use super::{build_host_router, lookup, spawn, HostConfig};
use pm_data::{PgPoolConfig, PgPoolHandle};
use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) async fn with_schema<F: std::future::Future<Output = ()> + 'static>(
    check: fn(HostConfig, PgPoolConfig) -> F,
) {
    let Ok(dsn) = std::env::var("PROOFMESH_DATABASE_URL") else {
        assert_ne!(
            std::env::var("PROOFMESH_REQUIRE_PG_TEST").as_deref(),
            Ok("1")
        );
        return;
    };
    let admin = PgPoolHandle::connect(&PgPoolConfig::new(&dsn))
        .await
        .unwrap();
    let schema = super::create_test_schema(&admin, "pm_worker_http").await;
    let config = HostConfig::from_lookup(lookup(&[
        ("PROOFMESH_DATABASE_URL", &dsn),
        ("PROOFMESH_RUST_PG_SCHEMA", &schema),
        ("PROOFMESH_RUST_ROUTES", "verifiers,live"),
        ("PROOFMESH_RUST_PUBLIC_DASHBOARD", "1"),
        ("PROOFMESH_RUST_PUBLIC_LIVE_CACHE_SECS", "60"),
        (
            "PROOFMESH_RUST_MEMBER_TOKENS",
            "Alice:worker-fixture:draft_verifier",
        ),
    ]))
    .unwrap();
    let local = tokio::task::LocalSet::new();
    let fixture_config = PgPoolConfig::new(dsn).with_schema(&schema);
    let test = local.spawn_local(check(config, fixture_config));
    let result = local.run_until(test).await;
    sqlx::query(&format!("DROP SCHEMA {schema} CASCADE"))
        .execute(admin.pool())
        .await
        .unwrap();
    admin.close().await;
    result.unwrap();
}

pub(super) async fn migrated_pool(fixture_config: PgPoolConfig) -> PgPoolHandle {
    let pool = PgPoolHandle::connect(&fixture_config).await.unwrap();
    pm_data::apply_schema_migrations(
        &pool,
        &pm_data::load_schema_bundle().unwrap(),
        pm_router::now_seconds(),
    )
    .await
    .unwrap();
    pool
}

#[tokio::test]
async fn github_verifier_promotion_keeps_device_and_prover_sessions() {
    with_schema(check_promotion).await;
}

async fn check_promotion(mut config: HostConfig, fixture_config: PgPoolConfig) {
    use pm_service::auth::sha256_bearer;
    use reqwest::StatusCode;

    let pool = migrated_pool(fixture_config).await;
    config.github_login = true;
    config.routes.insert(pm_router::RouteGroup::ProverAgents);
    config.routes.insert(pm_router::RouteGroup::AdminControl);
    let url = spawn(build_host_router(&config).await.unwrap()).await;
    let admin = format!("pm_web_{}", "a".repeat(43));
    let device = format!("pm_device_{}", "v".repeat(43));
    let prover = format!("pm_device_{}", "p".repeat(43));
    sqlx::query(
        r#"INSERT INTO github_members(github_id, login, member_id, roles, joined_at) VALUES
        (1,'admin','Admin','["admin"]',1),(2,'user','User','["draft_verifier","prover"]',1),
        (3,'other','Other','["draft_verifier"]',1)"#,
    )
    .execute(pool.pool())
    .await
    .unwrap();
    sqlx::query("INSERT INTO github_sessions VALUES ($1,1,'admin',$2)")
        .bind(sha256_bearer(&admin))
        .bind(pm_router::now_seconds() + 600.0)
        .execute(pool.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO github_devices(github_id,name,role,token_hash) VALUES
        (2,'desk','draft_verifier',$1),(2,'desk','prover',$2),
        (2,'laptop','draft_verifier','second'),(3,'desk','draft_verifier','other')",
    )
    .bind(sha256_bearer(&device))
    .bind(sha256_bearer(&prover))
    .execute(pool.pool())
    .await
    .unwrap();
    let client = reqwest::Client::new();
    let agents = format!("{url}/api/me/agents");
    let snapshot = client
        .get(&agents)
        .bearer_auth(&prover)
        .send()
        .await
        .unwrap();
    assert_eq!(snapshot.status(), StatusCode::OK);
    let attach = client
        .post(format!("{agents}/attach"))
        .bearer_auth(&prover)
        .header("content-type", "application/json")
        .body(r#"{"slot":1}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(attach.status(), StatusCode::CREATED);
    let instance: pm_domain::ProverAttachResult =
        serde_json::from_str(&attach.text().await.unwrap()).unwrap();
    let heartbeat = || {
        client
            .post(format!("{url}/api/verifiers/heartbeat"))
            .bearer_auth(&device)
            .header("content-type", "application/json")
            .body(
                json!({
                    "worker_id": "desk",
                    "backend": "lean",
                    "worker_version": "2.14.0",
                    "capabilities": {"only_own": true}
                })
                .to_string(),
            )
            .send()
    };
    let promote = |roles: Value| {
        client
            .post(format!("{url}/api/admin/github/promote-verifier"))
            .header("cookie", format!("__Host-proofmesh_session={admin}"))
            .header("content-type", "application/json")
            .body(json!({"github_id":2,"member_id":"User","expected_roles":roles}).to_string())
            .send()
    };
    let worker = || {
        sqlx::query_as::<_, (i32, bool)>(
            "SELECT trusted, (capabilities::jsonb->>'only_own')::boolean
             FROM verifier_workers WHERE worker_id='desk'",
        )
        .fetch_one(pool.pool())
    };
    assert_eq!(heartbeat().await.unwrap().status(), StatusCode::OK);
    assert_eq!(worker().await.unwrap(), (0, true));
    assert_eq!(
        promote(json!(["draft_verifier"])).await.unwrap().status(),
        StatusCode::CONFLICT
    );
    let roles = json!(["draft_verifier", "prover"]);
    let (first, second) = tokio::join!(promote(roles.clone()), promote(roles));
    let mut statuses = [first.unwrap().status(), second.unwrap().status()];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    assert_eq!(worker().await.unwrap(), (0, true));
    assert_eq!(heartbeat().await.unwrap().status(), StatusCode::OK);
    assert_eq!(worker().await.unwrap(), (1, true));
    let devices: Vec<(String, String)> = sqlx::query_as(
        "SELECT token_hash, role FROM github_devices
         WHERE token_hash IN ('second','other') ORDER BY token_hash",
    )
    .fetch_all(pool.pool())
    .await
    .unwrap();
    assert_eq!(
        devices,
        vec![
            ("other".into(), "draft_verifier".into()),
            ("second".into(), "trusted_verifier".into())
        ]
    );
    let pulse = client
        .post(format!("{agents}/heartbeat"))
        .bearer_auth(&instance.token)
        .header("content-type", "application/json")
        .body("{}")
        .send()
        .await
        .unwrap();
    assert_eq!(pulse.status(), StatusCode::OK);
    let result: pm_domain::ProverPulseResult =
        serde_json::from_str(&pulse.text().await.unwrap()).unwrap();
    assert!(!result.stop);
    let audits: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM github_audit
         WHERE github_id=2 AND actor='Admin' AND action='promote_verifier'",
    )
    .fetch_one(pool.pool())
    .await
    .unwrap();
    assert_eq!(audits, 1);
    pool.close().await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires PM_WORKER_BINARY, PM_EXECUTOR_LEAN_BIN and disposable PG16"]
async fn standalone_personal_worker_real_lean() {
    with_schema(standalone).await;
}

#[cfg(target_os = "linux")]
async fn standalone(mut config: HostConfig, fixture_config: PgPoolConfig) {
    use std::{
        env, fs,
        os::unix::fs::{DirBuilderExt, PermissionsExt},
        path::PathBuf,
        process::Command,
    };
    let binary = PathBuf::from(env::var_os("PM_WORKER_BINARY").unwrap());
    let bin = PathBuf::from(env::var_os("PM_EXECUTOR_LEAN_BIN").unwrap());
    let pool = migrated_pool(fixture_config).await;
    let root = env::temp_dir().join(format!(
        "pm_node_{}_{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(root.clone());
    let project = root.join("project");
    let state = root.join("state");
    let token = root.join("device");
    fs::create_dir(&project).unwrap();
    fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
    fs::write(&token, "worker-fixture").unwrap();
    fs::set_permissions(&token, fs::Permissions::from_mode(0o600)).unwrap();
    let pin = "leanprover/lean4:v4.36.0";
    let revision = "a".repeat(40);
    fs::write(project.join("lean-toolchain"), pin).unwrap();
    fs::write(project.join(".proofmesh-revision"), &revision).unwrap();
    fs::write(
        project.join("lakefile.toml"),
        "name = 'fixture'\nversion = '0.0.1'\n",
    )
    .unwrap();
    assert!(Command::new(bin.join("lake"))
        .current_dir(&project)
        .arg("update")
        .status()
        .unwrap()
        .success());
    let manifest = Command::new("sha256sum")
        .arg(project.join("lake-manifest.json"))
        .output()
        .unwrap();
    assert!(manifest.status.success());
    let digest = String::from_utf8(manifest.stdout)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_owned();
    sqlx::query("INSERT INTO verification_jobs(job_id,kind,backend,source,expected_signature,allow_sorry,created_at,trust_tier,preferred_member_id,priority) VALUES
    ('ok','L1','lean','theorem goal : True := by trivial','theorem goal : True',0,1,'DRAFT','Alice',3),
    ('bad','L1','lean','theorem goal : False := by trivial','theorem goal : False',0,1,'DRAFT','Alice',2),
    ('template','L1','lean','theorem goal : True := by sorry','theorem goal : True',1,1,'DRAFT','Alice',1),
    ('other','L1','lean','','',0,1,'DRAFT','Bob',20),('official','L1','lean','','',0,1,'AUTHORITATIVE','Alice',30)").execute(pool.pool()).await.unwrap();
    config.background_tasks = false;
    let url = spawn(build_host_router(&config).await.unwrap()).await;
    tokio::task::spawn_blocking(move || {
        for expected in ["confirmed", "confirmed", "confirmed", "idle"] {
            let output = Command::new(&binary)
                .args(["--personal", "--once"])
                .env_clear()
                .env("PROOFMESH_WORKER_MODE", "isolated-personal")
                .env("PROOFMESH_URL", &url)
                .env("PROOFMESH_WORKER_ID", "fixture-personal")
                .env("PROOFMESH_WORKER_STATE", &state)
                .env("PROOFMESH_TOKEN_FILE", &token)
                .env("PROOFMESH_LEAN_PROJECT", &project)
                .env("PROOFMESH_LEAN_BIN", &bin)
                .env("PROOFMESH_LEAN_TOOLCHAIN", pin)
                .env("PROOFMESH_LAKE_MANIFEST_SHA256", &digest)
                .env("PROOFMESH_PROJECT_REVISION", &revision)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), expected);
        }
    })
    .await
    .unwrap();
    let rows: Vec<(String, String, i32, Option<String>)> = sqlx::query_as(
        "SELECT job_id,status,attempts,result_json FROM verification_jobs ORDER BY job_id",
    )
    .fetch_all(pool.pool())
    .await
    .unwrap();
    assert_eq!(rows.len(), 5);
    for (id, status, attempts, raw) in rows {
        if matches!(id.as_str(), "official" | "other") {
            assert_eq!(status, "QUEUED");
            assert_eq!(attempts, 0);
            continue;
        }
        assert_eq!(attempts, 1);
        assert_eq!(status, if id == "bad" { "FAILED" } else { "DONE" });
        let receipt: Value = serde_json::from_str(&raw.unwrap()).unwrap();
        assert_eq!(receipt["compiler_checked"], true);
        assert_eq!(receipt["guard_ok"], true);
        assert_eq!(receipt["ok"], id != "bad");
        if id == "template" {
            assert!(receipt["verifiable_fact"]
                .as_str()
                .unwrap()
                .contains("placeholders"));
        }
        if id == "bad" {
            assert_eq!(receipt["execution_class"], "LEAN_DIAG");
        }
    }
    pool.close().await;
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "requires PM_WORKER_BINARY, PM_EXECUTOR_LEAN_BIN and pinned PM_WORKER_MATHLIB_PROJECT"]
async fn standalone_shared_drafts_real_mathlib() {
    with_schema(shared_node).await;
}

#[cfg(target_os = "linux")]
async fn shared_node(mut config: HostConfig, fixture_config: PgPoolConfig) {
    use std::{env, fs, os::unix::fs::PermissionsExt, process::Command};
    let pool = migrated_pool(fixture_config).await;
    let db = pool.pool();
    sqlx::query("INSERT INTO tasks(task_id,module_name,frozen_statement,imports,backend,status,dispatch_enabled) VALUES('demo','Demo','fixture','[]','lean','ACTIVE',1)").execute(db).await.unwrap();
    sqlx::query("INSERT INTO nodes(node_id,task_id,statement,imports,status) VALUES('demo_root','demo','fixture','[]','VERIFIED')").execute(db).await.unwrap();
    sqlx::query(r#"INSERT INTO verification_jobs(job_id,kind,backend,source,expected_signature,allowed_imports,requires_mathlib,created_at,trust_tier,preferred_member_id,submission_member_id,submission_operation,task_id,node_id,priority) VALUES
    ('shared','L1','lean','import Mathlib
theorem goal : Nat.Prime 2 := Nat.prime_two','theorem goal : Nat.Prime 2','["Mathlib"]',1,1,'DRAFT','Bob','Bob','verify_draft','demo','demo_root',1),
    ('invalid','L1','lean','theorem bad : False := by trivial','theorem bad : False','[]',0,1,'DRAFT','Bob','Bob','verify_draft','demo','demo_root',2),
    ('formal','L1','lean','','','[]',0,1,'AUTHORITATIVE','Alice',NULL,NULL,NULL,NULL,100),
    ('private','L1','lean','','','[]',0,1,'DRAFT','Bob',NULL,NULL,NULL,NULL,100)"#).execute(db).await.unwrap();
    config.background_tasks = false;
    let url = spawn(build_host_router(&config).await.unwrap()).await;
    tokio::task::spawn_blocking(move || {
        let state = env::temp_dir().join(format!(
            "pm_shared_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
        let token = state.join("device");
        fs::write(&token, "worker-fixture").unwrap();
        fs::set_permissions(&token, fs::Permissions::from_mode(0o600)).unwrap();
        let mut command = Command::new(env::var_os("PM_WORKER_BINARY").unwrap());
        command
            .args(["--shared-drafts", "--once"])
            .env_clear()
            .env("PROOFMESH_WORKER_MODE", "isolated-shared-drafts")
            .env("PROOFMESH_SHARED_SLOT_MEMORY", "16g")
            .env("PROOFMESH_URL", url)
            .env("PROOFMESH_WORKER_ID", "fixture-shared")
            .env("PROOFMESH_WORKER_STATE", &state)
            .env("PROOFMESH_TOKEN_FILE", token)
            .env(
                "PROOFMESH_LEAN_PROJECT",
                env::var_os("PM_WORKER_MATHLIB_PROJECT").unwrap(),
            )
            .env(
                "PROOFMESH_LEAN_BIN",
                env::var_os("PM_EXECUTOR_LEAN_BIN").unwrap(),
            )
            .env("PROOFMESH_LEAN_TOOLCHAIN", "leanprover/lean4:v4.36.0")
            .env(
                "PROOFMESH_LAKE_MANIFEST_SHA256",
                "11887e45895bc6c521059db7957e78e9fd7aec1884e8c931db4a42be6c1af9b5",
            )
            .env(
                "PROOFMESH_PROJECT_REVISION",
                "fc4f59e577feb1a4956671bc04ac18aaaf8cd842",
            );
        for (key, invalid, valid) in [
            (
                "PROOFMESH_WORKER_MODE",
                "isolated-personal",
                "isolated-shared-drafts",
            ),
            ("PROOFMESH_SHARED_SLOT_MEMORY", "8g", "16g"),
            (
                "PROOFMESH_LEAN_TOOLCHAIN",
                "leanprover/lean4:v4.35.0",
                "leanprover/lean4:v4.36.0",
            ),
        ] {
            let out = command.env(key, invalid).output().unwrap();
            assert!(!out.status.success());
            assert!(
                String::from_utf8_lossy(&out.stderr).contains("configuration")
                    || String::from_utf8_lossy(&out.stderr).contains("credentials")
            );
            command.env(key, valid);
        }
        for expected in ["confirmed", "confirmed", "idle"] {
            let out = command.output().unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), expected);
        }
        fs::remove_dir_all(state).unwrap();
    })
    .await
    .unwrap();
    let checks: Value = sqlx::query_scalar(
        "SELECT selfcheck_state::jsonb FROM verifier_workers
         WHERE worker_id='fixture-shared' AND trusted=0 AND member_id='Alice'
         AND capabilities::jsonb->>'participant_shared_drafts'='true'",
    )
    .fetch_one(db)
    .await
    .unwrap();
    for name in ["L1", "L1_MATHLIB"] {
        assert_eq!(checks[name]["ok"], true, "{checks}");
    }
    let rows: Vec<(String, String, i32, Option<String>)> = sqlx::query_as(
        "SELECT job_id,status,attempts,result_json FROM verification_jobs ORDER BY job_id",
    )
    .fetch_all(db)
    .await
    .unwrap();
    assert_eq!(rows.len(), 4);
    for (id, status, attempts, raw) in rows {
        if matches!(id.as_str(), "shared" | "invalid") {
            assert_eq!(
                status,
                if id == "shared" { "DONE" } else { "FAILED" },
                "{raw:?}"
            );
            assert_eq!(attempts, 1);
            let result: Value = serde_json::from_str(&raw.unwrap()).unwrap();
            assert_eq!(result["compiler_checked"], true);
            assert_eq!(result["guard_ok"], true);
            if id == "invalid" {
                assert_eq!(result["execution_class"], "LEAN_DIAG");
            }
        } else {
            assert_eq!(status, "QUEUED");
            assert_eq!(attempts, 0);
        }
    }
    pool.close().await;
}

#[tokio::test]
async fn queue_notifications_do_not_bypass_reclaim_interval() {
    with_schema(check_queue_isolation).await;
}

async fn check_queue_isolation(mut config: HostConfig, fixture: PgPoolConfig) {
    use std::time::Duration;

    let pool = migrated_pool(fixture).await;
    let channel = pm_data::queue_channel_for_schema(config.pg_schema.as_deref());
    config.routes.insert(pm_router::RouteGroup::Metrics);
    config.member_tokens = crate::config::parse_member_tokens("Ops:metrics-fixture:admin").unwrap();
    config.background_tasks = true;
    config.reclaim_interval = Duration::from_secs(120);
    config.queue_poll_interval = Duration::from_millis(50);
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(3))
        .build()
        .unwrap();
    for slots in [1, 2, 3] {
        config.pg_max_connections = slots;
        let host = super::build_host_runtime(
            &config,
            #[cfg(unix)]
            None,
        )
        .await
        .unwrap();
        let url = spawn(host.router).await;
        let metrics = || async {
            let response = client
                .get(format!("{url}/metrics"))
                .bearer_auth("metrics-fixture")
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 200);
            response.text().await.unwrap()
        };
        let leader = "proofmesh_rust_reclaim_runs_total{outcome=\"leader\"} 1";
        tokio::time::timeout(Duration::from_secs(6), async {
            loop {
                let before = metrics().await;
                if before.lines().any(|line| line == leader) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("timer-driven reclaim must leave the pool available");
        // Allow several fallback polls and actual notifications to reach the Host.
        let mut received = false;
        for _ in 0..8 {
            sqlx::query("SELECT pg_notify($1,'reclaimed')")
                .bind(&channel)
                .execute(pool.pool())
                .await
                .unwrap();
            tokio::time::sleep(Duration::from_millis(50)).await;
            let text = metrics().await;
            assert!(
                text.lines().any(|line| line == leader),
                "queue event triggered a sweep"
            );
            let notifications = text
                .lines()
                .find_map(|line| line.strip_prefix("proofmesh_rust_queue_notify_events_total "))
                .expect("notification counter")
                .parse::<u64>()
                .unwrap();
            received |= notifications > 0;
        }
        assert_eq!(received, slots > 1);
        tokio::time::timeout(Duration::from_secs(5), host.background.shutdown())
            .await
            .unwrap();
    }
    pool.close().await;
}

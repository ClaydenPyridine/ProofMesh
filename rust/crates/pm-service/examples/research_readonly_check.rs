//! Repeatable read-only research-data check for proof agents (#725 1A/1D).
//!
//! Calls the existing MCP tools with the caller's credential and prints:
//!   1. a short human-readable summary on stderr, and
//!   2. machine-readable evidence JSON on stdout (and optional `--out`).
//!
//! The tool never performs a lease, claim, write, dispatch, or promotion. It
//! reuses the live MCP response fields instead of maintaining a second catalog.
//!
//! Usage:
//!   research_readonly_check --url <MCP_URL> --token-file <PATH> \
//!     --task-id <TASK_ID> --query <QUERY> \
//!     [--route-description <TEXT>] [--parity-class <CLASS>] \
//!     [--shift-regime <REGIME>] [--limit <N>] [--out <REPORT.json>]
//!
//! Environment fallbacks: `PROOFMESH_MCP_URL`, `PROOFMESH_TOKEN` (or
//! `PROOFMESH_TOKEN_FILE`) for the URL and credential.  The credential is never
//! echoed or included in the report.

use flate2::read::GzDecoder;
use reqwest::header::{ACCEPT, ACCEPT_ENCODING, AUTHORIZATION, CONTENT_TYPE};
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const REPORT_SCHEMA_VERSION: u32 = 1;

fn usage() -> &'static str {
    "research_readonly_check --url <MCP_URL> --token-file <PATH> \
     --task-id <TASK_ID> --query <QUERY> \
     [--route-description <TEXT>] [--parity-class <CLASS>] \
     [--shift-regime <REGIME>] [--limit <N>] [--out <REPORT.json>]"
}

struct Client {
    http: reqwest::Client,
    url: String,
    token: String,
    next_id: u64,
}

impl Client {
    fn new(url: String, token: String) -> Result<Self, String> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(90))
            .build()
            .map_err(|error| format!("build HTTP client failed: {error}"))?;
        Ok(Self {
            http,
            url,
            token,
            next_id: 0,
        })
    }

    async fn rpc(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let body = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let response = self
            .http
            .post(&self.url)
            .header(AUTHORIZATION, format!("Bearer {}", self.token))
            .header(ACCEPT, "application/json, text/event-stream")
            .header(ACCEPT_ENCODING, "gzip")
            .header(CONTENT_TYPE, "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|error| format!("MCP {method} request failed: {error}"))?;
        let status = response.status();
        let encoding = response
            .headers()
            .get(reqwest::header::CONTENT_ENCODING)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        let bytes = response
            .bytes()
            .await
            .map_err(|error| format!("MCP {method} read failed: {error}"))?;
        let decoded = if encoding == "gzip" {
            let mut decoder = GzDecoder::new(bytes.as_ref());
            let mut text = Vec::new();
            decoder
                .read_to_end(&mut text)
                .map_err(|error| format!("MCP {method} gzip decode failed: {error}"))?;
            text
        } else {
            bytes.to_vec()
        };
        let text = String::from_utf8(decoded)
            .map_err(|error| format!("MCP {method} non-UTF-8 response: {error}"))?;
        if !status.is_success() {
            return Err(format!(
                "MCP {method} HTTP {status}: {}",
                text.chars().take(240).collect::<String>()
            ));
        }
        let payload =
            if text.trim_start().starts_with("data:") || text.trim_start().starts_with("event:") {
                let line = text
                    .lines()
                    .filter_map(|line| line.strip_prefix("data:"))
                    .next_back()
                    .ok_or_else(|| format!("MCP {method} returned no data line"))?;
                line.trim()
            } else {
                text.trim()
            };
        serde_json::from_str(payload).map_err(|error| format!("MCP {method} invalid JSON: {error}"))
    }

    async fn initialize(&mut self) -> Result<Vec<String>, String> {
        let _ = self
            .rpc(
                "initialize",
                json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": {"name": "proofmesh-research-readonly-check", "version": "1.0"}
                }),
            )
            .await?;
        let tools = self
            .rpc("tools/list", json!({}))
            .await?
            .pointer("/result/tools")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Ok(tools
            .iter()
            .filter_map(|tool| tool.get("name").and_then(Value::as_str))
            .map(str::to_string)
            .collect())
    }

    async fn call(&mut self, name: &str, arguments: Value) -> Result<Value, String> {
        let response = self
            .rpc("tools/call", json!({"name": name, "arguments": arguments}))
            .await?;
        if let Some(error) = response.get("error") {
            return Ok(json!({"_jsonrpc_error": error}));
        }
        let result = response.get("result").cloned().unwrap_or_else(|| json!({}));
        let text = result
            .pointer("/content/0/text")
            .and_then(Value::as_str)
            .unwrap_or("");
        let mut parsed: Value = serde_json::from_str(text)
            .unwrap_or_else(|_| json!({"text": text.chars().take(2000).collect::<String>()}));
        if result
            .get("isError")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            if let Some(object) = parsed.as_object_mut() {
                object.insert("_tool_is_error".into(), json!(true));
            }
        }
        Ok(parsed)
    }
}

fn value_text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn selected_case(value: &Value) -> Value {
    json!({
        "id": value.get("id"),
        "decl_name": value.get("decl_name"),
        "qualified_name": value.get("qualified_name"),
        "corpus_source": value.get("corpus_source"),
        "unconditional": value.get("unconditional"),
        "assumes_grh": value.get("assumes_grh"),
        "assumes_rh": value.get("assumes_rh"),
        "assumes_eh": value.get("assumes_eh"),
    })
}

fn success_status(payload: &Value) -> (&'static str, String) {
    if let Some(error) = payload.get("_jsonrpc_error") {
        return ("error", format!("JSON-RPC error: {error}"));
    }
    if let Some(error) = payload.get("_transport_error") {
        return ("error", format!("transport error: {error}"));
    }
    if payload.get("available").and_then(Value::as_bool) != Some(true) {
        return (
            "unavailable",
            value_text(payload, "hint").if_empty("search_success_cases unavailable"),
        );
    }
    if payload
        .get("using_builtin_fixture")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return (
            "builtin_fixture_only",
            value_text(payload, "hint").if_empty("built-in fixture index in use"),
        );
    }
    if payload
        .get("load_warning")
        .is_some_and(|warning| !warning.is_null())
    {
        return ("env_index_load_failed", value_text(payload, "load_warning"));
    }
    if payload.get("total_matches").and_then(Value::as_u64) == Some(0) {
        return (
            "real_index_zero_hits",
            "full corpus index loaded; zero matches".into(),
        );
    }
    (
        "real_index_hits",
        format!(
            "full corpus index loaded; {} match(es)",
            payload
                .get("total_matches")
                .and_then(Value::as_u64)
                .unwrap_or(0)
        ),
    )
}

trait EmptyFallback {
    fn if_empty(self, fallback: &str) -> String;
}

impl EmptyFallback for String {
    fn if_empty(self, fallback: &str) -> String {
        if self.is_empty() {
            fallback.to_string()
        } else {
            self
        }
    }
}

fn toolkit_status(payload: &Value) -> (&'static str, String) {
    if let Some(error) = payload.get("_jsonrpc_error") {
        return ("error", format!("JSON-RPC error: {error}"));
    }
    if let Some(error) = payload.get("_transport_error") {
        return ("error", format!("transport error: {error}"));
    }
    if payload.get("available").and_then(Value::as_bool) != Some(true) {
        return (
            "unavailable",
            value_text(payload, "hint").if_empty("toolkit catalog unavailable"),
        );
    }
    match payload.get("total_matches").and_then(Value::as_u64) {
        Some(0) => (
            "available_zero_hits",
            "catalog available; zero matches".into(),
        ),
        Some(n) => (
            "available_hits",
            format!("catalog available; {n} match(es)"),
        ),
        None => (
            "available_unknown",
            "catalog available; no total_matches".into(),
        ),
    }
}

fn selected_toolkit_entries(payload: &Value) -> Vec<Value> {
    payload
        .get("entries")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .take(20)
                .map(|entry| {
                    json!({
                        "id": entry.get("id"),
                        "kind": entry.get("kind"),
                        "stage": entry.get("stage"),
                        "importable_in_task": entry.get("importable_in_task"),
                        "signature_index_ready": entry.get("signature_index_ready"),
                        "verifier_ready_observed": entry.get("verifier_ready_observed"),
                        "verifier_ready": entry.get("verifier_ready"),
                        "reuse_mode": entry.get("reuse_mode"),
                        "preconditions": entry.get("preconditions"),
                        "assumes_grh": entry.get("assumes_grh"),
                        "applicable_shift_regimes": entry.get("applicable_shift_regimes"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn selected_task(payload: &Value) -> Value {
    let task = payload.get("task").unwrap_or(&Value::Null);
    json!({
        "task_id": task.get("task_id"),
        "module_name": task.get("module_name"),
        "status": task.get("status"),
        "backend": task.get("backend"),
        "dispatch_enabled": task.get("dispatch_enabled"),
        "allowed_imports": task.get("allowed_imports"),
        "imports": task.get("imports"),
        "tags": task.get("tags"),
        "priority": task.get("priority"),
    })
}

fn selected_nodes(payload: &Value) -> Vec<Value> {
    payload
        .get("nodes")
        .and_then(Value::as_array)
        .map(|nodes| {
            nodes
                .iter()
                .take(20)
                .map(|node| {
                    json!({
                        "node_id": node.get("node_id"),
                        "status": node.get("status"),
                        "difficulty": node.get("difficulty"),
                        "dispatch_paused": node.get("dispatch_paused"),
                        "min_tier": node.get("min_tier"),
                        "preferred_tier": node.get("preferred_tier"),
                        "claimed_by": node.get("claimed_by"),
                        "lease_epoch": node.get("lease_epoch"),
                        "failure_count": node.get("failure_count"),
                        "parent_node_id": node.get("parent_node_id"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn selected_exploration_items(payload: &Value, key: &str) -> Vec<Value> {
    payload
        .get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .take(20)
                .map(|item| {
                    json!({
                        "work_id": item.get("work_id"),
                        "event_id": item.get("event_id"),
                        "status": item.get("status"),
                        "task_id": item.get("task_id"),
                        "category": item.get("category"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn barrier_status(payload: &Value) -> (&'static str, String) {
    if let Some(error) = payload.get("_jsonrpc_error") {
        return ("error", format!("JSON-RPC error: {error}"));
    }
    if let Some(error) = payload.get("_transport_error") {
        return ("error", format!("transport error: {error}"));
    }
    let hits = payload
        .get("barrier_hits")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let scanned = payload
        .get("scanned_entries")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if hits == 0 {
        (
            "no_barrier_matches_in_scope",
            format!("scanned {scanned} entries; no matches in the supplied scope"),
        )
    } else {
        (
            "barrier_matches",
            format!("scanned {scanned} entries; {hits} match(es) in the supplied scope"),
        )
    }
}

fn role_error(payload: &Value) -> Option<String> {
    payload
        .pointer("/_jsonrpc_error/message")
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn print_summary(report: &Value) {
    let success = &report["success_cases"];
    let toolkit = &report["toolkit_catalog"];
    let barriers = &report["barriers"];
    let task = &report["task"];
    let tools = &report["tools"];
    let coverage = &report["coverage"];
    eprintln!("ProofMesh read-only research check");
    eprintln!(
        "task:          {}",
        report["input"]["task_id"].as_str().unwrap_or("")
    );
    eprintln!(
        "query:         {}",
        report["input"]["query"].as_str().unwrap_or("")
    );
    eprintln!(
        "success cases: [{}] {}",
        success["status"].as_str().unwrap_or("?"),
        success["status_detail"].as_str().unwrap_or("")
    );
    if success["using_builtin_fixture"] == true {
        eprintln!("  WARNING: built-in fixture only; this is not the full corpus.");
    }
    eprintln!(
        "toolkit global:[{}] {}",
        toolkit["global"]["status"].as_str().unwrap_or("?"),
        toolkit["global"]["status_detail"].as_str().unwrap_or("")
    );
    eprintln!(
        "toolkit task:  [{}] {}",
        toolkit["task"]["status"].as_str().unwrap_or("?"),
        toolkit["task"]["status_detail"].as_str().unwrap_or("")
    );
    eprintln!(
        "toolkit task/importable: [{}] {}",
        toolkit["task_importable"]["status"].as_str().unwrap_or("?"),
        toolkit["task_importable"]["status_detail"]
            .as_str()
            .unwrap_or("")
    );
    eprintln!(
        "barriers:      [{}] {}",
        barriers["status"].as_str().unwrap_or("?"),
        barriers["status_detail"].as_str().unwrap_or("")
    );
    eprintln!(
        "task summary:  [{}] {}",
        task["summary_status"].as_str().unwrap_or("?"),
        task["summary_detail"].as_str().unwrap_or("")
    );
    eprintln!(
        "exploration:   [{}] {}",
        task["exploration_status"].as_str().unwrap_or("?"),
        task["exploration_detail"].as_str().unwrap_or("")
    );
    eprintln!(
        "tools: list_exploration={} claim_next_exploration={} claim_exploration={} delegate_exploration={}",
        tools["list_exploration"], tools["claim_next_exploration"],
        tools["claim_exploration"], tools["delegate_exploration"]
    );
    eprintln!(
        "missing-tool conclusion allowed: {} ({})",
        coverage["missing_math_tool_conclusion_allowed"],
        coverage["reason"].as_str().unwrap_or("")
    );
    eprintln!(
        "direct import candidates: {}; read-only report: {}",
        toolkit["direct_import_candidates"], report["read_only"]
    );
}

fn parse_args() -> Result<Value, String> {
    let mut url: Option<String> = std::env::var("PROOFMESH_MCP_URL").ok();
    let mut token_file: Option<PathBuf> = std::env::var("PROOFMESH_TOKEN_FILE")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(PathBuf::from);
    let mut task_id: Option<String> = None;
    let mut query: Option<String> = None;
    let mut route_description: Option<String> = None;
    let mut parity_class: Option<String> = None;
    let mut shift_regime: Option<String> = None;
    let mut limit: usize = 5;
    let mut out: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--url" => url = args.next(),
            "--token-file" => token_file = args.next().map(PathBuf::from),
            "--task-id" => task_id = args.next(),
            "--query" => query = args.next(),
            "--route-description" => route_description = args.next(),
            "--parity-class" => parity_class = args.next(),
            "--shift-regime" => shift_regime = args.next(),
            "--limit" => {
                limit = args
                    .next()
                    .ok_or_else(|| "--limit requires a value".to_string())?
                    .parse::<usize>()
                    .map_err(|_| "--limit must be a positive integer".to_string())?;
                if limit == 0 || limit > 50 {
                    return Err("--limit must be between 1 and 50".into());
                }
            }
            "--out" => out = args.next().map(PathBuf::from),
            "-h" | "--help" => return Err(usage().into()),
            other => return Err(format!("unknown argument: {other}\n{}", usage())),
        }
    }
    let url = url
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "missing --url or PROOFMESH_MCP_URL".to_string())?;
    let task_id = task_id
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "missing --task-id".to_string())?;
    let query = query
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "missing --query".to_string())?;
    let token = if let Some(path) = token_file {
        std::fs::read_to_string(&path)
            .map_err(|error| format!("read token file {} failed: {error}", path.display()))?
            .trim()
            .to_string()
    } else {
        std::env::var("PROOFMESH_TOKEN").map_err(|_| {
            "missing --token-file, PROOFMESH_TOKEN_FILE or PROOFMESH_TOKEN".to_string()
        })?
    };
    if token.is_empty() {
        return Err("credential is empty".into());
    }
    Ok(json!({
        "url": url,
        "token": token,
        "task_id": task_id,
        "query": query,
        "route_description": route_description,
        "parity_class": parity_class,
        "shift_regime": shift_regime,
        "limit": limit,
        "out": out,
    }))
}

fn print_usage() {
    eprintln!("{}", usage());
    eprintln!(
        "Environment: PROOFMESH_MCP_URL, PROOFMESH_TOKEN or PROOFMESH_TOKEN_FILE.\n\
         Human summary goes to stderr; machine-readable JSON goes to stdout."
    );
}

#[tokio::main]
async fn main() -> ExitCode {
    let options = match parse_args() {
        Ok(options) => options,
        Err(error) => {
            if error == usage() {
                print_usage();
            } else {
                eprintln!("error: {error}");
            }
            return ExitCode::from(2);
        }
    };
    let url = options["url"].as_str().unwrap_or("").to_string();
    let token = options["token"].as_str().unwrap_or("").to_string();
    let task_id = options["task_id"].as_str().unwrap_or("").to_string();
    let query = options["query"].as_str().unwrap_or("").to_string();
    let limit = options["limit"].as_u64().unwrap_or(5) as usize;
    let route_description = options["route_description"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| query.clone());
    let mut client = match Client::new(url, token) {
        Ok(client) => client,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let tools = match client.initialize().await {
        Ok(tools) => tools,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let visible = |name: &str| tools.iter().any(|tool| tool == name);

    let success = client
        .call("search_success_cases", json!({"query": query, "limit": 1}))
        .await
        .unwrap_or_else(|error| json!({"_transport_error": error}));
    let toolkit_global = client
        .call(
            "search_toolkit_catalog",
            json!({"query": query, "limit": limit}),
        )
        .await
        .unwrap_or_else(|error| json!({"_transport_error": error}));
    let toolkit_task = client
        .call(
            "search_toolkit_catalog",
            json!({"query": query, "task_id": task_id, "limit": limit}),
        )
        .await
        .unwrap_or_else(|error| json!({"_transport_error": error}));
    let toolkit_task_importable = client
        .call(
            "search_toolkit_catalog",
            json!({
                "query": query,
                "task_id": task_id,
                "only_importable": true,
                "limit": limit
            }),
        )
        .await
        .unwrap_or_else(|error| json!({"_transport_error": error}));
    let mut barrier_args = json!({"route_description": route_description});
    for key in ["parity_class", "shift_regime"] {
        if let Some(value) = options.get(key).and_then(Value::as_str) {
            barrier_args[key] = json!(value);
        }
    }
    let barriers = client
        .call("check_route_barriers", barrier_args)
        .await
        .unwrap_or_else(|error| json!({"_transport_error": error}));
    let task_summary = client
        .call(
            "get_task_summary",
            json!({"task_id": task_id, "limit": limit}),
        )
        .await
        .unwrap_or_else(|error| json!({"_transport_error": error}));
    let exploration = client
        .call(
            "list_exploration",
            json!({"task_id": task_id, "limit": limit}),
        )
        .await
        .unwrap_or_else(|error| json!({"_transport_error": error}));

    let (success_state, success_detail) = success_status(&success);
    let (global_state, global_detail) = toolkit_status(&toolkit_global);
    let (task_state, task_detail) = toolkit_status(&toolkit_task);
    let (importable_state, importable_detail) = toolkit_status(&toolkit_task_importable);
    let (barrier_state, barrier_detail) = barrier_status(&barriers);
    let (summary_state, summary_detail) = if let Some(message) = role_error(&task_summary) {
        ("role_denied", message)
    } else if task_summary.get("_transport_error").is_some() {
        (
            "error",
            task_summary["_transport_error"]
                .as_str()
                .unwrap_or("task summary request failed")
                .to_string(),
        )
    } else if task_summary.get("_jsonrpc_error").is_some() {
        ("error", "task summary JSON-RPC error".to_string())
    } else {
        (
            "visible",
            format!(
                "counts={} nodes_returned={}",
                task_summary.get("counts").cloned().unwrap_or(Value::Null),
                task_summary
                    .get("nodes")
                    .and_then(Value::as_array)
                    .map(Vec::len)
                    .unwrap_or(0)
            ),
        )
    };
    let (exploration_state, exploration_detail) = if exploration.get("_transport_error").is_some() {
        (
            "error",
            exploration["_transport_error"]
                .as_str()
                .unwrap_or("exploration request failed")
                .to_string(),
        )
    } else if exploration.get("_jsonrpc_error").is_some() {
        ("error", "exploration JSON-RPC error".to_string())
    } else {
        let orders = exploration
            .get("orders")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        let events = exploration
            .get("events")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        if orders == 0 && events == 0 {
            (
                "empty_or_not_visible",
                "list_exploration returned no orders/events for this task".to_string(),
            )
        } else {
            ("visible_work", format!("orders={orders} events={events}"))
        }
    };

    let entries = selected_toolkit_entries(&toolkit_task_importable);
    let direct_import_candidates = entries
        .iter()
        .filter(|entry| entry["reuse_mode"].as_str() == Some("direct_import"))
        .count();
    let success_full = matches!(success_state, "real_index_hits" | "real_index_zero_hits");
    let toolkit_global_ready =
        toolkit_global.get("available").and_then(Value::as_bool) == Some(true);
    let toolkit_task_ready = toolkit_task_importable
        .get("available")
        .and_then(Value::as_bool)
        == Some(true)
        || toolkit_task.get("available").and_then(Value::as_bool) == Some(true);
    let barriers_ready = !matches!(barrier_state, "error");
    let task_visible = summary_state == "visible";
    let mut reasons: Vec<String> = Vec::new();
    if !success_full {
        reasons.push(format!("success cases: {success_state}"));
    }
    if !toolkit_global_ready {
        reasons.push(format!("toolkit global: {global_state}"));
    }
    if !toolkit_task_ready {
        reasons.push(format!("toolkit task: {task_state}"));
    }
    if !barriers_ready {
        reasons.push(format!("barrier ledger: {barrier_state}"));
    }
    if !task_visible {
        reasons.push(format!("task summary: {summary_state}"));
    }
    let missing_tool_allowed = reasons.is_empty();
    let reason = if missing_tool_allowed {
        "all three search sources and the task summary are available".to_string()
    } else {
        format!(
            "do not create a 'missing math tool' conclusion while coverage is degraded: {}",
            reasons.join("; ")
        )
    };

    let report = json!({
        "schema_version": REPORT_SCHEMA_VERSION,
        "read_only": true,
        "input": {
            "task_id": task_id,
            "query": query,
            "route_description": route_description,
            "parity_class": options.get("parity_class"),
            "shift_regime": options.get("shift_regime"),
        },
        "success_cases": {
            "status": success_state,
            "status_detail": success_detail,
            "available": success.get("available"),
            "index_source": success.get("index_source"),
            "using_builtin_fixture": success.get("using_builtin_fixture"),
            "load_warning": success.get("load_warning"),
            "index_sha256": success.get("index_sha256"),
            "schema_version": success.get("schema_version"),
            "generator": success.get("generator"),
            "generator_version": success.get("generator_version"),
            "corpus": success.get("corpus"),
            "total_matches": success.get("total_matches"),
            "returned": success.get("returned"),
            "next_offset": success.get("next_offset"),
            "hint": success.get("hint"),
            "first_case": success.pointer("/cases/0").map(selected_case),
        },
        "toolkit_catalog": {
            "global": {
                "status": global_state,
                "status_detail": global_detail,
                "available": toolkit_global.get("available"),
                "revision": toolkit_global.get("revision"),
                "source_repo": toolkit_global.get("source_repo"),
                "total_matches": toolkit_global.get("total_matches"),
                "returned": toolkit_global.get("returned"),
                "next_offset": toolkit_global.get("next_offset"),
                "hint": toolkit_global.get("hint"),
                "entries": selected_toolkit_entries(&toolkit_global),
            },
            "task": {
                "status": task_state,
                "status_detail": task_detail,
                "available": toolkit_task.get("available"),
                "revision": toolkit_task.get("revision"),
                "source_repo": toolkit_task.get("source_repo"),
                "total_matches": toolkit_task.get("total_matches"),
                "returned": toolkit_task.get("returned"),
                "next_offset": toolkit_task.get("next_offset"),
                "hint": toolkit_task.get("hint"),
                "entries": selected_toolkit_entries(&toolkit_task),
            },
            "task_importable": {
                "status": importable_state,
                "status_detail": importable_detail,
                "available": toolkit_task_importable.get("available"),
                "total_matches": toolkit_task_importable.get("total_matches"),
                "returned": toolkit_task_importable.get("returned"),
                "hint": toolkit_task_importable.get("hint"),
                "entries": entries,
            },
            "direct_import_candidates": direct_import_candidates,
        },
        "barriers": {
            "status": barrier_state,
            "status_detail": barrier_detail,
            "scanned_entries": barriers.get("scanned_entries"),
            "ledger_pinned_commit": barriers.get("ledger_pinned_commit"),
            "ledger_snapshot_sha256": barriers.get("ledger_snapshot_sha256"),
            "ledger_source": barriers.get("ledger_source"),
            "filtered_out_by_scope": barriers.get("filtered_out_by_scope"),
            "blocking_entries": barriers.get("blocking_entries"),
            "red_flag": barriers.get("red_flag"),
            "barrier_hits": barriers.get("barrier_hits"),
            "query_terms": barriers.get("query_terms"),
        },
        "task": {
            "summary_status": summary_state,
            "summary_detail": summary_detail,
            "counts": task_summary.get("counts"),
            "task": selected_task(&task_summary),
            "nodes": selected_nodes(&task_summary),
            "exploration_status": exploration_state,
            "exploration_detail": exploration_detail,
            "exploration_orders": selected_exploration_items(&exploration, "orders"),
            "exploration_events": selected_exploration_items(&exploration, "events"),
        },
        "tools": {
            "visible_count": tools.len(),
            "search_success_cases": visible("search_success_cases"),
            "search_toolkit_catalog": visible("search_toolkit_catalog"),
            "check_route_barriers": visible("check_route_barriers"),
            "get_task_summary": visible("get_task_summary"),
            "list_exploration": visible("list_exploration"),
            "claim_next_exploration": visible("claim_next_exploration"),
            "claim_exploration": visible("claim_exploration"),
            "delegate_exploration": visible("delegate_exploration"),
            "read_only_check": visible("search_success_cases")
                && visible("search_toolkit_catalog")
                && visible("check_route_barriers"),
        },
        "coverage": {
            "success_cases_full_corpus": success_full,
            "toolkit_global_available": toolkit_global_ready,
            "toolkit_task_available": toolkit_task_ready,
            "barrier_ledger_available": barriers_ready,
            "task_summary_visible": task_visible,
            "missing_math_tool_conclusion_allowed": missing_tool_allowed,
            "reason": reason,
        },
    });

    print_summary(&report);
    let pretty = match serde_json::to_string_pretty(&report) {
        Ok(pretty) => pretty,
        Err(error) => {
            eprintln!("error: serialize report failed: {error}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(out) = options.get("out").and_then(Value::as_str) {
        if let Some(parent) = PathBuf::from(out)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            if let Err(error) = std::fs::create_dir_all(parent) {
                eprintln!("error: create output directory failed: {error}");
                return ExitCode::FAILURE;
            }
        }
        if let Err(error) = std::fs::write(out, format!("{pretty}\n")) {
            eprintln!("error: write report failed: {error}");
            return ExitCode::FAILURE;
        }
    }
    println!("{pretty}");
    ExitCode::SUCCESS
}

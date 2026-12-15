//! Native Prover read paths, broadcasts, and replan proposals.
//!
//! This module deliberately contains the MCP-shaped validation and response
//! assembly.  SQL and transaction boundaries stay in pm-data.

use super::{McpService, McpSession, NativeToolError};
use pm_data::{McpProverRepository, NodeWriteRepository};
use serde_json::{json, Value};

mod history;

const GUIDE: &str = crate::mcp::catalog::DECOMPOSITION_GUIDANCE;

pub(crate) fn input_schema(name: &str) -> Value {
    let properties = match name {
        "get_model_tiers" => json!({"model_id":{"type":"string"}}),
        "list_failure_history" => json!({
            "task_id":{"type":"string","minLength":1,"maxLength":512},
            "node_id":{"type":"string","minLength":1,"maxLength":128},
            "version":{"type":"integer","minimum":1,"maximum":i64::MAX},
            "failure_class":{"type":"string","enum":super::FAILURE_CLASSES},
            "strategy_fingerprint":{"type":"string","maxLength":96},
            "limit":{"type":"integer","minimum":1,"maximum":50,"default":20},
            "before_id":{"type":"integer","minimum":1,"maximum":i64::MAX},
        }),
        "list_global_notices" => {
            json!({"after_id":{"type":"integer","minimum":0},"unread":{"type":"boolean"}})
        }
        "acknowledge_global_notice" | "revoke_global_notice" => {
            json!({"notice_id":{"type":"integer","minimum":1}})
        }
        "publish_global_notice" => {
            json!({"request_key":{"type":"string","minLength":1,"maxLength":128},"body":{"type":"string","minLength":1,"maxLength":4096},"audience":{"type":"string","enum":["human","agent"]},"level":{"type":"string","enum":["info","warning","critical"]},"public":{"type":"boolean"},"action":{"type":"string","enum":["inform","normal","pause","focus"]},"task_id":{"type":"string"},"starts_at":{"type":"number"},"expires_at":{"type":"number"},"deadline":{"type":"number"}})
        }
        "propose_replan" => {
            json!({"target_node_id":{"type":"string"},"glue_proof":{"type":"string"},"rationale":{"type":"string"},"child_specs":{"type":"array"},"keep_children":{"type":"array"},"shared_child_ids":{"type":"array"},"glue_helpers":{"type":"string"},"model_id":{"type":"string"},"model_family":{"type":"string"},"harness":{"type":"string"}})
        }
        "list_replan_proposals" => {
            json!({"task_id":{"type":"string"},"status":{"type":"string","enum":["PENDING","APPROVED","REJECTED","SUPERSEDED"]}})
        }
        "review_replan_proposal" => {
            json!({"proposal_id":{"type":"string"},"decision":{"type":"string","enum":["approve","reject"]},"review_note":{"type":"string"},"small_case":{"type":"string"},"counterexample":{"type":"string"}})
        }
        "replan_node" => {
            json!({"node_id":{"type":"string","minLength":1},"new_statement":{"type":"string"},"child_specs":{"type":"array","maxItems":8},"glue_proof":{"type":"string"},"proof_body":{"type":"string"},"keep_children":{"type":"array","items":{"type":"string"}}})
        }
        "review_count_counterexample" => {
            json!({"node_id":{"type":"string","minLength":1},"failure_id":{"type":"integer","minimum":1},"decision":{"type":"string","enum":["confirm","dismiss"]},"review_note":{"type":"string","minLength":1,"maxLength":2048}})
        }
        "search_toolkit_catalog" => json!({
            "query":{"type":"string","minLength":1,"maxLength":256},
            "task_id":{"type":"string","minLength":1,"maxLength":512},
            "kind":{"type":"string","enum":["kit","barrier","literature","research"]},
            "stage":{"type":"string","minLength":1,"maxLength":128},
            "only_importable":{"type":"boolean","default":false},
            "limit":{"type":"integer","minimum":1,"maximum":20,"default":5},
            "offset":{"type":"integer","minimum":0,"default":0},
            "family_id":{"type":"string","minLength":1,"maxLength":128},
            "parity_class":{"type":"string","enum":super::promotion_gate::PARITY_CLASSES},
            "shift_regime":{"type":"string","enum":super::promotion_gate::SHIFT_REGIMES},
            "representation_kind":{"type":"string","enum":super::promotion_gate::REPRESENTATION_KINDS},
            "target_shift_regime":{"type":"string","enum":super::promotion_gate::SHIFT_REGIMES},
        }),
        "search_success_cases" => json!({
            "query":{"type":"string","maxLength":pm_success_miner::SEARCH_QUERY_MAX_BYTES,"description":"Optional keyword filter over declaration names, qualified names, signatures, files, techniques, roles and imports; every term must match."},
            "techniques":{"type":"array","items":{"type":"string","enum":pm_success_miner::TECHNIQUES},"maxItems":20,"description":"Every listed technique fingerprint must be present on the case."},
            "exclude_grh":{"type":"boolean","default":false,"description":"When true only unconditional cases are returned: every case mentioning GRH, RH or EH in its signature is dropped."},
            "proof_role":{"type":"string","enum":pm_success_miner::PROOF_ROLES,"description":"Exact proof-role filter."},
            "target_profile":{"type":"string","enum":pm_success_miner::TARGET_PROFILES,"description":"Rank by the built-in obstacle profile's coverage x compatibility x co-occurrence score."},
            "limit":{"type":"integer","minimum":1,"maximum":50,"default":10},
            "offset":{"type":"integer","minimum":0,"default":0},
        }),
        "check_route_barriers" => json!({
            "route_description":{"type":"string","minLength":1,"maxLength":4096},
            "route_id":{"type":"string","minLength":1,"maxLength":128},
            "parity_class":{"type":"string","enum":super::promotion_gate::PARITY_CLASSES},
            "shift_regime":{"type":"string","enum":super::promotion_gate::SHIFT_REGIMES},
        }),
        "validate_parity_promotion" => json!({
            "candidate":{"description":"Promotion candidate JSON object, or its JSON text as a string.","anyOf":[{"type":"object"},{"type":"string","minLength":1,"maxLength":65536}]},
            "candidate_json":{"type":"string","minLength":1,"maxLength":65536},
            "active_task_family_ids":{"type":"array","items":{"type":"string","minLength":1,"maxLength":128},"maxItems":256},
        }),
        _ => json!({}),
    };
    let mut schema = json!({"type":"object","properties":properties});
    let required = match name {
        "list_failure_history" => json!(["task_id"]),
        "acknowledge_global_notice" | "revoke_global_notice" => json!(["notice_id"]),
        "publish_global_notice" => json!(["request_key", "body"]),
        "propose_replan" => json!(["target_node_id", "glue_proof", "rationale"]),
        "list_replan_proposals" => json!(["task_id"]),
        "review_replan_proposal" => json!(["proposal_id", "decision"]),
        "replan_node" => json!(["node_id"]),
        "review_count_counterexample" => {
            json!(["node_id", "failure_id", "decision", "review_note"])
        }
        "search_toolkit_catalog" => json!(["query"]),
        _ => json!([]),
    };
    schema["required"] = required;
    if name == "check_route_barriers" {
        schema["anyOf"] = json!([
            {"required": ["route_description"]},
            {"required": ["route_id"]},
        ]);
    }
    if name == "validate_parity_promotion" {
        schema["anyOf"] = json!([
            {"required": ["candidate"]},
            {"required": ["candidate_json"]},
        ]);
    }
    schema
}

pub(crate) async fn execute<R: NodeWriteRepository + McpProverRepository>(
    service: &McpService<R>,
    session: &McpSession,
    name: &str,
    args: &Value,
    now: f64,
) -> Result<Option<Value>, NativeToolError> {
    let actor = session
        .auth
        .member_id
        .as_deref()
        .or(session.auth.agent_id.as_deref())
        .unwrap_or("anonymous");
    let result = match name {
        "get_decomposition_guide" => Some(json!({"format":"markdown","markdown":GUIDE})),
        "get_model_tiers" => {
            let model_id = args
                .get("model_id")
                .map(|id| {
                    id.as_str().ok_or_else(|| {
                        pm_domain::DomainError::BadRequest("model_id must be a string".into())
                    })
                })
                .transpose()?;
            Some(service.config.model_tiers.query(&session.auth, model_id)?)
        }
        "list_failure_history" => Some(history::list(service, session, args, now).await?),
        "list_global_notices" | "acknowledge_global_notice" => Some(
            service
                .repo
                .prover_notice_call(name, actor, args, now)
                .await
                .map_err(pm_data::DataError::into_domain)?,
        ),
        "publish_global_notice" | "revoke_global_notice" => Some(
            service
                .repo
                .prover_notice_call(name, actor, args, now)
                .await
                .map_err(pm_data::DataError::into_domain)?,
        ),
        "propose_replan" | "list_replan_proposals" | "review_replan_proposal" => Some(
            service
                .repo
                .prover_replan_call(name, actor, args, now)
                .await
                .map_err(pm_data::DataError::into_domain)?,
        ),
        "search_success_cases" => Some(search_success_cases(service, args)?),
        _ => None,
    };
    Ok(result)
}

/// Read-only success-proof-case search (`search_success_cases`).
///
/// The indexed corpus is static Rust data loaded by `pm-service`; this tool never
/// writes tasks, leases, failures, notes, or tool packages.
fn search_success_cases<R>(
    service: &McpService<R>,
    args: &Value,
) -> Result<Value, pm_domain::DomainError> {
    use pm_domain::DomainError;

    super::reject_embedded_credentials(args)?;
    let query = match args.get("query") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(_) => return Err(DomainError::BadRequest("query must be a string".into())),
    };
    let techniques = match args.get("techniques") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => {
            let mut out: Vec<String> = Vec::new();
            for item in items {
                let Some(name) = item.as_str() else {
                    return Err(DomainError::BadRequest(
                        "techniques must be an array of strings".into(),
                    ));
                };
                if !out.iter().any(|existing| existing == name) {
                    out.push(name.to_string());
                }
            }
            out
        }
        Some(_) => {
            return Err(DomainError::BadRequest(
                "techniques must be an array of strings".into(),
            ))
        }
    };
    let exclude_grh = super::optional_bool(args, "exclude_grh")?.unwrap_or(false);
    let proof_role = super::optional_nonempty_str(args, "proof_role")?.map(str::to_string);
    let target_profile = super::optional_nonempty_str(args, "target_profile")?.map(str::to_string);
    let limit_raw = super::optional_i64(args, "limit")?
        .unwrap_or(pm_success_miner::SEARCH_LIMIT_DEFAULT as i64);
    if !(1..=pm_success_miner::SEARCH_LIMIT_MAX as i64).contains(&limit_raw) {
        return Err(DomainError::BadRequest(format!(
            "limit must be an integer from 1 to {}",
            pm_success_miner::SEARCH_LIMIT_MAX
        )));
    }
    let offset_raw = super::optional_i64(args, "offset")?.unwrap_or(0);
    if offset_raw < 0 {
        return Err(DomainError::BadRequest(
            "offset must be a nonnegative 63-bit integer".into(),
        ));
    }
    let request = pm_success_miner::SearchRequest {
        query,
        techniques,
        exclude_grh,
        proof_role,
        target_profile,
        limit: limit_raw as usize,
        offset: offset_raw as usize,
    };
    let corpus = &service.config.success_cases;
    let response = corpus
        .index
        .search(&request)
        .map_err(DomainError::BadRequest)?;
    let mut payload = serde_json::to_value(&response)
        .map_err(|e| DomainError::Internal(format!("encode success case search: {e}")))?;
    let corpus_stats = serde_json::to_value(&corpus.index.corpus)
        .map_err(|e| DomainError::Internal(format!("encode corpus stats: {e}")))?;
    let assumptions = serde_json::to_value(&corpus.index.assumptions)
        .map_err(|e| DomainError::Internal(format!("encode assumption stats: {e}")))?;
    let obj = payload
        .as_object_mut()
        .ok_or_else(|| DomainError::Internal("success case payload is not an object".into()))?;
    obj.insert("available".into(), json!(true));
    obj.insert("read_only".into(), json!(true));
    obj.insert("index_source".into(), json!(corpus.source));
    obj.insert(
        "using_builtin_fixture".into(),
        json!(corpus.source == "builtin_fixture"),
    );
    obj.insert("load_warning".into(), json!(corpus.warning));
    obj.insert("index_sha256".into(), json!(corpus.index.canonical_sha256));
    obj.insert("schema_version".into(), json!(corpus.index.schema_version));
    obj.insert("generator".into(), json!(corpus.index.generator));
    obj.insert(
        "generator_version".into(),
        json!(corpus.index.generator_version),
    );
    obj.insert("corpus".into(), corpus_stats);
    obj.insert("assumptions".into(), assumptions);
    obj.insert("policy".into(), json!(pm_success_miner::SEARCH_POLICY));
    let hint = if corpus.source == "builtin_fixture" {
        "Built-in curated fixture index. Set PM_SUCCESS_CORPUS_INDEX to a full index built with `pm-success-miner index` to search the complete corpus."
    } else {
        "Index loaded from PM_SUCCESS_CORPUS_INDEX. Cases are static reference evidence; verify any transfer in Lean before use."
    };
    obj.insert("hint".into(), json!(hint));
    Ok(payload)
}

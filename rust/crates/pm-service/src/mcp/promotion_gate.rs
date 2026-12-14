//! Failure-ledger barrier radar and anti-hollow-reduction promotion gate (#725 Slice 3).
//!
//! The embedded snapshot is a compact keyword projection of the external
//! `goldbach-frontier` failure ledger pinned at commit `0a60c0de` (351 entries,
//! 335 index rows).  Only `FALSE`/`BARRIER` hits are marked as blocking red
//! flags; every promotion decision is deterministic and offline.

use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::OnceLock;

pub const PARITY_CLASSES: [&str; 5] = [
    "parity_blind",
    "breaks_fixed_shift",
    "breaks_reflected_hN",
    "level_of_dist_gt_half",
    "harman_type_ii",
];

pub const SHIFT_REGIMES: [&str; 4] = ["fixed_h", "averaged_h", "sparse_N", "reflected_all_even_N"];

pub const REPRESENTATION_KINDS: [&str; 6] = [
    "dirichlet_conv",
    "fourier",
    "ramanujan_sum",
    "bilinear_matrix",
    "divisor_slice",
    "spectral_trace",
];

pub const LEDGER_SNAPSHOT_JSON: &str = include_str!("goldbach_frontier_failures.json");

pub fn is_valid_parity_class(value: &str) -> bool {
    PARITY_CLASSES.contains(&value)
}

pub fn is_valid_shift_regime(value: &str) -> bool {
    SHIFT_REGIMES.contains(&value)
}

pub fn is_valid_representation_kind(value: &str) -> bool {
    REPRESENTATION_KINDS.contains(&value)
}

pub fn is_lowercase_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Reachability tier for promotion decisions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReachabilityTier {
    InsufficientEvidence,
    R2OpenOrUnprovedConjecture,
    R1KnownLocalReduction,
    R0ClassicalEstablished,
}

impl ReachabilityTier {
    pub fn as_str(self) -> &'static str {
        match self {
            ReachabilityTier::R0ClassicalEstablished => "R0_classical_established",
            ReachabilityTier::R1KnownLocalReduction => "R1_known_local_reduction",
            ReachabilityTier::R2OpenOrUnprovedConjecture => "R2_open_or_unproved_conjecture",
            ReachabilityTier::InsufficientEvidence => "insufficient_evidence",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "R0_classical_established" | "R0ClassicalEstablished" => {
                Some(ReachabilityTier::R0ClassicalEstablished)
            }
            "R1_known_local_reduction" | "R1KnownLocalReduction" => {
                Some(ReachabilityTier::R1KnownLocalReduction)
            }
            "R2_open_or_unproved_conjecture" | "R2OpenOrUnprovedConjecture" => {
                Some(ReachabilityTier::R2OpenOrUnprovedConjecture)
            }
            "insufficient_evidence" | "InsufficientEvidence" => {
                Some(ReachabilityTier::InsufficientEvidence)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FailureLedgerEntry {
    pub id: String,
    pub name: String,
    pub track: String,
    pub status: String,
    pub tags: Vec<String>,
    pub keywords: String,
}

impl FailureLedgerEntry {
    pub fn is_blocking(&self) -> bool {
        let upper = self.status.to_ascii_uppercase();
        upper.contains("FALSE") || upper.contains("BARRIER")
    }

    pub fn status_class(&self) -> &'static str {
        let upper = self.status.to_ascii_uppercase();
        if upper.contains("FALSE") {
            "FALSE"
        } else if upper.contains("BARRIER") {
            "BARRIER"
        } else {
            "ADVISORY"
        }
    }
}

#[derive(Clone, Debug)]
pub struct FailureLedgerSnapshot {
    pub source_repo: String,
    pub pinned_commit: String,
    pub entry_count: usize,
    pub entries: Vec<FailureLedgerEntry>,
}

impl FailureLedgerSnapshot {
    pub fn from_json_str(raw: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(raw)
            .map_err(|error| format!("invalid ledger snapshot JSON: {error}"))?;
        let source_repo = value
            .get("source_repo")
            .and_then(Value::as_str)
            .ok_or_else(|| "ledger snapshot missing source_repo".to_string())?
            .to_string();
        let pinned_commit = value
            .get("pinned_commit")
            .and_then(Value::as_str)
            .ok_or_else(|| "ledger snapshot missing pinned_commit".to_string())?
            .to_string();
        let raw_entries = value
            .get("entries")
            .and_then(Value::as_array)
            .ok_or_else(|| "ledger snapshot missing entries".to_string())?;
        let mut entries = Vec::with_capacity(raw_entries.len());
        let mut seen = BTreeSet::new();
        for raw_entry in raw_entries {
            let id = raw_entry
                .get("id")
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| "ledger snapshot entry missing id".to_string())?
                .to_string();
            if !seen.insert(id.clone()) {
                return Err(format!("duplicate ledger entry id {id}"));
            }
            let name = raw_entry
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let track = raw_entry
                .get("track")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let status = raw_entry
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let tags = raw_entry
                .get("tags")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let keywords = raw_entry
                .get("keywords")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            entries.push(FailureLedgerEntry {
                id,
                name,
                track,
                status,
                tags,
                keywords,
            });
        }
        let entry_count = entries.len();
        Ok(Self {
            source_repo,
            pinned_commit,
            entry_count,
            entries,
        })
    }
}

pub fn default_failure_ledger() -> &'static FailureLedgerSnapshot {
    static LEDGER: OnceLock<FailureLedgerSnapshot> = OnceLock::new();
    LEDGER.get_or_init(|| {
        FailureLedgerSnapshot::from_json_str(LEDGER_SNAPSHOT_JSON)
            .expect("embedded goldbach-frontier ledger snapshot must be valid")
    })
}

fn is_stopword(token: &str) -> bool {
    matches!(
        token,
        "the"
            | "and"
            | "for"
            | "with"
            | "from"
            | "that"
            | "this"
            | "all"
            | "are"
            | "was"
            | "not"
            | "but"
            | "can"
            | "into"
            | "their"
            | "its"
            | "has"
            | "have"
            | "will"
            | "would"
            | "over"
            | "only"
            | "more"
            | "than"
            | "when"
            | "then"
            | "also"
            | "any"
            | "every"
            | "one"
            | "two"
            | "three"
            | "four"
            | "use"
            | "using"
            | "via"
            | "per"
            | "such"
            | "may"
            | "must"
            | "should"
            | "could"
            | "does"
            | "is"
            | "of"
            | "to"
            | "in"
            | "on"
            | "as"
            | "at"
            | "by"
            | "or"
            | "if"
            | "it"
            | "be"
            | "an"
            | "a"
            | "theorem"
            | "bound"
            | "bounds"
            | "identity"
            | "trivial"
            | "classical"
            | "explicit"
            | "constant"
            | "constants"
            | "family"
            | "candidate"
            | "true"
            | "reduction"
            | "even"
            | "large"
            | "sufficiently"
            | "small"
            | "lemma"
            | "lemmas"
            | "grid"
            | "rectangular"
            | "finite"
            | "combinatorial"
            | "combinatoric"
    )
}

fn tokenize_route_text(text: &str) -> BTreeSet<String> {
    let mut tokens = BTreeSet::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            current.push(ch.to_ascii_lowercase());
        } else if !current.is_empty() {
            if current.len() >= 3 && !is_stopword(&current) {
                tokens.insert(current.clone());
            }
            current.clear();
        }
    }
    if current.len() >= 3 && !is_stopword(&current) {
        tokens.insert(current);
    }
    tokens
}

#[derive(Clone, Debug, Default)]
pub struct RouteBarrierQuery {
    pub query: String,
    pub family_id: Option<String>,
    pub parity_class: Option<String>,
    pub shift_regime: Option<String>,
    pub missing_inputs: Vec<String>,
}

impl RouteBarrierQuery {
    pub fn new(query: &str) -> Self {
        Self {
            query: query.to_string(),
            ..Default::default()
        }
    }

    fn needles(&self) -> BTreeSet<String> {
        let mut needles = tokenize_route_text(&self.query);
        if let Some(family_id) = &self.family_id {
            needles.extend(tokenize_route_text(family_id));
        }
        for missing in &self.missing_inputs {
            needles.extend(tokenize_route_text(missing));
        }
        needles
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BarrierHit {
    pub id: String,
    pub name: String,
    pub track: String,
    pub status: String,
    pub status_class: String,
    pub severity: String,
    pub flagged_red: bool,
    pub blocking: bool,
    pub matched_terms: Vec<String>,
    pub matched_count: usize,
}

impl BarrierHit {
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "track": self.track,
            "status": self.status,
            "status_class": self.status_class,
            "severity": self.severity,
            "flagged_red": self.flagged_red,
            "blocking": self.blocking,
            "matched_terms": self.matched_terms,
            "matched_count": self.matched_count,
        })
    }
}

#[derive(Clone, Debug)]
pub struct BarrierRadarReport {
    pub query_terms: Vec<String>,
    pub scanned_entries: usize,
    pub blocking_entries: usize,
    pub barrier_hits: Vec<BarrierHit>,
    pub red_flag: bool,
    pub ledger_source: String,
    pub ledger_pinned_commit: String,
}

impl BarrierRadarReport {
    pub fn to_json(&self) -> Value {
        json!({
            "query_terms": self.query_terms,
            "scanned_entries": self.scanned_entries,
            "blocking_entries": self.blocking_entries,
            "barrier_hits": self.barrier_hits.iter().map(BarrierHit::to_json).collect::<Vec<_>>(),
            "red_flag": self.red_flag,
            "ledger_source": self.ledger_source,
            "ledger_pinned_commit": self.ledger_pinned_commit,
        })
    }
}

const MAX_BARRIER_HITS: usize = 24;

/// Cross-match a route/parity query against the failure ledger.  Only
/// `FALSE`/`BARRIER` entries are emitted as red blocking `barrier_hits`.
pub fn check_route_barriers(
    query: &RouteBarrierQuery,
    ledger: &FailureLedgerSnapshot,
) -> BarrierRadarReport {
    let needles = query.needles();
    let query_terms: Vec<String> = needles.iter().cloned().collect();
    let mut scored: Vec<(usize, BarrierHit)> = Vec::new();
    let mut blocking_entries = 0usize;
    for entry in &ledger.entries {
        if entry.is_blocking() {
            blocking_entries += 1;
        }
        let haystack = format!(
            "{} {} {} {}",
            entry.id.to_ascii_lowercase(),
            entry.name.to_ascii_lowercase(),
            entry.tags.join(" ").to_ascii_lowercase(),
            entry.keywords
        );
        let matched_terms: Vec<String> = needles
            .iter()
            .filter(|needle| haystack.contains(needle.as_str()))
            .cloned()
            .collect();
        let id_exact = needles.contains(&entry.id.to_ascii_lowercase());
        let strong = format!(
            "{} {} {}",
            entry.id.to_ascii_lowercase(),
            entry.name.to_ascii_lowercase(),
            entry.tags.join(" ").to_ascii_lowercase()
        );
        let strong_match = matched_terms
            .iter()
            .any(|term| strong.contains(term.as_str()));
        if !id_exact && (matched_terms.len() < 2 || !strong_match) {
            continue;
        }
        if !entry.is_blocking() {
            continue;
        }
        let blocking = true;
        let hit = BarrierHit {
            id: entry.id.clone(),
            name: entry.name.clone(),
            track: entry.track.clone(),
            status: entry.status.clone(),
            status_class: entry.status_class().to_string(),
            severity: "red_blocking".to_string(),
            flagged_red: true,
            blocking,
            matched_count: matched_terms.len(),
            matched_terms,
        };
        scored.push((hit.matched_count, hit));
    }
    scored.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.1.id.cmp(&right.1.id))
    });
    let barrier_hits: Vec<BarrierHit> = scored
        .into_iter()
        .take(MAX_BARRIER_HITS)
        .map(|(_, hit)| hit)
        .collect();
    let red_flag = !barrier_hits.is_empty();
    BarrierRadarReport {
        query_terms,
        scanned_entries: ledger.entry_count,
        blocking_entries,
        barrier_hits,
        red_flag,
        ledger_source: ledger.source_repo.clone(),
        ledger_pinned_commit: ledger.pinned_commit.clone(),
    }
}

pub fn check_route_barriers_default(query: &RouteBarrierQuery) -> BarrierRadarReport {
    check_route_barriers(query, default_failure_ledger())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingInputSpec {
    pub text: String,
    pub tier: ReachabilityTier,
    pub isolated: bool,
}

#[derive(Clone, Debug, Default)]
pub struct PromotionCandidate {
    pub candidate_id: String,
    pub family_id: String,
    pub parity_class: String,
    pub shift_regime: Option<String>,
    pub representation_kind: Option<String>,
    pub source_sha256: Option<String>,
    pub config_sha256: Option<String>,
    pub report_sha256: Option<String>,
    pub lean_reduction_skeleton: Option<String>,
    pub route_description: Option<String>,
    pub missing_inputs: Vec<MissingInputSpec>,
}

#[derive(Clone, Debug)]
pub struct PromotionDecision {
    pub allowed: bool,
    pub candidate_id: String,
    pub family_id: String,
    pub tier: ReachabilityTier,
    pub blocked_reasons: Vec<String>,
    pub barrier_hits: Vec<BarrierHit>,
    pub uniformity_warning: Option<String>,
}

impl PromotionDecision {
    pub fn to_json(&self) -> Value {
        json!({
            "allowed": self.allowed,
            "candidate_id": self.candidate_id,
            "family_id": self.family_id,
            "tier": self.tier.as_str(),
            "blocked_reasons": self.blocked_reasons,
            "barrier_hits": self.barrier_hits.iter().map(BarrierHit::to_json).collect::<Vec<_>>(),
            "uniformity_warning": self.uniformity_warning,
        })
    }
}

fn valid_family_id(value: &str) -> bool {
    let bytes = value.as_bytes();
    (1..=128).contains(&bytes.len())
        && bytes[0].is_ascii_alphanumeric()
        && bytes[1..]
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-'))
}

fn check_digest(field: &str, value: Option<&str>, reasons: &mut Vec<String>) -> Option<String> {
    match value {
        None | Some("") => {
            reasons.push(format!("missing_{field}"));
            None
        }
        Some(digest) if !is_lowercase_sha256(digest) => {
            reasons.push(format!("invalid_{field}"));
            None
        }
        Some(digest) => Some(digest.to_string()),
    }
}

/// Evaluates the anti-hollow-reduction promotion gate and returns full details.
pub fn evaluate_promotion_candidate(
    candidate: &PromotionCandidate,
    active_task_family_ids: &BTreeSet<String>,
    ledger: &FailureLedgerSnapshot,
) -> PromotionDecision {
    let mut reasons: Vec<String> = Vec::new();
    if candidate.candidate_id.trim().is_empty() {
        reasons.push("missing_candidate_id".to_string());
    }
    if !valid_family_id(&candidate.family_id) {
        reasons.push("invalid_family_id".to_string());
    } else if active_task_family_ids.contains(&candidate.family_id) {
        reasons.push("duplicate_active_family_id".to_string());
    }
    if !is_valid_parity_class(&candidate.parity_class) {
        reasons.push("invalid_parity_class".to_string());
    } else if candidate.parity_class == "parity_blind" {
        reasons.push("parity_blind_candidate".to_string());
    }
    if let Some(shift_regime) = &candidate.shift_regime {
        if !is_valid_shift_regime(shift_regime) {
            reasons.push("invalid_shift_regime".to_string());
        }
    }
    if let Some(representation_kind) = &candidate.representation_kind {
        if !is_valid_representation_kind(representation_kind) {
            reasons.push("invalid_representation_kind".to_string());
        }
    }
    let source = check_digest(
        "source_sha256",
        candidate.source_sha256.as_deref(),
        &mut reasons,
    );
    let config = check_digest(
        "config_sha256",
        candidate.config_sha256.as_deref(),
        &mut reasons,
    );
    let report = check_digest(
        "report_sha256",
        candidate.report_sha256.as_deref(),
        &mut reasons,
    );
    if let (Some(source), Some(config), Some(report)) = (&source, &config, &report) {
        if source == config || config == report || source == report {
            reasons.push("digests_not_separated".to_string());
        }
    }
    let mut has_r2 = false;
    let mut has_r1 = false;
    for missing in &candidate.missing_inputs {
        match missing.tier {
            ReachabilityTier::R2OpenOrUnprovedConjecture => {
                has_r2 = true;
                if !missing.isolated {
                    reasons.push("unisolated_r2_missing_input".to_string());
                }
            }
            ReachabilityTier::R1KnownLocalReduction => has_r1 = true,
            ReachabilityTier::R0ClassicalEstablished | ReachabilityTier::InsufficientEvidence => {}
        }
    }
    let mut query = RouteBarrierQuery {
        query: format!(
            "{} {} {} {}",
            candidate.candidate_id,
            candidate.route_description.as_deref().unwrap_or(""),
            candidate.representation_kind.as_deref().unwrap_or(""),
            candidate.lean_reduction_skeleton.as_deref().unwrap_or("")
        ),
        family_id: if candidate.family_id.is_empty() {
            None
        } else {
            Some(candidate.family_id.clone())
        },
        parity_class: Some(candidate.parity_class.clone()),
        shift_regime: candidate.shift_regime.clone(),
        missing_inputs: candidate
            .missing_inputs
            .iter()
            .map(|missing| missing.text.clone())
            .collect(),
    };
    if query.query.trim().is_empty() {
        query.query = candidate.parity_class.clone();
    }
    let radar = check_route_barriers(&query, ledger);
    if radar.red_flag {
        reasons.push("blocking_barrier_hits".to_string());
    }
    let uniformity_warning = if candidate.shift_regime.as_deref() == Some("fixed_h") {
        Some(
            "fixed_h evidence does not establish uniformity over reflected_all_even_N targets"
                .to_string(),
        )
    } else {
        None
    };
    reasons.sort();
    reasons.dedup();
    let tier = if !reasons.is_empty() {
        ReachabilityTier::InsufficientEvidence
    } else if has_r2 {
        ReachabilityTier::R2OpenOrUnprovedConjecture
    } else if has_r1 {
        ReachabilityTier::R1KnownLocalReduction
    } else {
        ReachabilityTier::R0ClassicalEstablished
    };
    PromotionDecision {
        allowed: reasons.is_empty(),
        candidate_id: candidate.candidate_id.clone(),
        family_id: candidate.family_id.clone(),
        tier,
        blocked_reasons: reasons,
        barrier_hits: radar.barrier_hits,
        uniformity_warning,
    }
}

/// Public promotion gate: `Ok(decision)` only when every hard check passes.
pub fn validate_promotion_candidate(
    candidate: &PromotionCandidate,
    active_task_family_ids: &BTreeSet<String>,
    ledger: &FailureLedgerSnapshot,
) -> Result<PromotionDecision, Vec<String>> {
    let decision = evaluate_promotion_candidate(candidate, active_task_family_ids, ledger);
    if decision.allowed {
        Ok(decision)
    } else {
        Err(decision.blocked_reasons)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_candidate() -> PromotionCandidate {
        PromotionCandidate {
            candidate_id: "parity-candidate-1".to_string(),
            family_id: "parity725-family-a".to_string(),
            parity_class: "harman_type_ii".to_string(),
            shift_regime: Some("reflected_all_even_N".to_string()),
            representation_kind: Some("dirichlet_conv".to_string()),
            source_sha256: Some("1".repeat(64)),
            config_sha256: Some("2".repeat(64)),
            report_sha256: Some("3".repeat(64)),
            lean_reduction_skeleton: Some("theorem reduction : True := trivial".to_string()),
            route_description: Some(
                "finite combinatorial parallelogram identity for a rectangular grid".to_string(),
            ),
            missing_inputs: vec![MissingInputSpec {
                text: "Classical Finset cardinality lemma".to_string(),
                tier: ReachabilityTier::R0ClassicalEstablished,
                isolated: true,
            }],
        }
    }

    #[test]
    fn embedded_ledger_loads_and_marks_false_barrier_red() {
        let ledger = default_failure_ledger();
        assert!(ledger.entry_count >= 335);
        assert_eq!(
            ledger.pinned_commit,
            "0a60c0de104087cd91536a95aa969d9b747a2ae6"
        );
        let mut query = RouteBarrierQuery::new("reflected Mobius Liouville parity");
        query.parity_class = Some("breaks_reflected_hN".to_string());
        query.shift_regime = Some("reflected_all_even_N".to_string());
        let radar = check_route_barriers(&query, ledger);
        assert!(radar.red_flag);
        assert!(!radar.barrier_hits.is_empty());
        for hit in &radar.barrier_hits {
            assert!(hit.blocking);
            assert!(hit.flagged_red);
            assert_eq!(hit.severity, "red_blocking");
            assert!(hit.status_class == "FALSE" || hit.status_class == "BARRIER");
        }
        assert!(radar.barrier_hits.iter().any(|hit| hit.id == "F-SN-010"));
    }

    #[test]
    fn hollow_reduction_with_unisolated_r2_is_blocked_one_hundred_percent() {
        let mut candidate = valid_candidate();
        candidate.route_description =
            Some("numerical parity control through 1e8 plus Lean skeleton".to_string());
        candidate.missing_inputs = vec![MissingInputSpec {
            text: "Uniform reflected estimate for fixed shifts and all sufficiently large even N"
                .to_string(),
            tier: ReachabilityTier::R2OpenOrUnprovedConjecture,
            isolated: false,
        }];
        let ledger = default_failure_ledger();
        let result = validate_promotion_candidate(&candidate, &BTreeSet::new(), ledger);
        let reasons = result.expect_err("hollow R2 reduction must be rejected");
        assert!(reasons.contains(&"unisolated_r2_missing_input".to_string()));
    }

    #[test]
    fn gate_blocks_missing_digests_duplicate_family_parity_blind_and_barriers() {
        let ledger = default_failure_ledger();
        let active = BTreeSet::from(["parity725-family-a".to_string()]);

        let mut candidate = valid_candidate();
        candidate.family_id = "parity725-family-a".to_string();
        let reasons = validate_promotion_candidate(&candidate, &active, ledger).unwrap_err();
        assert!(reasons.contains(&"duplicate_active_family_id".to_string()));

        let mut candidate = valid_candidate();
        candidate.parity_class = "parity_blind".to_string();
        let reasons =
            validate_promotion_candidate(&candidate, &BTreeSet::new(), ledger).unwrap_err();
        assert!(reasons.contains(&"parity_blind_candidate".to_string()));

        let mut candidate = valid_candidate();
        candidate.report_sha256 = None;
        let reasons =
            validate_promotion_candidate(&candidate, &BTreeSet::new(), ledger).unwrap_err();
        assert!(reasons.contains(&"missing_report_sha256".to_string()));

        let mut candidate = valid_candidate();
        candidate.source_sha256 = Some("4".repeat(64));
        candidate.config_sha256 = Some("4".repeat(64));
        let reasons =
            validate_promotion_candidate(&candidate, &BTreeSet::new(), ledger).unwrap_err();
        assert!(reasons.contains(&"digests_not_separated".to_string()));

        let mut candidate = valid_candidate();
        candidate.parity_class = "breaks_reflected_hN".to_string();
        candidate.shift_regime = Some("reflected_all_even_N".to_string());
        candidate.route_description =
            Some("reflected Mobius Liouville fixed-shift parity".to_string());
        let decision = evaluate_promotion_candidate(&candidate, &BTreeSet::new(), ledger);
        assert!(decision
            .blocked_reasons
            .contains(&"blocking_barrier_hits".to_string()));
        assert!(!decision.barrier_hits.is_empty());
    }

    #[test]
    fn clean_r0_candidate_passes_and_reports_tier_and_uniformity_warning() {
        let ledger = default_failure_ledger();
        let candidate = valid_candidate();
        let decision = validate_promotion_candidate(&candidate, &BTreeSet::new(), ledger)
            .expect("clean R0 candidate");
        assert_eq!(decision.tier, ReachabilityTier::R0ClassicalEstablished);
        assert!(decision.uniformity_warning.is_none());
        assert!(decision.allowed);

        let mut fixed = valid_candidate();
        fixed.family_id = "parity725-family-b".to_string();
        fixed.shift_regime = Some("fixed_h".to_string());
        let decision = validate_promotion_candidate(&fixed, &BTreeSet::new(), ledger).unwrap();
        assert!(decision.uniformity_warning.is_some());

        let mut isolated = valid_candidate();
        isolated.family_id = "parity725-family-c".to_string();
        isolated.missing_inputs.push(MissingInputSpec {
            text: "isolated R2 hypothesis kept separate from the final claim".to_string(),
            tier: ReachabilityTier::R2OpenOrUnprovedConjecture,
            isolated: true,
        });
        let decision = validate_promotion_candidate(&isolated, &BTreeSet::new(), ledger).unwrap();
        assert_eq!(decision.tier, ReachabilityTier::R2OpenOrUnprovedConjecture);
    }

    #[test]
    fn reachability_tier_round_trips() {
        for tier in [
            ReachabilityTier::R0ClassicalEstablished,
            ReachabilityTier::R1KnownLocalReduction,
            ReachabilityTier::R2OpenOrUnprovedConjecture,
            ReachabilityTier::InsufficientEvidence,
        ] {
            assert_eq!(ReachabilityTier::parse(tier.as_str()), Some(tier));
        }
        assert!(ReachabilityTier::parse("R9").is_none());
    }
}

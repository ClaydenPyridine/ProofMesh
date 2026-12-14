//! End-to-end failure-driven research loop (`pm-parity-lab run-loop`, #725 Slice 6).

use crate::dual_rep::{evaluate_dual_representations, DualRepEvaluation, DualRepFixture};
use crate::harman_opt::{solve_harman_lp, HarmanSolution, Rational};
use crate::ineq_tracker::{
    search_analytic_derivations, AnalyticRule, AnalyticTarget, DerivationReport, ReachabilityTier,
};
use crate::json::Json;
use crate::operator_grammar::{expand_dictionary_from_separator, ExpansionReport};
use crate::provenance::{
    contains_local_path, engine_source_sha256, report_sha256, text_sha256, validate_sha256_hex,
};
use crate::reflected_peak::reflected_sum;
use crate::sieve::{Deadline, Tables};
use crate::symbolic_dict::{
    build_dictionary, separator_vector, target_vector, verify_separator, DictTerm, TermKind,
};
use crate::{LabError, LabResult};
use std::collections::BTreeSet;

const EMBEDDED_DUAL_FIXTURE: &str = include_str!("../tests/fixtures/lichtman_2612_01398v1.json");
const EMBEDDED_LEDGER: &str =
    include_str!("../tests/fixtures/goldbach_frontier_ledger_snapshot.json");

#[derive(Clone, Debug)]
pub struct LoopRequest {
    pub target_name: String,
    pub route_description: String,
    pub parity_class: String,
    pub shift_regime: String,
    pub representation_kind: String,
    pub dual_target_domain: String,
    pub rounds: usize,
    pub budget: usize,
    pub max_depth: usize,
    pub scan_n: u32,
    pub harman_theta: Rational,
    pub harman_alpha1: Rational,
    pub harman_alpha2: Rational,
    pub available_rules: Vec<AnalyticRule>,
}

impl LoopRequest {
    pub fn reflection_default() -> Self {
        Self {
            target_name: "reflection_correlation".to_string(),
            route_description:
                "reflected correlation of Mobius and Liouville weighted primes under fixed shifts"
                    .to_string(),
            parity_class: "breaks_reflected_hN".to_string(),
            shift_regime: "fixed_h".to_string(),
            representation_kind: "dirichlet_conv".to_string(),
            dual_target_domain: "IntegerStrongGoldbach".to_string(),
            rounds: 2,
            budget: 8,
            max_depth: 2,
            scan_n: 5_000,
            harman_theta: Rational::new(1, 2).expect("valid rational"),
            harman_alpha1: Rational::new(1, 3).expect("valid rational"),
            harman_alpha2: Rational::new(1, 2).expect("valid rational"),
            available_rules: vec![AnalyticRule::CauchySchwarz],
        }
    }

    pub fn success_default() -> Self {
        Self {
            target_name: "finite_parity_identity".to_string(),
            route_description: "finite combinatorial parallelogram identity for a rectangular grid"
                .to_string(),
            parity_class: "harman_type_ii".to_string(),
            shift_regime: "reflected_all_even_N".to_string(),
            representation_kind: "bilinear_matrix".to_string(),
            dual_target_domain: "FunctionFieldLargeShift".to_string(),
            rounds: 2,
            budget: 6,
            max_depth: 2,
            scan_n: 2_000,
            harman_theta: Rational::new(1, 2).expect("valid rational"),
            harman_alpha1: Rational::new(1, 3).expect("valid rational"),
            harman_alpha2: Rational::new(1, 2).expect("valid rational"),
            available_rules: vec![],
        }
    }
}

#[derive(Clone, Debug)]
struct LedgerEntry {
    id: String,
    name: String,
    track: String,
    status: String,
    keywords: String,
}

#[derive(Clone, Debug)]
struct LedgerSnapshot {
    entry_count: usize,
    entries: Vec<LedgerEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerHit {
    pub id: String,
    pub name: String,
    pub status: String,
    pub severity: String,
    pub matched_terms: Vec<String>,
}

impl LedgerHit {
    fn to_json(&self) -> Json {
        Json::object(vec![
            ("id", Json::String(self.id.clone())),
            ("name", Json::String(self.name.clone())),
            ("status", Json::String(self.status.clone())),
            ("severity", Json::String(self.severity.clone())),
            (
                "matched_terms",
                Json::Array(
                    self.matched_terms
                        .iter()
                        .map(|term| Json::String(term.clone()))
                        .collect(),
                ),
            ),
        ])
    }
}

fn load_ledger() -> LabResult<LedgerSnapshot> {
    let value = Json::parse(EMBEDDED_LEDGER).map_err(LabError::Invalid)?;
    let entries_json = value
        .get("entries")
        .and_then(Json::as_array)
        .ok_or_else(|| LabError::Invalid("embedded ledger has no entries".into()))?;
    let mut entries = Vec::new();
    for item in entries_json {
        let id = item
            .get("id")
            .and_then(Json::as_str)
            .ok_or_else(|| LabError::Invalid("ledger entry missing id".into()))?
            .to_string();
        let name = item
            .get("name")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string();
        let track = item
            .get("track")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string();
        let status = item
            .get("status")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string();
        let keywords = item
            .get("keywords")
            .and_then(Json::as_str)
            .unwrap_or("")
            .to_string();
        entries.push(LedgerEntry {
            id,
            name,
            track,
            status,
            keywords,
        });
    }
    Ok(LedgerSnapshot {
        entry_count: entries.len(),
        entries,
    })
}

fn stopword(token: &str) -> bool {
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

fn tokenize(text: &str) -> BTreeSet<String> {
    let mut tokens = BTreeSet::new();
    let mut current = String::new();
    for character in text.chars() {
        if character.is_ascii_alphanumeric() {
            current.push(character.to_ascii_lowercase());
        } else if !current.is_empty() {
            if current.len() >= 3 && !stopword(&current) {
                tokens.insert(current.clone());
            }
            current.clear();
        }
    }
    if current.len() >= 3 && !stopword(&current) {
        tokens.insert(current);
    }
    tokens
}

fn check_ledger(query: &str, ledger: &LedgerSnapshot) -> Vec<LedgerHit> {
    let tokens = tokenize(query);
    let mut hits = Vec::new();
    for entry in &ledger.entries {
        let upper = entry.status.to_ascii_uppercase();
        if !(upper.contains("FALSE") || upper.contains("BARRIER")) {
            continue;
        }
        let strong = format!(
            "{} {}",
            entry.id.to_ascii_lowercase(),
            entry.name.to_ascii_lowercase()
        );
        let haystack = format!(
            "{} {} {}",
            strong,
            entry.track.to_ascii_lowercase(),
            entry.keywords
        );
        let matched: Vec<String> = tokens
            .iter()
            .filter(|token| haystack.contains(token.as_str()))
            .cloned()
            .collect();
        let id_exact = tokens.contains(&entry.id.to_ascii_lowercase());
        let strong_match = matched.iter().any(|token| strong.contains(token.as_str()));
        if !id_exact && (matched.len() < 2 || !strong_match) {
            continue;
        }
        let severity = if upper.contains("FALSE") {
            "red_false"
        } else {
            "red_barrier"
        };
        hits.push(LedgerHit {
            id: entry.id.clone(),
            name: entry.name.clone(),
            status: entry.status.clone(),
            severity: severity.to_string(),
            matched_terms: matched,
        });
    }
    hits.sort_by(|left, right| {
        right
            .matched_terms
            .len()
            .cmp(&left.matched_terms.len())
            .then_with(|| left.id.cmp(&right.id))
    });
    hits.truncate(16);
    hits
}

#[derive(Clone, Debug)]
pub struct ParityScan {
    pub n: u32,
    pub prime_mass: f64,
    pub reflected_mean: Option<f64>,
    pub numeric_parity_blind: bool,
    pub proof_status: String,
}

impl ParityScan {
    fn to_json(&self) -> Json {
        Json::object(vec![
            ("n", Json::Int(i64::from(self.n))),
            ("prime_mass", Json::Float(self.prime_mass)),
            (
                "reflected_mean",
                self.reflected_mean.map(Json::Float).unwrap_or(Json::Null),
            ),
            (
                "numeric_parity_blind",
                Json::Bool(self.numeric_parity_blind),
            ),
            ("proof_status", Json::String(self.proof_status.clone())),
        ])
    }
}

fn run_parity_scan(n: u32) -> LabResult<ParityScan> {
    let deadline = Deadline::none();
    let tables = Tables::build(n, &deadline)?;
    let (prime_mass, signed_sum) = reflected_sum(&tables, n, 0, &deadline)?;
    let reflected_mean = if prime_mass > 0.0 {
        Some(signed_sum / prime_mass)
    } else {
        None
    };
    let numeric_parity_blind = reflected_mean.is_none_or(|mean| mean.abs() < 0.02);
    Ok(ParityScan {
        n,
        prime_mass,
        reflected_mean,
        numeric_parity_blind,
        proof_status: "numerical_only_never_a_proof".to_string(),
    })
}

#[derive(Clone, Debug, Default)]
pub struct FailureConstraints {
    pub separator_y: Vec<i64>,
    pub bottleneck_rule: Option<String>,
    pub bottleneck_reasons: Vec<String>,
    pub failure_reasons: Vec<String>,
    pub missing_lemma: Option<String>,
    pub missing_tier: Option<String>,
}

impl FailureConstraints {
    fn to_json(&self) -> Json {
        Json::object(vec![
            (
                "separator_y",
                Json::Array(
                    self.separator_y
                        .iter()
                        .map(|value| Json::Int(*value))
                        .collect(),
                ),
            ),
            (
                "bottleneck_rule",
                self.bottleneck_rule
                    .as_ref()
                    .map(|value| Json::String(value.clone()))
                    .unwrap_or(Json::Null),
            ),
            (
                "bottleneck_reasons",
                Json::Array(
                    self.bottleneck_reasons
                        .iter()
                        .map(|value| Json::String(value.clone()))
                        .collect(),
                ),
            ),
            (
                "failure_reasons",
                Json::Array(
                    self.failure_reasons
                        .iter()
                        .map(|value| Json::String(value.clone()))
                        .collect(),
                ),
            ),
            (
                "missing_lemma",
                self.missing_lemma
                    .as_ref()
                    .map(|value| Json::String(value.clone()))
                    .unwrap_or(Json::Null),
            ),
            (
                "missing_tier",
                self.missing_tier
                    .as_ref()
                    .map(|value| Json::String(value.clone()))
                    .unwrap_or(Json::Null),
            ),
        ])
    }
}

#[derive(Clone, Debug)]
pub struct LoopGateDecision {
    pub allowed: bool,
    pub tier: String,
    pub blocked_reasons: Vec<String>,
    pub barrier_hits: Vec<LedgerHit>,
    pub uniformity_warning: Option<String>,
    pub parity_blind: bool,
}

impl LoopGateDecision {
    fn to_json(&self) -> Json {
        Json::object(vec![
            ("allowed", Json::Bool(self.allowed)),
            ("tier", Json::String(self.tier.clone())),
            (
                "blocked_reasons",
                Json::Array(
                    self.blocked_reasons
                        .iter()
                        .map(|value| Json::String(value.clone()))
                        .collect(),
                ),
            ),
            (
                "barrier_hits",
                Json::Array(self.barrier_hits.iter().map(LedgerHit::to_json).collect()),
            ),
            (
                "uniformity_warning",
                self.uniformity_warning
                    .as_ref()
                    .map(|value| Json::String(value.clone()))
                    .unwrap_or(Json::Null),
            ),
            ("parity_blind", Json::Bool(self.parity_blind)),
        ])
    }
}

#[derive(Clone, Debug)]
pub struct LoopRound {
    pub round: usize,
    pub used_separator_y: Option<Vec<i64>>,
    pub expansion: Option<ExpansionReport>,
    pub dual_evaluation: DualRepEvaluation,
    pub inequality_report: DerivationReport,
    pub harman_solution: HarmanSolution,
    pub parity_scan: ParityScan,
    pub ledger_entries_scanned: usize,
    pub ledger_hits: Vec<LedgerHit>,
    pub gate: LoopGateDecision,
    pub failure_constraints: Option<FailureConstraints>,
    pub task_proposal: Option<Json>,
}

impl LoopRound {
    fn to_json(&self) -> Json {
        Json::object(vec![
            ("round", Json::Int(self.round as i64)),
            (
                "used_separator_y",
                self.used_separator_y
                    .as_ref()
                    .map(|values| {
                        Json::Array(values.iter().map(|value| Json::Int(*value)).collect())
                    })
                    .unwrap_or(Json::Null),
            ),
            (
                "expansion",
                self.expansion
                    .as_ref()
                    .map(ExpansionReport::to_json)
                    .unwrap_or(Json::Null),
            ),
            ("dual_evaluation", self.dual_evaluation.to_json()),
            ("inequality_report", self.inequality_report.to_json()),
            ("harman_solution", self.harman_solution.to_json()),
            ("parity_scan", self.parity_scan.to_json()),
            (
                "ledger_entries_scanned",
                Json::Int(self.ledger_entries_scanned as i64),
            ),
            (
                "ledger_hits",
                Json::Array(self.ledger_hits.iter().map(LedgerHit::to_json).collect()),
            ),
            ("gate", self.gate.to_json()),
            (
                "failure_constraints",
                self.failure_constraints
                    .as_ref()
                    .map(FailureConstraints::to_json)
                    .unwrap_or(Json::Null),
            ),
            (
                "task_proposal",
                self.task_proposal.clone().unwrap_or(Json::Null),
            ),
        ])
    }
}

#[derive(Clone, Debug)]
pub struct LoopReport {
    pub target_name: String,
    pub final_status: String,
    pub rounds: Vec<LoopRound>,
    pub final_task_proposal: Option<Json>,
}

impl LoopReport {
    pub fn to_json(&self) -> Json {
        Json::object(vec![
            ("target_name", Json::String(self.target_name.clone())),
            ("final_status", Json::String(self.final_status.clone())),
            (
                "rounds",
                Json::Array(self.rounds.iter().map(LoopRound::to_json).collect()),
            ),
            (
                "final_task_proposal",
                self.final_task_proposal.clone().unwrap_or(Json::Null),
            ),
        ])
    }
}

fn build_task_proposal(
    request: &LoopRequest,
    gate: &LoopGateDecision,
    round: usize,
    separator_y: &[i64],
) -> LabResult<Json> {
    let config = Json::object(vec![
        ("target_name", Json::String(request.target_name.clone())),
        ("parity_class", Json::String(request.parity_class.clone())),
        ("shift_regime", Json::String(request.shift_regime.clone())),
        (
            "representation_kind",
            Json::String(request.representation_kind.clone()),
        ),
        ("rounds", Json::Int(request.rounds as i64)),
        ("budget", Json::Int(request.budget as i64)),
    ]);
    let config_sha256 = text_sha256(config.to_compact_sorted_string().as_bytes());
    let source_sha256 = engine_source_sha256();
    let family_seed = format!(
        "{}:{}:{}",
        request.target_name, request.parity_class, request.shift_regime
    );
    let family_id = format!(
        "parity725-s6-{}",
        &text_sha256(family_seed.as_bytes())[..16]
    );
    let report_core = Json::object(vec![
        ("family_id", Json::String(family_id.clone())),
        ("tier", Json::String(gate.tier.clone())),
        ("target_name", Json::String(request.target_name.clone())),
        ("parity_class", Json::String(request.parity_class.clone())),
        ("shift_regime", Json::String(request.shift_regime.clone())),
        ("round", Json::Int(round as i64)),
        (
            "separator_y",
            Json::Array(separator_y.iter().map(|value| Json::Int(*value)).collect()),
        ),
    ]);
    let report_sha256 = report_sha256(&report_core)?;
    validate_sha256_hex("source_sha256", &source_sha256)?;
    validate_sha256_hex("config_sha256", &config_sha256)?;
    validate_sha256_hex("report_sha256", &report_sha256)?;
    let proposal = Json::object(vec![
        (
            "candidate_kind",
            Json::String("tool_kit_task_proposal".to_string()),
        ),
        ("family_id", Json::String(family_id.clone())),
        ("tier", Json::String(gate.tier.clone())),
        ("parity_class", Json::String(request.parity_class.clone())),
        ("shift_regime", Json::String(request.shift_regime.clone())),
        (
            "representation_kind",
            Json::String(request.representation_kind.clone()),
        ),
        ("source_sha256", Json::String(source_sha256)),
        ("config_sha256", Json::String(config_sha256)),
        ("report_sha256", Json::String(report_sha256)),
        (
            "dependencies",
            Json::Array(vec![
                Json::String("family_id_dedup".to_string()),
                Json::String("dual_representation_equivalence".to_string()),
                Json::String("harman_rational_dual".to_string()),
                Json::String("parity_scan_numeric".to_string()),
                Json::String("failure_ledger_radar".to_string()),
            ]),
        ),
        (
            "isolation",
            Json::object(vec![
                ("only_importable", Json::Bool(true)),
                ("research_reference_importable", Json::Bool(false)),
                ("literature_caveated_importable", Json::Bool(false)),
            ]),
        ),
        (
            "proof_status",
            Json::String("proposed_not_mechanized".to_string()),
        ),
        ("requires_lean_formalization", Json::Bool(true)),
    ]);
    let serialized = proposal.to_compact_sorted_string();
    if contains_local_path(&serialized) {
        return Err(LabError::Invalid(
            "task proposal unexpectedly contains a local path".into(),
        ));
    }
    Ok(proposal)
}

fn gate_for_round(
    request: &LoopRequest,
    dual: &DualRepEvaluation,
    inequality: &DerivationReport,
    ledger_hits: &[LedgerHit],
) -> LoopGateDecision {
    let mut blocked_reasons = Vec::new();
    let parity_blind =
        request.parity_class == "parity_blind" || dual.parity_class == "parity_blind";
    if parity_blind {
        blocked_reasons.push("parity_blind".to_string());
    }
    if dual.integer_transfer_blocked {
        blocked_reasons.push("dual_representation_integer_r2_missing".to_string());
    }
    if !dual.compatible && !dual.integer_transfer_blocked {
        blocked_reasons.push("dual_representation_not_compatible".to_string());
    }
    let analytic_loss = inequality
        .bottleneck_step
        .as_ref()
        .is_some_and(|step| step.theta_loss.is_positive() || step.log_loss.is_positive());
    if analytic_loss {
        blocked_reasons.push("analytic_bottleneck".to_string());
    }
    if inequality
        .bottleneck_step
        .as_ref()
        .is_some_and(|step| step.missing_tier == ReachabilityTier::R2OpenOrUnprovedConjecture)
    {
        blocked_reasons.push("unisolated_r2_missing_input".to_string());
    }
    if !ledger_hits.is_empty() {
        blocked_reasons.push("blocking_barrier_hits".to_string());
    }
    blocked_reasons.sort();
    blocked_reasons.dedup();
    let tier = if !blocked_reasons.is_empty() {
        ReachabilityTier::InsufficientEvidence
    } else if dual.r2_tier == "R2_open_or_unproved_conjecture" {
        ReachabilityTier::R2OpenOrUnprovedConjecture
    } else if request.parity_class == "harman_type_ii" {
        ReachabilityTier::R1KnownLocalReduction
    } else {
        ReachabilityTier::R0ClassicalEstablished
    };
    let uniformity_warning = if request.shift_regime == "fixed_h" {
        Some(
            "fixed_h evidence does not supply uniformity over reflected_all_even_N targets"
                .to_string(),
        )
    } else {
        None
    };
    LoopGateDecision {
        allowed: blocked_reasons.is_empty(),
        tier: tier.as_str().to_string(),
        blocked_reasons,
        barrier_hits: ledger_hits.to_vec(),
        uniformity_warning,
        parity_blind,
    }
}

/// Runs the deterministic two-branch research loop and emits structured rounds.
pub fn run_loop(request: &LoopRequest) -> LabResult<LoopReport> {
    if request.rounds == 0 || request.rounds > 4 {
        return Err(LabError::Invalid("loop rounds must be in 1..=4".into()));
    }
    if request.budget > 256 || request.max_depth > 6 {
        return Err(LabError::Invalid(
            "loop budget must be <= 256 and max_depth <= 6".into(),
        ));
    }
    if request.scan_n < 100 {
        return Err(LabError::Invalid("loop scan_n must be >= 100".into()));
    }
    let terms = build_dictionary();
    let separator = separator_vector();
    verify_separator(&terms, &target_vector(), &separator)?;
    let fixture = DualRepFixture::from_json(EMBEDDED_DUAL_FIXTURE)?;
    let dual_evaluation =
        evaluate_dual_representations(&fixture, Some(&request.dual_target_domain))?;
    let harmonic = solve_harman_lp(
        request.harman_theta,
        request.harman_alpha1,
        request.harman_alpha2,
    )
    .map_err(LabError::Invalid)?;
    let ledger = load_ledger()?;
    let parity_scan = run_parity_scan(request.scan_n)?;
    let analytic_target = AnalyticTarget::new(
        &request.target_name,
        Rational::new(1, 1).expect("valid rational"),
        Rational::new(0, 1).expect("valid rational"),
    );
    let inequality_report = search_analytic_derivations(
        &analytic_target,
        &request.available_rules,
        request.max_depth,
    )?;

    let mut current_dict: Vec<DictTerm> = terms;
    let mut previous_constraints: Option<FailureConstraints> = None;
    let mut rounds = Vec::new();
    let mut final_status = "failure".to_string();
    let mut final_task_proposal: Option<Json> = None;

    for round_index in 1..=request.rounds {
        let (used_separator_y, expansion) = if round_index == 1 {
            (None, None)
        } else if let Some(constraints) = &previous_constraints {
            let used_y = constraints.separator_y.clone();
            let report = expand_dictionary_from_separator(&current_dict, &used_y, request.budget)?;
            for candidate in &report.candidates {
                let mut mask = [0i8; 9];
                for (index, value) in candidate.mask.iter().enumerate() {
                    mask[index] = i8::try_from((*value).clamp(-127, 127)).unwrap_or(0);
                }
                current_dict.push(DictTerm {
                    expr: candidate.canonical_expr.clone(),
                    kind: TermKind::Short,
                    mask,
                });
            }
            (Some(used_y), Some(report))
        } else {
            (None, None)
        };

        let missing_lemma = inequality_report
            .bottleneck_step
            .as_ref()
            .map(|step| step.missing_lemma.clone())
            .or_else(|| {
                inequality_report
                    .blocked_suggestions
                    .first()
                    .map(|item| item.missing_lemma.clone())
            });
        let query = format!(
            "{} {} {}",
            request.target_name,
            request.route_description,
            missing_lemma.clone().unwrap_or_default()
        );
        let ledger_hits = check_ledger(&query, &ledger);
        let gate = gate_for_round(request, &dual_evaluation, &inequality_report, &ledger_hits);
        let failure_constraints = if gate.allowed {
            None
        } else {
            Some(FailureConstraints {
                separator_y: used_separator_y
                    .clone()
                    .unwrap_or_else(|| separator.clone()),
                bottleneck_rule: inequality_report
                    .bottleneck_step
                    .as_ref()
                    .map(|step| step.rule.clone()),
                bottleneck_reasons: inequality_report.bottleneck_reasons.clone(),
                failure_reasons: gate.blocked_reasons.clone(),
                missing_lemma: missing_lemma.clone(),
                missing_tier: inequality_report
                    .bottleneck_step
                    .as_ref()
                    .map(|step| step.missing_tier.as_str().to_string()),
            })
        };
        let task_proposal = if gate.allowed {
            let proposal = build_task_proposal(
                request,
                &gate,
                round_index,
                &used_separator_y
                    .clone()
                    .unwrap_or_else(|| separator.clone()),
            )?;
            Some(proposal)
        } else {
            None
        };
        let round = LoopRound {
            round: round_index,
            used_separator_y,
            expansion,
            dual_evaluation: dual_evaluation.clone(),
            inequality_report: inequality_report.clone(),
            harman_solution: harmonic.clone(),
            parity_scan: parity_scan.clone(),
            ledger_entries_scanned: ledger.entry_count,
            ledger_hits: ledger_hits.clone(),
            gate,
            failure_constraints,
            task_proposal: task_proposal.clone(),
        };
        if round.gate.allowed {
            final_status = "success".to_string();
            final_task_proposal = round.task_proposal.clone();
            rounds.push(round);
            break;
        }
        previous_constraints = round.failure_constraints.clone();
        rounds.push(round);
    }
    if final_task_proposal.is_some() {
        final_status = "success".to_string();
    }
    Ok(LoopReport {
        target_name: request.target_name.clone(),
        final_status,
        rounds,
        final_task_proposal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reflection_failure_drives_second_round_separator_expansion() {
        let request = LoopRequest::reflection_default();
        let first = run_loop(&request).unwrap();
        assert_eq!(first.final_status, "failure");
        assert_eq!(first.rounds.len(), 2);
        let round1 = &first.rounds[0];
        assert!(round1.used_separator_y.is_none());
        assert!(round1.expansion.is_none());
        let constraints = round1.failure_constraints.as_ref().unwrap();
        assert_eq!(constraints.separator_y, separator_vector());
        assert!(constraints
            .failure_reasons
            .contains(&"blocking_barrier_hits".to_string()));
        assert!(constraints
            .failure_reasons
            .contains(&"analytic_bottleneck".to_string()));
        let round2 = &first.rounds[1];
        assert_eq!(
            round2.used_separator_y.as_deref(),
            Some(separator_vector().as_slice())
        );
        let expansion = round2.expansion.as_ref().unwrap();
        assert!(!expansion.candidates.is_empty());
        for candidate in &expansion.candidates {
            assert_ne!(candidate.dot_with_separator, 0);
        }
        assert!(round1.ledger_hits.iter().any(|hit| hit.id == "F-SN-010"));
        assert!(round1
            .ledger_hits
            .iter()
            .all(|hit| hit.severity.starts_with("red_")));
        let again = run_loop(&request).unwrap();
        assert_eq!(first.to_json(), again.to_json());
    }

    #[test]
    fn clean_route_success_emits_isolated_task_proposal_with_three_digests() {
        let request = LoopRequest::success_default();
        let report = run_loop(&request).unwrap();
        assert_eq!(report.final_status, "success");
        let proposal = report.final_task_proposal.as_ref().unwrap();
        assert_eq!(
            proposal.get("candidate_kind").and_then(Json::as_str),
            Some("tool_kit_task_proposal")
        );
        for field in ["source_sha256", "config_sha256", "report_sha256"] {
            let digest = proposal.get(field).and_then(Json::as_str).unwrap();
            assert_eq!(digest.len(), 64);
            assert!(digest
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')));
        }
        assert_eq!(
            proposal
                .get("isolation")
                .and_then(|isolation| isolation.get("only_importable"))
                .and_then(Json::as_bool),
            Some(true)
        );
        assert_eq!(
            proposal
                .get("isolation")
                .and_then(|isolation| isolation.get("research_reference_importable"))
                .and_then(Json::as_bool),
            Some(false)
        );
        assert!(proposal.get("import").is_none());
        assert!(proposal
            .get("dependencies")
            .and_then(Json::as_array)
            .is_some_and(|items| items.len() >= 4));
        assert_eq!(report.final_status, "success");
        let again = run_loop(&request).unwrap();
        assert_eq!(report.to_json(), again.to_json());
    }
}

//! Exact rational analytic-inequality rule library and bounded derivation
//! search with bottleneck identification (#725 Slice 6).

use crate::harman_opt::Rational;
use crate::json::Json;
use crate::{LabError, LabResult};
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReachabilityTier {
    R0ClassicalEstablished,
    R1KnownLocalReduction,
    R2OpenOrUnprovedConjecture,
    InsufficientEvidence,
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AnalyticRule {
    CauchySchwarz,
    Holder(u8, u8),
    PartialSummation,
    VaughanSplit(u32, u32),
    LargeSieve,
    BombieriVinogradov,
    BfiSmoothModuli,
    SiegelWalfisz,
    HarmanBuchstab,
}

impl AnalyticRule {
    pub const ALL: [AnalyticRule; 9] = [
        AnalyticRule::CauchySchwarz,
        AnalyticRule::Holder(3, 2),
        AnalyticRule::PartialSummation,
        AnalyticRule::VaughanSplit(2, 3),
        AnalyticRule::LargeSieve,
        AnalyticRule::BombieriVinogradov,
        AnalyticRule::BfiSmoothModuli,
        AnalyticRule::SiegelWalfisz,
        AnalyticRule::HarmanBuchstab,
    ];

    pub fn label(self) -> String {
        match self {
            AnalyticRule::CauchySchwarz => "CauchySchwarz".to_string(),
            AnalyticRule::Holder(p, q) => format!("Holder({p},{q})"),
            AnalyticRule::PartialSummation => "PartialSummation".to_string(),
            AnalyticRule::VaughanSplit(u, v) => format!("VaughanSplit({u},{v})"),
            AnalyticRule::LargeSieve => "LargeSieve".to_string(),
            AnalyticRule::BombieriVinogradov => "BombieriVinogradov(1/2)".to_string(),
            AnalyticRule::BfiSmoothModuli => "BfiSmoothModuli(theta)".to_string(),
            AnalyticRule::SiegelWalfisz => "SiegelWalfisz".to_string(),
            AnalyticRule::HarmanBuchstab => "HarmanBuchstab".to_string(),
        }
    }
}

fn rat(num: i128, den: i128) -> Rational {
    Rational::new(num, den).expect("hard-coded rational is valid")
}

#[derive(Clone, Debug)]
pub struct RuleSpec {
    pub delta_theta: Rational,
    pub delta_log: Rational,
    pub constant_factor: u32,
    pub max_input_theta: Option<Rational>,
    pub replacement_suggestion: String,
    pub missing_lemma: String,
    pub missing_tier: ReachabilityTier,
}

pub fn rule_spec(rule: AnalyticRule) -> RuleSpec {
    match rule {
        AnalyticRule::CauchySchwarz => RuleSpec {
            delta_theta: rat(1, 2),
            delta_log: rat(1, 2),
            constant_factor: 2,
            max_input_theta: None,
            replacement_suggestion:
                "replace Cauchy-Schwarz with a sign-preserving bilinear estimate".to_string(),
            missing_lemma: "sign-preserving reflected bilinear cancellation".to_string(),
            missing_tier: ReachabilityTier::R2OpenOrUnprovedConjecture,
        },
        AnalyticRule::Holder(p, q) => RuleSpec {
            delta_theta: rat(1, i128::from(p.max(1))),
            delta_log: rat(1, i128::from(q.max(1))),
            constant_factor: 2,
            max_input_theta: None,
            replacement_suggestion:
                "choose Holder exponents matching the factor lengths".to_string(),
            missing_lemma: "Holder exponent budget with explicit constants".to_string(),
            missing_tier: ReachabilityTier::R2OpenOrUnprovedConjecture,
        },
        AnalyticRule::PartialSummation => RuleSpec {
            delta_theta: Rational::new(0, 1).expect("zero rational"),
            delta_log: rat(1, 1),
            constant_factor: 1,
            max_input_theta: None,
            replacement_suggestion:
                "absorb the boundary term into a logarithmic loss".to_string(),
            missing_lemma: "uniform boundary-term control".to_string(),
            missing_tier: ReachabilityTier::R0ClassicalEstablished,
        },
        AnalyticRule::VaughanSplit(_u, _v) => RuleSpec {
            delta_theta: Rational::new(0, 1).expect("zero rational"),
            delta_log: Rational::new(0, 1).expect("zero rational"),
            constant_factor: 2,
            max_input_theta: None,
            replacement_suggestion:
                "use a Vaughan split with explicit truncation levels".to_string(),
            missing_lemma: "balanced Vaughan truncation".to_string(),
            missing_tier: ReachabilityTier::R0ClassicalEstablished,
        },
        AnalyticRule::LargeSieve => RuleSpec {
            delta_theta: rat(1, 4),
            delta_log: rat(0, 1),
            constant_factor: 1,
            max_input_theta: None,
            replacement_suggestion:
                "keep the diagonal contribution in the large sieve".to_string(),
            missing_lemma: "diagonal large-sieve saving".to_string(),
            missing_tier: ReachabilityTier::R1KnownLocalReduction,
        },
        AnalyticRule::BombieriVinogradov => RuleSpec {
            delta_theta: rat(-1, 4),
            delta_log: rat(0, 1),
            constant_factor: 1,
            max_input_theta: Some(rat(1, 2)),
            replacement_suggestion:
                "Bombieri-Vinogradov only reaches distribution level theta = 1/2; replace it by a level greater than 1/2 or a non-distribution route".to_string(),
            missing_lemma: "level of distribution strictly greater than 1/2".to_string(),
            missing_tier: ReachabilityTier::R2OpenOrUnprovedConjecture,
        },
        AnalyticRule::BfiSmoothModuli => RuleSpec {
            delta_theta: rat(-1, 8),
            delta_log: rat(0, 1),
            constant_factor: 1,
            max_input_theta: Some(rat(2, 3)),
            replacement_suggestion:
                "apply BFI smooth moduli only in its proven exponent range".to_string(),
            missing_lemma: "BFI smooth-moduli level at the required exponent".to_string(),
            missing_tier: ReachabilityTier::R1KnownLocalReduction,
        },
        AnalyticRule::SiegelWalfisz => RuleSpec {
            delta_theta: rat(-1, 4),
            delta_log: rat(2, 1),
            constant_factor: 1,
            max_input_theta: Some(rat(1, 2)),
            replacement_suggestion:
                "use Siegel-Walfisz with its explicit logarithmic loss".to_string(),
            missing_lemma: "uniform Siegel-Walfisz constants".to_string(),
            missing_tier: ReachabilityTier::R0ClassicalEstablished,
        },
        AnalyticRule::HarmanBuchstab => RuleSpec {
            delta_theta: rat(-1, 4),
            delta_log: rat(1, 1),
            constant_factor: 1,
            max_input_theta: Some(rat(1, 1)),
            replacement_suggestion:
                "replace the current estimate by a Harman-Buchstab rational dual certificate"
                    .to_string(),
            missing_lemma: "Harman-Buchstab dual certificate".to_string(),
            missing_tier: ReachabilityTier::R1KnownLocalReduction,
        },
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exponent {
    pub theta: Rational,
    pub log_power: Rational,
}

impl Exponent {
    pub fn new(theta: Rational, log_power: Rational) -> Self {
        Self { theta, log_power }
    }

    pub fn to_json(&self) -> Json {
        Json::object(vec![
            ("theta", self.theta.to_json()),
            ("log_power", self.log_power.to_json()),
        ])
    }
}

#[derive(Clone, Debug)]
pub struct AnalyticTarget {
    pub name: String,
    pub theta: Rational,
    pub log_power: Rational,
    pub required_theta: Option<Rational>,
}

impl AnalyticTarget {
    pub fn new(name: &str, theta: Rational, log_power: Rational) -> Self {
        Self {
            name: name.to_string(),
            theta,
            log_power,
            required_theta: None,
        }
    }

    pub fn with_required_theta(mut self, required: Rational) -> Self {
        self.required_theta = Some(required);
        self
    }

    pub fn exponent(&self) -> Exponent {
        Exponent::new(self.theta, self.log_power)
    }

    pub fn to_json(&self) -> Json {
        Json::object(vec![
            ("name", Json::String(self.name.clone())),
            ("theta", self.theta.to_json()),
            ("log_power", self.log_power.to_json()),
            (
                "required_theta",
                self.required_theta
                    .map(|value| value.to_json())
                    .unwrap_or(Json::Null),
            ),
        ])
    }
}

#[derive(Clone, Debug)]
pub struct AppliedStep {
    pub rule: String,
    pub before: Exponent,
    pub after: Exponent,
    pub theta_loss: Rational,
    pub log_loss: Rational,
    pub constant_factor: u32,
    pub replacement_suggestion: String,
    pub missing_lemma: String,
    pub missing_tier: ReachabilityTier,
}

impl AppliedStep {
    fn to_json(&self) -> Json {
        Json::object(vec![
            ("rule", Json::String(self.rule.clone())),
            ("before", self.before.to_json()),
            ("after", self.after.to_json()),
            ("theta_loss", self.theta_loss.to_json()),
            ("log_loss", self.log_loss.to_json()),
            (
                "constant_factor",
                Json::Int(i64::from(self.constant_factor)),
            ),
            (
                "replacement_suggestion",
                Json::String(self.replacement_suggestion.clone()),
            ),
            ("missing_lemma", Json::String(self.missing_lemma.clone())),
            (
                "missing_tier",
                Json::String(self.missing_tier.as_str().to_string()),
            ),
        ])
    }
}

#[derive(Clone, Debug)]
pub struct BlockedRuleSuggestion {
    pub rule: String,
    pub reason: String,
    pub replacement_suggestion: String,
    pub missing_lemma: String,
    pub missing_tier: ReachabilityTier,
}

impl BlockedRuleSuggestion {
    fn to_json(&self) -> Json {
        Json::object(vec![
            ("rule", Json::String(self.rule.clone())),
            ("reason", Json::String(self.reason.clone())),
            (
                "replacement_suggestion",
                Json::String(self.replacement_suggestion.clone()),
            ),
            ("missing_lemma", Json::String(self.missing_lemma.clone())),
            (
                "missing_tier",
                Json::String(self.missing_tier.as_str().to_string()),
            ),
        ])
    }
}

#[derive(Clone, Debug)]
pub struct DerivationReport {
    pub target: AnalyticTarget,
    pub best_derivation: Vec<AppliedStep>,
    pub final_exponent: Exponent,
    pub constant_factor: u64,
    pub bottleneck_index: Option<usize>,
    pub bottleneck_step: Option<AppliedStep>,
    pub bottleneck_reasons: Vec<String>,
    pub blocked_suggestions: Vec<BlockedRuleSuggestion>,
    pub explored_states: usize,
    pub max_depth: usize,
    pub rule_library: Vec<String>,
}

impl DerivationReport {
    pub fn to_json(&self) -> Json {
        Json::object(vec![
            ("target", self.target.to_json()),
            (
                "best_derivation",
                Json::Array(
                    self.best_derivation
                        .iter()
                        .map(AppliedStep::to_json)
                        .collect(),
                ),
            ),
            ("final_exponent", self.final_exponent.to_json()),
            ("constant_factor", Json::Int(self.constant_factor as i64)),
            (
                "bottleneck_index",
                self.bottleneck_index
                    .map(|index| Json::Int(index as i64))
                    .unwrap_or(Json::Null),
            ),
            (
                "bottleneck_step",
                self.bottleneck_step
                    .as_ref()
                    .map(AppliedStep::to_json)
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
                "blocked_suggestions",
                Json::Array(
                    self.blocked_suggestions
                        .iter()
                        .map(BlockedRuleSuggestion::to_json)
                        .collect(),
                ),
            ),
            ("explored_states", Json::Int(self.explored_states as i64)),
            ("max_depth", Json::Int(self.max_depth as i64)),
            (
                "rule_library",
                Json::Array(
                    self.rule_library
                        .iter()
                        .map(|value| Json::String(value.clone()))
                        .collect(),
                ),
            ),
        ])
    }
}

fn add_exponents(
    left: &Exponent,
    delta_theta: Rational,
    delta_log: Rational,
) -> LabResult<Exponent> {
    Ok(Exponent {
        theta: left
            .theta
            .checked_add(delta_theta)
            .map_err(LabError::Invalid)?,
        log_power: left
            .log_power
            .checked_add(delta_log)
            .map_err(LabError::Invalid)?,
    })
}

fn positive_part(value: Rational) -> Rational {
    if value.is_positive() {
        value
    } else {
        rat(0, 1)
    }
}

fn score_less(
    candidate: &([Rational; 2], usize),
    best: &([Rational; 2], usize),
) -> LabResult<bool> {
    match candidate.0[0]
        .checked_cmp(best.0[0])
        .map_err(LabError::Invalid)?
    {
        Ordering::Less => Ok(true),
        Ordering::Greater => Ok(false),
        Ordering::Equal => match candidate.0[1]
            .checked_cmp(best.0[1])
            .map_err(LabError::Invalid)?
        {
            Ordering::Less => Ok(true),
            Ordering::Greater => Ok(false),
            Ordering::Equal => Ok(candidate.1 < best.1),
        },
    }
}

fn record_blocked(blocked: &mut Vec<BlockedRuleSuggestion>, rule: AnalyticRule, reason: String) {
    let key = rule.label();
    if blocked.iter().any(|item| item.rule == key) {
        return;
    }
    let spec = rule_spec(rule);
    blocked.push(BlockedRuleSuggestion {
        rule: key,
        reason,
        replacement_suggestion: spec.replacement_suggestion,
        missing_lemma: spec.missing_lemma,
        missing_tier: spec.missing_tier,
    });
}

#[allow(clippy::too_many_arguments)]
fn explore(
    available_rules: &[AnalyticRule],
    max_depth: usize,
    current: &Exponent,
    steps: &mut Vec<AppliedStep>,
    constant_factor: u64,
    best: &mut Option<(Vec<AppliedStep>, Exponent, [Rational; 2])>,
    blocked: &mut Vec<BlockedRuleSuggestion>,
    explored_states: &mut usize,
) -> LabResult<()> {
    *explored_states += 1;
    if steps.len() >= max_depth {
        return Ok(());
    }
    for rule in available_rules {
        let spec = rule_spec(*rule);
        if let Some(maximum) = spec.max_input_theta {
            if current
                .theta
                .checked_cmp(maximum)
                .map_err(LabError::Invalid)?
                == Ordering::Greater
            {
                record_blocked(
                    blocked,
                    *rule,
                    format!(
                        "current theta {} exceeds the applicable theta bound {}; this route stalls at the distribution level",
                        current.theta, maximum
                    ),
                );
                continue;
            }
        }
        let next = add_exponents(current, spec.delta_theta, spec.delta_log)?;
        let theta_loss = positive_part(spec.delta_theta);
        let log_loss = positive_part(spec.delta_log);
        let step = AppliedStep {
            rule: rule.label(),
            before: current.clone(),
            after: next.clone(),
            theta_loss,
            log_loss,
            constant_factor: spec.constant_factor,
            replacement_suggestion: spec.replacement_suggestion.clone(),
            missing_lemma: spec.missing_lemma.clone(),
            missing_tier: spec.missing_tier,
        };
        let next_constant = constant_factor.saturating_mul(u64::from(spec.constant_factor));
        steps.push(step);
        let candidate_score = [next.theta, next.log_power];
        let should_take = match best {
            None => true,
            Some((_, _, score)) => score_less(&(candidate_score, steps.len()), &(*score, 0))?,
        };
        if should_take {
            let mut candidate_steps = steps.clone();
            let mut final_steps = Vec::with_capacity(candidate_steps.len());
            final_steps.append(&mut candidate_steps);
            *best = Some((final_steps, next.clone(), candidate_score));
        }
        explore(
            available_rules,
            max_depth,
            &next,
            steps,
            next_constant,
            best,
            blocked,
            explored_states,
        )?;
        steps.pop();
    }
    Ok(())
}

/// Bounded deterministic derivation search over the analytic rule library.
pub fn search_analytic_derivations(
    target: &AnalyticTarget,
    available_rules: &[AnalyticRule],
    max_depth: usize,
) -> LabResult<DerivationReport> {
    if max_depth > 6 {
        return Err(LabError::Invalid(
            "inequality derivation max_depth must be <= 6".into(),
        ));
    }
    let start = target.exponent();
    let mut best: Option<(Vec<AppliedStep>, Exponent, [Rational; 2])> = None;
    let mut blocked_suggestions = Vec::new();
    let mut explored_states = 0usize;
    let mut steps = Vec::new();
    explore(
        available_rules,
        max_depth,
        &start,
        &mut steps,
        1,
        &mut best,
        &mut blocked_suggestions,
        &mut explored_states,
    )?;
    blocked_suggestions.sort_by(|left, right| {
        left.rule
            .cmp(&right.rule)
            .then_with(|| left.reason.cmp(&right.reason))
    });
    let (best_derivation, final_exponent, constant_factor) =
        if let Some((derivation, exponent, _)) = best {
            let mut factor: u64 = 1;
            for step in &derivation {
                factor = factor.saturating_mul(u64::from(step.constant_factor));
            }
            (derivation, exponent, factor)
        } else {
            (Vec::new(), start, 1)
        };
    let mut bottleneck_index: Option<usize> = None;
    let mut bottleneck_step: Option<AppliedStep> = None;
    for (index, step) in best_derivation.iter().enumerate() {
        let better = match &bottleneck_step {
            None => true,
            Some(current) => {
                let theta_cmp = step
                    .theta_loss
                    .checked_cmp(current.theta_loss)
                    .map_err(LabError::Invalid)?;
                theta_cmp == Ordering::Greater
                    || (theta_cmp == Ordering::Equal
                        && step
                            .log_loss
                            .checked_cmp(current.log_loss)
                            .map_err(LabError::Invalid)?
                            == Ordering::Greater)
            }
        };
        if better {
            bottleneck_index = Some(index);
            bottleneck_step = Some(step.clone());
        }
    }
    let mut bottleneck_reasons = Vec::new();
    if let Some(step) = &bottleneck_step {
        if step.rule == "CauchySchwarz" {
            bottleneck_reasons.push(
                "Cauchy-Schwarz loss pushes the exponent above the target budget".to_string(),
            );
        }
        if step.rule.starts_with("BombieriVinogradov") {
            bottleneck_reasons
                .push("distribution level theta = 1/2 stalls the exponent improvement".to_string());
        }
        if step.theta_loss.is_positive() {
            bottleneck_reasons.push(format!(
                "largest exponent loss at step: +{}",
                step.theta_loss
            ));
        }
        if step.log_loss.is_positive() {
            bottleneck_reasons.push(format!(
                "largest logarithmic loss at step: +{}",
                step.log_loss
            ));
        }
    }
    Ok(DerivationReport {
        target: target.clone(),
        best_derivation,
        final_exponent,
        constant_factor,
        bottleneck_index,
        bottleneck_step,
        bottleneck_reasons,
        blocked_suggestions,
        explored_states,
        max_depth,
        rule_library: available_rules.iter().map(|rule| rule.label()).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(num: i128, den: i128) -> Rational {
        Rational::new(num, den).unwrap()
    }

    #[test]
    fn rule_library_covers_all_named_rules() {
        assert_eq!(AnalyticRule::ALL.len(), 9);
        let labels: Vec<String> = AnalyticRule::ALL.iter().map(|rule| rule.label()).collect();
        for expected in [
            "CauchySchwarz",
            "Holder(3,2)",
            "PartialSummation",
            "VaughanSplit(2,3)",
            "LargeSieve",
            "BombieriVinogradov(1/2)",
            "BfiSmoothModuli(theta)",
            "SiegelWalfisz",
            "HarmanBuchstab",
        ] {
            assert!(labels.iter().any(|label| label == expected));
        }
    }

    #[test]
    fn reflection_target_identifies_cauchy_schwarz_as_its_bottleneck() {
        let target = AnalyticTarget::new("reflection_correlation", r(1, 1), r(0, 1));
        let report =
            search_analytic_derivations(&target, &[AnalyticRule::CauchySchwarz], 2).unwrap();
        assert_eq!(report.best_derivation.len(), 1);
        assert_eq!(report.final_exponent.theta, r(3, 2));
        assert_eq!(report.final_exponent.log_power, r(1, 2));
        assert_eq!(report.bottleneck_index, Some(0));
        let bottleneck = report.bottleneck_step.as_ref().unwrap();
        assert_eq!(bottleneck.rule, "CauchySchwarz");
        assert_eq!(bottleneck.theta_loss, r(1, 2));
        assert!(bottleneck
            .replacement_suggestion
            .contains("sign-preserving bilinear"));
        assert_eq!(
            bottleneck.missing_tier,
            ReachabilityTier::R2OpenOrUnprovedConjecture
        );
        assert!(report
            .bottleneck_reasons
            .iter()
            .any(|reason| reason.contains("Cauchy-Schwarz")));
        let again =
            search_analytic_derivations(&target, &[AnalyticRule::CauchySchwarz], 2).unwrap();
        assert_eq!(report.to_json(), again.to_json());
    }

    #[test]
    fn blue_linnik_target_reports_distribution_level_stall() {
        let target = AnalyticTarget::new("blue_linnik_far_minor_arc_peak", r(1, 1), r(0, 1));
        let report = search_analytic_derivations(
            &target,
            &[
                AnalyticRule::BombieriVinogradov,
                AnalyticRule::BfiSmoothModuli,
            ],
            2,
        )
        .unwrap();
        assert!(report.best_derivation.is_empty());
        assert_eq!(report.final_exponent.theta, r(1, 1));
        assert_eq!(report.blocked_suggestions.len(), 2);
        assert!(report.blocked_suggestions.iter().any(|item| {
            item.rule.starts_with("BombieriVinogradov")
                && item.reason.contains("theta = 1/2")
                && item.missing_tier == ReachabilityTier::R2OpenOrUnprovedConjecture
        }));
        assert!(report.blocked_suggestions.iter().any(|item| {
            item.rule.starts_with("BfiSmoothModuli")
                && item.missing_tier == ReachabilityTier::R1KnownLocalReduction
        }));
    }

    #[test]
    fn applicable_bombieri_vinogradov_propagates_exact_saving() {
        let target = AnalyticTarget::new("distribution_level_test", r(1, 2), r(0, 1));
        let report =
            search_analytic_derivations(&target, &[AnalyticRule::BombieriVinogradov], 1).unwrap();
        assert_eq!(report.best_derivation.len(), 1);
        assert_eq!(report.final_exponent.theta, r(1, 4));
        assert_eq!(report.explored_states, 2);
        assert!(report.blocked_suggestions.is_empty());
    }
}

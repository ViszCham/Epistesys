//! Opt-in exact abstract-Boolean equivalence diagnostic, not learned creativity.
#![forbid(unsafe_code)]
pub use super::condition_profile::{DescriptionObservation, ProfileError};
use super::{
    condition_profile::{Atom, SourceProfile},
    *,
};
use crate::{
    solve_preparation::PreparedProjection, solver_lowering::PreparedAbstractSatisfiabilityQuery,
};
use lc631_core::{
    context::{ContextLimits, ContextPremise, ContextScope, PremiseBasis},
    AuthorityRevision,
};
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub enum ReframeError {
    Binding,
    Unsupported,
    Candidate(CreativeError),
    Selection(crate::joint_selection::SelectionError),
    Measurement,
    DescriptionProfile(ProfileError),
}

#[derive(Debug)]
pub struct ReframeSummary {
    pub candidate_payload_digest: Digest32,
    pub abstract_baseline_digest: Digest32,
    pub assignments_checked_each_direction: u16,
    pub source_interpretation_verified: bool,
    pub joint_needs_evidence: bool,
    pub formal_probes: usize,
    pub description_profile: Option<DescriptionObservation>,
    pub abstract_source_span_binding: Digest32,
    pub f1_missing_metrics: &'static [lc631_analysis::creativity_measurement::ComponentMetric],
    pub f2_missing_metrics: &'static [lc631_analysis::creativity_measurement::ComponentMetric],
}

/// Given the explicit caller's profile "preserve the selected abstract
/// condition", compare one generated reframe to the *actual* lowered formula.
/// Private AST ownership is retained during production and both-direction
/// exhaustive finite validation. No remaining task span or world atom is
/// treated as validated, and no score, authority, or recommendation is issued.
pub fn compare_current(
    current: &PreparedProjection<'_>,
    abstract_condition: &PreparedAbstractSatisfiabilityQuery<'_>,
    view: &ResourceReservationView<'_>,
) -> Result<ReframeSummary, ReframeError> {
    current
        .check_current(view)
        .map_err(|_| ReframeError::Binding)?;
    let task = current.logical();
    let original = current.context().original();
    let source = task.source_store();
    let condition_binding = abstract_condition.binding();
    if original.state().revision() != task.context_revision()
        || task.context_revision() != condition_binding.context_revision()
        || source.id().digest() != view.source_revision()
        || condition_binding.source_identity().as_bytes() != source.id().digest().as_bytes()
    {
        return Err(ReframeError::Binding);
    }
    let [condition] = task.conditions() else {
        return Err(ReframeError::Unsupported);
    };
    if condition.formula() != condition_binding.formula_id()
        || condition.span() != abstract_condition.condition_span()
    {
        return Err(ReframeError::Binding);
    }
    let baseline = abstract_condition.typed_condition();
    let [formula @ (BoolExpr::And(_) | BoolExpr::Or(_))] = baseline.assertions() else {
        return Err(ReframeError::Unsupported);
    };
    let span = condition.span();
    let parent = original.state().scope();
    let baseline_payload = abstract_condition.smt_payload();
    let scoped = |label: &[u8]| {
        let mut hash = Sha256::new();
        hash.update(b"epistesys.condition-reframe.equivalence.v1\0");
        hash.update((label.len() as u64).to_le_bytes());
        hash.update(label);
        hash.update(source.id().digest().as_bytes());
        hash.update(task.context_revision().interpretation_digest().as_bytes());
        hash.update(parent.semantics().as_bytes());
        hash.update((span.start() as u64).to_le_bytes());
        hash.update((span.end() as u64).to_le_bytes());
        hash.update((baseline_payload.len() as u64).to_le_bytes());
        hash.update(baseline_payload);
        Digest32::from_bytes(hash.finalize().into())
    };
    let premise_id = scoped(b"derived-premise");
    let goal_revision = scoped(b"preserve-abstract-formula-for-all-valuations");
    // The derived single-premise scope is deliberately not the host's original
    // premise set and does not proclaim its source interpreted or amendable.
    let premise = ContextPremise::from_source(premise_id, source, span, PremiseBasis::Given, true)
        .map_err(|_| ReframeError::Binding)?;
    let derived = OriginalContext::checked(
        task.context_revision().source(),
        ContextScope::declared(
            scoped(b"comparison"),
            goal_revision,
            scoped(b"probes"),
            scoped(b"policy"),
        ),
        AuthorityRevision(0),
        vec![premise],
        ContextLimits {
            max_contexts: 2,
            max_premises: 1,
            max_edits: 1,
            max_statement_bytes: 8192,
        },
    )
    .map_err(|_| ReframeError::Binding)?;
    let premise_bindings = [GivenPremise {
        id: premise_id,
        span,
        formula,
    }];
    let mut bridge = CreativeCandidateBridge::with_resources(
        source,
        derived,
        premise_id,
        &premise_bindings,
        GoalPolicy {
            revision: goal_revision,
            query: baseline,
        },
        BridgeLimits {
            max_candidates: 1,
            max_ast_nodes: 256,
            max_validation_checks: 512,
            max_payload_bytes: 8192,
        },
        view,
    )
    .map_err(ReframeError::Candidate)?;
    // Generator validates candidate => baseline; use the same checker in the
    // reverse direction to catch a strictly stronger candidate.
    let candidate = bridge
        .generate(Operator::ReframeDeMorgan, view)
        .map_err(ReframeError::Candidate)?;
    let typed = candidate
        .project_current(&bridge, view)
        .map_err(ReframeError::Candidate)?;
    let reverse = super::validator::check(baseline, typed, 512).map_err(ReframeError::Candidate)?;
    let forward_count = candidate.validation().assignments();
    if reverse.assignments() != forward_count
        || reverse.feasible_models() != candidate.validation().feasible_models()
    {
        return Err(ReframeError::Binding);
    }
    // The protected events are fixed by the baseline vocabulary, not picked
    // after measuring the candidate. This is a Given abstract comparison only.
    let formal_probes = select_measured(
        &bridge,
        &candidate,
        baseline,
        typed,
        baseline_payload,
        goal_revision,
        &scoped,
        view,
    )?;
    // Retain exact originating UTF-8 spans for the abstract vocabulary.
    // This does not establish that the abstract vocabulary means what the
    // author intended, or map an edited statement back into natural language.
    let mut lineage = Sha256::new();
    lineage.update(b"epistesys.abstract-source-spans.v1\0");
    lineage.update(scoped(b"abstract-vocabulary").as_bytes());
    let candidate_identity = candidate
        .measurement_identity_current(&bridge, view)
        .map_err(|_| ReframeError::Measurement)?;
    lineage.update(candidate_identity.as_bytes());
    let mut seen = [false; 8];
    let mut atoms = Vec::with_capacity(baseline.boolean_symbols().len());
    for atom in abstract_condition.atom_bindings() {
        let idx = baseline
            .boolean_symbols()
            .iter()
            .position(|&id| id == atom.symbol())
            .ok_or(ReframeError::Binding)?;
        let atom_span = atom.source_span();
        if atom_span.start() < span.start()
            || atom_span.end() > span.end()
            || std::mem::replace(&mut seen[idx], true)
        {
            return Err(ReframeError::Binding);
        }
        let original = source.slice(atom_span).map_err(|_| ReframeError::Binding)?;
        if original.is_empty() {
            return Err(ReframeError::Binding);
        }
        lineage.update(atom.symbol().get().to_le_bytes());
        lineage.update((atom_span.start() as u64).to_le_bytes());
        lineage.update((atom_span.end() as u64).to_le_bytes());
        lineage.update(original.as_bytes());
        atoms.push(Atom {
            symbol: atom.symbol(),
            span: atom_span,
        });
    }
    if seen[..baseline.boolean_symbols().len()].contains(&false) {
        return Err(ReframeError::Binding);
    }
    let description_scope = ContextScope::declared(
        scoped(b"two-atom-description-comparison"),
        goal_revision,
        scoped(b"two-atom-description-probes"),
        scoped(b"two-atom-description-policy"),
    );
    let description_profile = SourceProfile::capture(source, span, &atoms)
        .map(|profile| {
            profile.observe(
                typed,
                task.context_revision(),
                description_scope,
                candidate_identity,
                view,
            )
        })
        .transpose()
        .map_err(ReframeError::DescriptionProfile)?;
    candidate
        .project_current(&bridge, view)
        .map_err(ReframeError::Candidate)?;
    current
        .check_current(view)
        .map_err(|_| ReframeError::Binding)?;
    use lc631_analysis::creativity_measurement::formula::OriginalFormula;
    Ok(ReframeSummary {
        candidate_payload_digest: Digest32::from_bytes(
            Sha256::digest(candidate.historical_payload()).into(),
        ),
        abstract_baseline_digest: Digest32::from_bytes(Sha256::digest(baseline_payload).into()),
        assignments_checked_each_direction: forward_count,
        source_interpretation_verified: false,
        joint_needs_evidence: true,
        formal_probes,
        description_profile,
        abstract_source_span_binding: Digest32::from_bytes(lineage.finalize().into()),
        f1_missing_metrics: crate::original_score_pending::required_metrics(OriginalFormula::F1V1),
        f2_missing_metrics: crate::original_score_pending::required_metrics(OriginalFormula::F2V1),
    })
}

#[allow(clippy::too_many_arguments)]
fn select_measured(
    bridge: &CreativeCandidateBridge<'_, '_>,
    generated: &ValidatedFormalCandidate<'_, '_>,
    baseline: &SmtStatusQuery,
    target: &SmtStatusQuery,
    baseline_payload: &[u8],
    goal: Digest32,
    scoped: &impl Fn(&[u8]) -> Digest32,
    view: &ResourceReservationView<'_>,
) -> Result<usize, ReframeError> {
    use crate::{formal_boolean as f, formal_measurement as m, joint_selection as j};
    use j::formal::{reduce_formal_owned, reduction_policy_digest, BothDirectionReduction};
    use lc631_core::{measurement_numeric::Rational, CandidateId};
    use m::{
        owned::measure_owned,
        produced::{execute, ScheduledProbe},
    };
    let fail = |_| ReframeError::Measurement;
    let budget = m::WorkBudget {
        max_work: 1_000_000,
        max_payload_bytes: 1_048_576,
    };
    let parent = generated.prepared().parent();
    let proposed = generated.prepared().target();
    let scope = bridge.contexts().original().state().scope();
    let baseline_digest = Digest32::from_bytes(Sha256::digest(baseline_payload).into());
    let generated_id = generated
        .measurement_identity_current(bridge, view)
        .map_err(|_| ReframeError::Measurement)?;
    let symbols = baseline.boolean_symbols();
    if symbols.is_empty() || symbols.len() > 8 || symbols != target.boolean_symbols() {
        return Err(ReframeError::Unsupported);
    }
    let _scratch = view
        .claim_resources(&[ResourceRequest::new(
            ResourceKind::Ram,
            ResourceAmount::checked(64 * 1024).map_err(|_| ReframeError::Measurement)?,
        )])
        .map_err(|_| ReframeError::Measurement)?;
    let map = symbols.iter().map(|&id| (id, id)).collect::<Vec<_>>();
    let predicates = symbols
        .iter()
        .flat_map(|&id| {
            [
                BoolExpr::Variable(id),
                BoolExpr::Not(Box::new(BoolExpr::Variable(id))),
            ]
        })
        .collect::<Vec<_>>();
    let ids = symbols
        .iter()
        .flat_map(|id| {
            [0u8, 1].map(|polarity| {
                let mut key = [0u8; 5];
                key[..4].copy_from_slice(&id.get().to_le_bytes());
                key[4] = polarity;
                key
            })
        })
        .collect::<Vec<_>>();
    let baseline_requests = predicates
        .iter()
        .map(|predicate| {
            let mut request = f::Request {
                source: baseline,
                target: baseline,
                source_predicate: predicate,
                target_predicate: predicate,
                symbols: &map,
                unconstrained: f::UnconstrainedPolicy::ExplicitlyGiven,
                binding: f::Binding {
                    source: parent.source(),
                    target: parent.source(),
                    source_context: parent,
                    target_context: parent,
                    probe_set: scope.probes(),
                    probe_map: scoped(b"unbound-probe"),
                },
            };
            request.binding.probe_map =
                f::probe_map_digest(&request, 32_768).map_err(|_| ReframeError::Measurement)?;
            Ok(request)
        })
        .collect::<Result<Vec<_>, ReframeError>>()?;
    let target_requests = baseline_requests
        .iter()
        .map(|r| f::Request {
            target,
            binding: f::Binding {
                target_context: proposed,
                ..r.binding
            },
            ..*r
        })
        .collect::<Vec<_>>();
    let one = Rational::from_integer(1.into());
    let fixed = ids
        .iter()
        .zip(&target_requests)
        .map(|(id, template)| m::FixedProbe {
            identity: id,
            weight: &one,
            template,
        })
        .collect::<Vec<_>>();
    let definition = scoped(b"given-finite-boolean-probe-event-loss-v1");
    let plan = m::ProbePlan::checked(
        m::PlanScope {
            comparison: scope.comparison(),
            definition,
            probe_set: scope.probes(),
            source: parent.source(),
            context: parent,
        },
        baseline,
        &fixed,
        budget,
    )
    .map_err(fail)?;
    let base = m::Candidate::given(
        baseline_digest,
        scope.comparison(),
        baseline,
        parent.source(),
        parent,
    )
    .map_err(fail)?;
    let cand = m::Candidate::given(
        generated_id,
        scope.comparison(),
        target,
        proposed.source(),
        proposed,
    )
    .map_err(fail)?;
    let base_schedule = ids
        .iter()
        .zip(&baseline_requests)
        .map(|(id, request)| ScheduledProbe {
            identity: id,
            request,
            max_work: 32_768,
        })
        .collect::<Vec<_>>();
    let cand_schedule = ids
        .iter()
        .zip(&target_requests)
        .map(|(id, request)| ScheduledProbe {
            identity: id,
            request,
            max_work: 32_768,
        })
        .collect::<Vec<_>>();
    let input = super::measurement::MeasurementInput {
        source: baseline,
        plan: &plan,
        candidate: &cand,
        schedule: &cand_schedule,
        budget,
    };
    generated
        .check_measurement_input(bridge, input, view)
        .map_err(|_| ReframeError::Measurement)?;
    let mut pins = j::SelectionPins {
        source: parent.source(),
        scope,
        baseline: baseline_digest,
        hard_invariants: scoped(b"source-invariants-unverified"),
        policy: scoped(b"unbound-policy"),
        goal_profile: Some(goal),
        evidence_revision: scoped(b"given-abstract-finite-owned-v1"),
    };
    pins.policy = reduction_policy_digest(pins, definition, &one, &one, view)
        .map_err(|_| ReframeError::Measurement)?;
    let reduction =
        BothDirectionReduction::declared_registered(pins, pins.policy, definition, &one, &one);
    let base_batch = execute(&plan, &base, &base_schedule, budget, view)
        .map_err(|_| ReframeError::Measurement)?;
    let cand_batch = execute(&plan, &cand, &cand_schedule, budget, view)
        .map_err(|_| ReframeError::Measurement)?;
    let base_obs = base_batch
        .observations_current(view)
        .map_err(|_| ReframeError::Measurement)?;
    let cand_obs = cand_batch
        .observations_current(view)
        .map_err(|_| ReframeError::Measurement)?;
    let bs = measure_owned(
        &plan,
        &base,
        m::Direction::Soundness,
        base_obs.as_slice(),
        budget,
        view,
    )
    .map_err(|_| ReframeError::Measurement)?;
    let bc = measure_owned(
        &plan,
        &base,
        m::Direction::Completeness,
        base_obs.as_slice(),
        budget,
        view,
    )
    .map_err(|_| ReframeError::Measurement)?;
    let cs = measure_owned(
        &plan,
        &cand,
        m::Direction::Soundness,
        cand_obs.as_slice(),
        budget,
        view,
    )
    .map_err(|_| ReframeError::Measurement)?;
    let cc = measure_owned(
        &plan,
        &cand,
        m::Direction::Completeness,
        cand_obs.as_slice(),
        budget,
        view,
    )
    .map_err(|_| ReframeError::Measurement)?;
    let axis = |s, c, candidate| {
        reduce_formal_owned(&reduction, s, c, &plan, candidate, view)
            .map_err(|_| ReframeError::Measurement)
    };
    let b = axis(&bs, &bc, &base)?;
    let c = axis(&cs, &cc, &cand)?;
    // The finite equivalence precondition and the existing loss producer
    // must agree on the narrow probe-event loss. This is not total TL.
    let zero = lc631_core::measurement_numeric::RationalInterval::exact_ratio(0, 1)
        .map_err(|_| ReframeError::Measurement)?;
    if b.historical_bounds() != &zero || c.historical_bounds() != &zero {
        return Err(ReframeError::Measurement);
    }
    let (semantic, bv) = b
        .project_current(&reduction, pins, &plan, &base, view)
        .map_err(|_| ReframeError::Measurement)?;
    let (_, cv) = c
        .project_current(&reduction, pins, &plan, &cand, view)
        .map_err(|_| ReframeError::Measurement)?;
    let unknown = || j::AxisValue::Unavailable(j::MissingAxis::MissingEvaluator);
    let bv = [unknown(), bv, unknown()];
    let cv = [unknown(), cv, unknown()];
    let axes = [j::AxisKind::Goal(goal), semantic, j::AxisKind::Reframe];
    let policy = j::SelectionPolicy {
        pins,
        axes: &axes,
        representative_order: None,
        declared_goal_solve_overlap: false,
        max_candidates: 2,
        max_canonical_bytes: 16 * 1024,
    };
    let rows = [
        j::JointCandidate {
            id: CandidateId(1),
            context: parent,
            pins,
            hard_gate: j::ReportedGate::NeedsEvidence,
            map_back: j::ReportedGate::NeedsEvidence,
            axes: &bv,
            total_loss: unknown(),
            canonical_key: baseline_payload,
            measurement_binding: baseline_digest,
        },
        j::JointCandidate {
            id: CandidateId(2),
            context: proposed,
            pins,
            hard_gate: j::ReportedGate::NeedsEvidence,
            map_back: j::ReportedGate::NeedsEvidence,
            axes: &cv,
            total_loss: unknown(),
            canonical_key: generated.historical_payload(),
            measurement_binding: generated_id,
        },
    ];
    b.check_selection_row_current(
        &reduction,
        &policy,
        &rows[0],
        1,
        baseline_digest,
        &plan,
        &base,
        view,
    )
    .map_err(|_| ReframeError::Measurement)?;
    c.check_selection_row_current(
        &reduction,
        &policy,
        &rows[1],
        1,
        generated_id,
        &plan,
        &cand,
        view,
    )
    .map_err(|_| ReframeError::Measurement)?;
    let report = j::select_joint_reported(&policy, &rows, j::SearchCoverage::EvaluatedSet)
        .map_err(ReframeError::Selection)?;
    if report.recommendation.is_some()
        || !report.frontier.is_empty()
        || report.dispositions.as_slice()
            != [j::Disposition::NeedsEvidence, j::Disposition::NeedsEvidence]
    {
        return Err(ReframeError::Binding);
    }
    base_obs
        .check_current()
        .map_err(|_| ReframeError::Measurement)?;
    cand_obs
        .check_current()
        .map_err(|_| ReframeError::Measurement)?;
    generated
        .check_measurement_input(bridge, input, view)
        .map_err(|_| ReframeError::Measurement)?;
    if base_batch.produced_count() != fixed.len()
        || cand_batch.produced_count() != fixed.len()
        || base_batch.missing_count() != 0
        || cand_batch.missing_count() != 0
    {
        return Err(ReframeError::Measurement);
    }
    Ok(fixed.len())
}

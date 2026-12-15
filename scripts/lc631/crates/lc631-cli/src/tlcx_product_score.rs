//! Bounded explicitly Given finite product. No defaults, scalar injection,
//! host authority, ordinary-language semantics, ranking or recommendation.
use crate::{effect_error::CliFailure, io::CommandIo, tlcx_checked_tl_command::config as tuple};
use lc631_analysis::creativity_measurement::{ComponentState, RationalInterval};
use lc631_core::context::{ContextRevision, SourceRevision};
use lc631_runtime::checked_tl_reduction::input::*;
use lc631_runtime::{
    checked_tl_reduction as tl, product_cost as cost,
    resource::*,
    spatiotemporal_selection::{SpatialOwner, TemporalOwner},
    temporal_preservation::TemporalModelInput,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::Write;

const MAX: usize = 16 * 1024;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema_version: String,
    tuple: tuple::Config,
    atom: String,
    baseline: Expression,
    candidate: Expression,
    reference: Expression,
    weights: Weights,
    #[serde(default)]
    optional_boolean_probe: bool,
    construction_archive: Option<Vec<Expression>>,
    mutable_context: Option<Vec<MutableFact>>,
    boolean_bridge: Option<BooleanBridge>,
    #[serde(default)]
    fixed_framework_probe: bool,
    #[serde(default)]
    redundancy_probe: bool,
    coverage_goal: Option<Expression>,
    solve_goal: Option<[bool; 2]>,
    reframe_goal: Option<[bool; 2]>,
    rebind_goal: Option<[bool; 2]>,
    transfer_goal: Option<[bool; 4]>,
    prediction_replay_labels: Option<[Option<bool>; 2]>,
    bridge_actions: Option<[BridgeAction; 2]>,
    explanation_goal: Option<Expression>,
    circuit_design: Option<CircuitDesign>,
    migration_graph: Option<MigrationGraph>,
    optional_legacy: Option<[Option<bool>; 2]>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "snake_case")]
enum BridgeAction {
    Release,
    Engage,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CircuitDesign {
    outputs: [bool; 2],
    max_gates: u8,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MigrationGraph {
    kappa_steps: u32,
    edges: [MigrationEdge; 6],
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum MigrationEdge {
    Unknown,
    Excluded,
    Steps(u32),
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BooleanBridge {
    invert_forward: bool,
    invert_inverse: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MutableFact {
    fact: String,
    baseline: bool,
    candidate: bool,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Expression {
    Atom,
    NotAtom,
    RepeatedAtom,
    False,
    True,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Weights {
    f1: [u32; 6],
    f2: [u32; 8],
    structural: [u32; 5],
    reorganization: [u32; 4],
    utility: [u32; 4],
    sigma_bits: u32,
    match_scale_bits: u32,
    precision: u32,
}
fn diagnostic(e: impl std::fmt::Debug) -> String {
    format!("product_score:{e:?}")
}
impl From<Expression> for cost::ProductExpression {
    fn from(value: Expression) -> Self {
        match value {
            Expression::Atom => Self::Atom,
            Expression::NotAtom => Self::NotAtom,
            Expression::RepeatedAtom => Self::RepeatedAtom,
            Expression::False => Self::False,
            Expression::True => Self::True,
        }
    }
}
fn interval(value: &RationalInterval) -> Value {
    json!({"lower":value.lower().to_string(),"upper":value.upper().to_string()})
}

fn state(value: cost::OriginalProductState) -> Value {
    use cost::OriginalProductState as S;
    match value {
        S::PreservationBlocked(gates) => {
            json!({"state":"preservation_blocked","gates":gates.map(|g| format!("{g:?}"))})
        }
        S::MapBackBlocked => json!({"state":"map_back_blocked"}),
        S::CompatibilityBlocked(gate) => {
            json!({"state":"compatibility_blocked","gate":format!("{gate:?}")})
        }
        S::NeedsTranslationLoss => json!({"state":"needs_translation_loss"}),
        S::MissingMetrics(metrics) => {
            json!({"state":"no_scalar","missing":metrics.into_iter().map(|m| m as u16).collect::<Vec<_>>()})
        }
        S::UnmeasuredMetrics {
            missing,
            unmeasured,
        } => {
            json!({"state":"no_scalar","missing":missing.into_iter().map(|m| m as u16).collect::<Vec<_>>(),"unmeasured":unmeasured.into_iter().map(|(m,s)| (m as u16,format!("{s:?}"))).collect::<Vec<_>>()})
        }
        S::Arithmetic(score) => {
            json!({"state":"declared_uncalibrated_arithmetic","lower":score.raw.lower().to_string(),"upper":score.raw.upper().to_string(),"includes_estimates":score.includes_estimates})
        }
    }
}

pub(crate) fn run(resources: &CommandIo) -> Result<(), CliFailure> {
    let input = resources
        .read_from(&mut std::io::stdin().lock(), MAX as u64)
        .map_err(CliFailure::not_attempted)?;
    let output = resources
        .with_product_score_view(&input, |view| produce(&input, view))
        .map_err(CliFailure::not_attempted)?;
    std::io::stdout()
        .lock()
        .write_all(&output)
        .map_err(|_| CliFailure::from("product_score_output:UnknownDeliveryNoRetry"))
}

fn produce(raw: &str, view: &ResourceReservationView<'_>) -> Result<Vec<u8>, String> {
    if raw.len() > MAX || SourceRevision::of(raw).digest() != view.source_revision() {
        return Err("product_score:source_binding".into());
    }
    let _scratch = view
        .claim_resources(&[ResourceRequest::new(
            ResourceKind::Ram,
            ResourceAmount::checked(2 * 1024 * 1024).map_err(diagnostic)?,
        )])
        .map_err(diagnostic)?;
    let input: Input = serde_json::from_str(raw).map_err(diagnostic)?;
    if input.schema_version != "epistesys-given-product-score.v1"
        || input.atom.is_empty()
        || input.atom.len() > 32
        || !input.atom.bytes().all(|b| b.is_ascii_lowercase())
    {
        return Err("product_score:profile_or_atom".into());
    }
    input.tuple.check()?;
    let scope = tuple::scope(raw);
    let context = ContextRevision::original(SourceRevision::of(raw));
    let clock = input.tuple.clock();
    let query = TemporalQuery::checked(
        context,
        vec![TemporalNode::Atom(0)],
        0,
        TemporalProfile::ClosedFiniteKleeneV1,
    )
    .map_err(diagnostic)?;
    let base_trace = input.tuple.root.temporal.build(clock)?;
    let target_trace = input.tuple.target.temporal.build(clock)?;
    let temporal = |trace| TemporalModelInput {
        query: &query,
        trace,
        scope,
    };
    let source_time = temporal(&base_trace);
    let target_time = temporal(&target_trace);
    let source_space = input
        .tuple
        .root
        .spatial
        .build(&input.tuple, context, scope)?;
    let target_space = input
        .tuple
        .target
        .spatial
        .build(&input.tuple, context, scope)?;
    let base_tp = input.tuple.time_policy(source_time, source_time)?;
    let base_sp = input.tuple.space_policy(source_space, source_space)?;
    let tl_root = tl::RootPlan::capture(source_time, source_space, &base_tp, &base_sp, view)
        .map_err(diagnostic)?;
    let target_tuple =
        tl::TupleCandidate::capture(&tl_root, target_time, target_space).map_err(diagnostic)?;
    let target_tp = input.tuple.time_policy(source_time, target_time)?;
    let target_sp = input.tuple.space_policy(source_space, target_space)?;
    let time = TemporalOwner::produce(
        &target_tp,
        source_time,
        target_time,
        view,
        view,
        EvaluationBudget::default(),
    )
    .map_err(diagnostic)?;
    let space = SpatialOwner::produce(&target_sp, source_space, target_space, view, view)
        .map_err(diagnostic)?;
    let reduced = tl::reduce_current(
        &tl_root,
        &target_tuple,
        tl::Owners {
            temporal: Some(&time),
            spatial: Some(&space),
        },
        view,
    )
    .map_err(diagnostic)?;
    let w = input.weights;
    let archive = input.construction_archive.map(|rows| {
        rows.into_iter()
            .map(Into::into)
            .collect::<Vec<cost::ProductExpression>>()
    });
    let facts = input.mutable_context.map(|rows| {
        rows.into_iter()
            .map(|row| (row.fact, row.baseline, row.candidate))
            .collect::<Vec<_>>()
    });
    let pair = cost::evaluate_given_product(
        cost::GivenProductSpec {
            atom: &input.atom,
            clock_label: &input.tuple.clock_label,
            frame_label: &input.tuple.frame_label,
            baseline: input.baseline.into(),
            candidate: input.candidate.into(),
            reference: input.reference.into(),
            weights: cost::ProductWeights {
                f1: w.f1,
                f2: w.f2,
                structural: w.structural,
                reorganization: w.reorganization,
                utility: w.utility,
                sigma_bits: w.sigma_bits,
                match_scale_bits: w.match_scale_bits,
                precision: w.precision,
            },
            optional_boolean_probe: input.optional_boolean_probe,
            fixed_framework_probe: input.fixed_framework_probe,
            redundancy_probe: input.redundancy_probe,
            optional_legacy: input.optional_legacy,
            solve_goal: input.solve_goal,
            reframe_goal: input.reframe_goal,
            rebind_goal: input.rebind_goal,
            transfer_goal: input.transfer_goal,
            prediction_replay_labels: input.prediction_replay_labels,
            bridge_goal: input
                .bridge_actions
                .map(|actions| actions.map(|action| matches!(action, BridgeAction::Engage))),
            explanation_goal: input.explanation_goal.map(Into::into),
            circuit_design: input
                .circuit_design
                .map(|spec| (spec.outputs, spec.max_gates)),
            migration_graph: input.migration_graph.map(|g| cost::GivenMigrationGraph {
                kappa_steps: g.kappa_steps,
                edges: g.edges.map(|edge| match edge {
                    MigrationEdge::Unknown => cost::MigrationEdge::Unknown,
                    MigrationEdge::Excluded => cost::MigrationEdge::Excluded,
                    MigrationEdge::Steps(n) => cost::MigrationEdge::Steps(n),
                }),
            }),
            coverage_goal: input.coverage_goal.map(Into::into),
            boolean_bridge: input.boolean_bridge.map(|bridge| cost::GivenBooleanBridge {
                invert_forward: bridge.invert_forward,
                invert_inverse: bridge.invert_inverse,
            }),
            construction_archive: archive.as_deref(),
            mutable_context: facts.as_deref(),
        },
        context,
        scope,
        clock,
        source_time,
        target_time,
        source_space,
        target_space,
        &tl_root,
        &target_tuple,
        &reduced,
        view,
    )?;
    view.check().map_err(diagnostic)?;
    let observed = pair.observation;
    let counterexample = match &observed.counterexample_risk {
        ComponentState::Measured(range) => json!({"state":"measured","interval":interval(range)}),
        _ => json!({"state":"not_an_exact_observation"}),
    };
    serde_json::to_vec(&json!({
        "schema_version":"epistesys-given-product-score-result.v1","input_basis":"given",
        "source_semantics_verified":false,"authority_created":false,"host_final_bound":false,
        "recommendation":null,"gates":observed.preservation.map(|g|format!("{g:?}")),
        "observation":{
            "coverage_gain":observed.coverage_gain.as_ref().map(interval),
            "migration_cost":observed.migration_cost.as_ref().map(|(path,value)|json!({"path":format!("{path:?}"),"interval":value.as_ref().map(interval)})),
            "design_gain":observed.design_gain.as_ref().map(interval),
            "explain_gain":observed.explain_gain.as_ref().map(interval),
            "bridge_gain":observed.bridge_gain.as_ref().map(interval),
            "prediction_replay_gain":observed.prediction_gain.as_ref().map(interval),
            "transfer_gain":observed.transfer_gain.as_ref().map(interval),
            "rebind_fraction":observed.rebind_fraction.as_ref().map(interval),
            "reframe_gain":observed.reframe_gain.as_ref().map(interval),
            "solve_gain":observed.solve_gain.as_ref().map(interval),
            "optional_legacy_baseline_failure":observed.legacy_failure.as_ref().map(|pair|interval(&pair[0])),
            "optional_legacy_candidate_failure":observed.legacy_failure.as_ref().map(|pair|interval(&pair[1])) ,
            "baseline_bits":observed.baseline_bits,"candidate_bits":observed.candidate_bits,
            "translation_loss":observed.translation_loss.as_ref().map(interval),
            "reconstructed_exactly":observed.reconstructed_exactly,
            "counterexample_risk":counterexample,
            "optional_semantic_distance":observed.optional_semantic_distance.as_ref().map(interval),
        },
        "f1":state(pair.f1),"f2":state(pair.f2)
    }))
    .map_err(diagnostic)
}

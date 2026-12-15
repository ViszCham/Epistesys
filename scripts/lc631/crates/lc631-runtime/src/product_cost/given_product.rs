//! Bounded application adapter for explicitly Given finite product observations.
use super as cost;
use crate::{
    adversarial_measurement as risk, checked_tl_reduction as tl, description_measurement as desc,
    explanation_measurement as explain,
    facet_ledger::{ComparisonScope, Revision, ScopeId, TransformId},
    joint_selection::SelectionPins,
    memory_measurement as migration, prediction_measurement as prediction,
    product_correspondence::*,
    reconstruction_measurement as recon,
    resource::*,
    spatial_preservation::SpatialModelInput,
    temporal_preservation::TemporalModelInput,
};
use lc631_analysis::creativity_measurement::{
    formula::CoefficientSet, ComponentMetric as M, Rational,
};
use lc631_core::{
    context::{ContextRevision, ContextScope, SourceRevision},
    CandidateId,
};
use lc631_solvers::{
    temporal::{
        ClockSpec, FiniteTrace, Instant, TemporalNode, TemporalProfile, TemporalQuery, TimeScale,
        TimeUnit, TraceClosure, TraceStep, Truth,
    },
    typed_query::{BoolExpr, BoolSymbolId, SmtEmitLimits, SmtStatusQuery},
};
use lc631_substrate::{
    semantic_term::{encode, Term, TermLimits},
    Digest32,
};
use sha2::{Digest, Sha256};
const LIMITS: TermLimits = TermLimits {
    max_bytes: 1024,
    max_nodes: 32,
    max_depth: 8,
};

#[derive(Clone, Copy)]
pub enum ProductExpression {
    Atom,
    NotAtom,
    RepeatedAtom,
    False,
    True,
}

#[derive(Clone, Copy)]
pub struct ProductWeights {
    pub f1: [u32; 6],
    pub f2: [u32; 8],
    pub structural: [u32; 5],
    pub reorganization: [u32; 4],
    pub utility: [u32; 4],
    pub sigma_bits: u32,
    pub match_scale_bits: u32,
    pub precision: u32,
}
#[derive(Clone, Copy)]
pub enum MigrationEdge {
    Unknown,
    Excluded,
    Steps(u32),
}

#[derive(Clone, Copy)]
pub struct GivenMigrationGraph {
    /// Edges ordered 01,02,10,12,20,21; units are declared migration steps.
    pub edges: [MigrationEdge; 6],
    pub kappa_steps: u32,
}

pub struct GivenProductSpec<'a> {
    pub atom: &'a str,
    pub clock_label: &'a str,
    pub frame_label: &'a str,
    pub baseline: ProductExpression,
    pub candidate: ProductExpression,
    pub reference: ProductExpression,
    pub weights: ProductWeights,
    pub optional_boolean_probe: bool,
    pub fixed_framework_probe: bool,
    pub redundancy_probe: bool,
    pub optional_legacy: Option<[Option<bool>; 2]>,
    pub migration_graph: Option<GivenMigrationGraph>,
    pub circuit_design: Option<([bool; 2], u8)>,
    pub explanation_goal: Option<ProductExpression>,
    pub transfer_goal: Option<[bool; 4]>,
    pub prediction_replay_labels: Option<[Option<bool>; 2]>,
    pub rebind_goal: Option<[bool; 2]>,
    pub bridge_goal: Option<[bool; 2]>,
    pub reframe_goal: Option<[bool; 2]>,
    pub solve_goal: Option<[bool; 2]>,
    pub coverage_goal: Option<ProductExpression>,
    pub boolean_bridge: Option<cost::GivenBooleanBridge>,
    pub mutable_context: Option<&'a [(String, bool, bool)]>,
    pub construction_archive: Option<&'a [ProductExpression]>,
}
fn symbol(s: &str) -> Term {
    Term::Symbol(s.into())
}
fn app(s: &str, xs: Vec<Term>) -> Term {
    Term::Apply(s.into(), xs)
}
fn wire(term: Term) -> Result<Vec<u8>, String> {
    encode(&term, LIMITS).map_err(diagnostic)
}
fn diagnostic(e: impl std::fmt::Debug) -> String {
    format!("product_score:{e:?}")
}
fn rational(n: u32) -> Rational {
    Rational::from_integer(n.into())
}
impl ProductExpression {
    fn expr(self, id: BoolSymbolId) -> BoolExpr {
        match self {
            Self::Atom => BoolExpr::Variable(id),
            Self::NotAtom => BoolExpr::Not(Box::new(BoolExpr::Variable(id))),
            Self::RepeatedAtom => {
                BoolExpr::And(vec![BoolExpr::Variable(id), BoolExpr::Variable(id)])
            }
            Self::False => BoolExpr::Constant(false),
            Self::True => BoolExpr::Constant(true),
        }
    }
    fn term(self, atom: &str) -> Term {
        let a = || app("atom-v1", vec![symbol(atom)]);
        match self {
            Self::Atom => a(),
            Self::NotAtom => app("not-v1", vec![a()]),
            Self::RepeatedAtom => app("and-v1", vec![a(), a()]),
            Self::False => Term::Bool(false),
            Self::True => Term::Bool(true),
        }
    }
}
#[allow(clippy::too_many_arguments)]
pub fn evaluate_given_product<'i, 'p, 'v>(
    input: GivenProductSpec<'_>,
    context: ContextRevision,
    scope: ContextScope,
    clock: ClockSpec,
    source_time: TemporalModelInput<'i>,
    target_time: TemporalModelInput<'i>,
    source_space: SpatialModelInput,
    target_space: SpatialModelInput,
    tl_root: &tl::RootPlan<'i, 'p, 'v>,
    target_tuple: &tl::TupleCandidate<'_, 'i, 'p, 'v>,
    reduced: &tl::OwnedReduction<'_, '_, 'i, 'p, 'v>,
    view: &'v ResourceReservationView<'_>,
) -> Result<cost::OriginalProductPair, String> {
    if input.atom.is_empty()
        || input.atom.len() > 32
        || !input.atom.bytes().all(|b| b.is_ascii_lowercase())
    {
        return Err("product_score:atom".into());
    }
    let digest = |text| SourceRevision::of(text).digest();
    // Scope and definitions come from the actual raw input and typed producers.
    // A Boolean case is deliberately not used as a surrogate for another metric.
    let id = BoolSymbolId::new(0);
    let atoms = [risk::SemanticAtom {
        symbol: id,
        meaning: input.atom.as_bytes(),
    }];
    let spec = wire(app(
        "stage-b-case-spec-v1",
        vec![
            symbol("BooleanReferenceAgreement"),
            app("atoms-v1", vec![symbol(&input.atom)]),
            app("theory-v1", vec![]),
            symbol("SoftFiniteValidation"),
            symbol("AllAdmissibleAssignments"),
        ],
    ))?;
    let reference = wire(input.reference.term(&input.atom))?;
    let oracle = digest("given-product/closed-boolean-reference.v1");
    let one = rational(1);
    let key = b"boolean-reference";
    let cases = [CaseDeclaration {
        native_key: key,
        native_atoms: &atoms,
        semantic_spec: &spec,
        reference_contract: &reference,
        oracle,
        weight: &one,
    }];
    let role = |path, term| wire(app("identity-meaning-v1", vec![symbol(path), term]));
    let clock_meaning = role(
        "Clock/primary",
        app(
            "clock-meaning-v1",
            vec![
                symbol("Monotonic"),
                Term::Integer(0.into()),
                symbol(&input.clock_label),
            ],
        ),
    )?;
    let origin = role("Origin/primary", symbol("declared-origin"))?;
    let reference_role = role("Reference/primary", symbol("declared-reference"))?;
    let unit = match source_space.unit {
        crate::spatial_preservation::SpatialUnit::Pixel => "Pixel",
        crate::spatial_preservation::SpatialUnit::Millimeter => "Millimeter",
    };
    let frame = role(
        "Frame/primary",
        app(
            "frame-meaning-v1",
            vec![
                symbol(unit),
                symbol("given-x"),
                symbol("given-y"),
                symbol(&input.frame_label),
                Term::Integer(0.into()),
                Term::Integer(0.into()),
            ],
        ),
    )?;
    let roles = [
        IdentityDeclaration {
            kind: IdentityKind::Clock,
            local_role: 0,
            native_id: *clock.clock().as_bytes(),
            meaning: &clock_meaning,
        },
        IdentityDeclaration {
            kind: IdentityKind::Origin,
            local_role: 0,
            native_id: *clock.origin().as_bytes(),
            meaning: &origin,
        },
        IdentityDeclaration {
            kind: IdentityKind::Reference,
            local_role: 0,
            native_id: *clock.reference().as_bytes(),
            meaning: &reference_role,
        },
        IdentityDeclaration {
            kind: IdentityKind::Frame,
            local_role: 0,
            native_id: source_space.frame.0,
            meaning: &frame,
        },
    ];
    let time_meaning = wire(symbol("given-temporal-atom"))?;
    let plan = ProductPlan::declared(
        PlanSpec {
            context,
            scope,
            goal_profile: None,
            tl_profile: TlProfile::TemporalSpatial1To3,
            cases: &cases,
            identities: &roles,
            temporal_atom_meanings: &[&time_meaning],
            limits: ProductLimits::default(),
        },
        view,
    )
    .map_err(diagnostic)?;
    let theory = SmtStatusQuery::checked(vec![id], vec![], vec![], SmtEmitLimits::default())
        .map_err(diagnostic)?;
    let ref_expr = input.reference.expr(id);
    let base_expr = input.baseline.expr(id);
    let candidate_expr = input.candidate.expr(id);
    let baseline_responses = [risk::Response {
        case: key,
        term: &base_expr,
    }];
    let target_responses = [risk::Response {
        case: key,
        term: &candidate_expr,
    }];
    let baseline = plan
        .project_reported(
            ProductInput {
                responses: &baseline_responses,
                temporal: source_time,
                spatial: source_space,
            },
            view,
        )
        .map_err(diagnostic)?;
    let target = plan
        .project_reported(
            ProductInput {
                responses: &target_responses,
                temporal: target_time,
                spatial: target_space,
            },
            view,
        )
        .map_err(diagnostic)?;
    let baseline_pin = digest("given-product/fixed-baseline.v1");
    let selection = SelectionPins {
        source: context.source(),
        scope,
        baseline: baseline_pin,
        hard_invariants: scope.semantics(),
        policy: scope.semantics(),
        goal_profile: None,
        evidence_revision: digest("given-product/explicit-input.v1"),
    };
    let case = [risk::AttackCase {
        key,
        atoms: &atoms,
        theory: &theory,
        reference: &ref_expr,
        weight: &one,
    }];
    let catalog = risk::register(
        risk::CatalogBinding {
            selection,
            context,
            suite: digest("given-product/boolean-suite.v1"),
            attack_scope: scope.comparison(),
            oracle,
            definition: risk::definition_revision(),
            probe_set: scope.probes(),
            dependency_group: digest("given-product/single-owner.v1"),
            purpose: risk::CasePurpose::SoftFiniteValidation,
            quantification: risk::Quantification::AllAdmissibleAssignments,
        },
        &case,
        risk::AttackLimits {
            registration_ast_visits: 100_000,
            max_ast_visits: 100_000,
            max_trials: 1,
        },
        view,
    )
    .map_err(diagnostic)?;
    let base_binding =
        cost::original_product_candidate_binding(&plan, &baseline, CandidateId(0), view)
            .map_err(diagnostic)?;
    let target_binding =
        cost::original_product_candidate_binding(&plan, &target, CandidateId(1), view)
            .map_err(diagnostic)?;
    let base_response = risk::bind_candidate(&catalog, base_binding, &baseline_responses, view)
        .map_err(diagnostic)?;
    let target_response = risk::bind_candidate(&catalog, target_binding, &target_responses, view)
        .map_err(diagnostic)?;
    let base_risk = risk::execute(&base_response, view).map_err(diagnostic)?;
    let target_risk = risk::execute(&target_response, view).map_err(diagnostic)?;

    let comparison = ComparisonScope {
        id: ScopeId(*scope.comparison().as_bytes()),
        baseline: Revision(*baseline_pin.as_bytes()),
        root_goal: Revision(*scope.goal().as_bytes()),
        probes: Revision(*scope.probes().as_bytes()),
        policy: Revision(*scope.semantics().as_bytes()),
    };
    let probes = [recon::ProbeSpec {
        path: vec![],
        kind: recon::FeatureKind::NodeKind,
        weight: one.clone(),
    }];
    let features = recon::ProtectedFeatureSet::capture(
        baseline.semantic_bytes(),
        &probes,
        context,
        comparison,
        view,
    )
    .map_err(diagnostic)?;
    let base_recon =
        recon::produce(&features, baseline.semantic_bytes(), view).map_err(diagnostic)?;
    let target_recon =
        recon::produce(&features, target.semantic_bytes(), view).map_err(diagnostic)?;
    let base_desc_input = desc::ReconstructionInput {
        owner: &base_recon,
        plan: &features,
        target: baseline.semantic_bytes(),
        context,
        transform: TransformId(*base_binding.transform.as_bytes()),
    };
    let target_desc_input = desc::ReconstructionInput {
        owner: &target_recon,
        plan: &features,
        target: target.semantic_bytes(),
        context,
        transform: TransformId(*target_binding.transform.as_bytes()),
    };
    let desc_root = desc::RootPlan::capture(base_desc_input, 16, view).map_err(diagnostic)?;
    let base_desc = desc::produce(&desc_root, base_desc_input, view).map_err(diagnostic)?;
    let target_desc = desc::produce(&desc_root, target_desc_input, view).map_err(diagnostic)?;
    let product = cost::NativeProductInput {
        plan: &plan,
        baseline: &baseline,
        target: &target,
        owners: NativeOwnerRefs {
            baseline_description: &base_desc,
            target_description: &target_desc,
            baseline_risk: &base_risk,
            baseline_responses: &base_response,
            target_risk: &target_risk,
            target_responses: &target_response,
            tl_root,
            tl_candidate: target_tuple,
            tl_reduction: reduced,
        },
    };
    let package = cost::prepare_copy_pack_current(&product, view).map_err(diagnostic)?;
    let encoding = cost::declare_cost_profile(
        cost::ProfileSpec::copy_pack_tree_v1(package.as_inline().runtime),
        view,
    )
    .map_err(diagnostic)?;
    let cost_base = cost::capture_baseline_current(&encoding, &product, package.as_inline(), view)
        .map_err(diagnostic)?;
    let mut definitions = vec![
        (
            M::DescriptionBits,
            cost::original_product_description_definition(encoding.digest()),
        ),
        (
            M::Compression,
            cost::original_product_compression_definition(encoding.digest()),
        ),
        (
            M::Preserve,
            cost::original_product_exact_preservation_definition(encoding.digest()),
        ),
        (M::CounterexampleRisk, risk::definition_revision()),
    ];
    if input.optional_boolean_probe {
        definitions.push((
            M::SemanticConfigurationDistance,
            cost::original_product_optional_boolean_definition(),
        ));
    }
    if input.boolean_bridge.is_some() {
        definitions.push((
            M::Compatibility,
            cost::original_product_given_bridge_definition(),
        ));
    }
    if input.migration_graph.is_some() {
        definitions.push((M::BridgeCost, migration::definition_revision()));
    }
    if input.fixed_framework_probe {
        definitions.push((
            M::FrameworkDistance,
            cost::original_product_fixed_framework_definition(),
        ));
    }
    let coverage_goal = input
        .coverage_goal
        .map(|goal| cost::GivenCoverageGoal::new(goal.term(input.atom)));
    if coverage_goal.is_some() {
        definitions.push((
            M::Coverage,
            cost::original_product_given_coverage_definition(),
        ));
    }
    if input.redundancy_probe {
        definitions.push((
            M::Redundancy,
            cost::original_product_given_redundancy_definition(),
        ));
    }
    if input
        .optional_legacy
        .is_some_and(|cases| cases.iter().all(Option::is_none))
    {
        return Err("product_score:empty_optional_legacy_suite".into());
    }
    if input.solve_goal == Some([false, false]) {
        return Err("product_score:empty_solve_feasible_set".into());
    }
    if let Some((_, max)) = input.circuit_design {
        if max > 32 {
            return Err("product_score:circuit_design_gate_limit".into());
        }
        definitions.push((
            M::Design,
            cost::original_product_circuit_design_definition(),
        ));
    }
    if input.explanation_goal.is_some() {
        definitions.push((M::Explain, explain::definition_revision()));
    }
    if input.prediction_replay_labels.is_some() {
        definitions.push((M::Prediction, prediction::definition_revision()));
    }
    if let Some(g) = input.transfer_goal {
        // Reject equivalent one-variable and constant goals: their second
        // variable is irrelevant, so they aren't a new two-input task.
        if (g[0] == g[2] && g[1] == g[3]) || (g[0] == g[1] && g[2] == g[3]) {
            return Err("product_score:transfer_goal_requires_two_inputs".into());
        }
        definitions.push((
            M::Transfer,
            cost::original_product_given_transfer_definition(),
        ));
    }
    if input.rebind_goal.is_some() {
        definitions.push((M::Rebind, cost::original_product_given_rebind_definition()));
    }
    if input.bridge_goal.is_some() {
        definitions.push((
            M::Bridge,
            cost::original_product_cross_domain_bridge_definition(),
        ));
    }
    if input.reframe_goal.is_some() {
        definitions.push((
            M::Reframe,
            cost::original_product_given_reframe_definition(),
        ));
    }
    if input.solve_goal.is_some() {
        definitions.push((M::Solve, cost::original_product_given_solve_definition()));
    }
    if input.optional_legacy.is_some() {
        definitions.push((
            M::BreakCost,
            cost::original_product_given_legacy_definition(),
        ));
    }
    let archive = match input.construction_archive {
        Some(entries) => {
            if entries.is_empty() || entries.len() > 16 {
                return Err("product_score:invalid_construction_archive".into());
            }
            let terms = entries.iter().map(|e| e.term(input.atom)).collect();
            definitions.push((
                M::Knownness,
                cost::original_product_given_knownness_definition(),
            ));
            cost::GivenConstructionArchive::new(terms)
        }
        None => None,
    };
    let mutable_context = input
        .mutable_context
        .map(cost::GivenMutableContext::new)
        .transpose()?;
    if mutable_context.is_some() {
        definitions.push((M::ContextDistance, cost::given_context_definition()));
    }
    let w = input.weights;
    let profile = cost::capture_original_product_profile_current(
        &cost_base,
        CoefficientSet {
            f1: w.f1.map(rational),
            f2: w.f2.map(rational),
            structural: w.structural.map(rational),
            reorganization: w.reorganization.map(rational),
            utility: w.utility.map(rational),
        },
        rational(w.sigma_bits),
        rational(w.match_scale_bits),
        &definitions,
        w.precision,
        view,
    )
    .map_err(diagnostic)?;
    // No report is imported or rebound. The producer is born from this live
    // native product identity and the exact typed input/resource reservation.
    let migration_values = input.migration_graph.map(|g| {
        g.edges.map(|edge| match edge {
            MigrationEdge::Steps(steps) => rational(steps),
            MigrationEdge::Unknown | MigrationEdge::Excluded => rational(0),
        })
    });
    let kappa = input.migration_graph.map(|g| rational(g.kappa_steps));
    let mut state_payloads: [Vec<u8>; 3] = Default::default();
    if input.migration_graph.is_some() {
        let state_payload = |role: &[u8], parts: &[&[u8]]| {
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            h.update(b"given-product/migration-state.v1");
            h.update(role);
            for bytes in parts {
                h.update((bytes.len() as u64).to_le_bytes());
                h.update(bytes);
            }
            h.finalize().to_vec()
        };
        state_payloads[0] = state_payload(
            b"baseline",
            &[
                baseline.semantic_bytes(),
                baseline.identity_envelope_bytes(),
            ],
        );
        state_payloads[1] = state_payload(
            b"staging",
            &[&state_payloads[0], target_binding.target.as_bytes()],
        );
        state_payloads[2] = state_payload(
            b"candidate",
            &[target.semantic_bytes(), target.identity_envelope_bytes()],
        );
    }
    let states = state_payloads
        .each_ref()
        .into_iter()
        .enumerate()
        .map(|(i, canonical_payload)| migration::State {
            id: migration::StateId(i as u16),
            canonical_payload,
        })
        .collect::<Vec<_>>();
    let unit = migration::CostUnit(digest("given-product/migration-steps.v1"));
    let edge_ids: [(u16, u16); 6] = [(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)];
    let mut edge_assertions = [[0u8; 9]; 6];
    if let Some(g) = input.migration_graph {
        for (i, assertion) in edge_assertions.iter_mut().enumerate() {
            let (from, to) = edge_ids[i];
            assertion[..2].copy_from_slice(&from.to_le_bytes());
            assertion[2..4].copy_from_slice(&to.to_le_bytes());
            let (kind, steps) = match g.edges[i] {
                MigrationEdge::Unknown => (0, 0),
                MigrationEdge::Excluded => (1, 0),
                MigrationEdge::Steps(n) => (2, n),
            };
            assertion[4] = kind;
            assertion[5..].copy_from_slice(&steps.to_le_bytes());
        }
    }
    let explicit = digest("given-product/migration-assertion-not-external-evidence.v1");
    let pairs: [migration::Pair<'_>; 6] = std::array::from_fn(|i| {
        let (a, b) = edge_ids[i];
        let disposition = match (input.migration_graph, migration_values.as_ref()) {
            (Some(g), Some(values)) => match g.edges[i] {
                MigrationEdge::Unknown => migration::PairDisposition::Unknown,
                MigrationEdge::Excluded => migration::PairDisposition::Excluded { basis: explicit },
                MigrationEdge::Steps(_) => migration::PairDisposition::Allowed {
                    unit,
                    lower: &values[i],
                    upper: &values[i],
                    canonical_payload: &edge_assertions[i][..4],
                    evidence: explicit,
                    evidence_payload: &edge_assertions[i],
                },
            },
            _ => migration::PairDisposition::Unknown,
        };
        migration::Pair {
            from: migration::StateId(a),
            to: migration::StateId(b),
            disposition,
        }
    });
    let migration_plan = kappa.as_ref().map(|kappa| {
        migration::RegistryPlan::declared(
            migration::Binding {
                selection,
                context,
                candidate: target_binding.id,
                candidate_digest: target_binding.candidate_digest,
                target: target_binding.target,
                transform: target_binding.transform,
                definition: migration::definition_revision(),
                probe_set: scope.probes(),
                oracle: explicit,
                dependency_group: digest("given-product/migration-graph.v1"),
            },
            &states,
            &pairs,
            migration::StateId(0),
            migration::StateId(2),
            unit,
            kappa,
            migration::WorkBudget { max_steps: 4096 },
        )
    });
    let migration_owner = migration_plan
        .as_ref()
        .map(|p| migration::execute_owned(p, view))
        .transpose()
        .map_err(diagnostic)?;
    let mut additional = match (migration_owner.as_ref(), migration_plan.as_ref()) {
        (Some(owner), Some(plan)) => vec![
            crate::original_score_pending::owned_components::ComponentOwnerRef::BridgeCost {
                owner,
                plan,
            },
        ],
        _ => Vec::new(),
    };
    // This is retrospective Given replay, not a blind or externally timed forecast.
    // Compute the two profiles with no access to validation labels or the TL trace.
    let frozen_prediction = if let Some(labels) = input.prediction_replay_labels {
        let base_program = input.baseline.term(input.atom);
        let target_program = input.candidate.term(input.atom);
        let run = |program: &Term, assignment| {
            cost::original_formula::eval_boolean(program, input.atom.as_bytes(), assignment)
                .map(|b| rational(u32::from(b)))
                .map_err(diagnostic)
        };
        let b = [run(&base_program, false)?, run(&base_program, true)?];
        let t = [run(&target_program, false)?, run(&target_program, true)?];
        let replay_clock = ClockSpec::exact(
            digest("given-product/prediction-replay-clock.v1"),
            TimeScale::Monotonic,
            digest("given-product/prediction-replay-origin.v1"),
            digest("given-product/prediction-replay-reference.v1"),
        );
        let trace = |i: usize| {
            let observed = match labels[i] {
                Some(false) => Truth::False,
                Some(true) => Truth::True,
                None => Truth::Unknown,
            };
            let time =
                Instant::absolute(replay_clock, i as i64, TimeUnit::Second).map_err(diagnostic)?;
            FiniteTrace::checked(
                vec![TraceStep::new(time, vec![observed])],
                TraceClosure::Closed,
            )
            .map_err(diagnostic)
        };
        let traces = [trace(0)?, trace(1)?];
        let query = TemporalQuery::checked(
            context,
            vec![TemporalNode::Atom(0)],
            0,
            TemporalProfile::ClosedFiniteKleeneV1,
        )
        .map_err(diagnostic)?;
        let keys: [&[u8]; 2] = [b"validation/predictor=false", b"validation/predictor=true"];
        let specs: [prediction::Forecast<'_>; 2] = std::array::from_fn(|i| prediction::Forecast {
            canonical_sample: keys[i],
            baseline: &b[i],
            candidate: &t[i],
            weight: &one,
            query: &query,
            trace: &traces[i],
        });
        Some(
            prediction::freeze(
                prediction::ForecastBinding {
                    selection,
                    context,
                    candidate: target_binding.id,
                    candidate_digest: target_binding.candidate_digest,
                    target: target_binding.target,
                    transform: target_binding.transform,
                    definition: prediction::definition_revision(),
                    probe_set: scope.probes(),
                    oracle: query.digest(),
                    dependency_group: digest("given-product/prediction-local-replay.v1"),
                    baseline_model: Digest32::from_bytes(
                        Sha256::digest(wire(base_program)?).into(),
                    ),
                    candidate_model: Digest32::from_bytes(
                        Sha256::digest(wire(target_program)?).into(),
                    ),
                    split_digest: digest("given-product/two-fixed-validation-cases.v1"),
                    role: prediction::SplitRole::Validation,
                },
                &specs,
                prediction::ForecastLimits {
                    max_node_steps: 256,
                },
                view,
            )
            .map_err(diagnostic)?,
        )
    } else {
        None
    };
    let prediction_owner = frozen_prediction
        .as_ref()
        .map(|frozen| prediction::evaluate(frozen, view))
        .transpose()
        .map_err(diagnostic)?;
    if let (Some(owner), Some(frozen)) = (&prediction_owner, &frozen_prediction) {
        additional.push(
            crate::original_score_pending::owned_components::ComponentOwnerRef::Prediction {
                owner,
                frozen,
            },
        );
    }
    // Register the premise and requested derivation separately from the risk
    // reference and the candidate. The candidate expression is its conclusion.
    // The checker, not this adapter, determines whether its steps are valid.
    let explain_theory = SmtStatusQuery::checked(
        vec![id],
        vec![],
        vec![BoolExpr::Variable(id)],
        SmtEmitLimits::default(),
    )
    .map_err(diagnostic)?;
    let explain_goal = input.explanation_goal.map(|goal| goal.expr(id));
    let premise = BoolExpr::Variable(id);
    let priors = [explain::StepId(0), explain::StepId(0)];
    let explanation_steps = |expr: ProductExpression, conclusion| {
        [
            explain::Step {
                conclusion: &premise,
                rule: explain::Rule::Premise { index: 0 },
            },
            explain::Step {
                conclusion,
                rule: match expr {
                    ProductExpression::RepeatedAtom => explain::Rule::AndIntro { priors: &priors },
                    _ => explain::Rule::Premise { index: 0 },
                },
            },
        ]
    };
    let base_conclusion = input.baseline.expr(id);
    let candidate_conclusion = input.candidate.expr(id);
    let base_steps = explanation_steps(input.baseline, &base_conclusion);
    let candidate_steps = explanation_steps(input.candidate, &candidate_conclusion);
    let explain_key = b"boolean-conjunction-derivation";
    let explanation_cases = explain_goal.as_ref().map(|goal| {
        [explain::ExplainCase {
            key: explain_key,
            theory: &explain_theory,
            goal,
            weight: &one,
            baseline: explain::Submission::Certificate(explain::Certificate { steps: &base_steps }),
        }]
    });
    let explanation_spec = explanation_cases
        .as_ref()
        .map(|cases| explain::ExplainRootInput {
            binding: explain::Binding {
                selection,
                context,
                suite: digest("given-product/conjunction-derivation.v1"),
                oracle: explain::definition_revision(),
                definition: explain::definition_revision(),
                probe_set: scope.probes(),
                dependency_group: digest("given-product/conjunction-checker.v1"),
                role: explain::DatasetRole::ExplanationValidation,
            },
            cases,
            limits: explain::Limits {
                max_case_work: 512,
                max_run_work: 1024,
                max_dispatches: 2,
                max_split_work: 0,
            },
        });
    let explanation_responses = [explain::ExplainResponse {
        key: explain_key,
        submission: explain::Submission::Certificate(explain::Certificate {
            steps: &candidate_steps,
        }),
        prose: b"",
    }];
    let explain_input = explain::ExplainCandidateInput {
        binding: explain::CandidateBinding {
            id: target_binding.id,
            candidate_digest: target_binding.candidate_digest,
            context: target_binding.context,
            target: target_binding.target,
            transform: target_binding.transform,
        },
        responses: &explanation_responses,
    };
    let explain_root = explanation_spec
        .map(|spec| explain::capture_explain(spec, view))
        .transpose()
        .map_err(diagnostic)?;
    let explain_candidate = explain_root
        .as_ref()
        .map(|root| explain::admit_explain(root, explain_input, view))
        .transpose()
        .map_err(diagnostic)?;
    let explain_owner = explain_candidate
        .as_ref()
        .map(|candidate| explain::measure_explain(candidate, view))
        .transpose()
        .map_err(diagnostic)?;
    let explain_observer = match (
        explain_owner.as_ref(),
        explain_candidate.as_ref(),
        explanation_spec,
    ) {
        (Some(owner), Some(candidate), Some(root)) => Some((
            owner,
            candidate,
            explain::Expected {
                root,
                candidate: explain_input,
            },
        )),
        _ => None,
    };
    let mut score = cost::measure_original_product_pair_current(
        &cost_base,
        &product,
        package.as_inline(),
        &profile,
        &cost::OriginalProductObservers {
            given_mutable_context: mutable_context.as_ref(),
            given_construction_archive: archive.as_ref(),
            given_boolean_bridge: input.boolean_bridge,
            fixed_framework_probe: input.fixed_framework_probe,
            redundancy_probe: input.redundancy_probe,
            optional_legacy: input.optional_legacy,
            given_circuit_design: input.circuit_design,
            given_transfer_goal: input.transfer_goal,
            given_rebind_goal: input.rebind_goal,
            given_bridge_goal: input.bridge_goal,
            given_reframe_goal: input.reframe_goal,
            given_solve_goal: input.solve_goal,
            given_coverage_goal: coverage_goal.as_ref(),
            additional: &additional,
            explain: explain_observer,
            ..Default::default()
        },
        None,
        view,
    )
    .map_err(diagnostic)?;
    if let (Some(owner), Some(plan)) = (migration_owner.as_ref(), migration_plan.as_ref()) {
        use lc631_analysis::creativity_measurement::ComponentState;
        if !matches!(
            score.f2,
            cost::OriginalProductState::CompatibilityBlocked(_)
                | cost::OriginalProductState::PreservationBlocked(_)
                | cost::OriginalProductState::MapBackBlocked
        ) {
            let current = owner.report_current(plan, view).map_err(diagnostic)?;
            score.observation.migration_cost = Some((
                owner.historical_path_state(),
                match &current.state {
                    ComponentState::Measured(value) => Some(value.clone()),
                    _ => None,
                },
            ));
        }
    }
    if !matches!(
        score.f2,
        cost::OriginalProductState::CompatibilityBlocked(_)
            | cost::OriginalProductState::PreservationBlocked(_)
            | cost::OriginalProductState::MapBackBlocked
    ) {
        if let (Some(owner), Some(frozen)) = (&prediction_owner, &frozen_prediction) {
            use lc631_analysis::creativity_measurement::ComponentState;
            let current = owner
                .axis_current(frozen, selection, view)
                .map_err(diagnostic)?;
            if let ComponentState::Measured(value) = &current.report.state {
                score.observation.prediction_gain = Some(value.clone());
            }
        }
        if let Some((owner, candidate, expected)) = explain_observer {
            use lc631_analysis::creativity_measurement::ComponentState;
            let current = owner
                .report_current(candidate, expected, view)
                .map_err(diagnostic)?;
            if let ComponentState::Measured(value) = &current.state {
                score.observation.explain_gain = Some(value.clone());
            }
        }
    }
    Ok(score)
}

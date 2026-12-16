//! Evaluate the original formulas only on a live, reconstructed finite product.
use super::{claim, CostError, ExecutionState, ReconstructionState};
use super::{
    measure_candidate_current, InlinePackage, NativeProductInput, OwnedSemanticProductBaseline,
    OwnedSemanticProductCost,
};
use crate::{
    adversarial_measurement as risk,
    checked_tl_reduction::Gate,
    original_score_pending::required_metrics,
    product_correspondence::{ProductError, ProductPlan, ReportedProduct},
};
use lc631_analysis::creativity_measurement::{
    formula::{
        evaluate_components, CoefficientSet, ComponentFormulaInput, FormulaBinding, FormulaError,
        FormulaProfile, OriginalArithmetic, OriginalFormula, ScaleParameters, TranslationLossInput,
    },
    AssessmentPolicy, CandidateSubject, ComponentAssessment, ComponentMetric, ComponentReport,
    ComponentState, IndependenceStatus, InputBasis, MeasurementError, Rational, RationalInterval,
    SemanticValidation,
};
use lc631_core::CandidateId;
use lc631_substrate::{resource::ResourceReservationView, Digest32};
use sha2::{Digest, Sha256};

use crate::joint_selection::SelectionPins;
use crate::{
    bridge_gain_measurement as bridge, compatibility_measurement as compat,
    context_novelty_measurement as context,
    context_novelty_measurement::framework::novelty::semantic, explanation_measurement as explain,
    goal_suite_measurement as goal, original_score_pending::owned_components::ComponentOwnerRef,
    redundancy_measurement as redundancy, reorganization_measurement as reorg,
    reorganization_measurement::reframe, transfer_measurement as transfer,
};
use lc631_analysis::breakcost_measurement as breakcost;

#[derive(Default)]
pub struct OriginalProductObservers<'s, 'a, 'v> {
    pub context: Option<(
        &'s context::OwnedAssessment<'s, 'a, 'v>,
        context::ExpectedInputs<'s, 'a, 'v>,
    )>,
    pub semantic: Option<(
        &'s semantic::Owned<'s, 'a, 'v>,
        semantic::ExpectedPair<'s, 'a, 'v>,
    )>,
    pub compatibility: Option<(
        &'s compat::OwnedCompatibility<'a, 'a, 'a, 'v>,
        &'a compat::Plan<'a, 'v>,
        &'a compat::Program<'a, 'a, 'v>,
    )>,
    pub bridge: Option<(
        &'s bridge::OwnedBridgeGain<'a, 'a, 'a, 'a, 'a, 'v>,
        &'a bridge::BridgeRoot<'a, 'v>,
        &'a bridge::BridgeProgram<'a, 'a, 'v>,
    )>,
    pub redundancy: Option<&'s redundancy::OwnedRedundancy<'a, 'a, 'a, 'a, 'v>>,
    pub rebind: Option<&'s reorg::OwnedRebind<'a, 'a, 'a, 'a, 'v>>,
    pub reframe: Option<&'s reframe::OwnedReframe<'a, 'a, 'a, 'a, 'v>>,
    pub explain: Option<(
        &'s explain::OwnedExplainGain<'a, 'a, 'a, 'a, 'v>,
        &'a explain::ExplainCandidate<'a, 'a, 'a, 'v>,
        explain::Expected<'a, 'a>,
    )>,
    pub transfer: Option<(
        &'s transfer::OwnedTransferGain<'a, 'a, 'a, 'v>,
        &'a transfer::TransferCandidate<'a, 'a, 'v>,
        transfer::Expected<'a>,
    )>,
    pub objective: Option<(
        &'s goal::OwnedObjectivePair<'a, 'a, 'a, 'v>,
        &'a goal::ObjectiveRoot<'a, 'v>,
        goal::NativePair<'a, 'a, 'v>,
    )>,
    pub break_cost: Option<(
        &'s breakcost::OwnedBreakCost<'a, 'v>,
        breakcost::ExpectedInputs<'a, 'v>,
    )>,
    pub fixed_framework_probe: bool,
    pub redundancy_probe: bool,
    pub optional_legacy: Option<[Option<bool>; 2]>,
    pub given_transfer_goal: Option<[bool; 4]>,
    pub given_rebind_goal: Option<[bool; 2]>,
    pub given_bridge_goal: Option<[bool; 2]>,
    pub given_reframe_goal: Option<[bool; 2]>,
    pub given_circuit_design: Option<([bool; 2], u8)>,
    pub given_solve_goal: Option<[bool; 2]>,
    pub given_coverage_goal: Option<&'s GivenCoverageGoal>,
    pub given_boolean_bridge: Option<GivenBooleanBridge>,
    pub given_mutable_context: Option<&'s super::GivenMutableContext>,
    pub given_construction_archive: Option<&'s super::GivenConstructionArchive>,
    pub additional: &'s [ComponentOwnerRef<'a, 'v>],
}

pub struct OriginalArtifactObserver<'s, 'a, 'v, 'g, 'bi, 'br, 'ci, 'cr> {
    pub owner: &'s goal::OwnedArtifactPair<'a, 'a, 'a, 'v>,
    pub root: &'a goal::ArtifactPairRoot<'a, 'v>,
    pub pair: goal::CodingPair<'a, 'v>,
    pub gate: &'s mut goal::ArtifactCurrent<'g, 'bi, 'br, 'ci, 'cr>,
}

impl OriginalProductObservers<'_, '_, '_> {
    fn collect(
        &self,
        pins: SelectionPins,
        formula: OriginalFormula,
        subject: CandidateSubject,
        artifact: Option<OriginalArtifactObserver<'_, '_, '_, '_, '_, '_, '_, '_>>,
        view: &ResourceReservationView<'_>,
    ) -> Result<Vec<ComponentReport>, OriginalProductError> {
        if self.additional.len() > 19 {
            return Err(OriginalProductError::InvalidObservers);
        }
        let mut rows = Vec::with_capacity(19);
        let mut push = |report: &ComponentReport| {
            if !required_metrics(formula).contains(&report.metric) {
                return Ok(());
            }
            if CandidateSubject::from_binding(report.binding) != subject {
                return Err(OriginalProductError::SubjectMismatch);
            }
            if rows
                .iter()
                .any(|row: &ComponentReport| row.metric == report.metric)
            {
                return Err(OriginalProductError::InvalidObservers);
            }
            rows.push(report.clone());
            Ok(())
        };
        use ComponentMetric as M;
        if let Some((owner, expected)) = self.context {
            owner
                .with_current(expected, view, |current| {
                    for m in [M::ContextDistance, M::Knownness] {
                        if let Some(report) = current.report(m) {
                            push(report)?;
                        }
                    }
                    Ok(())
                })
                .map_err(OriginalProductError::Context)??;
        }
        if let Some((owner, expected)) = self.semantic {
            owner
                .with_current(expected, view, |current| {
                    for m in [M::FrameworkDistance, M::SemanticConfigurationDistance] {
                        if let Some(report) = current.report(m) {
                            push(report)?;
                        }
                    }
                    Ok(())
                })
                .map_err(OriginalProductError::Semantic)??;
        }
        if let Some((owner, plan, program)) = self.compatibility {
            push(
                owner
                    .report_current(plan, program, view)
                    .map_err(OriginalProductError::Compatibility)?,
            )?;
        }
        if let Some((owner, root, program)) = self.bridge {
            push(
                owner
                    .report_current(root, program, view)
                    .map_err(OriginalProductError::Bridge)?,
            )?;
        }
        if let Some(owner) = self.redundancy {
            push(
                owner
                    .report_current(view)
                    .map_err(OriginalProductError::Redundancy)?,
            )?;
        }
        if let Some(owner) = self.rebind {
            owner
                .with_current(view, |current| push(current.report()))
                .map_err(OriginalProductError::Rebind)??;
        }
        if let Some(owner) = self.reframe {
            owner
                .with_current(view, |current| push(current.report()))
                .map_err(OriginalProductError::Reframe)??;
        }
        if let Some((owner, expected_candidate, expected)) = self.explain {
            push(
                owner
                    .report_current(expected_candidate, expected, view)
                    .map_err(OriginalProductError::Explain)?,
            )?;
        }
        if let Some((owner, expected_candidate, expected)) = self.transfer {
            push(
                owner
                    .report_current(expected_candidate, expected, view)
                    .map_err(OriginalProductError::Transfer)?,
            )?;
        }
        if let Some((owner, root, pair)) = self.objective {
            owner
                .with_current(root, pair, view, |current| push(current.solve()))
                .map_err(OriginalProductError::Goal)??;
        }
        if let Some((owner, expected)) = self.break_cost {
            if required_metrics(formula).contains(&M::BreakCost) {
                push(
                    owner
                        .report_current(expected, view)
                        .map_err(OriginalProductError::BreakCost)?,
                )?;
            }
        }
        if let Some(artifact) = artifact.filter(|_| formula == OriginalFormula::F2V1) {
            artifact
                .owner
                .with_current(
                    artifact.root,
                    artifact.pair,
                    artifact.gate,
                    view,
                    |current| {
                        push(current.coverage())?;
                        if self.objective.is_none() {
                            push(current.solve())?;
                        }
                        Ok(())
                    },
                )
                .map_err(OriginalProductError::Goal)??;
        }
        for &owner in self.additional {
            let report = owner
                .report_current(pins, view)
                .map_err(OriginalProductError::Component)?;
            if matches!(report.metric, M::DescriptionBits | M::CounterexampleRisk) {
                return Err(OriginalProductError::InvalidObservers);
            }
            push(report)?;
        }
        Ok(rows)
    }
}

#[derive(Debug)]
pub enum OriginalProductError {
    Cost(CostError),
    Product(ProductError),
    Assessment(MeasurementError),
    Formula(Box<FormulaError>),
    ProfileMismatch,
    SubjectMismatch,
    InvalidObservers,
    BreakCost(breakcost::Error),
    Bridge(bridge::BridgeError),
    Redundancy(redundancy::Error),
    Rebind(reorg::Error),
    Reframe(reframe::Error),
    Explain(explain::Error),
    Transfer(transfer::Error),
    Goal(goal::Error),
    Context(context::Error),
    Semantic(semantic::Error),
    Compatibility(compat::Error),
    Component(crate::original_score_pending::owned_components::Error),
}

#[derive(Debug)]
pub enum OriginalProductState {
    PreservationBlocked([Gate; 2]),
    MapBackBlocked,
    CompatibilityBlocked(compat::HardState),
    NeedsTranslationLoss,
    MissingMetrics(Vec<ComponentMetric>),
    UnmeasuredMetrics {
        missing: Vec<ComponentMetric>,
        unmeasured: Vec<(ComponentMetric, ComponentState)>,
    },
    Arithmetic(Box<OriginalArithmetic>),
}

/// Build the risk-side identity from the live formal product, not detached
/// caller labels. Canonical semantic bytes and the native identity envelope are
/// both included: equal formal meanings do not prove identical native targets.
pub fn original_product_candidate_binding(
    plan: &ProductPlan<'_>,
    product: &ReportedProduct<'_>,
    id: CandidateId,
    view: &ResourceReservationView<'_>,
) -> Result<risk::CandidateBinding, OriginalProductError> {
    product
        .check_current(plan, view)
        .map_err(OriginalProductError::Product)?;
    let target = crate::product_correspondence::digest(
        b"epistesys.original-product.canonical-target.v1\0",
        product.semantic_bytes(),
    );
    let envelope = crate::product_correspondence::digest(
        b"epistesys.original-product.native-target.v1\0",
        product.identity_envelope_bytes(),
    );
    let mut h = Sha256::new();
    h.update(b"epistesys.original-product.candidate.v1\0");
    let context = plan.data.context;
    for pin in [
        context.source().digest(),
        context.interpretation_digest(),
        plan.data.scope.comparison(),
        target,
        envelope,
    ] {
        h.update(pin.as_bytes());
    }
    let candidate_digest = Digest32::from_bytes(h.finalize().into());
    view.check()
        .map_err(CostError::from)
        .map_err(OriginalProductError::Cost)?;
    Ok(risk::CandidateBinding {
        id,
        candidate_digest,
        context,
        target,
        transform: envelope,
    })
}

fn check_identity(
    report: &ComponentReport,
    binding: risk::CandidateBinding,
) -> Result<(), OriginalProductError> {
    if report.binding.candidate != binding.candidate_digest
        || report.binding.target != binding.target
        || report.binding.transform != binding.transform
        || report.binding.source != binding.context.source().digest()
        || report.binding.context != binding.context.interpretation_digest()
    {
        return Err(OriginalProductError::SubjectMismatch);
    }
    Ok(())
}

fn tagged(domain: &[u8], pin: Digest32) -> Digest32 {
    let mut h = Sha256::new();
    h.update(domain);
    h.update(pin.as_bytes());
    Digest32::from_bytes(h.finalize().into())
}

/// Distinguishes full, executed product bundle cost from legacy DescriptionBits.
pub fn original_product_description_definition(encoding: Digest32) -> Digest32 {
    tagged(
        b"epistesys.original-product.description-bits.v1\0",
        encoding,
    )
}

/// Compression requires identical canonical semantic bytes under the checked
/// finite map-back contract, not just a shorter bundle or passing TL gates.
pub fn original_product_compression_definition(encoding: Digest32) -> Digest32 {
    tagged(
        b"epistesys.original-product.compression-gain.v1\0",
        encoding,
    )
}

/// For the finite canonical product, checked equality proves every structural
/// property of that representation survives. This definition only covers an
/// exact round trip; changed products still need a structural observer.
pub fn original_product_exact_preservation_definition(encoding: Digest32) -> Digest32 {
    tagged(
        b"epistesys.original-product.exact-structure-preservation.v1\0",
        encoding,
    )
}

/// Bounded readable archive. Each entry is a single canonical construction,
/// without an inference that formal similarity implies general familiarity.
pub struct GivenConstructionArchive(Vec<super::Term>);

impl GivenConstructionArchive {
    pub(crate) fn new(terms: Vec<super::Term>) -> Option<Self> {
        (!terms.is_empty() && terms.len() <= 16).then_some(Self(terms))
    }
}

pub fn original_product_given_knownness_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.given-archive.canonical-one-construction.v1")
            .into(),
    )
}

fn given_knownness(
    input: &NativeProductInput<'_, '_>,
    archive: &GivenConstructionArchive,
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<Option<ComponentReport>, OriginalProductError> {
    use crate::product_correspondence::codec::{encode, fields, list};
    let error = OriginalProductError::Product;
    let [case] = input.plan.data.cases.as_slice() else {
        return Ok(None);
    };
    let [atom] = case.native_atoms.as_slice() else {
        return Ok(None);
    };
    let pieces = fields(input.target.term(), "tlcx-finite-product-v1", 3).map_err(error)?;
    let [slot] = list(&pieces[0], "response-cases-v1").map_err(error)? else {
        return Err(error(ProductError::CorrespondenceMismatch));
    };
    let term = &fields(slot, "case-slot-v1", 3).map_err(error)?[2];
    let limits = input.plan.data.limits;
    let candidate = encode(term, limits).map_err(error)?;
    let mut archive_bytes = Vec::with_capacity(archive.0.len());
    for entry in &archive.0 {
        view.check()
            .map_err(CostError::from)
            .map_err(OriginalProductError::Cost)?;
        crate::product_correspondence::codec::boolean::validate(entry, &[&atom.meaning], limits)
            .map_err(error)?;
        archive_bytes.push(encode(entry, limits).map_err(error)?);
    }
    archive_bytes.sort_unstable();
    archive_bytes.dedup();
    // Weighted Jaccard similarity of singleton feature sets is 1 for an
    // identical canonical construction, 0 otherwise. No reference/goal
    // output is used as an implicit archive entry.
    let matched = archive_bytes.binary_search(&candidate).is_ok();
    let definition = original_product_given_knownness_definition();
    let mut h = Sha256::new();
    h.update(b"epistesys.original-product.given-archive.evidence.v1");
    for entry in &archive_bytes {
        h.update((entry.len() as u32).to_le_bytes());
        h.update(entry);
    }
    let corpus = Digest32::from_bytes(h.finalize().into());
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = tagged(b"epistesys.original-product.knownness.exact.v1", corpus);
    let interval = RationalInterval::exact_ratio(i64::from(matched), 1)
        .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?;
    Ok(Some(ComponentReport {
        metric: ComponentMetric::Knownness,
        definition,
        binding,
        probe_set: corpus,
        oracle: definition,
        dependency_group: template.dependency_group,
        evidence_payload: binding.result,
        basis: InputBasis::Given,
        validation: SemanticValidation::Unassessed,
        independence: IndependenceStatus::SharedDependency,
        state: ComponentState::Measured(interval),
    }))
}

/// A separately declared, nonmandatory finite query suite: all two truth
/// assignments of the one named atom, with no asserted background theory.
pub fn original_product_optional_boolean_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.optional-boolean-distance.one-atom.v1").into(),
    )
}
/// Closed one-port executable Boolean representation mapping.
#[derive(Clone, Copy)]
pub struct GivenBooleanBridge {
    pub invert_forward: bool,
    pub invert_inverse: bool,
}

pub fn original_product_given_bridge_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.given-boolean-bridge.one-port.v1").into(),
    )
}

fn observe_boolean_pair(
    input: &NativeProductInput<'_, '_>,
    mut check: impl FnMut(bool, &super::Term, &super::Term, &[u8]) -> Result<(), OriginalProductError>,
) -> Result<bool, OriginalProductError> {
    use crate::product_correspondence::codec::{fields, list};
    let error = OriginalProductError::Product;
    let [case] = input.plan.data.cases.as_slice() else {
        return Ok(false);
    };
    let [atom] = case.native_atoms.as_slice() else {
        return Ok(false);
    };
    let spec = fields(&case.spec, "stage-b-case-spec-v1", 5).map_err(error)?;
    if !list(&spec[2], "theory-v1").map_err(error)?.is_empty() {
        return Ok(false);
    }
    fn response(term: &super::Term) -> Result<&super::Term, ProductError> {
        let product = fields(term, "tlcx-finite-product-v1", 3)?;
        let [slot] = list(&product[0], "response-cases-v1")? else {
            return Err(ProductError::CorrespondenceMismatch);
        };
        Ok(&fields(slot, "case-slot-v1", 3)?[2])
    }
    let a = response(input.baseline.term()).map_err(error)?;
    let b = response(input.target.term()).map_err(error)?;
    for assignment in [false, true] {
        check(assignment, a, b, &atom.meaning)?;
    }
    Ok(true)
}

pub(super) fn eval_boolean(
    term: &super::Term,
    name: &[u8],
    assignment: bool,
) -> Result<bool, ProductError> {
    use super::Term;
    match term {
        Term::Bool(value) => Ok(*value),
        Term::Apply(op, args) => match (op.as_str(), args.as_slice()) {
            ("atom-v1", [Term::Symbol(found)]) if found.as_bytes() == name => Ok(assignment),
            ("not-v1", [child]) => Ok(!eval_boolean(child, name, assignment)?),
            ("and-v1" | "or-v1", children) => {
                let is_and = op == "and-v1";
                let mut output = is_and;
                for child in children {
                    let value = eval_boolean(child, name, assignment)?;
                    output = if is_and {
                        output && value
                    } else {
                        output || value
                    };
                }
                Ok(output)
            }
            _ => Err(ProductError::UnsupportedProjection),
        },
        _ => Err(ProductError::UnsupportedProjection),
    }
}

pub fn original_product_given_solve_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.solve.boolean-witness.v1").into(),
    )
}

fn given_solve_gain(
    input: &NativeProductInput<'_, '_>,
    permitted: [bool; 2],
    bridge: GivenBooleanBridge,
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<Option<ComponentReport>, OriginalProductError> {
    let definition = original_product_given_solve_definition();
    let mut evidence = Sha256::new();
    for pin in [
        definition,
        template.binding.baseline,
        template.binding.candidate,
        template.binding.scope,
    ] {
        evidence.update(pin.as_bytes());
    }
    let goal = permitted.map(u8::from);
    evidence.update(goal);
    evidence.update([bridge.invert_forward, bridge.invert_inverse].map(u8::from));
    let (mut baseline, mut candidate) = (None, None);
    // Both enumerators evaluate exactly two inputs in native order. Select the
    // first witness produced by each candidate; the oracle must not steer search.
    if !observe_boolean_pair(input, |native, a, b, name| {
        view.check()
            .map_err(CostError::from)
            .map_err(OriginalProductError::Cost)?;
        let before = eval_boolean(a, name, native).map_err(OriginalProductError::Product)?;
        let after = eval_boolean(b, name, native).map_err(OriginalProductError::Product)?;
        if before && baseline.is_none() {
            baseline = Some(native);
        }
        if after && candidate.is_none() {
            candidate = Some(native ^ bridge.invert_inverse);
        }
        evidence.update([native, before, after].map(u8::from));
        Ok(())
    })? {
        return Ok(None);
    }
    // Separate, fixed root-context feasibility oracle. A well-formed witness
    // outside the permitted set (or no witness at all) scores zero.
    let valid = |w: Option<bool>| w.is_some_and(|bit| permitted[usize::from(bit)]);
    evidence.update([baseline, candidate].map(|w| w.map_or(2, u8::from)));
    let gain = i64::from(valid(candidate)) - i64::from(valid(baseline));
    let result = Digest32::from_bytes(evidence.finalize().into());
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = result;
    Ok(Some(ComponentReport {
        metric: ComponentMetric::Solve,
        definition,
        binding,
        probe_set: tagged(&goal, definition),
        oracle: definition,
        dependency_group: template.dependency_group,
        evidence_payload: result,
        basis: InputBasis::Given,
        validation: SemanticValidation::Unassessed,
        independence: IndependenceStatus::SharedDependency,
        state: ComponentState::Measured(
            RationalInterval::exact_ratio(gain, 1)
                .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?,
        ),
    }))
}

pub fn original_product_circuit_design_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.design.boolean-circuit-acceptance.v1").into(),
    )
}

/// Count logical operations in the actual design. Unlike description bits this
/// counts the executable netlist basis only; literal inputs cost no gates.
fn circuit_gates(term: &super::Term, depth: u8) -> Result<u16, ProductError> {
    use super::Term;
    if depth > 8 {
        return Err(ProductError::UnsupportedProjection);
    }
    match term {
        Term::Bool(_) => Ok(0),
        Term::Apply(op, args) => match (op.as_str(), args.as_slice()) {
            ("atom-v1", [Term::Symbol(_)]) => Ok(0),
            ("not-v1", [child]) => Ok(1 + circuit_gates(child, depth + 1)?),
            ("and-v1" | "or-v1", children) if (2..=32).contains(&children.len()) => children
                .iter()
                .try_fold((children.len() - 1) as u16, |n, child| {
                    n.checked_add(circuit_gates(child, depth + 1)?)
                        .ok_or(ProductError::UnsupportedProjection)
                }),
            _ => Err(ProductError::UnsupportedProjection),
        },
        _ => Err(ProductError::UnsupportedProjection),
    }
}

fn given_circuit_design_gain(
    input: &NativeProductInput<'_, '_>,
    (outputs, max_gates): ([bool; 2], u8),
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<Option<ComponentReport>, OriginalProductError> {
    let definition = original_product_circuit_design_definition();
    let probe = [u8::from(outputs[0]), u8::from(outputs[1]), max_gates];
    let mut evidence = Sha256::new();
    for pin in [
        definition,
        template.binding.baseline,
        template.binding.candidate,
        template.binding.scope,
    ] {
        evidence.update(pin.as_bytes());
    }
    evidence.update(probe);
    let (mut passed_before, mut passed_after) = (true, true);
    let mut gates = None;
    if !observe_boolean_pair(input, |value, before, after, name| {
        view.check()
            .map_err(CostError::from)
            .map_err(OriginalProductError::Cost)?;
        if gates.is_none() {
            gates = Some([
                circuit_gates(before, 0).map_err(OriginalProductError::Product)?,
                circuit_gates(after, 0).map_err(OriginalProductError::Product)?,
            ]);
        }
        let a = eval_boolean(before, name, value).map_err(OriginalProductError::Product)?;
        let b = eval_boolean(after, name, value).map_err(OriginalProductError::Product)?;
        let requirement = outputs[usize::from(value)];
        passed_before &= a == requirement;
        passed_after &= b == requirement;
        evidence.update([value, a, b].map(u8::from));
        Ok(())
    })? {
        return Ok(None);
    }
    let [a, b] = gates.ok_or(OriginalProductError::InvalidObservers)?;
    evidence.update(a.to_le_bytes());
    evidence.update(b.to_le_bytes());
    let limit = u16::from(max_gates);
    let gain = i64::from(passed_after && b <= limit) - i64::from(passed_before && a <= limit);
    let result = Digest32::from_bytes(evidence.finalize().into());
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = result;
    Ok(Some(ComponentReport {
        metric: ComponentMetric::Design,
        definition,
        binding,
        probe_set: tagged(&probe, definition),
        oracle: definition,
        dependency_group: template.dependency_group,
        evidence_payload: result,
        basis: InputBasis::Given,
        validation: SemanticValidation::Unassessed,
        independence: IndependenceStatus::SharedDependency,
        state: ComponentState::Measured(
            RationalInterval::exact_ratio(gain, 1)
                .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?,
        ),
    }))
}

pub fn original_product_given_reframe_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.reframe.boolean-perspective.v1").into(),
    )
}

fn given_reframe_gain(
    input: &NativeProductInput<'_, '_>,
    goal: [bool; 2],
    bridge: GivenBooleanBridge,
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<Option<ComponentReport>, OriginalProductError> {
    let definition = original_product_given_reframe_definition();
    let mut evidence = Sha256::new();
    for pin in [
        definition,
        template.binding.baseline,
        template.binding.candidate,
        template.binding.scope,
    ] {
        evidence.update(pin.as_bytes());
    }
    let probe = goal.map(u8::from);
    evidence.update(probe);
    let mut rescued = 0i64;
    if !observe_boolean_pair(input, |root, baseline, candidate, name| {
        view.check()
            .map_err(CostError::from)
            .map_err(OriginalProductError::Cost)?;
        let shifted = root ^ bridge.invert_forward;
        let returned = shifted ^ bridge.invert_inverse;
        let expected = goal[usize::from(root)];
        let before = eval_boolean(baseline, name, root).map_err(OriginalProductError::Product)?;
        let same_view =
            eval_boolean(candidate, name, root).map_err(OriginalProductError::Product)?;
        let new_view =
            eval_boolean(candidate, name, shifted).map_err(OriginalProductError::Product)?;
        // Require the coordinate change itself to matter, not just a better
        // candidate. The sought output and query stay in root coordinates.
        rescued += i64::from(
            shifted != root
                && returned == root
                && before != expected
                && same_view != expected
                && new_view == expected,
        );
        evidence.update(
            [
                root, shifted, returned, expected, before, same_view, new_view,
            ]
            .map(u8::from),
        );
        Ok(())
    })? {
        return Ok(None);
    }
    let result = Digest32::from_bytes(evidence.finalize().into());
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = result;
    Ok(Some(ComponentReport {
        metric: ComponentMetric::Reframe,
        definition,
        binding,
        probe_set: tagged(&probe, definition),
        oracle: definition,
        dependency_group: template.dependency_group,
        evidence_payload: result,
        basis: InputBasis::Given,
        validation: SemanticValidation::Unassessed,
        independence: IndependenceStatus::SharedDependency,
        state: ComponentState::Measured(
            RationalInterval::exact_ratio(rescued, 2)
                .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?,
        ),
    }))
}

pub fn original_product_cross_domain_bridge_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.bridge.boolean-to-control-action.v1").into(),
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlAction {
    Release,
    Engage,
}

impl From<bool> for ControlAction {
    fn from(value: bool) -> Self {
        if value {
            Self::Engage
        } else {
            Self::Release
        }
    }
}

fn given_cross_domain_bridge_gain(
    input: &NativeProductInput<'_, '_>,
    goal: [bool; 2],
    bridge: GivenBooleanBridge,
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<Option<ComponentReport>, OriginalProductError> {
    let definition = original_product_cross_domain_bridge_definition();
    let mut evidence = Sha256::new();
    for pin in [
        definition,
        template.binding.baseline,
        template.binding.candidate,
        template.binding.scope,
    ] {
        evidence.update(pin.as_bytes());
    }
    let probe = goal.map(u8::from);
    evidence.update(probe);
    evidence.update([bridge.invert_forward, bridge.invert_inverse].map(u8::from));
    let mut gain = 0i64;
    if !observe_boolean_pair(input, |root, baseline, candidate, name| {
        view.check()
            .map_err(CostError::from)
            .map_err(OriginalProductError::Cost)?;
        let encoded = root ^ bridge.invert_forward;
        let decoded = encoded ^ bridge.invert_inverse;
        let base = eval_boolean(baseline, name, root).map_err(OriginalProductError::Product)?;
        let target =
            eval_boolean(candidate, name, encoded).map_err(OriginalProductError::Product)?;
        // The control consumer accepts exactly one of two typed commands.
        // Check its requested action, not the byte or presence of the edge.
        let expected = ControlAction::from(goal[usize::from(root)]);
        let before = ControlAction::from(base) == expected;
        let after = decoded == root && ControlAction::from(target) == expected;
        gain += i64::from(after) - i64::from(before);
        evidence.update([root, encoded, decoded, base, target, before, after].map(u8::from));
        Ok(())
    })? {
        return Ok(None);
    }
    let result = Digest32::from_bytes(evidence.finalize().into());
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = result;
    Ok(Some(ComponentReport {
        metric: ComponentMetric::Bridge,
        definition,
        binding,
        probe_set: tagged(&probe, definition),
        oracle: definition,
        dependency_group: template.dependency_group,
        evidence_payload: result,
        basis: InputBasis::Given,
        validation: SemanticValidation::Unassessed,
        independence: IndependenceStatus::SharedDependency,
        state: ComponentState::Measured(
            RationalInterval::exact_ratio(gain, 2)
                .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?,
        ),
    }))
}

pub fn original_product_given_rebind_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.rebind.direct-to-derived-role.v1").into(),
    )
}

fn given_rebind_fraction(
    input: &NativeProductInput<'_, '_>,
    goal: [bool; 2],
    bridge: GivenBooleanBridge,
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<Option<ComponentReport>, OriginalProductError> {
    let definition = original_product_given_rebind_definition();
    let mut evidence = Sha256::new();
    for pin in [
        definition,
        template.binding.baseline,
        template.binding.candidate,
        template.binding.scope,
    ] {
        evidence.update(pin.as_bytes());
    }
    let probe = goal.map(u8::from);
    evidence.update(probe);
    evidence.update([bridge.invert_forward, bridge.invert_inverse].map(u8::from));
    let mut genuine = true;
    let mut preserved = true;
    let mut useful = true;
    let mut native_result = [false; 2];
    if !observe_boolean_pair(input, |root, baseline, candidate, name| {
        view.check()
            .map_err(CostError::from)
            .map_err(OriginalProductError::Cost)?;
        // Binding sites, not caller labels: the direct source role reads
        // the slot itself; the candidate role must compute an inverted signal
        // by actually consuming the slot. A constant or alias is not a role.
        let encoded = root ^ bridge.invert_forward;
        let decoded = encoded ^ bridge.invert_inverse;
        let base = eval_boolean(baseline, name, root).map_err(OriginalProductError::Product)?;
        let derived =
            eval_boolean(candidate, name, encoded).map_err(OriginalProductError::Product)?;
        native_result[usize::from(encoded)] = derived;
        genuine &= bridge.invert_forward && base == root && derived != encoded;
        preserved &= decoded == root && derived == base;
        useful &= derived == goal[usize::from(root)];
        evidence.update([root, encoded, decoded, base, derived].map(u8::from));
        Ok(())
    })? {
        return Ok(None);
    }
    // One fixed source unit. The whole role, map-back and root use must pass;
    // do not credit an unused unit, a label change, or just one assignment.
    let success = genuine && preserved && useful && native_result[0] != native_result[1];
    let result = Digest32::from_bytes(evidence.finalize().into());
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = result;
    Ok(Some(ComponentReport {
        metric: ComponentMetric::Rebind,
        definition,
        binding,
        probe_set: tagged(&probe, definition),
        oracle: definition,
        dependency_group: template.dependency_group,
        evidence_payload: result,
        basis: InputBasis::Given,
        validation: SemanticValidation::Unassessed,
        independence: IndependenceStatus::SharedDependency,
        state: ComponentState::Measured(
            RationalInterval::exact_ratio(i64::from(success), 1)
                .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?,
        ),
    }))
}

pub fn original_product_given_transfer_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.transfer.two-input-parity-zero-shot.v1").into(),
    )
}

fn given_transfer_gain(
    input: &NativeProductInput<'_, '_>,
    goal: [bool; 4],
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<Option<ComponentReport>, OriginalProductError> {
    let definition = original_product_given_transfer_definition();
    let mut evidence = Sha256::new();
    for pin in [
        definition,
        template.binding.baseline,
        template.binding.candidate,
        template.binding.scope,
    ] {
        evidence.update(pin.as_bytes());
    }
    let probe = goal.map(u8::from);
    evidence.update(probe);
    let mut scores = [true; 2];
    if !observe_boolean_pair(input, |parity, baseline, candidate, name| {
        // Domain map comes from distinct target inputs, not from the oracle.
        // No demonstrations, candidate rewrites or post-score adaptation.
        for left in [false, true] {
            let right = left ^ parity;
            view.check()
                .map_err(CostError::from)
                .map_err(OriginalProductError::Cost)?;
            let index = usize::from(left) * 2 + usize::from(right);
            let b = eval_boolean(baseline, name, left ^ right)
                .map_err(OriginalProductError::Product)?;
            let c = eval_boolean(candidate, name, left ^ right)
                .map_err(OriginalProductError::Product)?;
            scores[0] &= b == goal[index];
            scores[1] &= c == goal[index];
            evidence.update([left, right, b, c].map(u8::from));
        }
        Ok(())
    })? {
        return Ok(None);
    }
    // The given validation family is a single complete 2-input query.
    // Partial matches do not count as a successful transfer.
    let gain = i64::from(scores[1]) - i64::from(scores[0]);
    let result = Digest32::from_bytes(evidence.finalize().into());
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = result;
    Ok(Some(ComponentReport {
        metric: ComponentMetric::Transfer,
        definition,
        binding,
        probe_set: tagged(&probe, definition),
        oracle: definition,
        dependency_group: template.dependency_group,
        evidence_payload: result,
        basis: InputBasis::Given,
        validation: SemanticValidation::Unassessed,
        independence: IndependenceStatus::SharedDependency,
        state: ComponentState::Measured(
            RationalInterval::exact_ratio(gain, 1)
                .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?,
        ),
    }))
}

fn given_bridge_compatibility(
    input: &NativeProductInput<'_, '_>,
    bridge: GivenBooleanBridge,
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<(compat::HardState, Option<ComponentReport>), OriginalProductError> {
    let definition = original_product_given_bridge_definition();
    let mut evidence = Sha256::new();
    evidence.update(definition.as_bytes());
    for pin in [
        template.binding.baseline,
        template.binding.candidate,
        template.binding.scope,
    ] {
        evidence.update(pin.as_bytes());
    }
    evidence.update([
        u8::from(bridge.invert_forward),
        u8::from(bridge.invert_inverse),
    ]);
    let mut hard_ok = true;
    let mut use_equal = 0;
    if !observe_boolean_pair(input, |assignment, a, b, name| {
        view.check()
            .map_err(CostError::from)
            .map_err(OriginalProductError::Cost)?;
        let target_port = assignment ^ bridge.invert_forward;
        let returned_port = target_port ^ bridge.invert_inverse;
        hard_ok &= returned_port == assignment;
        let expected = eval_boolean(a, name, assignment).map_err(OriginalProductError::Product)?;
        let actual = eval_boolean(b, name, target_port).map_err(OriginalProductError::Product)?;
        use_equal += i64::from(expected == actual);
        evidence.update([assignment, target_port, returned_port, expected, actual].map(u8::from));
        Ok(())
    })? {
        return Ok((compat::HardState::NeedsEvidence, None));
    }
    if !hard_ok {
        return Ok((compat::HardState::Fail, None));
    }
    let result = Digest32::from_bytes(evidence.finalize().into());
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = result;
    let interval = RationalInterval::exact_ratio(use_equal, 2)
        .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?;
    Ok((
        compat::HardState::Pass,
        Some(ComponentReport {
            metric: ComponentMetric::Compatibility,
            definition,
            binding,
            probe_set: definition,
            oracle: definition,
            dependency_group: template.dependency_group,
            evidence_payload: result,
            basis: InputBasis::Given,
            validation: SemanticValidation::Unassessed,
            independence: IndependenceStatus::SharedDependency,
            state: ComponentState::Measured(interval),
        }),
    ))
}

/// The shared closed one-atom, no-axiom Boolean framework. Both products
/// use the same interpreter (including its full operator semantics), sort,
/// case contract and fixed inference profile. This is not context distance
/// or a claim about equivalence of different frameworks.
pub fn original_product_fixed_framework_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.framework.fixed-one-atom-closed-boolean.v1")
            .into(),
    )
}

fn fixed_framework_distance(
    input: &NativeProductInput<'_, '_>,
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<Option<ComponentReport>, OriginalProductError> {
    use crate::product_correspondence::codec::encode;
    use lc631_analysis::creativity_measurement::{set_distance, Feature};
    let _scratch = claim(view, 64 * 1024).map_err(OriginalProductError::Cost)?;
    // Closure establishes membership for the actual pair, not just a label.
    if !observe_boolean_pair(input, |assignment, base, target, name| {
        view.check()
            .map_err(CostError::from)
            .map_err(OriginalProductError::Cost)?;
        eval_boolean(base, name, assignment).map_err(OriginalProductError::Product)?;
        eval_boolean(target, name, assignment).map_err(OriginalProductError::Product)?;
        Ok(())
    })? {
        return Ok(None);
    }

    let definition = original_product_fixed_framework_definition();
    let mut evidence = Sha256::new();
    evidence.update(definition.as_bytes());
    for pin in [
        template.binding.baseline,
        template.binding.candidate,
        template.binding.scope,
    ] {
        evidence.update(pin.as_bytes());
    }
    let case = &input.plan.data.cases[0];
    let wire = encode(&case.spec, input.plan.data.limits).map_err(OriginalProductError::Product)?;
    evidence.update(&wire);
    let one = Rational::from_integer(1.into());
    // The case payload and fixed interpreter profile are one canonical
    // bounded signature, common because the same live product plan owns both.
    let signature = tagged(
        definition.as_bytes(),
        Digest32::from_bytes(Sha256::digest(&wire).into()),
    );
    let keys = [signature.as_bytes().as_slice()];
    let universe = [Feature {
        canonical_payload: keys[0],
        weight: &one,
    }];
    let interval =
        set_distance(&universe, &keys, &keys).map_err(OriginalProductError::Assessment)?;
    let result = Digest32::from_bytes(evidence.finalize().into());
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = result;
    Ok(Some(ComponentReport {
        metric: ComponentMetric::FrameworkDistance,
        definition,
        binding,
        probe_set: definition,
        oracle: definition,
        dependency_group: template.dependency_group,
        evidence_payload: result,
        basis: InputBasis::Given,
        validation: SemanticValidation::Unassessed,
        independence: IndependenceStatus::SharedDependency,
        state: ComponentState::Measured(interval),
    }))
}

/// A separate, preregistered exact Boolean solution goal; no result is supplied.
pub struct GivenCoverageGoal(super::Term);

impl GivenCoverageGoal {
    pub(crate) fn new(term: super::Term) -> Self {
        Self(term)
    }
}

pub fn original_product_given_coverage_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.coverage.fixed-boolean-solution.v1").into(),
    )
}

fn given_coverage_gain(
    input: &NativeProductInput<'_, '_>,
    goal: &GivenCoverageGoal,
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<Option<ComponentReport>, OriginalProductError> {
    use crate::product_correspondence::codec::encode;
    use lc631_analysis::creativity_measurement::{paired_gain, ProbePair};
    let _scratch = claim(view, 64 * 1024).map_err(OriginalProductError::Cost)?;
    let definition = original_product_given_coverage_definition();
    let goal_wire =
        encode(&goal.0, input.plan.data.limits).map_err(OriginalProductError::Product)?;
    let mut evidence = Sha256::new();
    evidence.update(definition.as_bytes());
    for pin in [
        template.binding.baseline,
        template.binding.candidate,
        template.binding.scope,
    ] {
        evidence.update(pin.as_bytes());
    }
    evidence.update(&goal_wire);
    let (mut base, mut target) = (true, true);
    if !observe_boolean_pair(input, |assignment, a, b, name| {
        view.check()
            .map_err(CostError::from)
            .map_err(OriginalProductError::Cost)?;
        let expected =
            eval_boolean(&goal.0, name, assignment).map_err(OriginalProductError::Product)?;
        let before = eval_boolean(a, name, assignment).map_err(OriginalProductError::Product)?;
        let after = eval_boolean(b, name, assignment).map_err(OriginalProductError::Product)?;
        base &= before == expected;
        target &= after == expected;
        evidence.update([assignment, expected, before, after].map(u8::from));
        Ok(())
    })? {
        return Ok(None);
    }
    // Each complete function is one solution query. Matching only some input
    // valuations is NOT treated as partially solving that query.
    let point = |passes| {
        RationalInterval::exact_ratio(i64::from(passes), 1)
            .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))
    };
    let base = point(base)?;
    let target = point(target)?;
    let one = Rational::from_integer(1.into());
    let result = Digest32::from_bytes(evidence.finalize().into());
    let baseline_node = tagged(b"epistesys.coverage.baseline.v1", result);
    let candidate_node = tagged(b"epistesys.coverage.candidate.v1", result);
    let interval = paired_gain(&[ProbePair {
        canonical_payload: &goal_wire,
        weight: &one,
        baseline: &base,
        candidate: &target,
        baseline_node,
        candidate_node,
    }])
    .map_err(OriginalProductError::Assessment)?;
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = result;
    Ok(Some(ComponentReport {
        metric: ComponentMetric::Coverage,
        definition,
        binding,
        probe_set: Digest32::from_bytes(Sha256::digest(&goal_wire).into()),
        oracle: definition,
        dependency_group: template.dependency_group,
        evidence_payload: result,
        basis: InputBasis::Given,
        validation: SemanticValidation::Unassessed,
        independence: IndependenceStatus::SharedDependency,
        state: ComponentState::Measured(interval),
    }))
}

pub fn original_product_given_redundancy_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.redundancy.closed-boolean-conclusion.v1")
            .into(),
    )
}

fn given_redundancy(
    input: &NativeProductInput<'_, '_>,
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<Option<ComponentReport>, OriginalProductError> {
    use super::Term;
    let _scratch = claim(view, 64 * 1024).map_err(OriginalProductError::Cost)?;
    let definition = original_product_given_redundancy_definition();
    let mut evidence = Sha256::new();
    evidence.update(definition.as_bytes());
    for pin in [
        template.binding.baseline,
        template.binding.candidate,
        template.binding.scope,
    ] {
        evidence.update(pin.as_bytes());
    }
    let mut tables = Vec::new();
    if !observe_boolean_pair(input, |assignment, _, target, name| {
        view.check()
            .map_err(CostError::from)
            .map_err(OriginalProductError::Cost)?;
        let units = match target {
            Term::Apply(op, children) if op == "and-v1" => children.as_slice(),
            single => std::slice::from_ref(single),
        };
        if units.is_empty() || units.len() > 32 {
            return Err(OriginalProductError::InvalidObservers);
        }
        if !assignment {
            tables.resize(units.len(), 0u8);
        }
        for (table, unit) in tables.iter_mut().zip(units) {
            let value =
                eval_boolean(unit, name, assignment).map_err(OriginalProductError::Product)?;
            *table |= u8::from(value) << u8::from(assignment);
        }
        Ok(())
    })? {
        return Ok(None);
    }
    let mut classes = [false; 4];
    for &table in &tables {
        classes[usize::from(table)] = true;
    }
    evidence.update(&tables);
    let count = tables.len();
    let distinct = classes.into_iter().filter(|seen| *seen).count();
    let interval = RationalInterval::exact_ratio((count - distinct) as i64, count as i64)
        .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?;
    let result = Digest32::from_bytes(evidence.finalize().into());
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = result;
    Ok(Some(ComponentReport {
        metric: ComponentMetric::Redundancy,
        definition,
        binding,
        probe_set: definition,
        oracle: definition,
        dependency_group: template.dependency_group,
        evidence_payload: result,
        basis: InputBasis::Given,
        validation: SemanticValidation::Unassessed,
        independence: IndependenceStatus::SharedDependency,
        state: ComponentState::Measured(interval),
    }))
}

pub fn original_product_given_legacy_definition() -> Digest32 {
    Digest32::from_bytes(
        Sha256::digest(b"epistesys.original-product.break-cost.optional-legacy-boolean.v1").into(),
    )
}

struct LegacyObservation {
    report: ComponentReport,
    baserate: RationalInterval,
}

fn given_legacy_failures(
    input: &NativeProductInput<'_, '_>,
    probes: [Option<bool>; 2],
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<Option<LegacyObservation>, OriginalProductError> {
    let definition = original_product_given_legacy_definition();
    let suite = probes.map(|v| v.map_or(2, u8::from));
    let mut evidence = Sha256::new();
    evidence.update(definition.as_bytes());
    evidence.update(suite);
    for pin in [
        template.binding.baseline,
        template.binding.candidate,
        template.binding.scope,
    ] {
        evidence.update(pin.as_bytes());
    }
    let (mut base_fail, mut target_fail, mut count) = (0, 0, 0);
    if !observe_boolean_pair(input, |assignment, a, b, name| {
        view.check()
            .map_err(CostError::from)
            .map_err(OriginalProductError::Cost)?;
        if let Some(required) = probes[usize::from(assignment)] {
            let before =
                eval_boolean(a, name, assignment).map_err(OriginalProductError::Product)?;
            let after = eval_boolean(b, name, assignment).map_err(OriginalProductError::Product)?;
            base_fail += i64::from(before != required);
            target_fail += i64::from(after != required);
            count += 1;
            evidence.update([assignment, required, before, after].map(u8::from));
        }
        Ok(())
    })? || count == 0
    {
        return Ok(None);
    }
    let ratio = |n| {
        RationalInterval::exact_ratio(n, count)
            .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))
    };
    let result = Digest32::from_bytes(evidence.finalize().into());
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = result;
    Ok(Some(LegacyObservation {
        baserate: ratio(base_fail)?,
        report: ComponentReport {
            metric: ComponentMetric::BreakCost,
            definition,
            binding,
            probe_set: tagged(&suite, definition),
            oracle: definition,
            dependency_group: template.dependency_group,
            evidence_payload: result,
            basis: InputBasis::Given,
            validation: SemanticValidation::Unassessed,
            independence: IndependenceStatus::SharedDependency,
            state: ComponentState::Measured(ratio(target_fail)?),
        },
    }))
}

fn optional_boolean_distance(
    input: &NativeProductInput<'_, '_>,
    template: &ComponentReport,
    view: &ResourceReservationView<'_>,
) -> Result<Option<ComponentReport>, OriginalProductError> {
    let definition = original_product_optional_boolean_definition();
    let mut evidence = Sha256::new();
    evidence.update(b"epistesys.original-product.optional-boolean-observation.v1");
    for pin in [
        definition,
        template.binding.baseline,
        template.binding.candidate,
        template.binding.scope,
    ] {
        evidence.update(pin.as_bytes());
    }
    let mut differences = 0;
    if !observe_boolean_pair(input, |assignment, a, b, name| {
        view.check()
            .map_err(CostError::from)
            .map_err(OriginalProductError::Cost)?;
        let base = eval_boolean(a, name, assignment).map_err(OriginalProductError::Product)?;
        let target = eval_boolean(b, name, assignment).map_err(OriginalProductError::Product)?;
        evidence.update([assignment, base, target].map(u8::from));
        differences += i64::from(base != target);
        Ok(())
    })? {
        return Ok(None);
    }
    let result = Digest32::from_bytes(evidence.finalize().into());
    let mut binding = template.binding;
    binding.producer = definition;
    binding.result = result;
    let interval = RationalInterval::exact_ratio(differences, 2)
        .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?;
    Ok(Some(ComponentReport {
        metric: ComponentMetric::SemanticConfigurationDistance,
        definition,
        binding,
        probe_set: definition,
        oracle: definition,
        dependency_group: template.dependency_group,
        evidence_payload: result,
        basis: InputBasis::Given,
        validation: SemanticValidation::Unassessed,
        independence: IndependenceStatus::SharedDependency,
        state: ComponentState::Measured(interval),
    }))
}

/// Consumes the actual product cost (including map-back), actual reduction, and
/// same-subject native observations. Does not authorize ranking or deployment.
pub fn evaluate_original_product_current(
    baseline: &OwnedSemanticProductBaseline<'_, '_>,
    candidate: &OwnedSemanticProductCost<'_, '_>,
    expected: &NativeProductInput<'_, '_>,
    profile: &FormulaProfile,
    formula: OriginalFormula,
    observers: &OriginalProductObservers<'_, '_, '_>,
    view: &ResourceReservationView<'_>,
) -> Result<OriginalProductState, OriginalProductError> {
    evaluate_original_product_with_artifact_current(
        baseline, candidate, expected, profile, formula, observers, None, view,
    )
}

// Keep the existing public explicit-artifact entry point; consolidate the
// common parameters internally without changing how callers supply evidence.
#[expect(
    clippy::too_many_arguments,
    reason = "preserve the explicit-artifact public entry point"
)]
pub fn evaluate_original_product_with_artifact_current(
    baseline: &OwnedSemanticProductBaseline<'_, '_>,
    candidate: &OwnedSemanticProductCost<'_, '_>,
    expected: &NativeProductInput<'_, '_>,
    profile: &FormulaProfile,
    formula: OriginalFormula,
    observers: &OriginalProductObservers<'_, '_, '_>,
    artifact: Option<OriginalArtifactObserver<'_, '_, '_, '_, '_, '_, '_, '_>>,
    view: &ResourceReservationView<'_>,
) -> Result<OriginalProductState, OriginalProductError> {
    candidate
        .with_current(baseline, expected, view, |current| {
            evaluate_live(
                LiveEvaluation {
                    baseline,
                    expected,
                    profile,
                    observers,
                    view,
                },
                formula,
                artifact,
                &current,
                &mut FiniteObservationBuffer::default(),
            )
        })
        .map_err(OriginalProductError::Cost)?
}

#[derive(Default)]
struct FiniteObservationBuffer {
    shared_boolean: Option<Option<ComponentReport>>,
    coverage_gain: Option<RationalInterval>,
    legacy_failure: Option<[RationalInterval; 2]>,
    solve_gain: Option<RationalInterval>,
    design_gain: Option<RationalInterval>,
    reframe_gain: Option<RationalInterval>,
    bridge_gain: Option<RationalInterval>,
    rebind_fraction: Option<RationalInterval>,
    transfer_gain: Option<RationalInterval>,
}

#[derive(Clone, Copy)]
struct LiveEvaluation<'a, 'b, 'c, 'd, 'e, 'f, 'g> {
    baseline: &'a OwnedSemanticProductBaseline<'b, 'c>,
    expected: &'a NativeProductInput<'b, 'c>,
    profile: &'a FormulaProfile,
    observers: &'a OriginalProductObservers<'d, 'e, 'f>,
    view: &'a ResourceReservationView<'g>,
}

fn evaluate_live(
    context: LiveEvaluation<'_, '_, '_, '_, '_, '_, '_>,
    formula: OriginalFormula,
    artifact: Option<OriginalArtifactObserver<'_, '_, '_, '_, '_, '_, '_, '_>>,
    current: &super::CurrentCostObservation<'_>,
    observed_metrics: &mut FiniteObservationBuffer,
) -> Result<OriginalProductState, OriginalProductError> {
    let LiveEvaluation {
        baseline,
        expected,
        profile,
        observers,
        view,
    } = context;
    let scratch = claim(view, 128 * 1024).map_err(OriginalProductError::Cost)?;
    let cost = current.cost();
    let base = baseline.historical_report();
    let risk = current.target_risk_report();
    let base_risk = current.baseline_risk_report();
    // The numerical CandidateId is not part of the score identity.
    // Verify the actual closed native owner before using its metric lineage.
    check_identity(
        base_risk,
        original_product_candidate_binding(expected.plan, expected.baseline, CandidateId(0), view)?,
    )?;
    check_identity(
        risk,
        original_product_candidate_binding(expected.plan, expected.target, CandidateId(0), view)?,
    )?;
    let identity = CandidateSubject::from_binding(risk.binding);
    let binding = profile.binding();
    if binding.comparison_scope != identity.scope
        || binding.baseline_revision != identity.baseline
        || binding.baseline_candidate != base_risk.binding.candidate
        || binding.tl_reduction_policy != expected.owners.tl_root.digest()
        || binding.encoding_revision != cost.profile_digest()
        || cost.baseline_bits() != Some(base.bits())
        || !profile.matches_baseline_bits(base.bits())
    {
        return Err(OriginalProductError::ProfileMismatch);
    }
    profile
        .ranking_allowed(formula)
        .map_err(|error| OriginalProductError::Formula(Box::new(error)))?;
    if let Some((owner, plan, program)) = observers.compatibility {
        let report = owner
            .report_current(plan, program, view)
            .map_err(OriginalProductError::Compatibility)?;
        if CandidateSubject::from_binding(report.binding) != identity {
            return Err(OriginalProductError::SubjectMismatch);
        }
        let hard = owner
            .hard_current(plan, program, view)
            .map_err(OriginalProductError::Compatibility)?;
        if hard != compat::HardState::Pass {
            return Ok(OriginalProductState::CompatibilityBlocked(hard));
        }
    }
    let gates = current.translation_report().hard_gates();
    if gates != [Gate::Pass; 2] {
        return Ok(OriginalProductState::PreservationBlocked(gates));
    }
    for row in [base, cost] {
        if row.inverse_state() != ExecutionState::Completed
            || row.reconstruction_state() != ReconstructionState::Matched
            || row.reconstruction_bytes() != Some(row.semantic_bytes())
        {
            return Ok(OriginalProductState::MapBackBlocked);
        }
    }
    let Some(loss) = current
        .translation_report()
        .total()
        .filter(|loss| loss.is_exact())
    else {
        return Ok(OriginalProductState::NeedsTranslationLoss);
    };
    let description_bits = Rational::from_integer(cost.bits().into());
    let description_state = ComponentState::Measured(
        RationalInterval::new(description_bits.clone(), description_bits)
            .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?,
    );
    let mut description_binding = risk.binding;
    description_binding.producer = tagged(
        b"epistesys.original-product.cost-owner.v1\0",
        cost.profile_digest(),
    );
    description_binding.transform = cost.binding();
    description_binding.result = cost.binding();
    let description = ComponentReport {
        metric: ComponentMetric::DescriptionBits,
        definition: original_product_description_definition(cost.profile_digest()),
        binding: description_binding,
        probe_set: risk.probe_set,
        oracle: cost.profile_digest(),
        dependency_group: base.binding(),
        evidence_payload: cost.binding(),
        basis: InputBasis::Given,
        validation: SemanticValidation::Unassessed,
        independence: IndependenceStatus::SharedDependency,
        state: description_state,
    };
    let mut tl_binding = risk.binding;
    tl_binding.producer = tagged(
        b"epistesys.original-product.live-tl-owner.v1\0",
        expected.owners.tl_root.digest(),
    );
    tl_binding.transform = cost.binding();
    tl_binding.result = tagged(
        b"epistesys.original-product.live-tl-result.v1\0",
        cost.binding(),
    );
    let tl_state = ComponentState::Measured(loss.clone());
    let loss = TranslationLossInput {
        binding: tl_binding,
        reduction_policy: expected.owners.tl_root.digest(),
        state: &tl_state,
    };
    let observed =
        observers.collect(baseline.selection_pins(), formula, identity, artifact, view)?;
    let compression = if formula == OriginalFormula::F2V1
        && base.semantic_bytes() == cost.semantic_bytes()
    {
        let k0 = i64::try_from(base.bits()).map_err(|_| OriginalProductError::InvalidObservers)?;
        let kz = i64::try_from(cost.bits()).map_err(|_| OriginalProductError::InvalidObservers)?;
        let gain = RationalInterval::exact_ratio(k0 - kz, k0.max(kz))
            .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?;
        Some(ComponentReport {
            metric: ComponentMetric::Compression,
            definition: original_product_compression_definition(cost.profile_digest()),
            state: ComponentState::Measured(gain),
            ..description.clone()
        })
    } else {
        None
    };
    let preserve_definition = original_product_exact_preservation_definition(cost.profile_digest());
    let exact_preserve = if formula == OriginalFormula::F2V1
        && profile.matches_definition(ComponentMetric::Preserve, preserve_definition)
        && base.semantic_bytes() == cost.semantic_bytes()
        && !observed
            .iter()
            .any(|row| row.metric == ComponentMetric::Preserve)
    {
        Some(ComponentReport {
            metric: ComponentMetric::Preserve,
            definition: preserve_definition,
            state: ComponentState::Measured(
                RationalInterval::exact_ratio(1, 1)
                    .map_err(|e| OriginalProductError::Formula(Box::new(e.into())))?,
            ),
            ..description.clone()
        })
    } else {
        None
    };
    let boolean_distance = if profile.matches_definition(
        ComponentMetric::SemanticConfigurationDistance,
        original_product_optional_boolean_definition(),
    ) && !observed
        .iter()
        .any(|row| row.metric == ComponentMetric::SemanticConfigurationDistance)
    {
        if observed_metrics.shared_boolean.is_none() {
            observed_metrics.shared_boolean =
                Some(optional_boolean_distance(expected, &description, view)?);
        }
        observed_metrics
            .shared_boolean
            .as_ref()
            .and_then(Option::as_ref)
    } else {
        None
    };
    let known = match observers.given_construction_archive {
        Some(archive)
            if formula == OriginalFormula::F1V1
                && profile.matches_definition(
                    ComponentMetric::Knownness,
                    original_product_given_knownness_definition(),
                )
                && !observed
                    .iter()
                    .any(|row| row.metric == ComponentMetric::Knownness) =>
        {
            given_knownness(expected, archive, &description, view)?
        }
        _ => None,
    };
    let context_distance = match observers.given_mutable_context {
        Some(context)
            if formula == OriginalFormula::F1V1
                && profile.matches_definition(
                    ComponentMetric::ContextDistance,
                    super::given_context_definition(),
                )
                && !observed
                    .iter()
                    .any(|r| r.metric == ComponentMetric::ContextDistance) =>
        {
            Some(context.measure(&description, view)?)
        }
        _ => None,
    };
    let bridge_report = match observers.given_boolean_bridge {
        Some(bridge) => {
            if observers.compatibility.is_some()
                || !profile.matches_definition(
                    ComponentMetric::Compatibility,
                    original_product_given_bridge_definition(),
                )
            {
                return Err(OriginalProductError::InvalidObservers);
            }
            let (hard, report) = given_bridge_compatibility(expected, bridge, &description, view)?;
            if hard != compat::HardState::Pass {
                return Ok(OriginalProductState::CompatibilityBlocked(hard));
            }
            report
        }
        None => None,
    };
    let framework = if formula == OriginalFormula::F2V1
        && observers.fixed_framework_probe
        && bridge_report.is_some()
        && profile.matches_definition(
            ComponentMetric::FrameworkDistance,
            original_product_fixed_framework_definition(),
        )
        && !observed
            .iter()
            .any(|row| row.metric == ComponentMetric::FrameworkDistance)
    {
        fixed_framework_distance(expected, &description, view)?
    } else {
        None
    };
    let coverage = match observers.given_coverage_goal {
        Some(goal)
            if formula == OriginalFormula::F2V1
                && profile.matches_definition(
                    ComponentMetric::Coverage,
                    original_product_given_coverage_definition(),
                )
                && !observed
                    .iter()
                    .any(|row| row.metric == ComponentMetric::Coverage) =>
        {
            given_coverage_gain(expected, goal, &description, view)?
        }
        _ => None,
    };
    let redundancy = if formula == OriginalFormula::F2V1
        && observers.redundancy_probe
        && profile.matches_definition(
            ComponentMetric::Redundancy,
            original_product_given_redundancy_definition(),
        )
        && !observed
            .iter()
            .any(|row| row.metric == ComponentMetric::Redundancy)
    {
        given_redundancy(expected, &description, view)?
    } else {
        None
    };
    let legacy = match observers.optional_legacy {
        Some(probes)
            if formula == OriginalFormula::F2V1
                && profile.matches_definition(
                    ComponentMetric::BreakCost,
                    original_product_given_legacy_definition(),
                )
                && !observed
                    .iter()
                    .any(|row| row.metric == ComponentMetric::BreakCost) =>
        {
            given_legacy_failures(expected, probes, &description, view)?
        }
        _ => None,
    };
    if let Some(LegacyObservation {
        baserate,
        report:
            ComponentReport {
                state: ComponentState::Measured(value),
                ..
            },
    }) = legacy.as_ref()
    {
        observed_metrics.legacy_failure = Some([baserate.clone(), value.clone()]);
    }
    let solve = match (observers.given_solve_goal, observers.given_boolean_bridge) {
        (Some(goal), Some(bridge))
            if formula == OriginalFormula::F2V1
                && bridge_report.is_some()
                && profile.matches_definition(
                    ComponentMetric::Solve,
                    original_product_given_solve_definition(),
                )
                && !observed
                    .iter()
                    .any(|row| row.metric == ComponentMetric::Solve) =>
        {
            given_solve_gain(expected, goal, bridge, &description, view)?
        }
        _ => None,
    };
    if let Some(ComponentReport {
        state: ComponentState::Measured(value),
        ..
    }) = solve.as_ref()
    {
        observed_metrics.solve_gain = Some(value.clone());
    }
    let design = match observers.given_circuit_design {
        Some(spec)
            if formula == OriginalFormula::F2V1
                && profile.matches_definition(
                    ComponentMetric::Design,
                    original_product_circuit_design_definition(),
                )
                && !observed
                    .iter()
                    .any(|row| row.metric == ComponentMetric::Design) =>
        {
            given_circuit_design_gain(expected, spec, &description, view)?
        }
        _ => None,
    };
    if let Some(ComponentReport {
        state: ComponentState::Measured(value),
        ..
    }) = design.as_ref()
    {
        observed_metrics.design_gain = Some(value.clone());
    }
    let reframe = match (observers.given_reframe_goal, observers.given_boolean_bridge) {
        (Some(goal), Some(bridge))
            if formula == OriginalFormula::F2V1
                && bridge_report.is_some()
                && profile.matches_definition(
                    ComponentMetric::Reframe,
                    original_product_given_reframe_definition(),
                )
                && !observed
                    .iter()
                    .any(|row| row.metric == ComponentMetric::Reframe) =>
        {
            given_reframe_gain(expected, goal, bridge, &description, view)?
        }
        _ => None,
    };
    if let Some(ComponentReport {
        state: ComponentState::Measured(value),
        ..
    }) = reframe.as_ref()
    {
        observed_metrics.reframe_gain = Some(value.clone());
    }
    let bridge_gain = match (observers.given_bridge_goal, observers.given_boolean_bridge) {
        (Some(goal), Some(bridge))
            if formula == OriginalFormula::F2V1
                && bridge_report.is_some()
                && profile.matches_definition(
                    ComponentMetric::Bridge,
                    original_product_cross_domain_bridge_definition(),
                )
                && !observed
                    .iter()
                    .any(|row| row.metric == ComponentMetric::Bridge) =>
        {
            given_cross_domain_bridge_gain(expected, goal, bridge, &description, view)?
        }
        _ => None,
    };
    if let Some(ComponentReport {
        state: ComponentState::Measured(value),
        ..
    }) = bridge_gain.as_ref()
    {
        observed_metrics.bridge_gain = Some(value.clone());
    }
    let rebind = match (observers.given_rebind_goal, observers.given_boolean_bridge) {
        (Some(goal), Some(bridge))
            if formula == OriginalFormula::F2V1
                && bridge_report.is_some()
                && profile.matches_definition(
                    ComponentMetric::Rebind,
                    original_product_given_rebind_definition(),
                )
                && !observed
                    .iter()
                    .any(|row| row.metric == ComponentMetric::Rebind) =>
        {
            given_rebind_fraction(expected, goal, bridge, &description, view)?
        }
        _ => None,
    };
    if let Some(ComponentReport {
        state: ComponentState::Measured(value),
        ..
    }) = rebind.as_ref()
    {
        observed_metrics.rebind_fraction = Some(value.clone());
    }
    let transfer = match observers.given_transfer_goal {
        Some(goal)
            if formula == OriginalFormula::F2V1
                && profile.matches_definition(
                    ComponentMetric::Transfer,
                    original_product_given_transfer_definition(),
                )
                && !observed
                    .iter()
                    .any(|row| row.metric == ComponentMetric::Transfer) =>
        {
            given_transfer_gain(expected, goal, &description, view)?
        }
        _ => None,
    };
    if let Some(ComponentReport {
        state: ComponentState::Measured(value),
        ..
    }) = transfer.as_ref()
    {
        observed_metrics.transfer_gain = Some(value.clone());
    }
    let mut reports = Vec::with_capacity(18 + observed.len());
    reports.extend(transfer.iter());
    reports.extend(rebind.iter());
    reports.extend(bridge_gain.iter());
    reports.extend(reframe.iter());
    reports.extend(design.iter());
    reports.extend(solve.iter());
    reports.extend(legacy.iter().map(|row| &row.report));
    reports.extend(redundancy.iter());
    if let Some(ComponentReport {
        state: ComponentState::Measured(value),
        ..
    }) = coverage.as_ref()
    {
        observed_metrics.coverage_gain = Some(value.clone());
    }
    reports.extend(coverage.iter());
    reports.extend(framework.iter());
    reports.extend(bridge_report.iter());
    reports.extend(context_distance.iter());
    reports.extend(known.iter());
    reports.extend(boolean_distance);
    reports.extend(exact_preserve.iter());
    reports.extend([&description, risk]);
    reports.extend(compression.iter());
    reports.extend(observed.iter());
    let result = evaluate(profile, formula, identity, loss, &reports);
    scratch
        .check()
        .map_err(CostError::from)
        .map_err(OriginalProductError::Cost)?;
    result
}

/// Freeze the scoring preferences against the executed baseline before opening
/// candidate scoring. No target costs or target metrics enter this derivation.
pub fn capture_original_product_profile_current(
    baseline: &OwnedSemanticProductBaseline<'_, '_>,
    coefficients: CoefficientSet,
    sigma_bits: Rational,
    match_scale_bits: Rational,
    definitions: &[(ComponentMetric, Digest32)],
    precision: u32,
    view: &ResourceReservationView<'_>,
) -> Result<FormulaProfile, OriginalProductError> {
    let (root, risk, cost) = baseline
        .original_profile_inputs(view)
        .map_err(OriginalProductError::Cost)?;
    let binding = FormulaBinding {
        comparison_scope: risk.binding.scope,
        baseline_revision: risk.binding.baseline,
        baseline_candidate: risk.binding.candidate,
        encoding_revision: cost.profile_digest(),
        tl_reduction_policy: root,
    };
    FormulaProfile::checked(
        binding,
        coefficients,
        ScaleParameters {
            baseline_bits: Rational::from_integer(cost.bits().into()),
            sigma_bits,
            match_scale_bits,
        },
        definitions,
        precision,
    )
    .map_err(|error| OriginalProductError::Formula(Box::new(error)))
}

#[derive(Debug)]
pub struct OriginalProductPair {
    pub f1: OriginalProductState,
    pub f2: OriginalProductState,
    pub observation: OriginalProductPairObservation,
}

#[derive(Debug)]
pub struct OriginalProductPairObservation {
    pub baseline_bits: u64,
    pub candidate_bits: u64,
    pub translation_loss: Option<RationalInterval>,
    pub preservation: [Gate; 2],
    pub reconstructed_exactly: bool,
    pub counterexample_risk: ComponentState,
    pub optional_semantic_distance: Option<RationalInterval>,
    pub coverage_gain: Option<RationalInterval>,
    pub legacy_failure: Option<[RationalInterval; 2]>,
    pub solve_gain: Option<RationalInterval>,
    pub explain_gain: Option<RationalInterval>,
    pub design_gain: Option<RationalInterval>,
    pub reframe_gain: Option<RationalInterval>,
    pub bridge_gain: Option<RationalInterval>,
    pub rebind_fraction: Option<RationalInterval>,
    pub transfer_gain: Option<RationalInterval>,
    pub prediction_gain: Option<RationalInterval>,
    pub migration_cost: Option<(
        crate::memory_measurement::PathState,
        Option<RationalInterval>,
    )>,
}

/// Execute native product cost once, then consume that exact candidate for both
/// formulas. An arithmetic result here is not selection, deployment or a
/// recommendation. Missing leaves remain individually visible per formula.
pub fn measure_original_product_pair_current<'a, 'v>(
    baseline: &'a OwnedSemanticProductBaseline<'a, 'v>,
    input: &'a NativeProductInput<'a, 'v>,
    package: InlinePackage<'_>,
    profile: &FormulaProfile,
    observers: &OriginalProductObservers<'_, '_, '_>,
    artifact: Option<OriginalArtifactObserver<'_, '_, '_, '_, '_, '_, '_, '_>>,
    view: &'v ResourceReservationView<'_>,
) -> Result<OriginalProductPair, OriginalProductError> {
    let candidate = measure_candidate_current(baseline, input, package, view)
        .map_err(OriginalProductError::Cost)?;
    candidate
        .with_current(baseline, input, view, |current| {
            let mut observed_metrics = FiniteObservationBuffer::default();
            let context = LiveEvaluation {
                baseline,
                expected: input,
                profile,
                observers,
                view,
            };
            let f1 = evaluate_live(
                context,
                OriginalFormula::F1V1,
                None,
                &current,
                &mut observed_metrics,
            )?;
            let f2 = evaluate_live(
                context,
                OriginalFormula::F2V1,
                artifact,
                &current,
                &mut observed_metrics,
            )?;
            let target = current.cost();
            let base = baseline.historical_report();
            let reduction = current.translation_report();
            let reconstructed_exactly = [base, target].into_iter().all(|row| {
                row.inverse_state() == ExecutionState::Completed
                    && row.reconstruction_state() == ReconstructionState::Matched
                    && row.reconstruction_bytes() == Some(row.semantic_bytes())
            });
            // Expose exactly the observation consumed by both formulas,
            // never a separately re-evaluated row with different lineage.
            let optional_semantic_distance =
                observed_metrics
                    .shared_boolean
                    .flatten()
                    .and_then(|row| match row.state {
                        ComponentState::Measured(value) => Some(value),
                        _ => None,
                    });
            let observation = OriginalProductPairObservation {
                baseline_bits: base.bits(),
                candidate_bits: target.bits(),
                translation_loss: reduction.total().cloned(),
                preservation: reduction.hard_gates(),
                reconstructed_exactly,
                counterexample_risk: current.target_risk_report().state.clone(),
                optional_semantic_distance,
                coverage_gain: observed_metrics.coverage_gain,
                legacy_failure: observed_metrics.legacy_failure,
                solve_gain: observed_metrics.solve_gain,
                design_gain: observed_metrics.design_gain,
                reframe_gain: observed_metrics.reframe_gain,
                bridge_gain: observed_metrics.bridge_gain,
                rebind_fraction: observed_metrics.rebind_fraction,
                transfer_gain: observed_metrics.transfer_gain,
                migration_cost: None,
                prediction_gain: None,
                explain_gain: None,
            };
            Ok(OriginalProductPair {
                f1,
                f2,
                observation,
            })
        })
        .map_err(OriginalProductError::Cost)?
}

fn evaluate(
    profile: &FormulaProfile,
    formula: OriginalFormula,
    subject: CandidateSubject,
    loss: TranslationLossInput<'_>,
    reports: &[&ComponentReport],
) -> Result<OriginalProductState, OriginalProductError> {
    let required = required_metrics(formula);
    if reports
        .iter()
        .any(|report| CandidateSubject::from_binding(report.binding) != subject)
    {
        return Err(OriginalProductError::SubjectMismatch);
    }
    let mut missing = Vec::new();
    let mut unmeasured = Vec::new();
    for &metric in required {
        match reports.iter().find(|report| report.metric == metric) {
            None => missing.push(metric),
            Some(report) => {
                profile
                    .check_component_definition(metric, report.definition)
                    .map_err(|error| OriginalProductError::Formula(Box::new(error)))?;
                if !matches!(
                    report.state,
                    ComponentState::Measured(_) | ComponentState::Estimated { .. }
                ) {
                    unmeasured.push((metric, report.state.clone()));
                }
            }
        }
    }
    if !unmeasured.is_empty() {
        return Ok(OriginalProductState::UnmeasuredMetrics {
            missing,
            unmeasured,
        });
    }
    if !missing.is_empty() {
        return Ok(OriginalProductState::MissingMetrics(missing));
    }
    let assessment = ComponentAssessment::from_reports(
        &AssessmentPolicy {
            scope: subject.scope,
            baseline: subject.baseline,
            required,
        },
        subject,
        reports,
    )
    .map_err(OriginalProductError::Assessment)?;
    let input = ComponentFormulaInput {
        assessment: &assessment,
        translation_loss: loss,
    };
    let result = evaluate_components(profile, formula, &input)
        .map_err(|error| OriginalProductError::Formula(Box::new(error)))?;
    Ok(OriginalProductState::Arithmetic(Box::new(
        result.arithmetic,
    )))
}

// Formula arithmetic smoke test only. These explicit synthetic leaves are
// never accepted by the runtime entry point or substituted for missing owners.
#[cfg(test)]
mod tests {
    use super::*;
    use lc631_analysis::creativity_measurement::formula::{
        CoefficientSet, FormulaBinding, ScaleParameters,
    };
    use lc631_analysis::creativity_measurement::MeasurementBinding;

    #[test]
    fn full_formula_rows_do_reach_both_original_arithmetics() {
        let digest = Digest32::from_bytes([7; 32]);
        let binding = MeasurementBinding {
            scope: digest,
            candidate: digest,
            source: digest,
            target: digest,
            context: digest,
            baseline: digest,
            producer: digest,
            transform: digest,
            result: digest,
        };
        let subject = CandidateSubject::from_binding(binding);
        for (formula, expected) in [(OriginalFormula::F1V1, 2), (OriginalFormula::F2V1, 3)] {
            let definitions = required_metrics(formula)
                .iter()
                .map(|m| (*m, digest))
                .collect::<Vec<_>>();
            let unit = || Rational::from_integer(1.into());
            let profile = FormulaProfile::checked(
                FormulaBinding {
                    comparison_scope: digest,
                    baseline_revision: digest,
                    baseline_candidate: digest,
                    encoding_revision: digest,
                    tl_reduction_policy: digest,
                },
                CoefficientSet {
                    f1: std::array::from_fn(|_| unit()),
                    f2: std::array::from_fn(|_| unit()),
                    structural: std::array::from_fn(|_| unit()),
                    reorganization: std::array::from_fn(|_| unit()),
                    utility: std::array::from_fn(|_| unit()),
                },
                ScaleParameters {
                    baseline_bits: unit(),
                    sigma_bits: unit(),
                    match_scale_bits: unit(),
                },
                &definitions,
                32,
            )
            .unwrap();
            let mut rows = definitions
                .iter()
                .map(|&(metric, definition)| {
                    let n = i64::from(matches!(
                        metric,
                        ComponentMetric::DescriptionBits
                            | ComponentMetric::Compatibility
                            | ComponentMetric::Knownness
                            | ComponentMetric::Preserve
                            | ComponentMetric::Coverage
                    ));
                    ComponentReport {
                        metric,
                        definition,
                        binding,
                        probe_set: digest,
                        oracle: digest,
                        dependency_group: digest,
                        evidence_payload: digest,
                        basis: InputBasis::Assumed,
                        validation: SemanticValidation::Unassessed,
                        independence: IndependenceStatus::Unassessed,
                        state: ComponentState::Measured(
                            RationalInterval::exact_ratio(n, 1).unwrap(),
                        ),
                    }
                })
                .collect::<Vec<_>>();
            let zero = ComponentState::Measured(RationalInterval::exact_ratio(0, 1).unwrap());
            let loss = || TranslationLossInput {
                binding,
                reduction_policy: digest,
                state: &zero,
            };
            let refs = rows.iter().collect::<Vec<_>>();
            let OriginalProductState::Arithmetic(value) =
                evaluate(&profile, formula, subject, loss(), &refs).unwrap()
            else {
                panic!("all leaves provided")
            };
            // F1: compatibility + complexity match - knownness = 1.
            // F2: coverage + preserve + complexity parity = 3.
            let expected = if formula == OriginalFormula::F1V1 {
                expected - 1
            } else {
                expected
            };
            assert_eq!(
                value.raw,
                RationalInterval::exact_ratio(expected, 1).unwrap()
            );
            assert!(matches!(
                evaluate(&profile, formula, subject, loss(), &refs[1..]),
                Ok(OriginalProductState::MissingMetrics(_))
            ));
            drop(refs);
            // A missing unrelated metric must not mask a definition mismatch
            // on an observed metric. In particular it cannot appear as agreed
            // evidence in a partial runtime preview.
            let real_definition = rows[1].definition;
            let foreign_metric = rows[1].metric;
            rows[1].definition = Digest32::from_bytes([9; 32]);
            let partial = rows.iter().skip(1).collect::<Vec<_>>();
            assert!(matches!(
                evaluate(&profile, formula, subject, loss(), &partial),
                Err(OriginalProductError::Formula(error))
                    if matches!(*error, FormulaError::DefinitionMismatch(metric) if metric == foreign_metric)
            ));
            rows[1].definition = real_definition;
            let unmeasured = rows[1].metric;
            rows[1].state = ComponentState::Unknown(
                lc631_analysis::creativity_measurement::MeasurementGap::MissingObservation,
            );
            {
                let refs = rows
                    .iter()
                    .skip(2)
                    .chain(rows.iter().take(2))
                    .skip(1)
                    .collect::<Vec<_>>();
                let OriginalProductState::UnmeasuredMetrics {
                    missing,
                    unmeasured: states,
                } = evaluate(&profile, formula, subject, loss(), &refs).unwrap()
                else {
                    panic!("must preserve exact missing and unobserved reasons")
                };
                assert_eq!(missing, vec![rows[2].metric]);
                assert_eq!(states, vec![(unmeasured, rows[1].state.clone())]);
            }
            rows[0].binding.target = Digest32::from_bytes([8; 32]);
            let refs = rows.iter().collect::<Vec<_>>();
            assert!(matches!(
                evaluate(&profile, formula, subject, loss(), &refs),
                Err(OriginalProductError::SubjectMismatch)
            ));
        }
    }
}

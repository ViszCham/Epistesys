//! Same-source structure diagnostic. Never a semantic decision or permission.
use super::{produce, select_current, FeatureKind, ProbeSpec, ProtectedFeatureSet, SelectionGoal};
use crate::{
    facet_ledger::{ComparisonScope, Revision, ScopeId},
    resource::ResourceReservationView,
    solve_preparation::PreparedSolve,
};
use lc631_analysis::{
    creativity_measurement::Rational,
    logical_lowering::{AtomRole, FormulaKind},
};
use lc631_substrate::semantic_term::{encode, Term, TermLimits};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Observation {
    /// 0 = second leaf removed, 1 = both leaves kept. Not a recommendation.
    pub structural_preference: Option<usize>,
    pub probe_digest: lc631_substrate::Digest32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiagnosticError {
    Unsupported,
    Binding,
    Budget,
    Measurement,
}

pub fn compare_current(
    prepared: &PreparedSolve<'_>,
    view: &ResourceReservationView<'_>,
) -> Result<Observation, DiagnosticError> {
    let current = prepared
        .project_current(view)
        .map_err(|_| DiagnosticError::Binding)?;
    let task = current.logical();
    let context = task.context_revision();
    let [condition] = task.conditions() else {
        return Err(DiagnosticError::Unsupported);
    };
    let formula = task
        .program_ir()
        .formula(condition.formula())
        .map_err(|_| DiagnosticError::Binding)?;
    let FormulaKind::All(children) = formula.kind() else {
        return Err(DiagnosticError::Unsupported);
    };
    let [first, second] = children.as_slice() else {
        return Err(DiagnosticError::Unsupported);
    };
    let atom = |id| {
        let found = task
            .program_ir()
            .formula(id)
            .map_err(|_| DiagnosticError::Binding)?;
        if !matches!(
            found.kind(),
            FormulaKind::Atom {
                role: AtomRole::UninterpretedCondition
            }
        ) {
            return Err(DiagnosticError::Unsupported);
        }
        let span = found.span();
        let condition_span = condition.span();
        if span.start() < condition_span.start() || span.end() > condition_span.end() {
            return Err(DiagnosticError::Binding);
        }
        let text = task
            .source_store()
            .slice(span)
            .map_err(|_| DiagnosticError::Binding)?;
        if text.len() > 128 || text.is_empty() {
            return Err(DiagnosticError::Budget);
        }
        Ok(Term::Symbol(text.to_owned()))
    };
    let (a, b) = (atom(*first)?, atom(*second)?);
    if a == b {
        return Err(DiagnosticError::Unsupported);
    }
    let limits = TermLimits {
        max_bytes: 512,
        max_nodes: 8,
        max_depth: 4,
    };
    let cut = encode(&Term::Apply("and".into(), vec![a.clone()]), limits)
        .map_err(|_| DiagnosticError::Budget)?;
    let intact = encode(&Term::Apply("and".into(), vec![a, b]), limits)
        .map_err(|_| DiagnosticError::Budget)?;
    let probes = [
        (vec![], FeatureKind::Operator),
        (vec![0], FeatureKind::Symbol),
        (vec![1], FeatureKind::Symbol),
    ]
    .map(|(path, kind)| ProbeSpec {
        path,
        kind,
        weight: Rational::from_integer(1.into()),
    });
    let scope = current.context().original().state().scope();
    let plan = ProtectedFeatureSet::capture(
        &intact,
        &probes,
        context,
        ComparisonScope {
            id: ScopeId(*scope.comparison().as_bytes()),
            baseline: Revision(*context.source().digest().as_bytes()),
            root_goal: Revision(*scope.goal().as_bytes()),
            probes: Revision(*scope.probes().as_bytes()),
            policy: Revision(*scope.semantics().as_bytes()),
        },
        view,
    )
    .map_err(|_| DiagnosticError::Measurement)?;
    let a = produce(&plan, &cut, view).map_err(|_| DiagnosticError::Measurement)?;
    let b = produce(&plan, &intact, view).map_err(|_| DiagnosticError::Measurement)?;
    let selected = select_current(
        &plan,
        [&a, &b],
        [&cut, &intact],
        context,
        SelectionGoal::DeclaredHypothesisSatisfied,
        view,
    )
    .map_err(|_| DiagnosticError::Measurement)?;
    let structural_preference = selected
        .current(view)
        .map_err(|_| DiagnosticError::Binding)?
        .recommendation();
    Ok(Observation {
        structural_preference,
        probe_digest: plan.probe_digest(),
    })
}

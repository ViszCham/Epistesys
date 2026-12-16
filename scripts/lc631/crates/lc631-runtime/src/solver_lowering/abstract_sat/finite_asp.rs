//! Explicit finite translation of the same abstract condition, not source truth.
use super::PreparedAbstractSatisfiabilityQuery;
use lc631_solvers::{
    asp::{
        native::{execute_native_asp, NativeAspOutcome, NativeAspSetupError, NativeAspStore},
        AspBinding, AspCompleteness, AspError, AspEvaluation, AspLimits, AspProgram, AspSemantics,
        AtomId, GroundRule,
    },
    registry::SolverRegistry,
    runner::ExecutionBudget,
    typed_query::{BoolExpr, BoolSymbolId},
};
use lc631_substrate::resource::{
    ResourceAmount, ResourceError, ResourceKind, ResourceRequest, ResourceReservationView,
};
use std::path::Path;

#[derive(Debug)]
pub enum ConditionAspError {
    Scope,
    Unsupported,
    Resource(ResourceError),
    Program(AspError),
    Native(NativeAspSetupError),
}

impl PreparedAbstractSatisfiabilityQuery<'_> {
    /// One bounded native Clingo attempt and stable-model recheck. The caller
    /// must explicitly opt into the finite Boolean to ground-normal mapping.
    pub fn recheck_finite_asp<'view>(
        &self,
        registry: &SolverRegistry,
        budget: &ExecutionBudget,
        view: &'view ResourceReservationView<'_>,
        cwd: &Path,
    ) -> Result<ConditionAspOutcome<'view>, ConditionAspError> {
        let context = self.binding.context_revision();
        if context.source().digest() != view.source_revision() {
            return Err(ConditionAspError::Scope);
        }
        let _construction = view
            .claim_resources(&[ResourceRequest::new(
                ResourceKind::Ram,
                ResourceAmount::checked(64 * 1024).map_err(ConditionAspError::Resource)?,
            )])
            .map_err(ConditionAspError::Resource)?;
        let symbols = self.typed.boolean_symbols();
        let [assertion] = self.typed.assertions() else {
            return Err(ConditionAspError::Unsupported);
        };
        let program = translate(symbols, assertion, context)?;
        let mut store =
            NativeAspStore::with_resources(1, view).map_err(ConditionAspError::Native)?;
        let outcome = execute_native_asp(&program, registry, budget, view, cwd, &mut store)
            .map_err(ConditionAspError::Native)?;
        let checked_count = match outcome.evaluation() {
            Ok(models) if models.completeness() == AspCompleteness::Exhaustive => {
                recheck_source_assignments(symbols, assertion, models).ok()
            }
            _ => None,
        };
        view.check().map_err(ConditionAspError::Resource)?;
        Ok(ConditionAspOutcome {
            outcome,
            checked_count,
        })
    }
}

/// Keeps the actual observation on a mismatch, but publishes no model count.
pub struct ConditionAspOutcome<'view> {
    outcome: NativeAspOutcome<'view>,
    checked_count: Option<usize>,
}

impl ConditionAspOutcome<'_> {
    pub fn report(&self) -> lc631_solvers::runner::SolverExecutionReport {
        self.outcome.report()
    }

    pub fn checked_count(&self) -> Option<usize> {
        self.checked_count
    }
}

fn recheck_source_assignments(
    symbols: &[BoolSymbolId],
    assertion: &BoolExpr,
    models: &AspEvaluation,
) -> Result<usize, ConditionAspError> {
    let mut observed = [false; 16];
    for i in 0..models.models().len() {
        let atoms = models.model_atoms(i).ok_or(ConditionAspError::Scope)?;
        if atoms.len() != symbols.len() {
            return Err(ConditionAspError::Scope);
        }
        let mut assigned = 0usize;
        let mut row = 0usize;
        for atom in atoms {
            let encoded = usize::from(atom.get());
            let index = encoded / 2;
            if index >= symbols.len() || assigned & (1 << index) != 0 {
                return Err(ConditionAspError::Scope);
            }
            assigned |= 1 << index;
            if encoded % 2 == 0 {
                row |= 1 << index;
            }
        }
        if observed[row] {
            return Err(ConditionAspError::Scope);
        }
        observed[row] = true;
    }
    for (row, present) in observed.into_iter().take(1 << symbols.len()).enumerate() {
        if present != eval(assertion, symbols, row)? {
            return Err(ConditionAspError::Scope);
        }
    }
    Ok(models.models().len())
}

fn translate(
    symbols: &[BoolSymbolId],
    assertion: &BoolExpr,
    context: lc631_core::context::ContextRevision,
) -> Result<AspProgram, ConditionAspError> {
    if !(1..=4).contains(&symbols.len()) {
        return Err(ConditionAspError::Unsupported);
    }
    // For every variable i, atoms 2i and 2i+1 stand for true and false.
    // The only stable assignments choose exactly one atom per variable.
    let mut atoms = Vec::with_capacity(symbols.len() * 2);
    let mut rules = Vec::with_capacity(symbols.len() * 2 + (1 << symbols.len()));
    for i in 0..symbols.len() as u16 {
        let yes = AtomId::new(2 * i);
        let no = AtomId::new(2 * i + 1);
        atoms.extend([yes, no]);
        rules.push(GroundRule::new(Some(yes), vec![], vec![no]));
        rules.push(GroundRule::new(Some(no), vec![], vec![yes]));
    }
    for row in 0..(1 << symbols.len()) {
        if !eval(assertion, symbols, row)? {
            let positive = (0..symbols.len())
                .map(|i| AtomId::new((2 * i + usize::from(row & (1 << i) == 0)) as u16))
                .collect();
            rules.push(GroundRule::new(None, positive, vec![]));
        }
    }
    AspProgram::checked(
        AspBinding::declared(
            context,
            lc631_core::context::SourceRevision::of("condition-finite-boolean/4").digest(),
            lc631_core::context::SourceRevision::of(
                "condition-finite-boolean/assignment-constraints/v1",
            )
            .digest(),
        ),
        AspSemantics::StableModelsClosedWorld,
        atoms,
        rules,
        vec![],
        AspLimits::checked(8, 24, 96, 16, 1_000_000, 4096).map_err(ConditionAspError::Program)?,
    )
    .map_err(ConditionAspError::Program)
}

fn eval(expr: &BoolExpr, symbols: &[BoolSymbolId], row: usize) -> Result<bool, ConditionAspError> {
    Ok(match expr {
        BoolExpr::Constant(value) => *value,
        BoolExpr::Variable(id) => {
            row & (1
                << symbols
                    .binary_search(id)
                    .map_err(|_| ConditionAspError::Scope)?)
                != 0
        }
        BoolExpr::Not(child) => !eval(child, symbols, row)?,
        BoolExpr::And(children) => {
            let mut all = true;
            for child in children {
                all &= eval(child, symbols, row)?;
            }
            all
        }
        BoolExpr::Or(children) => {
            let mut any = false;
            for child in children {
                any |= eval(child, symbols, row)?;
            }
            any
        }
        _ => return Err(ConditionAspError::Unsupported),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lc631_core::context::{ContextRevision, SourceRevision};

    #[test]
    fn source_recheck_rejects_stable_models_of_a_different_condition() {
        let context = ContextRevision::original(SourceRevision::of("test-only abstract source"));
        let a = BoolSymbolId::new(5);
        let b = BoolSymbolId::new(7);
        let symbols = [a, b];
        let both = BoolExpr::And(vec![BoolExpr::Variable(a), BoolExpr::Variable(b)]);
        let either = BoolExpr::Or(vec![BoolExpr::Variable(a), BoolExpr::Variable(b)]);
        let models = translate(&symbols, &both, context)
            .unwrap()
            .enumerate()
            .unwrap();
        assert_eq!(models.completeness(), AspCompleteness::Exhaustive);
        assert_eq!(
            recheck_source_assignments(&symbols, &both, &models).unwrap(),
            1
        );
        assert!(recheck_source_assignments(&symbols, &either, &models).is_err());
        let impossible = BoolExpr::And(vec![
            BoolExpr::Variable(a),
            BoolExpr::Not(Box::new(BoolExpr::Variable(a))),
        ]);
        let no_models = translate(&symbols, &impossible, context)
            .unwrap()
            .enumerate()
            .unwrap();
        assert_eq!(no_models.completeness(), AspCompleteness::Exhaustive);
        assert_eq!(
            recheck_source_assignments(&symbols, &impossible, &no_models).unwrap(),
            0
        );
        assert!(recheck_source_assignments(&symbols, &both, &no_models).is_err());
    }
}

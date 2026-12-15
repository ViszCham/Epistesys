//! Bounded R03 diagnostic: real R01 lowering feeds actual K6 structural
//! measurements and a current two-target selection. Test-only projection, no
//! natural-language truth, cross-context recommendation, F1/F2 or authority.
use lc631_analysis::{
    creativity_measurement::{Rational, RationalInterval},
    logical_lowering::{AtomRole, FormulaKind, LogicProfile, LogicalLoweringBudget},
    ConditionEvidenceState,
};
use lc631_core::{
    context::{ContextLimits, ContextScope, SourceRevision, TaskKind},
    AuthorityRevision,
};
use lc631_runtime::{
    creative_candidate_bridge::condition_reframe::compare_current,
    facet_ledger::{ComparisonScope, Revision, ScopeId},
    joint_selection::Disposition,
    reconstruction_measurement::*,
    resource::*,
    solve_preparation::*,
    solver_lowering::{
        prepare_abstract_condition_satisfiability, AbstractSatisfiabilityDecision,
        AbstractSatisfiabilityInterpretation,
    },
};
use lc631_substrate::semantic_term::{encode, Term, TermLimits};
use std::time::Duration;

#[test]
fn tlcx43_actual_r01_condition_drives_scoped_structural_selection_and_cuts() {
    const SOURCE: &str = "Please verify the result if ready and safe.\r\n";
    let revision = SourceRevision::of(SOURCE);
    let limits = ResourceLimits::uniform(96 * 1024 * 1024).unwrap();
    let broker = ResourceBroker::new(limits).unwrap();
    let cancel = Cancellation::default();
    let run = broker
        .begin_run(
            43,
            revision.digest(),
            limits,
            Deadline::after(Duration::from_secs(30)).unwrap(),
            cancel.clone(),
        )
        .unwrap();
    let mut lease = run
        .reserve(&[
            ResourceRequest::new(
                ResourceKind::Ram,
                ResourceAmount::checked(64 * 1024 * 1024).unwrap(),
            ),
            ResourceRequest::new(
                ResourceKind::Output,
                ResourceAmount::checked(32 * 1024 * 1024).unwrap(),
            ),
        ])
        .unwrap();
    {
        let view = lease.lease();
        let scope = ContextScope::declared(
            SourceRevision::of("diagnostic comparison").digest(),
            SourceRevision::of("declared structural diagnostic only").digest(),
            SourceRevision::of("operator and both children").digest(),
            SourceRevision::of("fixed K6 projection").digest(),
        );
        let prepared = prepare(
            PreparationRequest {
                source: SOURCE,
                source_revision: revision,
                expected_lowered_context: None,
                provided: ProvidedPreparation {
                    scope,
                    authority_revision: AuthorityRevision(0),
                    task: TaskKind::Reasoning,
                    logic_profile: LogicProfile::ClassicalPropositionalV1,
                    context_limits: ContextLimits {
                        max_contexts: 4,
                        max_premises: 1024,
                        max_edits: 8,
                        max_statement_bytes: MAX_PREPARATION_SOURCE_BYTES,
                    },
                    logical_budget: LogicalLoweringBudget::default(),
                },
            },
            PreparationBudget::checked(PREPARATION_RAM_FLOOR).unwrap(),
            &view,
        )
        .unwrap();
        let current = prepared.project_current(&view).unwrap();
        let task = current.logical();
        let context = task.context_revision();
        assert_eq!(context.source(), revision);
        assert_eq!(task.source_store().text(), SOURCE);
        let [condition] = task.conditions() else {
            panic!("fixture must have one source-bound condition");
        };
        let AbstractSatisfiabilityDecision::Prepared(query) =
            prepare_abstract_condition_satisfiability(
                task,
                condition.formula(),
                AbstractSatisfiabilityInterpretation::FreeBooleanAtoms,
                Default::default(),
                Default::default(),
            )
        else {
            panic!("fixture must reach the R01 abstract condition projection");
        };
        assert_eq!(query.binding().context_revision(), context);
        assert_eq!(query.condition_span(), condition.span());
        assert_eq!(
            query.condition_reported_state(),
            ConditionEvidenceState::Unknown
        );

        let measured = compare_current(&current, &query, &view).unwrap();
        assert_eq!(measured.description_profile.unwrap().valuations_checked, 4);
        assert!(!measured.source_interpretation_verified);
        let mut foreign = run
            .reserve(&[ResourceRequest::new(
                ResourceKind::Ram,
                ResourceAmount::checked(1024).unwrap(),
            )])
            .unwrap();
        assert!(matches!(
            compare_current(&current, &query, &foreign.lease()),
            Err(lc631_runtime::creative_candidate_bridge::condition_reframe::ReframeError::Binding)
        ));
        foreign.release_confirmed().unwrap();

        // Deliberately limited adapter: conjunction of two plain condition atoms.
        // Both term leaves come from the spans bound in the actual R01 query.
        let formula = task.program_ir().formula(condition.formula()).unwrap();
        let FormulaKind::All(children) = formula.kind() else {
            panic!("fixture must lower to a conjunction");
        };
        let [first, second] = children.as_slice() else {
            panic!("fixture must lower to exactly two children");
        };
        assert_eq!(query.atom_bindings().len(), 2);
        let atom = |id| {
            let formula = task.program_ir().formula(id).unwrap();
            assert!(matches!(
                formula.kind(),
                FormulaKind::Atom {
                    role: AtomRole::UninterpretedCondition
                }
            ));
            let binding = query
                .atom_bindings()
                .iter()
                .find(|binding| binding.formula_id() == id)
                .expect("R01 owns the same atom");
            assert_eq!(binding.source_span(), formula.span());
            Term::Symbol(
                task.source_store()
                    .slice(binding.source_span())
                    .unwrap()
                    .to_owned(),
            )
        };
        let children = [atom(*first), atom(*second)];
        assert_eq!(
            children,
            [Term::Symbol("ready".into()), Term::Symbol("safe".into())]
        );
        let encoding = TermLimits {
            max_bytes: 128,
            max_nodes: 8,
            max_depth: 4,
        };
        let term = |leaves| Term::Apply("and".into(), leaves);
        let given = encode(&term(children.to_vec()), encoding).unwrap();
        let truncated = encode(&term(vec![children[0].clone()]), encoding).unwrap();
        let reconstructed = encode(&term(children.to_vec()), encoding).unwrap();
        let plan = ProtectedFeatureSet::capture(
            &given,
            &[
                ProbeSpec {
                    path: vec![],
                    kind: FeatureKind::Operator,
                    weight: Rational::from_integer(1.into()),
                },
                ProbeSpec {
                    path: vec![0],
                    kind: FeatureKind::Symbol,
                    weight: Rational::from_integer(1.into()),
                },
                ProbeSpec {
                    path: vec![1],
                    kind: FeatureKind::Symbol,
                    weight: Rational::from_integer(1.into()),
                },
            ],
            context,
            ComparisonScope {
                id: ScopeId(*scope.comparison().as_bytes()),
                baseline: Revision(*revision.digest().as_bytes()),
                root_goal: Revision(*scope.goal().as_bytes()),
                probes: Revision(*scope.probes().as_bytes()),
                policy: Revision(*scope.semantics().as_bytes()),
            },
            &view,
        )
        .unwrap();
        let lost = produce(&plan, &truncated, &view).unwrap();
        let restored = produce(&plan, &reconstructed, &view).unwrap();
        assert_eq!(
            lost.historical_bounds(),
            Some(&RationalInterval::exact_ratio(1, 3).unwrap())
        );
        assert_eq!(
            restored.historical_bounds(),
            Some(&RationalInterval::exact_ratio(0, 1).unwrap())
        );
        assert_eq!(restored.semantic_status(), SemanticStatus::Unverified);
        let goal = SelectionGoal::DeclaredHypothesisSatisfied;
        let selected = select_current(
            &plan,
            [&lost, &restored],
            [&truncated, &reconstructed],
            context,
            goal,
            &view,
        )
        .unwrap();
        assert_eq!(selected.current(&view).unwrap().recommendation(), Some(1));
        assert_eq!(
            selected.current(&view).unwrap().dispositions(),
            &[Disposition::Dominated { by: 1 }, Disposition::Frontier]
        );
        assert!(select_current(
            &plan,
            [&lost, &restored],
            [&truncated, &truncated],
            context,
            goal,
            &view,
        )
        .is_err());
        let bad = [255];
        let missing = produce(&plan, &bad, &view).unwrap();
        assert!(missing.historical_bounds().is_none());
        let cut = select_current(
            &plan,
            [&lost, &missing],
            [&truncated, &bad],
            context,
            goal,
            &view,
        )
        .unwrap();
        assert_ne!(cut.current(&view).unwrap().recommendation(), Some(1));
        assert_eq!(
            cut.current(&view).unwrap().dispositions()[1],
            Disposition::NeedsEvidence
        );
        assert!(!prepared.source_interpretation_verified());
        cancel.cancel();
        assert!(selected.current(&view).is_err());
        assert!(compare_current(&current, &query, &view).is_err());
    }
    lease.release_confirmed().unwrap();
}

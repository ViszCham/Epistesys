//! 実prepareだけを呼ぶproduction入口。scope labelは未設定metadataで権限ではない。
//! Production preparation only; internal unconfigured scope labels are not authority.
#![forbid(unsafe_code)]

use super::services::file::{read_registry_file, ConfigFile};
use super::{
    check_source, digest_hex, encode_report_summary, read_source, ParsedCommand, MAX_SOURCE_BYTES,
    MAX_SUMMARY_BYTES,
};
use crate::{
    effect_error::CliFailure,
    io::{encode_pretty_bounded, CommandIo},
};
use lc631_analysis::logical_lowering::{LogicProfile, LogicalLoweringBudget};
use lc631_core::{
    context::{ContextLimits, ContextScope, DecisionStatus, MissingStage, SourceRevision},
    AuthorityRevision,
};
use lc631_runtime::solve_preparation::{
    prepare, PreparationBudget, PreparationError, PreparationRequest, PreparationState,
    PreparedProjection, ProvidedPreparation, MAX_PREPARATION_SOURCE_BYTES, PREPARATION_RAM_FLOOR,
};
use lc631_runtime::solver_lowering::{
    prepare_abstract_condition_satisfiability, AbstractNativeModelError,
    AbstractSatisfiabilityDecision, AbstractSatisfiabilityInterpretation,
};
use lc631_runtime::RuntimeReport;
use lc631_runtime::{
    canonical_solve::ExecutionBudget,
    resource::ResourceReservationView,
    scoped_solver::{LogicalResult, ProcessRunState, Satisfiability, ScopedSolverStore},
};
use serde::Serialize;
use std::{io::Write, path::Path};

/// The existing CommandIo owns ingress and actual-source reservations. No new
/// ResourceBroker, legacy solve, process backend, retry or fallback is created.
pub(super) fn run(resources: &CommandIo, command: ParsedCommand<'_>) -> Result<(), CliFailure> {
    resources
        .with_view((MAX_SOURCE_BYTES + 1) as u64, |_| {
            let owned;
            let source = match command.prompt {
                Some(source) => {
                    check_source(source).map_err(|e| format!("canonical_source:{e:?}"))?;
                    source
                }
                None => {
                    owned = read_source(&mut std::io::stdin().lock())
                        .map_err(|e| format!("canonical_source:{e:?}"))?;
                    &owned
                }
            };
            // This is a distinct preparation profile, without truncation or
            // fallback. Legacy DGCL/embedding admission remains 256KiB.
            if source.len() > MAX_PREPARATION_SOURCE_BYTES {
                return Err(format!("canonical_preparation:{:?}", PreparationError::SourceLimit));
            }
            let operation = |view: &ResourceReservationView<'_>| {
                let budget = PreparationBudget::checked(PREPARATION_RAM_FLOOR)
                    .map_err(|e| format!("canonical_preparation:{e:?}"))?;
                // EXACTLY ONE actual prepare invocation. It owns actual source
                // parsing, context lowering and logical lowering internally.
                let prepared = prepare(
                    PreparationRequest {
                        source,
                        source_revision: SourceRevision::of(source),
                        expected_lowered_context: None,
                        provided: metadata(command),
                    },
                    budget,
                    view,
                )
                .map_err(|e| format!("canonical_preparation:{e:?}"))?;
                let current = prepared
                    .project_current(view)
                    .map_err(|e| format!("canonical_preparation_projection:{e:?}"))?;
                let report = RuntimeReport {
                    context: current.context().original().state().revision(),
                    task: current.logical().task_kind(),
                    status: match current.state() {
                        PreparationState::Clarify => DecisionStatus::Clarify,
                        PreparationState::NextRequiredStageSolverPortfolio => {
                            DecisionStatus::NotConnected(MissingStage::SolverPortfolio)
                        }
                    },
                    source_bytes: current.context().source_store().text().len(),
                };
                // Recheck source and owner before projection and again before writing.
                // Neither check is an atomic cancellation/send fence.
                prepared
                    .project_current(view)
                    .map_err(|e| format!("canonical_preparation_projection:{e:?}"))?;
                let bytes = if command.condition_query {
                    let mut summary = condition_summary(
                        &current, command.solver_registry, command.condition_model_recheck,
                        command.condition_asp_recheck, command.condition_reframe, view,
                    )?;
                    if command.condition_structure {
                        use lc631_runtime::reconstruction_measurement::condition_diagnostic::compare_current;
                        let witness_admitted = command.solver_registry.is_none()
                            || summary.abstract_sat_model_rechecked == Some(true)
                            || summary.finite_asp_stable_models_rechecked.is_some_and(|n| n > 0);
                        summary.condition_structure = Some(if !witness_admitted {
                            ConditionStructure {
                                state: "hold_unverified_witness",
                                structural_preference: None,
                                probe_digest: None,
                            }
                        } else {
                            match compare_current(&prepared, view) {
                            Ok(observation) => ConditionStructure {
                                state: "measured",
                                structural_preference: observation.structural_preference,
                                probe_digest: Some(digest_hex(observation.probe_digest.as_bytes())
                                    .map_err(|e| format!("condition_structure_probe_digest:{e:?}"))?),
                            },
                            Err(_) => ConditionStructure { state: "hold", structural_preference: None, probe_digest: None },
                            }
                        });
                    }
                    encode_pretty_bounded(&summary, MAX_SUMMARY_BYTES, Some(view))
                        .map_err(|e| format!("canonical_condition_query_summary:{e:?}"))?
                } else {
                    encode_report_summary(Some(report))
                        .map_err(|e| format!("canonical_preparation_summary:{e:?}"))?
                };
                prepared.project_current(view)
                    .map_err(|e| format!("canonical_preparation_projection:{e:?}"))?;
                std::io::stdout().lock().write_all(&bytes).map_err(|_| {
                    "canonical_preparation:WriteFailedAfterRuntime; delivery_unobserved_no_retry".to_owned()
                })?;
                Ok(())
            };
            if command.solver_registry.is_some() {
                resources.with_condition_solver_view(source, command.condition_structure, operation)
            } else if command.condition_structure || command.condition_reframe {
                resources.with_condition_structure_view(source, operation)
            } else {
                resources.with_preparation_view(source, operation)
            }
        })
        .map_err(CliFailure::from)
}

/// These explicit domain-separated internal labels represent missing user
/// comparison/goal/probe registries. Hashing labels does not validate a scope,
/// create a GoalProfile, infer condition truth or establish current authority.
/// AuthorityRevision(0) is UNCONFIGURED metadata, not an execution receipt.
fn metadata(command: ParsedCommand<'_>) -> ProvidedPreparation {
    ProvidedPreparation {
        scope: ContextScope::declared(
            SourceRevision::of("epistesys.cli.prepare.v1\0canonical/no-comparison").digest(),
            SourceRevision::of("epistesys.cli.prepare.v1\0canonical/no-goal-profile").digest(),
            SourceRevision::of("epistesys.cli.prepare.v1\0canonical/no-probes").digest(),
            SourceRevision::of(
                "epistesys.cli.prepare.v1\0declared/controlled-classical-conditions.v1",
            )
            .digest(),
        ),
        authority_revision: AuthorityRevision(0),
        task: command.task,
        logic_profile: LogicProfile::ClassicalPropositionalV1,
        context_limits: ContextLimits {
            max_contexts: 4,
            max_premises: 1024,
            max_edits: 8,
            max_statement_bytes: MAX_PREPARATION_SOURCE_BYTES,
        },
        logical_budget: LogicalLoweringBudget::default(),
    }
}

#[derive(Serialize)]
struct ConditionStructure {
    state: &'static str,
    structural_preference: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    probe_digest: Option<String>,
}
#[derive(Serialize)]
struct ConditionReframe {
    state: &'static str,
    candidate_payload_digest: Option<String>,
    abstract_baseline_digest: Option<String>,
    assignments_checked_each_direction: Option<u16>,
    source_interpretation_verified: bool,
    joint_state: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    abstract_formal_probes_per_row: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    abstract_source_span_binding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    creativity_pending: Option<CreativityPending>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description_profile: Option<ConditionDescription>,
}
#[derive(Serialize)]
struct ConditionDescription {
    profile: &'static str,
    binding: String,
    baseline_bits: u64,
    candidate_bits: u64,
    valuations_checked: u8,
    inverse_scope: &'static str,
}
#[derive(Serialize)]
struct CreativityPending {
    state: &'static str,
    f1_missing_metric_ids: Vec<u16>,
    f2_missing_metric_ids: Vec<u16>,
    total_translation_loss_observed: bool,
}
impl ConditionReframe {
    fn hold() -> Self {
        Self {
            state: "hold",
            candidate_payload_digest: None,
            abstract_baseline_digest: None,
            assignments_checked_each_direction: None,
            source_interpretation_verified: false,
            joint_state: None,
            abstract_formal_probes_per_row: None,
            abstract_source_span_binding: None,
            creativity_pending: None,
            description_profile: None,
        }
    }
}
#[derive(Serialize)]
struct ConditionQuerySummary {
    #[serde(skip_serializing_if = "Option::is_none")]
    condition_reframe: Option<ConditionReframe>,
    #[serde(skip_serializing_if = "Option::is_none")]
    condition_structure: Option<ConditionStructure>,
    schema_version: &'static str,
    status: &'static str,
    reason: Option<String>,
    source_bytes: usize,
    source_digest: String,
    context_interpretation_digest: String,
    program_digest: String,
    condition_span: Option<[usize; 2]>,
    atom_count: usize,
    query_bytes: Option<usize>,
    query_digest: Option<String>,
    solver_executed: bool,
    solver_state: Option<String>,
    satisfiability: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    abstract_sat_model_rechecked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    abstract_sat_model_query_digest: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    finite_asp_stable_models_rechecked: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    finite_asp_query_digest: Option<String>,
    condition_verified: bool,
    authority_created: bool,
    implementation_complete: bool,
}

fn condition_summary(
    current: &PreparedProjection<'_>,
    registry_path: Option<&str>,
    model_recheck: bool,
    asp_recheck: bool,
    reframe: bool,
    view: &ResourceReservationView<'_>,
) -> Result<ConditionQuerySummary, String> {
    let task = current.logical();
    let store = current.context().source_store();
    let mut output = ConditionQuerySummary {
        condition_structure: None,
        condition_reframe: reframe.then(ConditionReframe::hold),
        schema_version: "epistesys-condition-query.v1",
        status: "hold",
        reason: None,
        source_bytes: store.text().len(),
        source_digest: digest_hex(store.id().digest().as_bytes())
            .map_err(|e| format!("canonical_condition_query_digest:{e:?}"))?,
        context_interpretation_digest: digest_hex(
            task.context_revision().interpretation_digest().as_bytes(),
        )
        .map_err(|e| format!("canonical_condition_context_digest:{e:?}"))?,
        program_digest: task.program_ir().legacy_program_digest().to_owned(),
        condition_span: None,
        atom_count: 0,
        query_bytes: None,
        query_digest: None,
        solver_executed: false,
        solver_state: None,
        satisfiability: None,
        abstract_sat_model_rechecked: model_recheck.then_some(false),
        abstract_sat_model_query_digest: None,
        finite_asp_stable_models_rechecked: None,
        finite_asp_query_digest: None,
        condition_verified: false,
        authority_created: false,
        implementation_complete: false,
    };
    let [condition] = task.conditions() else {
        output.reason = Some("requires_one_condition".to_owned());
        return Ok(output);
    };
    match prepare_abstract_condition_satisfiability(
        task,
        condition.formula(),
        AbstractSatisfiabilityInterpretation::FreeBooleanAtoms,
        Default::default(),
        Default::default(),
    ) {
        AbstractSatisfiabilityDecision::Hold(held) => {
            output.reason = Some(format!("{:?}", held.reason()));
        }
        AbstractSatisfiabilityDecision::Prepared(query) => {
            let span = query.condition_span();
            output.status = "prepared";
            output.condition_span = Some([span.start(), span.end()]);
            output.atom_count = query.atom_bindings().len();
            let payload = query.smt_payload();
            let text = std::str::from_utf8(payload)
                .map_err(|_| "canonical_condition_query:InvalidUtf8")?;
            output.query_bytes = Some(payload.len());
            output.query_digest = Some(
                digest_hex(SourceRevision::of(text).digest().as_bytes())
                    .map_err(|e| format!("canonical_condition_query_digest:{e:?}"))?,
            );
            if reframe {
                use lc631_runtime::creative_candidate_bridge::condition_reframe::compare_current;
                if let Ok(report) = compare_current(current, &query, view) {
                    let description_profile = if let Some(description) = report.description_profile
                    {
                        Some(ConditionDescription {
                            profile: "exact_two_opaque_boolean_atoms",
                            binding: digest_hex(description.binding.as_bytes())
                                .map_err(|e| format!("condition_description_binding:{e:?}"))?,
                            baseline_bits: description.baseline_bits,
                            candidate_bits: description.candidate_bits,
                            valuations_checked: description.valuations_checked,
                            inverse_scope: "exact_ordered_atoms_and_connective",
                        })
                    } else {
                        None
                    };
                    output.condition_reframe = Some(ConditionReframe {
                        state: "abstract_equivalent",
                        description_profile,
                        candidate_payload_digest: Some(
                            digest_hex(report.candidate_payload_digest.as_bytes())
                                .map_err(|e| format!("condition_reframe_candidate_digest:{e:?}"))?,
                        ),
                        abstract_baseline_digest: Some(
                            digest_hex(report.abstract_baseline_digest.as_bytes())
                                .map_err(|e| format!("condition_reframe_baseline_digest:{e:?}"))?,
                        ),
                        assignments_checked_each_direction: Some(
                            report.assignments_checked_each_direction,
                        ),
                        source_interpretation_verified: report.source_interpretation_verified,
                        joint_state: report.joint_needs_evidence.then_some("needs_evidence"),
                        abstract_formal_probes_per_row: Some(report.formal_probes),
                        abstract_source_span_binding: Some(
                            digest_hex(report.abstract_source_span_binding.as_bytes())
                                .map_err(|e| format!("condition_span_binding:{e:?}"))?,
                        ),
                        creativity_pending: Some(CreativityPending {
                            state: "no_scalar",
                            f1_missing_metric_ids: report
                                .f1_missing_metrics
                                .iter()
                                .map(|m| *m as u16)
                                .collect(),
                            f2_missing_metric_ids: report
                                .f2_missing_metrics
                                .iter()
                                .map(|m| *m as u16)
                                .collect(),
                            total_translation_loss_observed: false,
                        }),
                    });
                }
            }
            if let Some(path) = registry_path {
                let config = ConfigFile::checked(Path::new(path))
                    .map_err(|e| format!("canonical_condition_registry_path:{e:?}"))?;
                let registry = read_registry_file(config, view)
                    .map_err(|e| format!("canonical_condition_registry:{e:?}"))?;
                let context = current.context().original().state();
                let budget = ExecutionBudget::checked(
                    5000,
                    4096,
                    4096,
                    1024,
                    16,
                    4096,
                    64 * 1024 * 1024,
                    0,
                    65536,
                )
                .map_err(|e| format!("canonical_condition_budget:{e:?}"))?;
                let cwd = std::env::current_dir()
                    .map_err(|e| format!("canonical_condition_cwd:{:?}", e.kind()))?;
                if asp_recheck {
                    output.status = "hold";
                    match query.recheck_finite_asp(registry.registry(), &budget, view, &cwd) {
                        Ok(outcome) => {
                            let report = outcome.report();
                            output.solver_executed =
                                report.process_state() == Some(ProcessRunState::Completed);
                            output.solver_state = Some(format!("{:?}", report.state()));
                            if let Some(count) = outcome.checked_count() {
                                view.check().map_err(|e| {
                                    format!("canonical_condition_asp_current:{e:?}; no_retry")
                                })?;
                                output.finite_asp_stable_models_rechecked = Some(count);
                                output.finite_asp_query_digest =
                                    Some(digest_hex(report.query().as_bytes()).map_err(|e| {
                                        format!(
                                            "canonical_condition_asp_query_digest:{e:?}; no_retry"
                                        )
                                    })?);
                                output.status = "finite_asp_rechecked";
                            } else {
                                output.reason =
                                    Some("no_checked_finite_asp_models_no_retry".to_owned());
                            }
                        }
                        Err(e) => output.reason = Some(format!("finite_asp_hold:{e:?}; no_retry")),
                    }
                    return Ok(output);
                }
                if model_recheck {
                    match query.recheck_native_sat_model(
                        context,
                        registry.registry(),
                        &budget,
                        view,
                        &cwd,
                    ) {
                        Ok(checked) => {
                            checked.check_current(view).map_err(|e| {
                                format!("canonical_condition_model_current:{e:?}; no_retry")
                            })?;
                            let report = checked.observation().report();
                            output.solver_executed =
                                report.process_state() == Some(ProcessRunState::Completed);
                            output.solver_state = Some(format!("{:?}", report.state()));
                            output.satisfiability = Some("sat");
                            output.abstract_sat_model_query_digest =
                                Some(digest_hex(report.query().as_bytes()).map_err(|e| {
                                    format!(
                                        "canonical_condition_model_query_digest:{e:?}; no_retry"
                                    )
                                })?);
                            output.abstract_sat_model_rechecked = Some(true);
                            output.status = "abstract_model_rechecked";
                        }
                        Err(error) => {
                            output.status = "hold";
                            if let Some(report) = error.report() {
                                output.solver_executed =
                                    report.process_state() == Some(ProcessRunState::Completed);
                                output.solver_state = Some(format!("{:?}", report.state()));
                            }
                            output.reason = Some(
                                match error {
                                    AbstractNativeModelError::ContextMismatch => {
                                        "model_context_mismatch"
                                    }
                                    AbstractNativeModelError::ParserLimits(_) => {
                                        "model_parser_limits"
                                    }
                                    AbstractNativeModelError::Store(_) => "model_store_unavailable",
                                    AbstractNativeModelError::Native(_) => {
                                        "no_checked_sat_model_no_retry"
                                    }
                                }
                                .to_owned(),
                            );
                        }
                    }
                    return Ok(output);
                }
                let mut scoped = ScopedSolverStore::with_resources(1, view)
                    .map_err(|e| format!("canonical_condition_store:{e:?}"))?;
                let receipt = scoped.execute(&query, context, Some(context.scope()),
                    registry.registry(), &budget, view, &cwd)
                    .map_err(|e| format!("canonical_condition_native:{e:?}; actual_attempt_may_have_executed_no_retry"))?;
                let report = receipt.report();
                scoped.lookup_current(&query, context, Some(context.scope()), report.invocation_digest(), view)
                    .map_err(|e| format!("canonical_condition_lookup:{e:?}; actual_attempt_may_have_executed_no_retry"))?;
                output.solver_executed = report.process_state() == Some(ProcessRunState::Completed);
                output.solver_state = Some(format!("{:?}", report.state()));
                output.satisfiability = match report.logical_result() {
                    Some(LogicalResult::Satisfiability(Satisfiability::Sat)) => Some("sat"),
                    Some(LogicalResult::Satisfiability(Satisfiability::Unsat)) => Some("unsat"),
                    Some(LogicalResult::Satisfiability(Satisfiability::Unknown)) => Some("unknown"),
                    _ => None,
                };
                output.status = if output
                    .satisfiability
                    .is_some_and(|value| value != "unknown")
                {
                    "solver_reported"
                } else {
                    "hold"
                };
            }
        }
    }
    Ok(output)
}

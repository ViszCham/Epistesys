use serde_json::Value;
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn run(source: &[u8], extra: &[&str]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lc631"))
        .args(["epistesys-solve", "--prompt-stdin", "--condition-query"])
        .args(extra)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(source);
    child.wait_with_output().unwrap()
}

fn decoded(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn actual_cli_exposes_opt_in_structural_preference_only() {
    let source = b"Please verify the result if ready and safe.\r\n";
    let ordinary = decoded(run(source, &[]));
    let measured = decoded(run(source, &["--condition-structure"]));
    assert!(ordinary.get("condition_structure").is_none());
    assert_eq!(measured["source_digest"], ordinary["source_digest"]);
    assert_eq!(measured["query_digest"], ordinary["query_digest"]);
    assert_eq!(
        measured["condition_structure"]["state"], "measured",
        "{measured}"
    );
    assert_eq!(measured["condition_structure"]["structural_preference"], 1);
    let probe_digest = measured["condition_structure"]["probe_digest"]
        .as_str()
        .unwrap();
    assert_eq!(probe_digest.len(), 64);
    let repeat = decoded(run(source, &["--condition-structure"]));
    assert_eq!(repeat["condition_structure"]["probe_digest"], probe_digest);
    for key in [
        "condition_verified",
        "authority_created",
        "implementation_complete",
        "solver_executed",
    ] {
        assert_eq!(measured[key], false);
    }
}

#[test]
fn unsupported_formula_and_solver_combination_do_not_produce_a_preference() {
    let source = b"Please verify the result if ready or safe.";
    let out = decoded(run(source, &["--condition-structure"]));
    assert_eq!(out["condition_structure"]["state"], "hold");
    assert!(out["condition_structure"]["structural_preference"].is_null());
    assert!(out["condition_structure"].get("probe_digest").is_none());
    assert!(!run(
        source,
        &["--condition-structure", "--solver-registry", "not-read"]
    )
    .status
    .success());
}

#[test]
fn real_reframe_is_opt_in_and_preserves_all_abstract_valuations() {
    let source = b"Please verify the result if ready and safe.";
    let ordinary = decoded(run(source, &[]));
    let reframe = decoded(run(source, &["--condition-reframe"]));
    let measured = &reframe["condition_reframe"];
    assert!(ordinary.get("condition_reframe").is_none());
    assert_eq!(reframe["query_digest"], ordinary["query_digest"]);
    assert_eq!(measured["state"], "abstract_equivalent", "{reframe}");
    assert_eq!(measured["assignments_checked_each_direction"], 4);
    assert_eq!(measured["source_interpretation_verified"], false);
    assert_eq!(measured["joint_state"], "needs_evidence");
    assert_eq!(measured["abstract_formal_probes_per_row"], 4);
    assert_eq!(
        measured["abstract_source_span_binding"]
            .as_str()
            .unwrap()
            .len(),
        64
    );
    assert_eq!(measured["creativity_pending"]["state"], "no_scalar");
    assert_eq!(
        measured["creativity_pending"]["f1_missing_metric_ids"]
            .as_array()
            .unwrap()
            .len(),
        5
    );
    assert_eq!(
        measured["creativity_pending"]["f2_missing_metric_ids"]
            .as_array()
            .unwrap()
            .len(),
        19
    );
    assert_eq!(
        measured["creativity_pending"]["total_translation_loss_observed"],
        false
    );
    let revised = decoded(run(
        b"Please verify the result if safe and ready.",
        &["--condition-reframe"],
    ));
    assert_ne!(
        revised["condition_reframe"]["abstract_source_span_binding"],
        measured["abstract_source_span_binding"]
    );
    let description = &measured["description_profile"];
    assert_eq!(description["profile"], "exact_two_opaque_boolean_atoms");
    assert_eq!(description["valuations_checked"], 4);
    assert_eq!(description["binding"].as_str().unwrap().len(), 64);
    assert!(description["baseline_bits"].as_u64().unwrap() > 0);
    assert!(
        description["candidate_bits"].as_u64().unwrap()
            > description["baseline_bits"].as_u64().unwrap()
    );
    assert_ne!(
        revised["condition_reframe"]["description_profile"]["binding"],
        description["binding"]
    );
    assert!(measured.get("recommendation").is_none());
    assert_ne!(
        measured["candidate_payload_digest"],
        measured["abstract_baseline_digest"]
    );
    assert_eq!(
        decoded(run(source, &["--condition-reframe"]))["condition_reframe"],
        *measured
    );
    for key in [
        "condition_verified",
        "authority_created",
        "implementation_complete",
        "solver_executed",
    ] {
        assert_eq!(reframe[key], false);
    }
}

#[test]
fn reframe_does_not_fabricate_candidate_for_atom_or_missing_condition() {
    for source in [
        &b"Please verify the result if ready."[..],
        &b"Please verify the result."[..],
    ] {
        let held = decoded(run(source, &["--condition-reframe"]));
        assert_eq!(held["condition_reframe"]["state"], "hold", "{held}");
        assert!(held["condition_reframe"]["candidate_payload_digest"].is_null());
        assert!(held["condition_reframe"]["joint_state"].is_null());
        assert!(held["condition_reframe"]
            .get("abstract_formal_probes_per_row")
            .is_none());
        assert!(held["condition_reframe"]
            .get("abstract_source_span_binding")
            .is_none());
        assert!(held["condition_reframe"]
            .get("creativity_pending")
            .is_none());
    }
    assert!(!run(
        b"if ready and safe",
        &["--condition-reframe", "--condition-structure"]
    )
    .status
    .success());
    assert!(!run(
        b"if ready and safe",
        &["--condition-reframe", "--solver-registry", "not-read"]
    )
    .status
    .success());
}

#[test]
fn reframe_disjunction_uses_same_bounded_formal_axis_without_creativity_claim() {
    let measured = decoded(run(
        b"Please verify the result if ready or safe.",
        &["--condition-reframe"],
    ));
    let row = &measured["condition_reframe"];
    assert_eq!(row["state"], "abstract_equivalent");
    assert_eq!(row["abstract_formal_probes_per_row"], 4);
    assert_eq!(row["joint_state"], "needs_evidence");
    assert_eq!(row["source_interpretation_verified"], false);
    for key in [
        "creativity_score",
        "total_loss",
        "frontier",
        "recommendation",
    ] {
        assert!(row.get(key).is_none(), "{row}");
    }
}

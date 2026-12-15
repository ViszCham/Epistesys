//! Actual bounded CLI processes; caller-Given finite tuple, never NL/host truth.
use lc631_process_supervisor::{
    required_ram_bytes, run_bounded_with_resources_observed, RunRequest,
};
use lc631_runtime::resource::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    ffi::{OsStr, OsString},
    time::Duration,
};

fn config() -> Value {
    let trace = json!({"times_ns":[0,10,20,30],"values":["true","true","true","true"]});
    let objects = json!({"left":{"min":[0,0],"max":[1,1]},"right":{"min":[3,0],"max":[4,1]}});
    json!({"schema_version":"epistesys-given-tl-tuple.v1","clock_label":"declared-clock","frame_label":"declared-frame","unit":"pixel","declare_identity_map":true,"spatial_probe":"strict_left","root":{"temporal":trace.clone(),"spatial":objects.clone()},"target":{"temporal":trace,"spatial":objects}})
}
fn cli(args: &[&str], input: &[u8]) -> (Option<i32>, String, String) {
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    let environment: Vec<_> = std::env::vars_os().collect();
    let cwd = std::env::current_dir().unwrap();
    let request = RunRequest {
        executable: OsStr::new(env!("CARGO_BIN_EXE_lc631")),
        arguments: &args,
        current_dir: &cwd,
        environment: &environment,
        stdin: Some(input),
        timeout: Duration::from_secs(20),
        stdout_limit: 65536,
        stderr_limit: 16384,
    };
    let ram = required_ram_bytes(&request).unwrap();
    let limits = ResourceLimits::uniform(ram.max(1024 * 1024)).unwrap();
    let broker = ResourceBroker::new(limits).unwrap();
    let mut run = broker
        .begin_run(
            319,
            Digest32::from_bytes([19; 32]),
            limits,
            Deadline::after(Duration::from_secs(25)).unwrap(),
            Cancellation::default(),
        )
        .unwrap();
    let amount = |n| ResourceAmount::checked(n).unwrap();
    let mut reservation = run
        .reserve(&[
            ResourceRequest::new(ResourceKind::Ram, amount(ram)),
            ResourceRequest::new(ResourceKind::Output, amount(81920)),
            ResourceRequest::new(ResourceKind::Child, amount(1)),
            ResourceRequest::new(ResourceKind::Cleanup, amount(1)),
        ])
        .unwrap();
    let result = {
        let view = reservation.lease();
        let observed = run_bounded_with_resources_observed(request, &view).unwrap();
        let out = observed.outcome();
        assert!(
            !observed.cancelled()
                && !out.timed_out
                && !out.stdout_truncated
                && !out.stderr_truncated
        );
        assert!(observed.cleanup_complete());
        (
            out.exit_code,
            String::from_utf8(out.stdout.clone()).unwrap(),
            String::from_utf8(out.stderr.clone()).unwrap(),
        )
    };
    reservation.release_confirmed().unwrap();
    run.close_confirmed().unwrap();
    result
}
fn evaluate(value: &Value) -> Value {
    let raw = value.to_string();
    let (exit, out, err) = cli(&["epistesys-tl-check", "--config-stdin"], raw.as_bytes());
    assert_eq!(exit, Some(0), "{err}");
    serde_json::from_str(&out).unwrap()
}
#[test]
fn tlcx_checked_tl_cli_actual_fixed_tuple_gold_and_raw_source_identity() {
    let mut c = config();
    let raw = format!("  {}\n", c);
    let (exit, out, err) = cli(&["epistesys-tl-check", "--config-stdin"], raw.as_bytes());
    assert_eq!(exit, Some(0), "{err}");
    let v: Value = serde_json::from_str(&out).unwrap();
    let digest: String = Sha256::digest(raw.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(v["source_revision_hex"], digest);
    assert_eq!(v["total"]["lower"], "0");
    assert_eq!(v["total"]["upper"], "0");
    assert_eq!(v["denominator"], 4);
    assert_eq!(v["weights"], json!([1, 3]));
    assert_eq!(v["gates"], json!(["pass", "pass"]));
    assert_eq!(v["actual_temporal_observations"], 2);
    assert_eq!(v["actual_spatial_observations"], 8);
    for field in [
        "authority_created",
        "output_commit_allowed",
        "host_final_bound",
        "source_semantics_verified",
        "verified_eligibility",
    ] {
        assert_eq!(v[field], false, "{field}");
    }
    assert_eq!(v["input_basis"], "given");
    assert_eq!(v["cross_domain_association"], "given_unverified");
    c["target"]["temporal"]["values"] = json!(["false", "false", "false", "false"]);
    let left = c["target"]["spatial"]["left"].clone();
    c["target"]["spatial"]["left"] = c["target"]["spatial"]["right"].clone();
    c["target"]["spatial"]["right"] = left;
    let v = evaluate(&c);
    assert_eq!(v["temporal"]["lower"], "1/4");
    assert_eq!(v["spatial"]["lower"], "1");
    assert_eq!(v["total"]["lower"], "13/16");
    assert_eq!(v["gates"], json!(["fail", "fail"]));
}
#[test]
fn tlcx_checked_tl_cli_unknown_unavailable_and_unsupported_are_not_zero() {
    let mut c = config();
    c["target"]["temporal"]["values"] = json!(["unknown", "unknown", "unknown", "unknown"]);
    let v = evaluate(&c);
    assert_eq!(v["total"]["lower"], "0");
    assert_eq!(v["total"]["upper"], "1/16");
    assert_eq!(v["gates"][0], "needs_evidence");
    c["declare_identity_map"] = json!(false);
    let v = evaluate(&c);
    assert!(v["total"].is_null());
    assert!(v["gaps"][0].as_str().unwrap().contains("Uncalibrated"));
    let mut c = config();
    c["spatial_probe"] = json!("continuous_distance");
    let v = evaluate(&c);
    assert!(v["total"].is_null());
    assert!(v["gaps"][1].as_str().unwrap().contains("Unsupported"));
    assert_eq!(v["denominator"], 4);
    let mut c = config();
    c["target"]["spatial"]["right"] = Value::Null;
    let v = evaluate(&c);
    assert_eq!(v["total"]["upper"], "3/4");
    assert_eq!(v["gates"][1], "needs_evidence");
}
#[test]
fn tlcx_checked_tl_cli_rejects_unbounded_malformed_injected_and_unselected_inputs() {
    for input in [
        b"{".as_slice(),
        b"{}".as_slice(),
        &[0xff, 0xfe],
        &vec![b' '; 16385],
    ] {
        let (exit, out, _) = cli(&["epistesys-tl-check", "--config-stdin"], input);
        assert!(exit.is_some_and(|c| c != 0));
        assert!(out.is_empty());
    }
    for field in [
        "weights",
        "mask",
        "total_loss",
        "hard_gate",
        "authority_created",
    ] {
        let mut c = config();
        c[field] = json!(true);
        let (exit, out, _) = cli(
            &["epistesys-tl-check", "--config-stdin"],
            c.to_string().as_bytes(),
        );
        assert!(exit.is_some_and(|c| c != 0), "{field}");
        assert!(out.is_empty());
    }
    for args in [
        vec!["epistesys-tl-check"],
        vec!["epistesys-tl-check", "--config-stdin", "--config-stdin"],
        vec!["epistesys-tl-check", "--prompt-stdin"],
    ] {
        let (exit, _, _) = cli(&args, config().to_string().as_bytes());
        assert!(exit.is_some_and(|c| c != 0));
    }
    for mutation in 0..4 {
        let mut c = config();
        match mutation {
            0 => c["root"]["temporal"]["times_ns"] = json!([0, 0, 1, 2]),
            1 => c["target"]["temporal"]["values"] = json!(["true"]),
            2 => c["target"]["spatial"]["left"]["min"] = json!([2, 2]),
            _ => c["clock_label"] = json!("x".repeat(129)),
        };
        let (exit, out, _) = cli(
            &["epistesys-tl-check", "--config-stdin"],
            c.to_string().as_bytes(),
        );
        assert!(exit.is_some_and(|c| c != 0), "mutation{mutation}");
        assert!(out.is_empty());
    }
}

const CREATIVITY_ARGS: [&str; 3] = [
    "epistesys-tl-check",
    "--config-stdin",
    "--observe-creativity",
];

fn creativity(config: &Value) -> Value {
    let (exit, out, err) = cli(&CREATIVITY_ARGS, config.to_string().as_bytes());
    assert_eq!(exit, Some(0), "{err}");
    serde_json::from_str(&out).unwrap()
}

#[test]
fn tlcx_tl_creativity_observes_only_exact_same_tuple_evidence() {
    let mut c = config();
    assert!(evaluate(&c).get("creativity_observation").is_none());
    let v = creativity(&c);
    let exact = &v["creativity_observation"];
    assert_eq!(exact["profile"], "given_same_tuple_exact_tl.v1");
    assert_eq!(exact["translation_loss_exact"]["lower"], "0");
    assert_eq!(exact["score_state"], "no_scalar");
    assert_eq!(exact["f1_missing_metric_ids"].as_array().unwrap().len(), 5);
    assert_eq!(exact["f2_missing_metric_ids"].as_array().unwrap().len(), 19);

    c["target"]["temporal"]["values"] = json!(["false", "false", "false", "false"]);
    let different = creativity(&c);
    assert_ne!(different["root_plan_digest_hex"], v["root_plan_digest_hex"]);
    assert_eq!(
        different["creativity_observation"]["temporal_loss_exact"]["lower"],
        "1/4"
    );
    assert_eq!(
        different["creativity_observation"]["translation_loss_exact"]["lower"],
        "1/16"
    );

    c["target"]["spatial"]["right"] = Value::Null;
    let observed = creativity(&c);
    let partial = &observed["creativity_observation"];
    assert_eq!(partial["temporal_loss_exact"]["lower"], "1/4");
    assert!(partial["spatial_loss_exact"].is_null());
    assert!(partial["translation_loss_exact"].is_null());
    assert!(
        !observed["total"].is_null(),
        "legacy conservative bound remains available"
    );
    assert_eq!(partial["score_state"], "no_scalar");

    c["creativity_observation"] = exact.clone();
    let (exit, out, _) = cli(&CREATIVITY_ARGS, c.to_string().as_bytes());
    assert_eq!(exit, Some(2));
    assert!(out.is_empty());
}

#[test]
fn tlcx_tl_creativity_cancelled_child_emits_no_observation() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    let mut child = Command::new(env!("CARGO_BIN_EXE_lc631"))
        .args(CREATIVITY_ARGS)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    // Withhold EOF so cancellation happens before the bounded input can be admitted.
    let written = input.write_all(config().to_string().as_bytes());
    child.kill().unwrap();
    drop(input);
    let result = child.wait_with_output().unwrap();
    written.unwrap();
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
}

fn product_config() -> Value {
    json!({
        "schema_version":"epistesys-given-product-score.v1",
        "tuple":config(),"atom":"active","baseline":"atom","candidate":"atom","reference":"atom",
        "weights":{"f1":([1; 6]),"f2":([1; 8]),"structural":([1; 5]),"reorganization":([1; 4]),
            "utility":([1; 4]),"sigma_bits":32,"match_scale_bits":32,"precision":32}
    })
}
fn product(value: &Value) -> Value {
    let (exit, out, err) = cli(
        &["epistesys-product-score", "--config-stdin"],
        value.to_string().as_bytes(),
    );
    assert_eq!(exit, Some(0), "{err}");
    serde_json::from_str(&out).unwrap()
}
#[test]
fn actual_product_score_routes_live_preservation_and_declines_missing_leaves() {
    let mut input = product_config();
    let value = product(&input);
    assert_eq!(value["source_semantics_verified"], false);
    assert_eq!(value["authority_created"], false);
    assert_eq!(value["gates"], json!(["Pass", "Pass"]));
    assert_eq!(value["f1"]["state"], "no_scalar");
    assert_eq!(value["f2"]["state"], "no_scalar");
    assert_eq!(value["f1"]["missing"].as_array().unwrap().len(), 4);
    assert_eq!(value["f2"]["missing"].as_array().unwrap().len(), 15);
    assert!(value["recommendation"].is_null());
    let observation = &value["observation"];
    assert_eq!(observation["reconstructed_exactly"], true);
    assert_eq!(
        observation["translation_loss"],
        json!({"lower":"0","upper":"0"})
    );
    assert_eq!(observation["counterexample_risk"]["interval"]["lower"], "0");
    assert!(observation["baseline_bits"].as_u64().unwrap() > 0);
    assert_eq!(observation["candidate_bits"], observation["baseline_bits"]);

    input["optional_boolean_probe"] = json!(true);
    let with_optional = product(&input);
    assert_eq!(with_optional["f1"]["missing"].as_array().unwrap().len(), 3);
    assert_eq!(with_optional["f2"]["missing"].as_array().unwrap().len(), 14);
    assert_eq!(
        with_optional["observation"]["optional_semantic_distance"],
        json!({"lower":"0","upper":"0"})
    );
    input["construction_archive"] = json!(["atom", "not_atom"]);
    let archived = product(&input);
    assert_eq!(archived["f1"]["missing"].as_array().unwrap().len(), 2);
    assert_eq!(archived["f2"]["missing"].as_array().unwrap().len(), 14);
    input["mutable_context"] = json!([
        {"fact":"shared","baseline":true,"candidate":true},
        {"fact":"additional","baseline":false,"candidate":true}
    ]);
    let context = product(&input);
    assert_eq!(context["f1"]["missing"].as_array().unwrap().len(), 1);
    assert_eq!(context["f2"], archived["f2"]);
    input.as_object_mut().unwrap().remove("mutable_context");
    input
        .as_object_mut()
        .unwrap()
        .remove("construction_archive");
    input["candidate"] = json!("not_atom");
    let changed = product(&input);
    assert_eq!(
        changed["observation"]["counterexample_risk"]["interval"]["lower"],
        "1"
    );
    assert_ne!(
        changed["observation"]["candidate_bits"],
        observation["candidate_bits"]
    );
    assert_eq!(changed["f2"]["missing"].as_array().unwrap().len(), 16);
    assert_eq!(
        changed["observation"]["optional_semantic_distance"],
        json!({"lower":"1","upper":"1"})
    );

    input["candidate"] = json!("true");
    let halfway = product(&input);
    assert_eq!(
        halfway["observation"]["optional_semantic_distance"],
        json!({"lower":"1/2","upper":"1/2"})
    );

    input["tuple"]["target"]["temporal"]["values"][0] = json!("false");
    let value = product(&input);
    assert_eq!(value["f1"]["state"], "preservation_blocked");
    assert_eq!(value["f2"]["state"], "preservation_blocked");
    assert!(value["observation"]["optional_semantic_distance"].is_null());
}
#[test]
fn declared_bridge_executes_both_directions_and_admits_finite_f1() {
    let mut input = product_config();
    input["optional_boolean_probe"] = json!(true);
    input["construction_archive"] = json!(["atom"]);
    input["mutable_context"] = json!([]);
    input["boolean_bridge"] = json!({"invert_forward":false,"invert_inverse":false});
    let exact = product(&input);
    assert_eq!(exact["f1"]["state"], "declared_uncalibrated_arithmetic");
    assert_eq!(exact["f1"]["lower"], "1");
    assert_eq!(exact["f1"]["upper"], "1");
    assert_eq!(exact["f1"]["includes_estimates"], false);
    assert_eq!(exact["f2"]["state"], "no_scalar");
    assert_eq!(exact["f2"]["missing"].as_array().unwrap().len(), 13);
    input["fixed_framework_probe"] = json!(true);
    let with_framework = product(&input);
    assert_eq!(with_framework["f1"], exact["f1"]);
    assert_eq!(
        with_framework["f2"]["missing"].as_array().unwrap().len(),
        12
    );
    assert_eq!(with_framework["f2"]["state"], "no_scalar");
    let mut no_bridge = input.clone();
    no_bridge.as_object_mut().unwrap().remove("boolean_bridge");
    assert_eq!(
        product(&no_bridge)["f2"]["missing"]
            .as_array()
            .unwrap()
            .len(),
        14
    );
    input["boolean_bridge"]["invert_forward"] = json!(true);
    let blocked = product(&input);
    assert_eq!(blocked["f1"]["state"], "compatibility_blocked");
    assert_eq!(blocked["f2"]["state"], "compatibility_blocked");
    input["boolean_bridge"]["invert_inverse"] = json!(true);
    let valid_reversible_incompatible_use = product(&input);
    assert_eq!(valid_reversible_incompatible_use["f1"]["lower"], "0");
    assert_eq!(valid_reversible_incompatible_use["f1"]["upper"], "0");
}

#[test]
fn coverage_compares_complete_solutions_to_a_separate_declared_goal() {
    let mut input = product_config();
    input["candidate"] = json!("not_atom");
    assert!(product(&input)["observation"]["coverage_gain"].is_null());
    for (goal, gain) in [("atom", "-1"), ("not_atom", "1"), ("true", "0")] {
        input["coverage_goal"] = json!(goal);
        let score = product(&input);
        assert_eq!(
            score["observation"]["coverage_gain"],
            json!({"lower":gain,"upper":gain})
        );
        assert_eq!(
            score["observation"]["counterexample_risk"]["interval"]["lower"],
            "1"
        );
        assert_eq!(score["f2"]["state"], "no_scalar");
    }
}

#[test]
fn redundancy_observer_is_opt_in_and_accepts_repeated_assertion() {
    let mut input = product_config();
    input["candidate"] = json!("repeated_atom");
    let absent = product(&input);
    input["redundancy_probe"] = json!(true);
    let measured = product(&input);
    assert_eq!(
        measured["observation"]["counterexample_risk"]["interval"]["lower"],
        "0"
    );
    assert_eq!(
        absent["f2"]["missing"].as_array().unwrap().len(),
        1 + measured["f2"]["missing"].as_array().unwrap().len()
    );
}

#[test]
fn finite_f2_combines_observed_leaves_and_reports_soft_legacy_separately() {
    let mut input = product_config();
    input["optional_boolean_probe"] = json!(true);
    input["boolean_bridge"] = json!({"invert_forward":false,"invert_inverse":false});
    input["fixed_framework_probe"] = json!(true);
    input["coverage_goal"] = json!("atom");
    input["redundancy_probe"] = json!(true);
    let before = product(&input);
    assert_eq!(before["f2"]["missing"].as_array().unwrap().len(), 10);
    assert!(before["observation"]["optional_legacy_candidate_failure"].is_null());
    input["optional_legacy"] = json!([true, true]);
    let after = product(&input);
    let half = json!({"lower":"1/2","upper":"1/2"});
    assert_eq!(after["f2"]["missing"].as_array().unwrap().len(), 9);
    assert_eq!(
        after["observation"]["optional_legacy_baseline_failure"],
        half
    );
    assert_eq!(
        after["observation"]["optional_legacy_candidate_failure"],
        half
    );
    input["migration_graph"] = json!({
        "kappa_steps": 5,
        "edges": [{"steps":2},{"steps":8},"excluded",{"steps":3},"excluded","excluded"]
    });
    input["solve_goal"] = json!([true, true]);
    let all = product(&input);
    assert_eq!(all["f2"]["state"], "no_scalar");
    assert_eq!(all["f2"]["missing"].as_array().unwrap().len(), 7);
    assert_eq!(
        all["observation"]["migration_cost"]["interval"]["lower"],
        "1/2"
    );
    input["circuit_design"] = json!({"outputs":[false,true],"max_gates":0});
    let with_design = product(&input);
    assert_eq!(with_design["f2"]["missing"].as_array().unwrap().len(), 6);
    input["explanation_goal"] = json!("atom");
    let with_explanation = product(&input);
    assert_eq!(
        with_explanation["f2"]["missing"].as_array().unwrap().len(),
        5
    );
    input["reframe_goal"] = json!([false, true]);
    let with_reframe = product(&input);
    assert_eq!(with_reframe["f2"]["missing"].as_array().unwrap().len(), 4);
    input["bridge_actions"] = json!(["release", "engage"]);
    let with_bridge = product(&input);
    assert_eq!(with_bridge["f2"]["missing"].as_array().unwrap().len(), 3);
    input["rebind_goal"] = json!([false, true]);
    let with_rebind = product(&input);
    assert_eq!(with_rebind["f2"]["missing"].as_array().unwrap().len(), 2);
    input["transfer_goal"] = json!([false, true, true, false]);
    let with_transfer = product(&input);
    assert_eq!(with_transfer["f2"]["missing"].as_array().unwrap().len(), 1);
    input["prediction_replay_labels"] = json!([false, true]);
    let complete = product(&input);
    let (exit, out, err) = cli(
        &["lc631-dgcl-run", "--finite-product-score", "--config-stdin"],
        input.to_string().as_bytes(),
    );
    assert_eq!(exit, Some(0), "{err}");
    assert_eq!(serde_json::from_str::<Value>(&out).unwrap(), complete);
    let (exit, out, err) = cli(
        &["lc631-dgcl-run", "--finite-product-score", "--prompt-stdin"],
        input.to_string().as_bytes(),
    );
    assert_ne!(exit, Some(0));
    assert!(out.is_empty());
    assert!(err.contains("product_score_expected_config_stdin"), "{err}");
    assert_eq!(
        complete["f2"]["state"], "declared_uncalibrated_arithmetic",
        "{complete}"
    );
    assert_eq!(
        complete["observation"]["prediction_replay_gain"],
        json!({"lower":"0","upper":"0"})
    );
    input["prediction_replay_labels"] = json!([false, null]);
    let unobserved = product(&input);
    assert!(unobserved["observation"]["prediction_replay_gain"].is_null());
    assert_eq!(unobserved["f2"]["state"], "no_scalar");

    input["optional_legacy"] = json!([null, null]);
    let (exit, _, err) = cli(
        &["epistesys-product-score", "--config-stdin"],
        input.to_string().as_bytes(),
    );
    assert_ne!(exit, Some(0));
    assert!(err.contains("empty_optional_legacy_suite"), "{err}");
}

#[test]
fn solve_checks_a_real_witness_against_root_feasibility_at_equal_budget() {
    let mut input = product_config();
    input["candidate"] = json!("not_atom");
    input["solve_goal"] = json!([true, false]);
    assert!(product(&input)["observation"]["solve_gain"].is_null());
    input["boolean_bridge"] = json!({"invert_forward":false,"invert_inverse":false});
    for (goal, gain) in [
        ([true, false], "1"),
        ([false, true], "-1"),
        ([true, true], "0"),
    ] {
        input["solve_goal"] = json!(goal);
        assert_eq!(
            product(&input)["observation"]["solve_gain"],
            json!({"lower":gain,"upper":gain})
        );
    }
    input["solve_goal"] = json!([false, true]);
    input["boolean_bridge"] = json!({"invert_forward":true,"invert_inverse":true});
    let inverted = product(&input);
    assert_eq!(
        inverted["observation"]["solve_gain"],
        json!({"lower":"0","upper":"0"})
    );
    input["candidate"] = json!("false");
    let absent_witness = product(&input);
    assert_eq!(
        absent_witness["observation"]["solve_gain"],
        json!({"lower":"-1","upper":"-1"})
    );
    input["solve_goal"] = json!([false, false]);
    let (exit, _, err) = cli(
        &["epistesys-product-score", "--config-stdin"],
        input.to_string().as_bytes(),
    );
    assert_ne!(exit, Some(0));
    assert!(err.contains("empty_solve_feasible_set"), "{err}");
}

#[test]
fn transfer_executes_a_distinct_two_input_validation_query() {
    let mut input = product_config();
    input["candidate"] = json!("not_atom");
    assert!(product(&input)["observation"]["transfer_gain"].is_null());
    for (goal, gain) in [
        ([false, true, true, false], "-1"),
        ([true, false, false, true], "1"),
        ([false, false, false, true], "0"),
    ] {
        input["transfer_goal"] = json!(goal);
        assert_eq!(
            product(&input)["observation"]["transfer_gain"],
            json!({"lower":gain,"upper":gain})
        );
    }
    input["transfer_goal"] = json!([false, false, true, true]);
    let (exit, _, error) = cli(
        &["epistesys-product-score", "--config-stdin"],
        input.to_string().as_bytes(),
    );
    assert_ne!(exit, Some(0));
    assert!(
        error.contains("transfer_goal_requires_two_inputs"),
        "{error}"
    );
}

#[test]
fn rebind_requires_changed_role_with_useful_map_back() {
    let mut input = product_config();
    input["rebind_goal"] = json!([false, true]);
    assert!(product(&input)["observation"]["rebind_fraction"].is_null());
    input["candidate"] = json!("repeated_atom");
    input["boolean_bridge"] = json!({"invert_forward":false,"invert_inverse":false});
    let value = |n| json!({"lower":n,"upper":n});
    assert_eq!(
        product(&input)["observation"]["rebind_fraction"],
        value("0")
    );
    input["boolean_bridge"] = json!({"invert_forward":true,"invert_inverse":true});
    input["candidate"] = json!("not_atom");
    assert_eq!(
        product(&input)["observation"]["rebind_fraction"],
        value("1")
    );
    input["rebind_goal"] = json!([false, false]);
    assert_eq!(
        product(&input)["observation"]["rebind_fraction"],
        value("0")
    );
    input["candidate"] = json!("false");
    assert_eq!(
        product(&input)["observation"]["rebind_fraction"],
        value("0")
    );
}

#[test]
fn bridge_compares_typed_control_actions_and_not_edge_presence() {
    let mut input = product_config();
    input["baseline"] = json!("not_atom");
    input["candidate"] = json!("not_atom");
    input["bridge_actions"] = json!(["release", "engage"]);
    assert!(product(&input)["observation"]["bridge_gain"].is_null());
    input["boolean_bridge"] = json!({"invert_forward":false,"invert_inverse":false});
    assert_eq!(
        product(&input)["observation"]["bridge_gain"],
        json!({"lower":"0","upper":"0"})
    );
    input["boolean_bridge"] = json!({"invert_forward":true,"invert_inverse":true});
    assert_eq!(
        product(&input)["observation"]["bridge_gain"],
        json!({"lower":"1","upper":"1"})
    );
    input["bridge_actions"] = json!(["engage", "release"]);
    assert_eq!(
        product(&input)["observation"]["bridge_gain"],
        json!({"lower":"-1","upper":"-1"})
    );
    input["boolean_bridge"]["invert_inverse"] = json!(false);
    let blocked = product(&input);
    assert_eq!(blocked["f2"]["state"], "compatibility_blocked");
    assert!(blocked["observation"]["bridge_gain"].is_null());
}

#[test]
fn reframe_requires_actual_frame_change_and_same_root_query() {
    let mut input = product_config();
    input["baseline"] = json!("not_atom");
    input["candidate"] = json!("not_atom");
    input["reframe_goal"] = json!([false, true]);
    assert!(product(&input)["observation"]["reframe_gain"].is_null());
    input["boolean_bridge"] = json!({"invert_forward":false,"invert_inverse":false});
    assert_eq!(
        product(&input)["observation"]["reframe_gain"],
        json!({"lower":"0","upper":"0"})
    );
    input["boolean_bridge"] = json!({"invert_forward":true,"invert_inverse":true});
    assert_eq!(
        product(&input)["observation"]["reframe_gain"],
        json!({"lower":"1","upper":"1"})
    );
    input["reframe_goal"] = json!([true, true]);
    assert_eq!(
        product(&input)["observation"]["reframe_gain"],
        json!({"lower":"1/2","upper":"1/2"})
    );
    input["candidate"] = json!("true");
    assert_eq!(
        product(&input)["observation"]["reframe_gain"],
        json!({"lower":"0","upper":"0"})
    );
    input["boolean_bridge"]["invert_inverse"] = json!(false);
    assert!(product(&input)["observation"]["reframe_gain"].is_null());
}

#[test]
fn explanation_requires_valid_derivation_not_only_the_declared_conclusion() {
    let mut input = product_config();
    assert!(product(&input)["observation"]["explain_gain"].is_null());
    input["baseline"] = json!("repeated_atom");
    input["explanation_goal"] = json!("atom");
    assert_eq!(
        product(&input)["observation"]["explain_gain"],
        json!({"lower":"1","upper":"1"})
    );
    input["explanation_goal"] = json!("repeated_atom");
    assert_eq!(
        product(&input)["observation"]["explain_gain"],
        json!({"lower":"-1","upper":"-1"})
    );
    input["candidate"] = json!("not_atom");
    input["explanation_goal"] = json!("not_atom");
    assert_eq!(
        product(&input)["observation"]["explain_gain"],
        json!({"lower":"0","upper":"0"})
    );
}

#[test]
fn circuit_design_checks_function_and_gate_constraint() {
    let mut input = product_config();
    input["baseline"] = json!("repeated_atom");
    assert!(product(&input)["observation"]["design_gain"].is_null());
    input["circuit_design"] = json!({"outputs":[false,true],"max_gates":0});
    let score = product(&input);
    assert_eq!(
        score["observation"]["design_gain"],
        json!({"lower":"1","upper":"1"})
    );
    input["circuit_design"]["max_gates"] = json!(1);
    assert_eq!(
        product(&input)["observation"]["design_gain"],
        json!({"lower":"0","upper":"0"})
    );
    input["candidate"] = json!("false");
    assert_eq!(
        product(&input)["observation"]["design_gain"],
        json!({"lower":"-1","upper":"-1"})
    );
    input["circuit_design"]["max_gates"] = json!(33);
    let (exit, _, error) = cli(
        &["epistesys-product-score", "--config-stdin"],
        input.to_string().as_bytes(),
    );
    assert_ne!(exit, Some(0));
    assert!(error.contains("circuit_design_gate_limit"), "{error}");
}

#[test]
fn migration_cost_uses_native_minimum_path_and_does_not_guess_open_graphs() {
    let mut input = product_config();
    assert!(product(&input)["observation"]["migration_cost"].is_null());
    input["migration_graph"] = json!({
        "kappa_steps": 5,
        "edges": [{"steps":2},{"steps":8},"excluded",{"steps":3},"excluded","excluded"]
    });
    let connected = product(&input);
    assert_eq!(
        connected["observation"]["migration_cost"],
        json!({"path":"Connected","interval":{"lower":"1/2","upper":"1/2"}})
    );
    assert_eq!(connected["f2"]["missing"].as_array().unwrap().len(), 14);
    input["migration_graph"]["edges"] =
        json!(["excluded", "excluded", "excluded", "excluded", "excluded", "excluded"]);
    assert_eq!(
        product(&input)["observation"]["migration_cost"],
        json!({"path":"Disconnected","interval":{"lower":"1","upper":"1"}})
    );
    input["migration_graph"]["edges"][0] = json!("unknown");
    let open = product(&input);
    assert_eq!(
        open["observation"]["migration_cost"],
        json!({"path":"Unresolved","interval":null})
    );
    assert_eq!(open["f2"]["unmeasured"].as_array().unwrap().len(), 1);
    // Even a known direct edge cannot make an open registry exact: the
    // unknown leg could supply a cheaper route.
    input["migration_graph"]["edges"][1] = json!({"steps": 8});
    assert_eq!(
        product(&input)["observation"]["migration_cost"],
        json!({"path":"Unresolved","interval":null})
    );
    input["migration_graph"]["edges"][0] = json!("excluded");
    input["migration_graph"]["edges"][1] = json!({"steps": 0});
    assert_eq!(
        product(&input)["observation"]["migration_cost"],
        json!({"path":"Connected","interval":{"lower":"0","upper":"0"}})
    );
    input["boolean_bridge"] = json!({"invert_forward":true,"invert_inverse":false});
    let blocked = product(&input);
    assert_eq!(blocked["f2"]["state"], "compatibility_blocked");
    assert!(blocked["observation"]["migration_cost"].is_null());
    input["migration_graph"]["kappa_steps"] = json!(0);
    let (exit, _, error) = cli(
        &["epistesys-product-score", "--config-stdin"],
        input.to_string().as_bytes(),
    );
    assert_ne!(exit, Some(0));
    assert!(error.contains("InvalidKappa"), "{error}");
}
#[test]
fn product_score_rejects_caller_supplied_evidence_and_requires_weights() {
    let mut input = product_config();
    input["counterexample_risk"] = json!(0);
    let run = |input: &Value| {
        cli(
            &["epistesys-product-score", "--config-stdin"],
            input.to_string().as_bytes(),
        )
    };
    let (status, out, error) = run(&input);
    assert_eq!(status, Some(2));
    assert!(out.is_empty());
    assert!(error.contains("unknown field"));
    input.as_object_mut().unwrap().remove("counterexample_risk");
    input.as_object_mut().unwrap().remove("weights");
    let (status, out, error) = run(&input);
    assert_eq!(status, Some(2));
    assert!(out.is_empty());
    assert!(error.contains("weights"));
}

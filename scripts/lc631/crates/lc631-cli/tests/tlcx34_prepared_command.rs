//! Plain CLI subprocess tests; embedding run_io remains an explicit legacy diagnostic.
use lc631_process_supervisor::{
    required_ram_bytes, run_bounded_with_resources_observed, RunRequest,
};
use lc631_runtime::resource::{
    Cancellation, Deadline, Digest32, ResourceAmount, ResourceBroker, ResourceKind, ResourceLimits,
    ResourceRequest,
};
use serde_json::Value;
use std::ffi::{OsStr, OsString};
use std::time::Duration;

struct Output {
    exit_code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn cli(arguments: &[&str], input: &[u8]) -> Output {
    const STDOUT: usize = 64 * 1024;
    const STDERR: usize = 16 * 1024;
    let arguments: Vec<OsString> = arguments
        .iter()
        .map(|argument| OsString::from(*argument))
        .collect();
    // Caller-owned test transport only. Environment values are never logged.
    let environment: Vec<_> = std::env::vars_os().collect();
    let current_dir = std::env::current_dir().unwrap();
    let request = RunRequest {
        executable: OsStr::new(env!("CARGO_BIN_EXE_lc631")),
        arguments: &arguments,
        current_dir: &current_dir,
        environment: &environment,
        stdin: Some(input),
        timeout: Duration::from_secs(20),
        stdout_limit: STDOUT,
        stderr_limit: STDERR,
    };
    let ram = required_ram_bytes(&request).unwrap();
    let output = (STDOUT + STDERR) as u64;
    let limits = ResourceLimits::uniform(ram.max(output).max(1024 * 1024)).unwrap();
    let broker = ResourceBroker::new(limits).unwrap();
    let mut run = broker
        .begin_run(
            1,
            Digest32::from_bytes([34; 32]),
            limits,
            Deadline::after(Duration::from_secs(25)).unwrap(),
            Cancellation::default(),
        )
        .unwrap();
    let amount = |n| ResourceAmount::checked(n).unwrap();
    let mut reservation = run
        .reserve(&[
            ResourceRequest::new(ResourceKind::Ram, amount(ram)),
            ResourceRequest::new(ResourceKind::Output, amount(output)),
            ResourceRequest::new(ResourceKind::Child, amount(1)),
            ResourceRequest::new(ResourceKind::Cleanup, amount(1)),
        ])
        .unwrap();
    let captured = {
        let view = reservation.lease();
        let observed = run_bounded_with_resources_observed(request, &view).unwrap();
        let outcome = observed.outcome();
        assert!(!observed.cancelled() && !outcome.timed_out);
        assert!(!outcome.stdout_truncated && !outcome.stderr_truncated);
        assert!(
            observed.cleanup_complete(),
            "supervisor did not observe complete process/pipe cleanup"
        );
        // Bounded copies are caller-owned test artifacts, outside child claims.
        Output {
            exit_code: outcome.exit_code,
            stdout: outcome.stdout.clone(),
            stderr: outcome.stderr.clone(),
        }
    };
    reservation.release_confirmed().unwrap();
    run.close_confirmed().unwrap();
    captured
}
fn summary(output: &Output) -> Value {
    assert!(
        output.exit_code == Some(0),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stdout.len() <= 64 * 1024);
    let value: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["schema_version"], "epistesys-canonical-summary.v1");
    for key in [
        "implementation_complete",
        "authority_created",
        "host_delivery_observed",
    ] {
        assert_eq!(value[key], false);
    }
    assert!(value.get("pipeline").is_none());
    assert!(value.get("payload").is_none());
    assert!(value.get("recommendation").is_none());
    assert_eq!(value.as_object().unwrap().len(), 9);
    value
}
fn errors(output: &Output) -> String {
    assert!(output.exit_code.is_some_and(|code| code != 0));
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!text.contains("epistesys-canonical-summary.v1"));
    assert!(!text.contains("\"pipeline\""));
    text
}

#[test]
fn single_condition_projects_without_resolving_its_truth() {
    let source = "Please verify the result if ready.";
    let args = ["epistesys-solve", "--prompt-stdin", "--condition-query"];
    let out = cli(&args, source.as_bytes());
    assert_eq!(out.exit_code, Some(0), "{:?}", out.stderr);
    let value: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(value["schema_version"], "epistesys-condition-query.v1");
    assert_eq!(value["status"], "prepared");
    assert_eq!(value["source_bytes"], source.len());
    assert_eq!(
        value["source_digest"],
        "672b6bee68faec388e1f036869b44e70ff885e8ca35903547446351ad9b1e77c"
    );
    assert_eq!(value["atom_count"], 1);
    assert!(value["query_bytes"].as_u64().unwrap() > 0);
    for key in [
        "context_interpretation_digest",
        "program_digest",
        "query_digest",
    ] {
        let digest = value[key].as_str().unwrap();
        let hex = digest.strip_prefix("sha256:").unwrap_or(digest);
        assert_eq!(hex.len(), 64);
        assert!(hex.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }
    assert_eq!(value["solver_executed"], false);
    assert_eq!(value["condition_verified"], false);
    assert_eq!(value["authority_created"], false);
    assert_eq!(value["implementation_complete"], false);
    let changed = "Please verify the result if ready.\r\n注記";
    let changed_out = cli(&args, changed.as_bytes());
    assert_eq!(changed_out.exit_code, Some(0));
    let changed_value: Value = serde_json::from_slice(&changed_out.stdout).unwrap();
    assert_eq!(changed_value["source_bytes"], changed.len());
    assert_ne!(changed_value["source_digest"], value["source_digest"]);
    let span = value["condition_span"].as_array().unwrap();
    let start = span[0].as_u64().unwrap() as usize;
    let end = span[1].as_u64().unwrap() as usize;
    assert!(source[start..end].contains("ready"));
    let ja = "テストが成功した場合のみ公開してください。\r\n";
    let ja_out = cli(&args, ja.as_bytes());
    assert_eq!(ja_out.exit_code, Some(0));
    let ja_value: Value = serde_json::from_slice(&ja_out.stdout).unwrap();
    assert_eq!(ja_value["status"], "prepared");
    assert_eq!(ja_value["condition_verified"], false);
    assert_eq!(ja_value["source_bytes"], ja.len());
    let ja_span = ja_value["condition_span"].as_array().unwrap();
    let lo = ja_span[0].as_u64().unwrap() as usize;
    let hi = ja_span[1].as_u64().unwrap() as usize;
    assert!(ja[lo..hi].contains("成功"));
    errors(&cli(&args, &[0xff]));
    errors(&cli(&args, &vec![b'a'; 16 * 1024 + 1]));
    errors(&cli(
        &[
            "epistesys-solve",
            "--condition-query",
            "--prompt-stdin",
            "--task",
            "coding",
        ],
        b"Please verify the result if ready.",
    ));
    let cut = cli(&args, b"Please verify the result.");
    assert_eq!(cut.exit_code, Some(0));
    let held: Value = serde_json::from_slice(&cut.stdout).unwrap();
    assert_eq!(held["status"], "hold");
    assert!(held["query_bytes"].is_null());
    assert!(held["query_digest"].is_null());
    assert_ne!(held["source_digest"], value["source_digest"]);
    errors(&cli(
        &[
            "epistesys-solve",
            "--prompt-stdin",
            "--condition-query",
            "--condition-query",
        ],
        b"input",
    ));
}

#[test]
fn tlcx34_production_cli_uses_actual_preparation_clarify_without_legacy_placeholder() {
    let output = cli(
        &[
            "epistesys-solve",
            "--prompt",
            "Please verify the result if ready.",
            "--task",
            "coding",
        ],
        &[],
    );
    let value = summary(&output);
    assert_eq!(value["status"], "clarify");
    assert!(value["missing_stage"].is_null());
    assert_eq!(value["task"], "coding");
    assert!(!String::from_utf8_lossy(&output.stdout).contains("context_lowering"));
}

#[test]
fn tlcx34_production_cli_stdin_preserves_exact_utf8_bytes_and_digest() {
    let source = "日本語🙂 exact\r\n最後\n";
    let output = cli(
        &["epistesys-solve", "--prompt-stdin", "--task", "explanation"],
        source.as_bytes(),
    );
    let value = summary(&output);
    assert_eq!(value["source_bytes"], source.len());
    assert_eq!(
        value["source_digest"],
        // Independent .NET SHA-256 over the exact 28 UTF-8 bytes, including CRLF.
        "6233a0d8ef9458d24726dad16dc543a61a68b427b3275721a48dc580131f1e61"
    );
    assert_eq!(value["task"], "explanation");
    assert!(!String::from_utf8_lossy(&output.stdout).contains("日本語"));
}

#[test]
fn tlcx34_production_cli_explicit_preparation_source_limit_never_falls_back() {
    let source = "a".repeat(16 * 1024 + 1);
    let literal = cli(&["epistesys-solve", "--prompt", &source], &[]);
    assert!(errors(&literal).contains("SourceLimit"));
    let stdin = cli(&["epistesys-solve", "--prompt-stdin"], source.as_bytes());
    assert!(errors(&stdin).contains("SourceLimit"));
}

#[test]
fn tlcx34_production_cli_invalid_utf8_stdin_is_an_error_without_fallback() {
    let output = cli(&["epistesys-solve", "--prompt-stdin"], &[0xff, 0xfe]);
    assert!(errors(&output).contains("InvalidUtf8"));
}

#[test]
fn tlcx34_production_cli_accepts_exact_preparation_boundary_without_dump() {
    let source = "a".repeat(16 * 1024);
    let output = cli(&["epistesys-solve", "--prompt-stdin"], source.as_bytes());
    let value = summary(&output);
    assert_eq!(value["source_bytes"], 16 * 1024);
    assert_eq!(value["status"], "clarify");
    assert!(value["missing_stage"].is_null());
}

#[test]
fn tlcx34_production_cli_inspect_and_resume_keep_missing_store_capability() {
    for command in ["epistesys-inspect", "epistesys-resume"] {
        let output = cli(&[command, "--artifact", "local:decision-1"], &[]);
        let value = summary(&output);
        assert_eq!(value["status"], "not_connected");
        assert_eq!(value["missing_stage"], "artifact_store_capability");
        assert!(value["source_bytes"].is_null());
        assert!(value["source_digest"].is_null());
    }
}

#[test]
#[ignore = "requires registered native Z3; not portable-default evidence"]
fn condition_query_native_z3_is_only_abstract() {
    use std::{fs::OpenOptions, io::Write as _};
    let executable = std::env::var("EPISTESYS_TLCX10_NATIVE_Z3").unwrap();
    let expected = if cfg!(windows) {
        "5f32b2d2b93291b56e3c10a43b088cae78acc84017ebff8fa741a7ecee6c6ca5"
    } else {
        "c45e787b5d1a3d94079d1e83b98e23bbc884ccaf542ea38c3814f31ac2f79197"
    };
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    for (tag, protocol, recheck, pin, status, observation, executed) in [
        (
            "pinned",
            "smt_lib_status_v1",
            false,
            expected,
            "solver_reported",
            "SolverReported",
            true,
        ),
        (
            "different_pin",
            "smt_lib_status_v1",
            false,
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "hold",
            "BindingMismatch",
            false,
        ),
        (
            "model",
            "smt_lib_payload_wire_v2",
            true,
            expected,
            "abstract_model_rechecked",
            "PayloadWireObserved",
            true,
        ),
        (
            "model_protocol_cut",
            "smt_lib_status_v1",
            true,
            expected,
            "hold",
            "UnsupportedProfile",
            false,
        ),
        (
            "model_pin_cut",
            "smt_lib_payload_wire_v2",
            true,
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "hold",
            "BindingMismatch",
            false,
        ),
    ] {
        let name = format!("epistesys-r02-{tag}-{}-{stamp}.json", std::process::id());
        let path = std::env::temp_dir().canonicalize().unwrap().join(name);
        let path_string = path.to_str().unwrap();
        #[cfg(windows)]
        let path_string = path_string.strip_prefix(r"\\?\").unwrap_or(path_string);
        let registry = serde_json::json!({
            "schema_version":"epistesys-solver-registry.v1",
            "entries":[{"id":"z3","profile":"smt_boolean_qf_lia","protocol":protocol,
                "executable":executable,"version":"5.3.2","binary_sha256":pin,"fixed_arguments":["-in","-smt2"],
                "caps":{"max_argv_count":16,"max_argv_bytes":4096,"max_stdin_bytes":4096,"max_stdout_bytes":4096,
                    "max_stderr_bytes":1024,"max_timeout_ms":5000,"max_ram_bytes":67108864,
                    "max_disk_bytes":0,"max_cleanup_bytes":65536,"max_child_count":1}}]
        });
        {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .unwrap();
            file.write_all(registry.to_string().as_bytes()).unwrap();
        }
        let mut args = vec![
            "epistesys-solve",
            "--prompt-stdin",
            "--condition-query",
            "--solver-registry",
            path_string,
        ];
        if recheck {
            args.push("--condition-model-recheck");
        }
        let out = cli(&args, b"Please verify the result if ready.");
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            out.exit_code,
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let result: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(result["status"], status);
        if tag == "model_protocol_cut" {
            // The status-only profile is not a model witness, regardless of
            // whether the adapter has a pre-launch report for this cut.
            assert_eq!(result["reason"], "no_checked_sat_model_no_retry");
        } else {
            assert_eq!(result["solver_state"], observation, "{tag}: {result}");
        }
        assert_eq!(result["solver_executed"], executed);
        assert_eq!(
            result
                .get("abstract_sat_model_rechecked")
                .and_then(Value::as_bool),
            recheck.then_some(executed)
        );
        if recheck && executed {
            let witness = result["abstract_sat_model_query_digest"].as_str().unwrap();
            assert_eq!(witness.len(), 64);
            assert_ne!(witness, result["query_digest"].as_str().unwrap());
        } else {
            assert!(result.get("abstract_sat_model_query_digest").is_none());
        }
        assert_eq!(result["implementation_complete"], false);
        assert_eq!(result["condition_verified"], false);
        assert_eq!(result["authority_created"], false);
        if executed {
            assert_eq!(result["satisfiability"], "sat");
        } else {
            assert!(result["satisfiability"].is_null());
        }
    }
}

#[test]
fn condition_model_recheck_rejects_missing_explicit_route_and_registry() {
    for args in [
        vec![
            "epistesys-solve",
            "--prompt-stdin",
            "--condition-model-recheck",
        ],
        vec![
            "epistesys-solve",
            "--prompt-stdin",
            "--condition-query",
            "--condition-model-recheck",
        ],
    ] {
        errors(&cli(&args, b"Please verify the result if ready."));
    }
}

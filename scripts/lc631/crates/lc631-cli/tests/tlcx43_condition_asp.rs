use serde_json::{json, Value};
use std::{
    fs::OpenOptions,
    io::Write,
    process::{Command, Stdio},
};

#[test]
#[ignore = "requires the explicit native Clingo Python profile used by TLCX12"]
fn finite_condition_rechecks_complete_stable_models() {
    let executable = std::env::var("EPISTESYS_TLCX10_CLINGO_PYTHON").unwrap();
    let pinned = if cfg!(windows) {
        "0b471133e110cfb53a061cad528ce8e517d7b9ac41a0a396c39ad795a487fc14"
    } else {
        "e50d468e8b0adfb05733f5b87b3cff34829c4a8c1aea50c865aa8bdfe4bb150f"
    };
    for (suffix, pin, want) in [
        ("native", pinned, Some(1)),
        (
            "pin_cut",
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            None,
        ),
    ] {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "epistesys-asp-{}-{stamp}-{suffix}.json",
            std::process::id()
        ));
        let config = json!({
            "schema_version":"epistesys-solver-registry.v1",
            "entries":[{"id":"clingo","profile":"asp_finite_ground_normal","protocol":"clingo_status_v1",
                 "executable":executable,"binary_sha256":pin,"version":"5.8.2",
                 "fixed_arguments":["-I","-B","-m","clingo","--models=0","-"],
                 "caps":{"max_argv_count":16,"max_argv_bytes":4096,"max_stdin_bytes":4096,
                         "max_stdout_bytes":4096,"max_stderr_bytes":1024,"max_timeout_ms":5000,
                         "max_ram_bytes":67108864,"max_disk_bytes":0,"max_cleanup_bytes":65536,"max_child_count":1}}]
        });
        {
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .unwrap();
            f.write_all(config.to_string().as_bytes()).unwrap();
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_lc631"))
            .args([
                "epistesys-solve",
                "--prompt-stdin",
                "--condition-query",
                "--condition-asp-recheck",
                "--condition-structure",
                "--solver-registry",
            ])
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"Please verify the result if ready and safe.")
            .unwrap();
        let response = child.wait_with_output().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(
            response.status.success(),
            "{}",
            String::from_utf8_lossy(&response.stderr)
        );
        let output: Value = serde_json::from_slice(&response.stdout).unwrap();
        assert_eq!(
            output["finite_asp_stable_models_rechecked"].as_u64(),
            want,
            "{output}"
        );
        assert_eq!(output["solver_executed"], want.is_some(), "{output}");
        assert_eq!(
            output["status"],
            if want.is_some() {
                "finite_asp_rechecked"
            } else {
                "hold"
            }
        );
        assert_eq!(
            output["condition_structure"]["state"],
            if want.is_some() {
                "measured"
            } else {
                "hold_unverified_witness"
            }
        );
        if want.is_some() {
            assert_eq!(output["condition_structure"]["structural_preference"], 1);
        } else {
            assert!(output["condition_structure"]["structural_preference"].is_null());
        }
        assert_eq!(output["condition_verified"], false);
        assert_eq!(output["authority_created"], false);
        assert_eq!(output["implementation_complete"], false);
    }
}

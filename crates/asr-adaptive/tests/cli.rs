#![cfg(feature = "tinyasr-backend")]

use std::process::Command;

#[test]
fn score_fixture_reports_counts_without_loading_models() {
    let output = Command::new(env!("CARGO_BIN_EXE_asr-bench"))
        .args([
            "score",
            concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/transcripts.json"),
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["metrics"]["reference_words"], 8);
    assert_eq!(report["metrics"]["word_errors"], 2);
    assert_eq!(report["metrics"]["matched_terms"], 0);
    assert_eq!(report["metrics"]["extra_terms"], 1);
    assert_eq!(report["word_error_rate"], 0.25);
    assert!(report["offered_terms"].is_null());
}

#[test]
fn unsupported_command_exits_nonzero() {
    assert!(
        !Command::new(env!("CARGO_BIN_EXE_asr-bench"))
            .arg("unknown")
            .output()
            .unwrap()
            .status
            .success()
    );
}

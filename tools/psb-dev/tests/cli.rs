use std::process::Command;

fn run(args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_psb-dev"))
        .args(args)
        .output()
        .unwrap();
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.code().unwrap_or(-1), text)
}

#[test]
fn help_mentions_trace_recording() {
    let (code, text) = run(&["--help"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("--record-trace"), "{text}");
    assert!(text.contains("--source"), "{text}");
}

#[test]
fn empty_source_is_a_usage_error() {
    assert_eq!(run(&["--source", ""]).0, 2);
}

#[test]
fn list_or_source_is_required() {
    assert_eq!(run(&[]).0, 2);
}

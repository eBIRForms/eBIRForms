//! The `.env` refusal proven with a REAL spawned child: this test binary re-executes itself with a
//! planted `.env` beside it as the working directory, exactly the route `bir` children of headless
//! tests take (#751). The child applies `load_dotenv` at startup and reports the planted names it can
//! see; under EBIR_TEST_ENV it must see none of them, whatever the caller forgot to strip.

use std::env;
use std::process::Command;

const PLANTED: &[&str] = &["BIR_SFTP_LIVE", "BUWIZ_RELAY_SEND", "BIR_RELAY_URL"];

fn child_main() -> ! {
    let _ = bir_core::env_file::load_dotenv();
    for name in PLANTED {
        if env::var_os(name).is_some() {
            eprintln!("VISIBLE:{name}");
        }
    }
    eprintln!("CHILD-DONE");
    std::process::exit(0);
}

#[test]
fn a_spawned_child_under_the_test_marker_never_reads_dotenv() {
    if env::var_os("ENV_FILE_SPAWN_CHILD").is_some() {
        child_main();
    }
    let folder = tempfile::tempdir().unwrap();
    let mut dotenv = String::new();
    for name in PLANTED {
        dotenv.push_str(&format!("{name}=invented\n"));
    }
    std::fs::write(folder.path().join(".env"), dotenv).unwrap();
    let exe = env::current_exe().unwrap();

    // Control: without the marker the child really does apply the planted file (the test proves nothing otherwise).
    let control = Command::new(&exe)
        .arg("a_spawned_child_under_the_test_marker_never_reads_dotenv")
        .arg("--exact")
        .arg("--test-threads=1")
        .arg("--nocapture")
        .current_dir(folder.path())
        .env_clear()
        .env("PATH", env::var("PATH").unwrap_or_default())
        .env("ENV_FILE_SPAWN_CHILD", "1")
        .output()
        .unwrap();
    let control_out = String::from_utf8_lossy(&control.stderr);
    assert!(
        control_out.contains("VISIBLE:BIR_SFTP_LIVE"),
        "control child did not apply the planted .env: {control_out}"
    );

    // The guarded spawn: the marker set, nothing else but the loader's own doing.
    let guarded = Command::new(&exe)
        .arg("a_spawned_child_under_the_test_marker_never_reads_dotenv")
        .arg("--exact")
        .arg("--test-threads=1")
        .arg("--nocapture")
        .current_dir(folder.path())
        .env_clear()
        .env("PATH", env::var("PATH").unwrap_or_default())
        .env("ENV_FILE_SPAWN_CHILD", "1")
        .env("EBIR_TEST_ENV", "1")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&guarded.stderr);
    assert!(out.contains("CHILD-DONE"), "child did not run: {out}");
    assert!(
        !out.contains("VISIBLE:"),
        "guarded child saw planted names: {out}"
    );
}

//! `legacy-fixture <run-folder>/bir_data.db [--solo|--solo-handoff]` — the BIR_DEVICE_DIR contract's generator: an
//! unlocked pre-rooms database (the current schema, as v0.2.0 writes it) with one taxpayer
//! profile and one Queued return. `--solo` adds the ownership settings today's migration infers
//! for that one taxpayer, for an already-set-up scratch device; `--solo-handoff` also turns the
//! client door on and gives the second invented taxpayer its runner fixture PIN. The run folder is the target's parent. Debug builds in the
//! test environment only; anything else refuses. test-support only (required-features), so no
//! normal build contains it.

fn main() -> std::process::ExitCode {
    if !(cfg!(debug_assertions) && bir_core::db::test_environment()) {
        eprintln!("legacy-fixture is a debug-build, test-environment tool only");
        return std::process::ExitCode::from(2);
    }
    let mut args = std::env::args().skip(1);
    let Some(target) = args.next() else {
        eprintln!("usage: legacy-fixture <run-folder>/bir_data.db [--solo|--solo-handoff]");
        return std::process::ExitCode::from(2);
    };
    let mode = match args.next().as_deref() {
        None => 0,
        Some("--solo") | Some("solo") => 1,
        Some("--solo-handoff") | Some("solo-handoff") => 2,
        Some(_) => {
            eprintln!("usage: legacy-fixture <run-folder>/bir_data.db [--solo|--solo-handoff]");
            return std::process::ExitCode::from(2);
        }
    };
    let target = std::path::PathBuf::from(target);
    let Some(run_folder) = target.parent().map(std::path::Path::to_path_buf) else {
        eprintln!("legacy-fixture: the target has no parent folder");
        return std::process::ExitCode::from(2);
    };
    let write = match mode {
        2 => bir_core::legacy_claim::fixture::write_handoff_fixture,
        1 => bir_core::legacy_claim::fixture::write_solo_fixture,
        _ => bir_core::legacy_claim::fixture::write_legacy_fixture,
    };
    match write(&run_folder, &target) {
        Ok(()) => {
            println!("legacy fixture written at {}", target.display());
            std::process::ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}", bir_core::logging::redact_secrets(&error.to_string()));
            std::process::ExitCode::from(2)
        }
    }
}

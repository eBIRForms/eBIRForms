//! `legacy-fixture <run-folder>/bir_data.db [--locked|--solo]` — the BIR_DEVICE_DIR contract's generator: an
//! unlocked pre-rooms database (the current schema, as v0.2.0 writes it) with the planted taxpayer profiles and
//! return rows the run-folder rehearsals need. `--solo` adds the ownership settings today's migration infers for
//! the active taxpayer; `--locked` writes the fixture already set up behind its local sign-in. The run folder is
//! the target's parent. Debug builds in the test environment only; anything else refuses. test-support only
//! (required-features), so no normal build contains it.

fn main() -> std::process::ExitCode {
    if !(cfg!(debug_assertions) && bir_core::db::test_environment()) {
        eprintln!("legacy-fixture is a debug-build, test-environment tool only");
        return std::process::ExitCode::from(2);
    }
    let usage = "usage: legacy-fixture <run-folder>/bir_data.db [--locked|--solo]";
    let mut args = std::env::args().skip(1);
    let Some(target) = args.next() else {
        eprintln!("{usage}");
        return std::process::ExitCode::from(2);
    };
    let mode = match args.next().as_deref() {
        None => Mode::Plain,
        Some("--locked") => Mode::Locked,
        Some("--solo") | Some("solo") => Mode::Solo,
        Some(_) => {
            eprintln!("{usage}");
            return std::process::ExitCode::from(2);
        }
    };
    if args.next().is_some() {
        eprintln!("{usage}");
        return std::process::ExitCode::from(2);
    }
    let target = std::path::PathBuf::from(target);
    let Some(run_folder) = target.parent().map(std::path::Path::to_path_buf) else {
        eprintln!("legacy-fixture: the target has no parent folder");
        return std::process::ExitCode::from(2);
    };
    let write = match mode {
        Mode::Plain => bir_core::legacy_claim::fixture::write_legacy_fixture,
        Mode::Locked => bir_core::legacy_claim::fixture::write_locked_legacy_fixture,
        Mode::Solo => bir_core::legacy_claim::fixture::write_solo_fixture,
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

enum Mode {
    Plain,
    Locked,
    Solo,
}

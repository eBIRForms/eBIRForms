//! `legacy-fixture <run-folder>/bir_data.db [--solo|--locked|--locked-solo|--locked-recovery]` — the
//! BIR_DEVICE_DIR contract's generator: an unlocked pre-rooms database (the current schema, as v0.2.0 writes it)
//! with one taxpayer profile and one Queued return. `--solo` adds the ownership settings today's migration infers
//! for that one taxpayer, for an already-set-up scratch device. `--locked` adds a help-desk lock whose
//! fixed invented administrator PIN is 1357; `--locked-solo` instead marks the one taxpayer as the solo owner behind
//! a local sign-in; `--locked-recovery` adds the help-desk lock's fixed invented recovery key.
//! The run folder is the target's parent. Debug builds in the
//! test environment only; anything else refuses. test-support only (required-features), so no
//! normal build contains it.

fn main() -> std::process::ExitCode {
    if !(cfg!(debug_assertions) && bir_core::db::test_environment()) {
        eprintln!("legacy-fixture is a debug-build, test-environment tool only");
        return std::process::ExitCode::from(2);
    }
    let mut args = std::env::args().skip(1);
    let Some(target) = args.next() else {
        eprintln!(
            "usage: legacy-fixture <run-folder>/bir_data.db [--solo|--locked|--locked-solo|--locked-recovery]"
        );
        return std::process::ExitCode::from(2);
    };
    enum Shape {
        Plain,
        Solo,
        Locked,
        LockedSolo,
        LockedRecovery,
    }
    let shape = match args.next().as_deref() {
        None => Shape::Plain,
        Some("--solo") | Some("solo") => Shape::Solo,
        Some("--locked") | Some("locked") => Shape::Locked,
        Some("--locked-solo") | Some("locked-solo") => Shape::LockedSolo,
        Some("--locked-recovery") | Some("locked-recovery") => Shape::LockedRecovery,
        Some(_) => {
            eprintln!(
                "usage: legacy-fixture <run-folder>/bir_data.db [--solo|--locked|--locked-solo|--locked-recovery]"
            );
            return std::process::ExitCode::from(2);
        }
    };
    let target = std::path::PathBuf::from(target);
    let Some(run_folder) = target.parent().map(std::path::Path::to_path_buf) else {
        eprintln!("legacy-fixture: the target has no parent folder");
        return std::process::ExitCode::from(2);
    };
    let write = match shape {
        Shape::Plain => bir_core::legacy_claim::fixture::write_legacy_fixture,
        Shape::Solo => bir_core::legacy_claim::fixture::write_solo_fixture,
        Shape::Locked => bir_core::legacy_claim::fixture::write_locked_fixture,
        Shape::LockedSolo => bir_core::legacy_claim::fixture::write_locked_legacy_fixture,
        Shape::LockedRecovery => bir_core::legacy_claim::fixture::write_locked_recovery_fixture,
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

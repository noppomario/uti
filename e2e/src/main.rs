//! `tools/e2e/run.sh` for Windows: runs scenarios one after another on the
//! desktop of the session, against a portable folder of uti (its data folder is
//! emptied). One that fails is run again, to tell a busy machine from a plain
//! bug; the run fails either way.
//!
//! Usage, in the repository: `uti-e2e APP_DIR OUT_DIR I/N`, for part I of N of
//! the scenarios that `spec.toml` has for Windows.
//! Env: `E2E_TEST` (the built scenarios), `E2E_REPEAT` (how often each has to
//! pass, default 1).

#[cfg(windows)]
#[path = "run_windows.rs"]
mod run;

fn main() {
    #[cfg(windows)]
    run::main();
    #[cfg(not(windows))]
    {
        eprintln!("only for Windows: use `just e2e`");
        std::process::exit(1);
    }
}

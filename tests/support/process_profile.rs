//! Tests that exercise environment-based storage run with a private profile.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

const PROFILE_ENV: &str = "NOVA_INTEGRATION_TEST_PROFILE";

/// The parent runs this exact test again with its own profile. Only the child
/// gets a directory back so only the child runs the test body.
pub(crate) fn isolated_profile(configure: impl FnOnce(&mut Command, &Path)) -> Option<PathBuf> {
    if let Some(root) = std::env::var_os(PROFILE_ENV) {
        return Some(root.into());
    }

    let thread = std::thread::current();
    let name = thread.name().expect("integration test name");
    let profile = tempfile::tempdir().expect("create integration test profile");
    let mut child = Command::new(std::env::current_exe().expect("integration test binary"));
    child
        .args(["--exact", name, "--nocapture"])
        .env(PROFILE_ENV, profile.path());
    configure(&mut child, profile.path());
    let output = child
        .output()
        .expect("run integration test in its own profile");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success()
            && stdout
                .lines()
                .any(|line| line.starts_with("test result: ok. 1 passed;")),
        "{name} in its own profile exited with {}\n{}\n{}",
        output.status,
        stdout,
        stderr,
    );
    // Let libtest show child output when the parent requests it.
    print!("{stdout}");
    eprint!("{stderr}");
    None
}

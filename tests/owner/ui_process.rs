//! Keep each UI mode in its own test process without mutating the parent's environment.
use std::{env, ffi::OsStr, process::Command};

/// Return true when this exact test already ran in a child with the selected mode.
pub(crate) fn in_mode(mode: Option<&str>) -> bool {
    env::var_os("CASKHEAD_UI").as_deref() == mode.map(OsStr::new)
}

pub(crate) fn ui_subprocess(module: &str, test: &str, mode: Option<&str>) -> bool {
    if in_mode(mode) {
        return false;
    }
    // libtest reports names without the crate prefix, including crate-root tests.
    let name = module
        .split_once("::")
        .map_or_else(|| test.to_owned(), |(_, path)| format!("{path}::{test}"));
    let mut command = Command::new(env::current_exe().unwrap());
    command.args(["--exact", &name, "--nocapture"]);
    if let Some(mode) = mode {
        command.env("CASKHEAD_UI", mode);
    } else {
        command.env_remove("CASKHEAD_UI");
    }
    let result = command.output().expect("start isolated UI test");
    let stdout = String::from_utf8_lossy(&result.stdout);
    print!("{stdout}");
    assert!(
        result.status.success() && stdout.contains("1 passed; 0 failed"),
        "isolated {name} ({mode:?}) did not pass: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    true
}

macro_rules! legacy_ui {
    (native $test:ident) => {
        if cfg!(feature = "owner-ui")
            && $crate::native_ui_subprocess(module_path!(), stringify!($test), Some("legacy")).await
        {
            return;
        }
    };
    ($test:ident) => {
        if cfg!(feature = "owner-ui")
            && $crate::ui_process::ui_subprocess(module_path!(), stringify!($test), Some("legacy"))
        {
            return;
        }
    };
}

pub(crate) use legacy_ui;

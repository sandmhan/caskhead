use std::{
    io::{self, Write},
    net::TcpListener,
    path::Path,
    process::{Child, ExitStatus},
};

use super::{CHILD_POLL, CLOSE_LIMIT};

pub(super) fn installed_helper() -> io::Result<&'static Path> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let path = option_env!("CASKHEAD_DESKTOP_HELPER").map(Path::new);
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let path: Option<&Path> = None;
    path.filter(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::Unsupported,
                "native desktop helper is not installed for this build",
            )
        })
}

pub(super) struct Window(Child);

impl Window {
    pub(super) fn start(helper: &Path, socket: TcpListener, credential: &str) -> io::Result<Self> {
        let mut window = Self(spawn(helper, socket)?);
        let pipe = window.0.stdin.as_mut().ok_or_else(launch_error)?;
        // Inherited anonymous pipe: no shell, file, argument or environment
        // variable carries the credential. Keep the write end open as a lease.
        let record = format!("{credential}\n");
        pipe.write_all(record.as_bytes())
            .map_err(|_| launch_error())?;
        Ok(window)
    }

    pub(super) async fn wait(&mut self) -> io::Result<()> {
        loop {
            if let Some(status) = self.status()? {
                return if status.success() {
                    Ok(())
                } else {
                    Err(launch_error())
                };
            }
            tokio::time::sleep(CHILD_POLL).await;
        }
    }

    fn status(&mut self) -> io::Result<Option<ExitStatus>> {
        self.0.try_wait().map_err(|_| launch_error())
    }

    pub(super) async fn close(&mut self) -> io::Result<()> {
        // EOF tells the helper to destroy the view without a prompt on process
        // shutdown. Its listening FD stays reserved until the helper exits.
        drop(self.0.stdin.take());
        match tokio::time::timeout(CLOSE_LIMIT, self.wait()).await {
            Ok(result) => result,
            Err(_) => {
                self.0.kill().map_err(|_| launch_error())?;
                self.0.wait().map_err(|_| launch_error())?;
                Err(launch_error())
            }
        }
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        // Defensive fallback for spawn/provisioning errors or a cancelled run.
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn spawn(helper: &Path, socket: TcpListener) -> io::Result<Child> {
    use std::{
        os::fd::OwnedFd,
        process::{Command, Stdio},
    };

    // Do not propagate loader overrides or network tracing into a viewer
    // that will receive the session cookie. Keep the graphical environment.
    let mut child = Command::new(helper);
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"DYLD_") {
            child.env_remove(key);
        }
    }
    // The helper never writes to stdout. It verifies this FD is the actual
    // listening socket and holds it open, preventing same-port replacement
    // while its view exists, including if the server process exits first.
    child
        .stdin(Stdio::piped())
        .stdout(Stdio::from(OwnedFd::from(socket)))
        .stderr(Stdio::null())
        .env_remove("WEBKIT_INSPECTOR_SERVER")
        .env_remove("WEBKIT_INSPECTOR_HTTP_SERVER")
        .env_remove("WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS")
        .env_remove("LD_PRELOAD")
        .env_remove("CFNETWORK_DIAGNOSTICS")
        .spawn()
        .map_err(|_| launch_error())
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn spawn(_: &Path, _: TcpListener) -> io::Result<Child> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "native desktop is not supported on this platform",
    ))
}

fn launch_error() -> io::Error {
    io::Error::other(
        "native desktop window could not run; check the desktop installation and graphical session",
    )
}

#[cfg(all(test, any(target_os = "linux", target_os = "macos")))]
mod tests {
    use super::*;
    use std::{fs, net::Ipv4Addr, os::unix::fs::PermissionsExt};

    #[test]
    fn viewer_does_not_inherit_diagnostics() {
        // Inject overrides only into a separate launcher process, never the
        // shared test environment. Require the exact lease test to run.
        let test = "desktop::window::tests::child_reserves_the_listener_until_pipe_eof_and_receives_no_arguments";
        let empty = tempfile::tempdir().unwrap();
        let _guard = crate::PROCESS_FIXTURE_LOCK.blocking_lock();
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", test, "--format", "pretty"])
            .env("DYLD_LIBRARY_PATH", empty.path())
            .env("CFNETWORK_DIAGNOSTICS", "synthetic")
            .env("WEBKIT_INSPECTOR_SERVER", "synthetic")
            .output()
            .unwrap();
        assert!(output.status.success(), "launcher fixture failed");
        assert!(String::from_utf8_lossy(&output.stdout).contains(test));
    }

    #[tokio::test]
    async fn failed_startup_reports_generic_error_without_retry_and_releases_listener() {
        let dir = tempfile::tempdir().unwrap();
        let helper = dir.path().join("synthetic-private-helper-path");
        let marker = dir.path().join("launches");
        let guard = crate::PROCESS_FIXTURE_LOCK.lock().await;
        fs::write(
            &helper,
            r#"#!/bin/sh
marker=${0%/*}/launches
printf 'launch\n' >> "$marker"
IFS= read -r record || exit 2
[ "$record" = 'synthetic-launch-record' ] || exit 3
printf 'record-read\n' >> "$marker"
exit 42
"#,
        )
        .unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = socket.local_addr().unwrap();
        let record = "synthetic-launch-record";
        let mut window = Window::start(&helper, socket, record).unwrap();
        drop(guard);
        let error = tokio::time::timeout(std::time::Duration::from_secs(5), window.wait())
            .await
            .expect("failed helper did not exit")
            .expect_err("failed helper must report an error");
        let message = format!("{error} {error:?}");
        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert!(message.contains("native desktop window could not run"));
        assert!(!message.contains(record));
        assert!(!message.contains("synthetic-private-helper-path"));
        assert!(!message.contains(dir.path().to_string_lossy().as_ref()));
        assert!(TcpListener::bind(address).is_ok());
        // Leave time for an unintended background retry, then count launches.
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        assert_eq!(fs::read_to_string(marker).unwrap(), "launch\nrecord-read\n");
    }

    #[tokio::test]
    async fn close_reaps_stalled_startup_and_releases_listener_before_drop() {
        use std::{os::unix::process::ExitStatusExt, time::Duration};

        let dir = tempfile::tempdir().unwrap();
        let helper = dir.path().join("synthetic-private-helper-path");
        let marker = dir.path().join("state");
        let guard = crate::PROCESS_FIXTURE_LOCK.lock().await;
        fs::write(
            &helper,
            r#"#!/bin/sh
IFS= read -r record || exit 2
[ "$record" = 'synthetic-launch-record' ] || exit 3
printf 'ready\n' > "${0%/*}/state"
IFS= read -r extra && exit 4
printf 'eof\n' >> "${0%/*}/state"
exec sleep 30
"#,
        )
        .unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = socket.local_addr().unwrap();
        let mut window = Window::start(&helper, socket, "synthetic-launch-record").unwrap();
        drop(guard);
        tokio::time::timeout(Duration::from_secs(5), async {
            while !matches!(fs::read_to_string(&marker).as_deref(), Ok("ready\n")) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("helper did not read the record");
        assert_eq!(
            TcpListener::bind(address).unwrap_err().kind(),
            io::ErrorKind::AddrInUse
        );

        // Signal 0 observes even an exited, unreaped child without waiting for it.
        // Check the same probe works before close, then use it before try_wait.
        let pid = window.0.id().to_string();
        let probe = || {
            std::process::Command::new("sh")
                .args(["-c", "kill -0 \"$1\"", "sh", &pid])
                .output()
                .unwrap()
                .status
        };
        {
            let _guard = crate::PROCESS_FIXTURE_LOCK.lock().await;
            assert!(probe().success());
        }
        let started = std::time::Instant::now();
        let error = tokio::time::timeout(Duration::from_secs(10), window.close())
            .await
            .expect("close did not finish")
            .expect_err("stalled helper must report an error");
        assert!(started.elapsed() >= CLOSE_LIMIT);
        assert_eq!(error.kind(), io::ErrorKind::Other);
        assert_eq!(error.to_string(), launch_error().to_string());
        assert_eq!(fs::read_to_string(marker).unwrap(), "ready\neof\n");
        {
            let _guard = crate::PROCESS_FIXTURE_LOCK.lock().await;
            assert_eq!(probe().code(), Some(1), "child still present after close");
        }
        let status = window.0.try_wait().unwrap().expect("missing cached status");
        assert_eq!(status.signal(), Some(9));
        assert!(TcpListener::bind(address).is_ok());
        // `window` is still alive here: Drop must not be needed for cleanup.
    }

    #[tokio::test]
    async fn child_reserves_the_listener_until_pipe_eof_and_receives_no_arguments() {
        let dir = tempfile::tempdir().unwrap();
        let helper = dir.path().join("viewer");
        let guard = crate::PROCESS_FIXTURE_LOCK.lock().await;
        fs::write(
            &helper,
            r#"#!/bin/sh
[ "$#" = 0 ] || exit 1
[ -z "${DYLD_INSERT_LIBRARIES}${DYLD_LIBRARY_PATH}${DYLD_FRAMEWORK_PATH}" ] || exit 5
[ -z "${CFNETWORK_DIAGNOSTICS}${DYLD_PRINT_TO_FILE}${WEBKIT_INSPECTOR_SERVER}" ] || exit 6
IFS= read -r record || exit 2
[ "${#record}" = 64 ] || exit 3
IFS= read -r extra && exit 4
exit 0
"#,
        )
        .unwrap();
        fs::set_permissions(&helper, fs::Permissions::from_mode(0o700)).unwrap();
        let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = socket.local_addr().unwrap();
        let mut child = Window::start(&helper, socket, &"e".repeat(64)).unwrap();
        drop(guard);
        assert_eq!(
            TcpListener::bind(address).unwrap_err().kind(),
            io::ErrorKind::AddrInUse
        );
        child.close().await.unwrap();
        assert!(TcpListener::bind(address).is_ok());
    }
}

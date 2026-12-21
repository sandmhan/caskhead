//! Native desktop lifecycle. The helper gets only an inherited socket and pipe.

use std::{
    io,
    net::{Ipv4Addr, TcpListener},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use tokio::sync::oneshot;

mod window;

// No Debug or serialization. Only the desktop lifecycle owns this handle;
// router clones get its revocation flag, not another owner of the lease.
pub(crate) struct DesktopAccess {
    pub(crate) cookie: String,
    pub(crate) revoked: Arc<AtomicBool>,
}

impl DesktopAccess {
    pub(crate) fn credential(&self) -> &str {
        &self.cookie
    }
}

impl Drop for DesktopAccess {
    fn drop(&mut self) {
        self.revoked.store(true, Ordering::Release);
    }
}

/// Run an installed private app window against the owner's local collection.
/// Without a supported and bundled helper, fail before touching the collection.
pub async fn run(dir: &Path) -> io::Result<()> {
    run_window(
        dir,
        #[cfg(feature = "ocr")]
        None,
    )
    .await
}

/// Run the private desktop window with an explicitly configured local OCR engine.
#[cfg(feature = "ocr")]
pub async fn run_with_label(dir: &Path, engine: crate::media::ocr::Tesseract) -> io::Result<()> {
    run_window(dir, Some(engine)).await
}

async fn run_window(
    dir: &Path,
    #[cfg(feature = "ocr")] engine: Option<crate::media::ocr::Tesseract>,
) -> io::Result<()> {
    let helper = window::installed_helper()?;
    let pool = crate::storage::open(dir)
        .await
        .map_err(|error| match error {
            crate::storage::Error::Busy => io::Error::other("collection is already open"),
            _ => io::Error::other("cannot open the local collection"),
        })?;
    let result = open_window(
        helper,
        &pool,
        #[cfg(feature = "ocr")]
        engine,
    )
    .await;
    pool.close().await;
    result
}

async fn open_window(
    helper: &Path,
    pool: &sqlx::SqlitePool,
    #[cfg(feature = "ocr")] engine: Option<crate::media::ocr::Tesseract>,
) -> io::Result<()> {
    let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    socket.set_nonblocking(true)?;
    let listener = tokio::net::TcpListener::from_std(socket.try_clone()?)?;
    let owner = DesktopAccess::new()?;
    let port = socket.local_addr()?.port();
    #[cfg(feature = "ocr")]
    let router = match engine {
        Some(engine) => owner.router_with_label(port, pool, engine)?,
        None => owner.router(port, pool)?,
    };
    #[cfg(not(feature = "ocr"))]
    let router = owner.router(port, pool)?;
    #[cfg(unix)]
    let mut terminate = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    let mut window = window::Window::start(helper, socket, owner.credential())?;
    let (stop, stopped) = oneshot::channel();
    let mut server = tokio::spawn(crate::web::serve(listener, router, async {
        let _ = stopped.await;
    }));
    let shutdown = async {
        #[cfg(unix)]
        tokio::select! {
            _ = tokio::signal::ctrl_c() => (),
            _ = terminate.recv() => (),
        }
        #[cfg(not(unix))]
        let _ = tokio::signal::ctrl_c().await;
    };
    let (closed, server_done) = tokio::select! {
        status = window.wait() => (status, None),
        result = &mut server => (Ok(()), Some(result)),
        () = shutdown => (Ok(()), None),
    };
    // Revoke before draining admitted connections. A write accepted before
    // revocation may still commit; neither this process nor the view retries it.
    drop(owner);
    let _ = stop.send(());
    let window_done = window.close().await;
    let served = match server_done {
        Some(result) => result,
        None => server.await,
    };
    closed?;
    window_done?;
    served.map_err(|_| io::Error::other("desktop listener failed"))?
}

const CHILD_POLL: Duration = Duration::from_millis(50);
const CLOSE_LIMIT: Duration = Duration::from_secs(3);

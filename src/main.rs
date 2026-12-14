use std::{env, io, process::ExitCode};

use caskhead::{
    cli::{Cli, Command},
    config, storage, web,
};
use clap::Parser;
use tokio::signal;

#[tokio::main]
async fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            // Clap can echo invalid positional arguments, which may be private paths.
            // Keep help and version output, and retain existing serve diagnostics.
            if is_restore_invocation()
                && !matches!(
                    error.kind(),
                    clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
                )
            {
                eprintln!("caskhead: invalid restore arguments; use restore FILE --preview");
                return ExitCode::from(2);
            }
            error.exit();
        }
    };
    if let Command::Restore { ref file, .. } = cli.command {
        return preview_restore(file).await;
    }
    let dir = match config::data_dir(
        cli.data_dir,
        env::var_os("CASKHEAD_DATA_DIR").map(Into::into),
        dirs::data_local_dir(),
    ) {
        Ok(dir) => dir,
        Err(message) => {
            eprintln!("caskhead: {message}");
            return ExitCode::from(2);
        }
    };
    let pool = match storage::open(&dir).await {
        Ok(pool) => pool,
        Err(error) => {
            eprintln!("caskhead: storage error: {error}");
            return ExitCode::FAILURE;
        }
    };

    let result = serve(cli.command, &pool).await;
    pool.close().await;
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("caskhead: server error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn is_restore_invocation() -> bool {
    // Only the subcommand counts, not an option value or filename.
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--data-dir" {
            args.next();
        } else if !arg.as_encoded_bytes().starts_with(b"--data-dir=") {
            return arg == "restore";
        }
    }
    false
}

async fn preview_restore(file: &std::path::Path) -> ExitCode {
    use std::os::unix::fs::PermissionsExt;

    let parent = match tempfile::Builder::new()
        .prefix("caskhead-preview-")
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
    {
        Ok(parent) => parent,
        Err(_) => {
            eprintln!("caskhead: could not create temporary storage");
            return ExitCode::FAILURE;
        }
    };
    let result = storage::restore_scratch(file, parent.path())
        .await
        .and_then(|stage| stage.close().map_err(storage::Error::from));
    if parent.close().is_err() {
        eprintln!("caskhead: could not remove temporary preview storage");
        return ExitCode::FAILURE;
    }
    match result {
        Ok(()) => {
            println!("Backup verified; no live data was changed.");
            ExitCode::SUCCESS
        }
        Err(storage::Error::Filesystem(_) | storage::Error::Database(_)) => {
            eprintln!("caskhead: backup preview failed; check the file, permissions and space");
            ExitCode::FAILURE
        }
        Err(_) => {
            eprintln!("caskhead: invalid or unsupported backup; keep the original");
            ExitCode::from(2)
        }
    }
}

async fn serve(command: Command, pool: &sqlx::SqlitePool) -> io::Result<()> {
    let (listener, owner, lan) = match command {
        Command::Serve {
            port,
            owner,
            lan,
            accept_plaintext,
        } => {
            if lan.is_some() != accept_plaintext || (lan.is_some() && !owner) {
                return Err(io::Error::other("incomplete phone access opt-in"));
            }
            (web::bind(port).await?, owner, lan)
        }
        Command::Restore { .. } => unreachable!("restore is handled before opening storage"),
        #[cfg(feature = "container")]
        Command::ContainerServe => {
            eprintln!(
                "Container bridge: publish only on host 127.0.0.1:8080; never use host networking"
            );
            (
                tokio::net::TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, 8080)).await?,
                false,
                None,
            )
        }
    };
    let address = listener.local_addr()?;
    #[cfg(unix)]
    let mut terminate = signal::unix::signal(signal::unix::SignalKind::terminate())?;
    let shutdown = async move {
        #[cfg(unix)]
        tokio::select! {
            _ = signal::ctrl_c() => (),
            _ = terminate.recv() => (),
        }
        #[cfg(not(unix))]
        let _ = signal::ctrl_c().await;
    };
    let port = address.port();
    let (router, phone) = if let Some(endpoint) = lan {
        eprintln!(
            "Warning: unencrypted HTTP on trusted private Wi-Fi only. Network peers could intercept or change traffic. Never expose this port to the internet."
        );
        // Bind both sockets before creating a one-time owner file. Never fall
        // back to another interface if the configured private address fails.
        let socket = tokio::net::TcpListener::bind(endpoint.socket_addr()).await?;
        let sessions = std::sync::Arc::new(tokio::sync::Mutex::new(Default::default()));
        let desktop = web::owner_router_with_pairing(port, pool, sessions.clone())?;
        let url = format!("{}/mobile", endpoint.origin());
        let mobile = web::phone_router_with_entry(endpoint, sessions, pool);
        eprintln!("Open {url} on the phone. Generate a PIN on the desktop account page.");
        (desktop, Some((socket, mobile)))
    } else if owner {
        (web::owner_router(port, pool)?, None)
    } else {
        (web::router(port), None)
    };
    eprintln!("Listening on http://127.0.0.1:{port}/healthz");
    if owner {
        eprintln!(
            "Sign in at http://127.0.0.1:{port}/owner/login with the newest owner-{port}-*.txt in your private data directory (5 minutes)."
        );
    }
    let Some((socket, mobile)) = phone else {
        return web::serve(listener, router, shutdown).await;
    };
    // One signal stops both accept loops before either finishes draining.
    // A listener error fails the whole server, not just one half of the pair.
    let (stop, stopped) = tokio::sync::oneshot::channel();
    tokio::try_join!(
        web::serve(listener, router, async {
            shutdown.await;
            let _ = stop.send(());
        }),
        web::serve(socket, mobile, async {
            let _ = stopped.await;
        }),
    )?;
    Ok(())
}

use std::{env, ffi::OsString, io, path::Path, process::ExitCode};

use caskhead::{
    cli::{
        Cli, Collection, Command, ExportFormat, ImportFormat, Tasting, Wishlist, add_bottle,
        browse_collection, collection_stats, confirm_import_csv, confirm_import_json,
        export_collection_csv, export_collection_json, generate_flight, list_wishes,
        preview_import_csv, report_collection_open_error,
    },
    config, desktop,
    domain::CollectionQuery,
    storage, web,
};
use clap::Parser;
use tokio::signal;

#[tokio::main]
async fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            // Clap can echo invalid arguments, which may contain private paths.
            if !matches!(
                error.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) && let Some(message) = private_usage_error(env::args_os().skip(1))
            {
                use std::io::Write as _;
                // A failed diagnostic must not turn a usage error into a panic.
                let _ = writeln!(io::stderr().lock(), "caskhead: {message}");
                return ExitCode::from(2);
            }
            error.exit();
        }
    };
    // Recovery uses only explicit paths. Never infer a replacement target.
    if let Command::Restore {
        file,
        preview,
        to_new,
        replace,
        keep_original,
        yes,
        json,
    } = &cli.command
    {
        return match (*preview, to_new, replace, keep_original, *yes) {
            (true, None, None, None, false) => preview_restore(file, *json).await,
            (false, Some(destination), None, None, true) => recover(file, destination, *json).await,
            (false, None, Some(live), Some(previous), true) => {
                replace_collection(file, live, previous, *json).await
            }
            _ => {
                eprintln!("caskhead: invalid restore arguments; use restore --help");
                ExitCode::from(2)
            }
        };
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
    if let Command::Desktop {
        #[cfg(feature = "ocr")]
        tesseract,
        #[cfg(feature = "ocr")]
        tessdata,
    } = cli.command
    {
        #[cfg(feature = "ocr")]
        let result = if let (Some(executable), Some(models)) = (tesseract, tessdata) {
            match caskhead::media::ocr::Tesseract::new(executable, models) {
                Ok(engine) => desktop::run_with_label(&dir, engine).await,
                Err(_) => Err(io::Error::other("invalid local OCR configuration")),
            }
        } else {
            desktop::run(&dir).await
        };
        #[cfg(not(feature = "ocr"))]
        let result = desktop::run(&dir).await;
        return match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("caskhead: desktop: {error}");
                ExitCode::FAILURE
            }
        };
    }
    if let Command::Collection { command } = cli.command {
        return match command {
            Collection::Browse(query) => browse_collection(&dir, query).await,
            Collection::Add(add) => add_bottle(&dir, add).await,
            Collection::Stats { json } => collection_stats(&dir, json).await,
        };
    }
    if let Command::Tasting { command } = cli.command {
        let Tasting::Generate {
            count,
            search,
            kind,
            location,
            tag,
            json,
        } = command;
        let filters = CollectionQuery {
            search: search.unwrap_or_default(),
            kind,
            location,
            tag,
            ..CollectionQuery::default()
        };
        return generate_flight(&dir, filters, usize::from(count), json).await;
    }
    if let Command::Wishlist { command } = cli.command {
        return match command {
            Wishlist::List { before, json } => list_wishes(&dir, before, json).await,
        };
    }
    if let Command::Backup { output, json } = cli.command {
        return backup(&dir, &output, json).await;
    }
    if let Command::Export {
        format,
        output,
        tag,
        include_archived,
        json,
    } = cli.command
    {
        return match format {
            ExportFormat::Csv => {
                export_collection_csv(&dir, &output, tag, include_archived, json).await
            }
            ExportFormat::Json if tag.is_some() || include_archived => {
                // Never silently broaden a filtered request to a full private export.
                eprintln!("caskhead: --tag and --include-archived apply only to CSV exports");
                ExitCode::from(2)
            }
            ExportFormat::Json => export_collection_json(&dir, &output, json).await,
        };
    }
    if let Command::Import {
        file,
        format,
        preview,
        yes,
        duplicates,
        json,
    } = cli.command
    {
        return match (format, preview, yes, duplicates) {
            (ImportFormat::Csv, true, false, None) => preview_import_csv(&dir, file, json).await,
            (ImportFormat::Csv, false, true, Some(policy)) => {
                confirm_import_csv(&dir, file, policy, json).await
            }
            (ImportFormat::Json, false, true, None) => confirm_import_json(&dir, file, json).await,
            _ => {
                eprintln!("caskhead: invalid import arguments; use import --help");
                ExitCode::from(2)
            }
        };
    }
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

fn private_usage_error(mut args: impl Iterator<Item = OsString>) -> Option<&'static str> {
    // Skip global option values, which could themselves be command names.
    // If malformed leading arguments hide the command, fail closed.
    let mut arg = args.next()?;
    let general = Some("invalid arguments; use --help");
    loop {
        if arg == "--data-dir" {
            args.next();
        } else if !arg.as_encoded_bytes().starts_with(b"--data-dir=") {
            break;
        }
        let Some(next) = args.next() else {
            return general;
        };
        arg = next;
    }
    // Even unexpected positionals and option names can contain private values.
    match arg.as_encoded_bytes() {
        b"desktop" => Some("invalid desktop arguments; see desktop --help"),
        b"serve" => Some("invalid serve arguments; see serve --help for --port and other options"),
        #[cfg(feature = "container")]
        b"container-serve" => Some("invalid container-serve arguments; use container-serve --help"),
        b"backup" => Some("invalid backup arguments; use backup --output FILE"),
        b"collection" => Some("invalid collection arguments; use collection --help"),
        b"wishlist" => Some("invalid wishlist arguments; use wishlist list --help"),
        b"tasting" => Some("invalid tasting arguments; use tasting generate --help"),
        b"export" => Some("invalid export arguments; use export --help"),
        b"import" => Some("invalid import arguments; use import --help"),
        b"restore" => Some("invalid restore arguments; use restore --help"),
        _ => general,
    }
}

// A lost confirmation does not undo a backup, recovery or replacement.
fn confirmation(report: &str, lost: &str) -> ExitCode {
    use std::io::Write;

    let mut out = io::stdout().lock();
    if writeln!(out, "{report}")
        .and_then(|()| out.flush())
        .is_err()
    {
        let _ = writeln!(io::stderr().lock(), "caskhead: {lost}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

async fn backup(dir: &Path, output: &Path, json: bool) -> ExitCode {
    // Do not use the serving opener: it may initialize or upgrade the source.
    let pool = match storage::open_current_read_only(dir).await {
        Ok(pool) => pool,
        Err(error) => {
            return report_collection_open_error(
                &error,
                "backup requires an existing, valid current database; check --data-dir, permissions and the app version",
            );
        }
    };
    let result = storage::backup_zip(&pool, output).await;
    pool.close().await;
    match result {
        Ok(()) => confirmation(
            if json {
                r#"{"created":true}"#
            } else {
                "Backup created; verify it with restore FILE --preview."
            },
            "backup created but confirmation failed; verify the ZIP before retrying",
        ),
        Err(storage::Error::BackupLimit) => {
            eprintln!("caskhead: collection exceeds backup format limits; no archive created");
            ExitCode::FAILURE
        }
        Err(_) => {
            eprintln!(
                "caskhead: backup failed; check the collection and use a new file in a writable folder outside the data directory"
            );
            ExitCode::FAILURE
        }
    }
}

async fn recover(file: &Path, destination: &Path, json: bool) -> ExitCode {
    match storage::restore_new(file, destination).await {
        Ok(()) => confirmation(
            if json {
                r#"{"restored":true}"#
            } else {
                "Backup restored to a new directory."
            },
            "backup restored but confirmation failed; check the new directory",
        ),
        Err(storage::Error::Filesystem(_) | storage::Error::Database(_)) => {
            // A parent-directory sync can fail after exclusive publication.
            eprintln!(
                "caskhead: recovery failed; keep the ZIP and check the destination, permissions and space before retrying"
            );
            ExitCode::FAILURE
        }
        Err(_) => {
            eprintln!("caskhead: invalid or unsupported backup; keep the original");
            ExitCode::from(2)
        }
    }
}

async fn replace_collection(file: &Path, live: &Path, previous: &Path, json: bool) -> ExitCode {
    use storage::Error;

    match storage::restore_replace(file, live, previous).await {
        Ok(()) => confirmation(
            if json {
                r#"{"replaced":true}"#
            } else {
                "Backup restored; original collection retained."
            },
            "collection replaced but confirmation failed; keep both directories and check before retrying",
        ),
        Err(error @ (Error::Busy | Error::ReplacementUncertain)) => {
            eprintln!("caskhead: {error}");
            ExitCode::FAILURE
        }
        Err(Error::Filesystem(_) | Error::Database(_)) => {
            // The verified incoming directory may already have been published.
            eprintln!(
                "caskhead: replacement failed; keep the ZIP and both directories, check paths, space and filesystem support before retrying"
            );
            ExitCode::FAILURE
        }
        Err(_) => {
            eprintln!(
                "caskhead: replacement refused; check the backup and stopped collection, preserve all files including recovery journals"
            );
            ExitCode::from(2)
        }
    }
}

async fn preview_restore(file: &Path, json: bool) -> ExitCode {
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
        Ok(()) => confirmation(
            if json {
                r#"{"verified":true}"#
            } else {
                "Backup verified; no live data was changed."
            },
            "backup verified but confirmation failed; no live data was changed",
        ),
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
    #[cfg(feature = "ocr")]
    let ocr = match &command {
        Command::Serve {
            tesseract: None,
            tessdata: None,
            ..
        } => None,
        Command::Serve {
            owner: true,
            lan: Some(_),
            accept_plaintext: true,
            tesseract: Some(executable),
            tessdata: Some(tessdata),
            ..
        } => Some(
            caskhead::media::ocr::Tesseract::new(executable.clone(), tessdata.clone())
                .map_err(io::Error::other)?,
        ),
        Command::Serve { .. } => return Err(io::Error::other("incomplete label OCR opt-in")),
        _ => None,
    };
    let (listener, owner, lan) = match command {
        Command::Serve {
            port,
            owner,
            lan,
            accept_plaintext,
            ..
        } => {
            if lan.is_some() != accept_plaintext || (lan.is_some() && !owner) {
                return Err(io::Error::other("incomplete phone access opt-in"));
            }
            (web::bind(port).await?, owner, lan)
        }
        Command::Desktop { .. }
        | Command::Backup { .. }
        | Command::Collection { .. }
        | Command::Wishlist { .. }
        | Command::Tasting { .. }
        | Command::Export { .. }
        | Command::Import { .. }
        | Command::Restore { .. } => {
            unreachable!("desktop and file commands do not use the service opener")
        }
        #[cfg(feature = "container")]
        Command::ContainerServe { owner } => {
            eprintln!(
                "Container bridge: publish only on host 127.0.0.1:8080; never use host networking"
            );
            if owner {
                eprintln!("With Compose, the private sign-in file is under ./data on the host.");
            }
            (
                tokio::net::TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, 8080)).await?,
                owner,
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
        let url = format!("{}/mobile", endpoint.origin());
        #[cfg(feature = "ocr")]
        let (desktop, mobile) = match ocr {
            Some(engine) => web::paired_routers_with_ocr(port, endpoint, pool, engine)?,
            None => web::paired_routers(port, endpoint, pool)?,
        };
        #[cfg(not(feature = "ocr"))]
        let (desktop, mobile) = web::paired_routers(port, endpoint, pool)?;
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

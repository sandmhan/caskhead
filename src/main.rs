use std::{env, io, process::ExitCode};

use caskhead::{
    cli::{Cli, Command},
    config, storage, web,
};
use clap::Parser;
use tokio::signal;

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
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

    let result = match cli.command {
        Command::Serve { port } => serve(port).await,
    };
    pool.close().await;
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("caskhead: server error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn serve(port: u16) -> io::Result<()> {
    let listener = web::bind(port).await?;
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
    eprintln!("Listening on http://{address}/healthz");
    axum::serve(listener, web::router(address.port()))
        .with_graceful_shutdown(shutdown)
        .await
}

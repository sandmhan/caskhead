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

    let result = serve(cli.command).await;
    pool.close().await;
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("caskhead: server error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn serve(command: Command) -> io::Result<()> {
    let listener = match command {
        Command::Serve { port } => web::bind(port).await?,
        #[cfg(feature = "container")]
        Command::ContainerServe => {
            eprintln!(
                "Container bridge: publish only on host 127.0.0.1:8080; never use host networking"
            );
            tokio::net::TcpListener::bind((std::net::Ipv4Addr::UNSPECIFIED, 8080)).await?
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
    eprintln!("Listening on http://127.0.0.1:{}/healthz", address.port());
    axum::serve(listener, web::router(address.port()))
        .with_graceful_shutdown(shutdown)
        .await
}

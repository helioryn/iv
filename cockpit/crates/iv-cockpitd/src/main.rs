use anyhow::{Context, Result};
use clap::Parser;
use iv_cockpitd::{generate_token, is_loopback_bind, run_server, AppState};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Parser)]
struct Cli {
    #[arg(long)]
    iv_home: Option<PathBuf>,
    #[arg(long, default_value = "127.0.0.1")]
    bind: String,
    #[arg(long, default_value_t = 8787)]
    port: u16,
    #[arg(long)]
    ui_dir: Option<PathBuf>,
}

fn iv_home(cli: &Cli) -> PathBuf {
    cli.iv_home.clone().unwrap_or_else(|| {
        std::env::var("IV_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                std::env::var("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| PathBuf::from("."))
                    .join(".iv")
            })
    })
}

fn find_ui_dir(cli: &Cli, home: &std::path::Path) -> Option<PathBuf> {
    if let Some(d) = &cli.ui_dir {
        if d.is_dir() {
            return Some(d.clone());
        }
    }
    let candidates = [
        PathBuf::from("cockpit/ui/dist"),
        PathBuf::from("ui/dist"),
        home.join("ui"),
    ];
    candidates.into_iter().find(|c| c.is_dir())
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    if !is_loopback_bind(&cli.bind) {
        anyhow::bail!("refusing to bind to non-loopback address: {}", cli.bind);
    }
    let home = iv_home(&cli);
    std::fs::create_dir_all(&home)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700));
    }
    let db_path = home.join("cockpit.sqlite");
    let db = iv_cockpit_core::Database::open(&db_path).context("open db")?;
    let token = generate_token();
    let ui_dir = find_ui_dir(&cli, &home);
    let state = Arc::new(AppState {
        db: Arc::new(tokio::sync::Mutex::new(db)),
        token: token.clone(),
        port: cli.port,
        iv_home: home.clone(),
        ui_dir,
    });
    println!("iv-cockpitd token: {}", token);
    println!("iv-cockpitd listening on http://127.0.0.1:{}", cli.port);
    run_server(state).await
}

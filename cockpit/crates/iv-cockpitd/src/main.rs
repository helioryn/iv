use anyhow::Result;
use clap::Parser;
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;

#[derive(Parser)]
struct Cli {
    #[arg(long)]
    iv_home: Option<PathBuf>,
}

fn iv_home(cli: &Cli) -> PathBuf {
    cli.iv_home.clone().unwrap_or_else(|| {
        std::env::var("IV_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|_| dirs_home().join(".iv"))
    })
}

fn dirs_home() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let home = iv_home(&cli);
    std::fs::create_dir_all(&home)?;
    // ensure 0700
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700));
    }
    let sock = home.join("cockpit.sock");
    if sock.exists() {
        let _ = std::fs::remove_file(&sock);
    }
    let listener = UnixListener::bind(&sock)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&sock, std::fs::Permissions::from_mode(0o600));
    }
    println!("iv-cockpitd listening on {}", sock.display());
    loop {
        let (stream, _) = listener.accept().await?;
        tokio::spawn(async move {
            let (r, mut w) = stream.into_split();
            let mut reader = BufReader::new(r);
            let mut line = String::new();
            if reader.read_line(&mut line).await.unwrap_or(0) == 0 {
                return;
            }
            let resp = if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                let cmd = v.get("cmd").and_then(|x| x.as_str()).unwrap_or("");
                match cmd {
                    "ping" => serde_json::json!({"ok":true,"data":"pong"}),
                    _ => serde_json::json!({"ok":false,"error":"unknown command"}),
                }
            } else {
                serde_json::json!({"ok":false,"error":"bad request"})
            };
            let _ = w.write_all(format!("{}\n", resp).as_bytes()).await;
        });
    }
}

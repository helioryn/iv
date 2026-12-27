use clap::{Parser, Subcommand};
use iv_io_lens::classify;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

static SHUTDOWN: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_sigint(_sig: libc::c_int) {
    SHUTDOWN.store(true, Ordering::SeqCst);
}

#[derive(Parser)]
#[command(name = "iv-io-lens", version, about = "IV I/O lens — file system watcher")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Watch {
        path: PathBuf,
        #[arg(long)]
        json: bool,
        #[arg(long, default_value = "100")]
        debounce_ms: u64,
        #[arg(long)]
        depth: Option<usize>,
    },
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Watch {
            path,
            json,
            debounce_ms,
            depth,
        } => {
            if let Err(e) = run_watch(path, json, debounce_ms, depth) {
                eprintln!("error: {}", e);
                std::process::exit(1);
            }
        }
    }
}

fn run_watch(
    path: PathBuf,
    json: bool,
    debounce_ms: u64,
    depth: Option<usize>,
) -> Result<(), String> {
    // signal handler
    unsafe {
        libc::signal(libc::SIGINT, handle_sigint as *const () as libc::sighandler_t);
    }

    let (tx, rx) = mpsc::channel();
    let mut watcher: RecommendedWatcher = notify::recommended_watcher(move |res| {
        if let Ok(event) = res {
            let _ = tx.send(event);
        }
    })
    .map_err(|e| e.to_string())?;

    watcher
        .watch(&path, RecursiveMode::Recursive)
        .map_err(|e| e.to_string())?;

    let mut last_emit: Option<(String, Instant)> = None;
    let debounce = Duration::from_millis(debounce_ms);

    while !SHUTDOWN.load(Ordering::SeqCst) {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(event) => {
                for io_event in classify(&event) {
                    // depth filter
                    if let Some(p) = io_event.path.as_ref().or(io_event.from.as_ref()).or(io_event.to.as_ref()) {
                        let pb = PathBuf::from(p);
                        if !iv_io_lens::within_depth(&path, &pb, depth) {
                            continue;
                        }
                    }
                    // debounce: skip if same key emitted recently
                    let key = format!("{}:{}", io_event.event, io_event.path.clone().or_else(|| io_event.from.clone()).unwrap_or_default());
                    let now = Instant::now();
                    if let Some((prev_key, prev_time)) = &last_emit {
                        if prev_key == &key && now.duration_since(*prev_time) < debounce {
                            continue;
                        }
                    }
                    last_emit = Some((key, now));

                    if json {
                        println!("{}", io_event.to_json_line());
                    } else {
                        println!("{}", io_event.to_text());
                    }
                    use std::io::Write;
                    let _ = std::io::stdout().flush();
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }

    // drop watcher
    drop(watcher);
    Ok(())
}
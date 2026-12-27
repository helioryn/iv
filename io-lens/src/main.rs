use clap::{Parser, Subcommand};
use iv_io_lens::classify;
use iv_io_lens::net::{self, NetConn};
use iv_io_lens::proc_io::{self, ProcIo};
use iv_io_lens::tokens;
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
#[command(
    name = "iv-io-lens",
    version,
    about = "IV I/O lens — observe file, network, process, and model-token I/O (watch/net/proc/tokens)"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Watch file system changes under a path
    Watch {
        path: PathBuf,
        #[arg(long)]
        json: bool,
        #[arg(long, default_value = "100")]
        debounce_ms: u64,
        #[arg(long)]
        depth: Option<usize>,
    },
    /// Show network connections
    Net {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        watch: bool,
        #[arg(long, default_value = "2")]
        interval: u64,
        #[arg(long)]
        pid: Option<u32>,
        #[arg(long)]
        state: Option<String>,
    },
    /// Show per-process I/O
    Proc {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        watch: bool,
        #[arg(long, default_value = "2")]
        interval: u64,
        #[arg(long)]
        pid: Option<u32>,
        #[arg(long, default_value = "read")]
        sort: String,
    },
    /// Aggregate model-call token usage from local agent JSONL transcripts
    Tokens {
        /// JSONL transcript files or directories to scan recursively
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Output as JSON (one object, or one JSON line per --watch tick)
        #[arg(long)]
        json: bool,
        /// Group by: model|session|day|file
        #[arg(long, default_value = "model")]
        by: String,
        /// Watch for changes and refresh the aggregate snapshot
        #[arg(long)]
        watch: bool,
        /// Refresh interval in seconds when --watch is set
        #[arg(long, default_value = "2")]
        interval: u64,
        /// Only include records on/after this day (YYYY-MM-DD)
        #[arg(long)]
        since: Option<String>,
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
        Commands::Net {
            json,
            watch,
            interval,
            pid,
            state,
        } => {
            if let Err(e) = run_net(json, watch, interval, pid, state) {
                eprintln!("error: {}", e);
                std::process::exit(1);
            }
        }
        Commands::Proc {
            json,
            watch,
            interval,
            pid,
            sort,
        } => {
            if let Err(e) = run_proc(json, watch, interval, pid, sort) {
                eprintln!("error: {}", e);
                std::process::exit(1);
            }
        }
        Commands::Tokens {
            paths,
            json,
            by,
            watch,
            interval,
            since,
        } => {
            if let Err(e) = run_tokens(paths, json, by, watch, interval, since) {
                eprintln!("error: {}", e);
                std::process::exit(1);
            }
        }
    }
}

fn print_net(conns: &[NetConn], json: bool) {
    if json {
        for c in conns {
            println!("{}", c.to_json_line());
        }
    } else {
        println!(
            "{:<6} {:<22} {:<22} {:<12} {:<8} PROCESS",
            "PROTO", "LOCAL", "REMOTE", "STATE", "PID"
        );
        for c in conns {
            println!("{}", c.to_text());
        }
    }
    use std::io::Write;
    let _ = std::io::stdout().flush();
}

fn print_proc(list: &[ProcIo], json: bool) {
    if json {
        for p in list {
            println!("{}", p.to_json_line());
        }
    } else {
        println!(
            "{:<8} {:<20} {:<14} {:<14} {:<8} THREADS",
            "PID", "NAME", "READ_BYTES", "WRITE_BYTES", "FDS"
        );
        for p in list {
            println!("{}", p.to_text());
        }
    }
    use std::io::Write;
    let _ = std::io::stdout().flush();
}

fn run_net(
    json: bool,
    watch: bool,
    interval: u64,
    pid: Option<u32>,
    state: Option<String>,
) -> Result<(), String> {
    unsafe {
        libc::signal(libc::SIGINT, handle_sigint as *const () as libc::sighandler_t);
    }
    let interval = Duration::from_secs(interval.max(1));
    loop {
        let conns = net::collect_net();
        let conns = net::filter_net(conns, pid, state.as_deref());
        print_net(&conns, json);
        if !watch {
            break;
        }
        if SHUTDOWN.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(interval);
        if SHUTDOWN.load(Ordering::SeqCst) {
            break;
        }
    }
    Ok(())
}

fn run_proc(
    json: bool,
    watch: bool,
    interval: u64,
    pid: Option<u32>,
    sort: String,
) -> Result<(), String> {
    unsafe {
        libc::signal(libc::SIGINT, handle_sigint as *const () as libc::sighandler_t);
    }
    let interval = Duration::from_secs(interval.max(1));
    loop {
        let mut list = proc_io::collect_proc(pid);
        proc_io::sort_proc(&mut list, &sort);
        print_proc(&list, json);
        if !watch {
            break;
        }
        if SHUTDOWN.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(interval);
        if SHUTDOWN.load(Ordering::SeqCst) {
            break;
        }
    }
    Ok(())
}

fn run_tokens(
    paths: Vec<PathBuf>,
    json: bool,
    by: String,
    watch: bool,
    interval: u64,
    since: Option<String>,
) -> Result<(), String> {
    tokens::validate_by(&by)?;
    if let Some(ref s) = since {
        tokens::validate_since(s)?;
    }
    unsafe {
        libc::signal(libc::SIGINT, handle_sigint as *const () as libc::sighandler_t);
    }
    let interval = Duration::from_secs(interval.max(1));
    let mut state = tokens::ScanState::default();
    loop {
        tokens::scan_paths(&paths, &by, since.as_deref(), &mut state)?;
        let report = tokens::build_report_from_state(&by, &state);
        if json {
            println!("{}", tokens::render_json(&report));
        } else {
            println!("{}", tokens::render_text(&report));
        }
        use std::io::Write;
        let _ = std::io::stdout().flush();
        if !watch {
            break;
        }
        if SHUTDOWN.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(interval);
        if SHUTDOWN.load(Ordering::SeqCst) {
            break;
        }
    }
    Ok(())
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
                    if let Some(p) = io_event
                        .path
                        .as_ref()
                        .or(io_event.from.as_ref())
                        .or(io_event.to.as_ref())
                    {
                        let pb = PathBuf::from(p);
                        if !iv_io_lens::within_depth(&path, &pb, depth) {
                            continue;
                        }
                    }
                    // debounce: skip if same key emitted recently
                    let key = format!(
                        "{}:{}",
                        io_event.event,
                        io_event
                            .path
                            .clone()
                            .or_else(|| io_event.from.clone())
                            .unwrap_or_default()
                    );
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

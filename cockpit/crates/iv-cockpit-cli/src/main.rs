use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use iv_adapter::Adapter;
use iv_cockpit_core::{
    default_out_dir, infuse_prompt, run_drip, Database, DripRequest, EventLog, Project, Thread,
    WorktreeManager,
};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "iv-cockpit", version)]
struct Cli {
    #[arg(long, env = "IV_HOME")]
    iv_home: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Commands,
}

#[derive(Subcommand)]
enum Commands {
    Project {
        #[command(subcommand)]
        c: ProjectCmd,
    },
    Thread {
        #[command(subcommand)]
        c: ThreadCmd,
    },
    Session {
        #[command(subcommand)]
        c: SessionCmd,
    },
    ContextDrip {
        #[arg(long)]
        project: String,
        #[arg(long)]
        out: String,
        #[arg(long)]
        task: Option<String>,
        #[arg(long)]
        question: Option<String>,
        #[arg(long, default_value_t = 4000)]
        budget: u64,
    },
}

#[derive(Subcommand)]
enum ProjectCmd {
    Add {
        #[arg(long)]
        name: String,
        #[arg(long)]
        path: String,
        #[arg(long, default_value = "main")]
        default_branch: String,
    },
    List,
}
#[derive(Subcommand)]
enum ThreadCmd {
    List {
        #[arg(long)]
        project: Option<String>,
    },
    New {
        #[arg(long)]
        project: String,
        #[arg(long)]
        title: String,
        #[arg(long)]
        base: Option<String>,
    },
    Run {
        #[arg(long)]
        thread: String,
        #[arg(long)]
        prompt: String,
    },
    Events {
        #[arg(long)]
        thread: String,
    },
    Archive {
        #[arg(long)]
        thread: String,
    },
}
#[derive(Subcommand)]
enum SessionCmd {
    Stop {
        #[arg(long)]
        session: String,
    },
}

fn home(cli: &Cli) -> PathBuf {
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

fn db_path(home: &std::path::Path) -> PathBuf {
    home.join("cockpit.sqlite")
}

fn open_db(cli: &Cli) -> Result<Database> {
    let h = home(cli);
    std::fs::create_dir_all(&h)?;
    Database::open(&db_path(&h))
}

fn find_project(conn: &rusqlite::Connection, key: &str) -> Result<String> {
    // key can be id or name
    let mut stmt = conn.prepare("SELECT id FROM project WHERE id=?1 OR name=?1")?;
    let id: String = stmt
        .query_row([key], |r| r.get(0))
        .context("project not found")?;
    Ok(id)
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match &cli.cmd {
        Commands::Project { c } => match c {
            ProjectCmd::Add {
                name,
                path,
                default_branch,
            } => {
                let db = open_db(&cli)?;
                let p = Project::add(&db.conn, name, path, default_branch)?;
                println!("added project {} ({})", p.name, p.id);
            }
            ProjectCmd::List => {
                let db = open_db(&cli)?;
                for p in Project::list(&db.conn)? {
                    println!("{}  {}  {}  {}", p.id, p.name, p.path, p.default_branch);
                }
            }
        },
        Commands::Thread { c } => match c {
            ThreadCmd::List { project } => {
                let db = open_db(&cli)?;
                let pid = project
                    .as_ref()
                    .map(|k| find_project(&db.conn, k))
                    .transpose()?;
                for t in Thread::list(&db.conn, pid.as_deref())? {
                    println!(
                        "{}  {}  {}  {}  {}",
                        t.id,
                        t.project_id,
                        t.title,
                        t.status,
                        t.worktree_path.clone().unwrap_or_default()
                    );
                }
            }
            ThreadCmd::New {
                project,
                title,
                base,
            } => {
                let db = open_db(&cli)?;
                let pid = find_project(&db.conn, project)?;
                // get project path + default branch
                let (ppath, dbranch): (String, String) = db.conn.query_row(
                    "SELECT path, default_branch FROM project WHERE id=?1",
                    [&pid],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )?;
                let base_ref = base.clone().unwrap_or(dbranch.clone());
                // create worktree
                let tid = uuid::Uuid::new_v4().to_string();
                let h = home(&cli);
                let dest = h.join("worktrees").join(&pid).join(&tid);
                let branch = format!("iv/{}-{}", tid, slug(title));
                WorktreeManager::create(std::path::Path::new(&ppath), &dest, &branch, &base_ref)?;
                // now persist thread with known id? Thread::create generates id; we already generated tid mismatch.
                // Instead create thread first? Need worktree path. Let's create thread record with generated id by calling a variant.
                // We'll insert manually via Thread::create then move worktree? Simpler: create thread first (no worktree), then worktree, then update.
                // Rework: generate thread id first.
                // Already have tid; insert thread manually.
                let now = chrono::Utc::now().to_rfc3339();
                db.conn.execute(
                    "INSERT INTO thread (id,project_id,title,status,worktree_path,branch,base_ref,permission_mode,created_at,updated_at) VALUES (?1,?2,?3,'active',?4,?5,?6,'supervised',?7,?7)",
                    rusqlite::params![tid, pid, title, dest.to_string_lossy().to_string(), branch, base_ref, now],
                )?;
                println!("created thread {} worktree {}", tid, dest.display());
            }
            ThreadCmd::Run { thread, prompt } => {
                let db = open_db(&cli)?;
                let (tid, wpath): (String, Option<String>) = db
                    .conn
                    .query_row(
                        "SELECT id, worktree_path FROM thread WHERE id=?1",
                        [thread],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .context("thread not found")?;
                let cwd = wpath.clone().unwrap_or_else(|| ".".to_string());
                let source: String = db.conn.query_row(
                    "SELECT p.path FROM thread t JOIN project p ON p.id = t.project_id WHERE t.id=?1",
                    [&tid],
                    |r| r.get(0),
                )?;
                let out_dir = default_out_dir(std::path::Path::new(&cwd));
                let infused = match run_drip(&DripRequest {
                    source: PathBuf::from(&source),
                    out_dir: out_dir.clone(),
                    task: None,
                    question: Some(prompt.clone()),
                    budget: 4000,
                }) {
                    Ok(pack) => {
                        let log = EventLog { conn: &db.conn };
                        let ev = iv_adapter::NormalizedEvent {
                            seq: 0,
                            ts: chrono::Utc::now(),
                            event_type: iv_adapter::EventType::System,
                            actor: "iv".to_string(),
                            payload: serde_json::json!({
                                "kind": "context.drip",
                                "markdown": pack.markdown_path,
                                "json": pack.json_path
                            }),
                            parent_id: None,
                        };
                        log.append(&tid, None, &ev)?;
                        infuse_prompt(&pack.markdown, prompt)
                    }
                    Err(e) => {
                        eprintln!("iv context drip skipped: {e}");
                        prompt.clone()
                    }
                };
                let adapter = iv_adapter_opencode::OpenCodeAdapter::new("opencode");
                // session record
                let sid = uuid::Uuid::new_v4().to_string();
                let now = chrono::Utc::now().to_rfc3339();
                db.conn.execute(
                    "INSERT INTO session (id,thread_id,adapter_id,status,started_at,cwd) VALUES (?1,?2,'opencode','running',?3,?4)",
                    rusqlite::params![sid, tid, now, cwd],
                )?;
                let run = adapter.start(
                    &infused,
                    std::path::Path::new(&cwd),
                    iv_adapter::PermissionMode::Supervised,
                )?;
                let log = EventLog { conn: &db.conn };
                for ev in &run.events {
                    log.append(&tid, Some(&sid), ev)?;
                }
                // exit event
                let ts = chrono::Utc::now();
                let exit_ev = iv_adapter::NormalizedEvent {
                    seq: 0,
                    ts,
                    event_type: iv_adapter::EventType::Exit,
                    actor: "opencode".to_string(),
                    payload: serde_json::json!({"code": run.exit_code}),
                    parent_id: None,
                };
                log.append(&tid, Some(&sid), &exit_ev)?;
                // update session
                db.conn.execute("UPDATE session SET status='completed', ended_at=?1, external_session_ref=?2 WHERE id=?3",
                    rusqlite::params![chrono::Utc::now().to_rfc3339(), run.external_session_ref, sid])?;
                println!("session {} completed; {} events", sid, run.events.len() + 1);
            }
            ThreadCmd::Events { thread } => {
                let db = open_db(&cli)?;
                let log = EventLog { conn: &db.conn };
                for e in log.list(thread)? {
                    println!("{}  {}  {}  {}", e.seq, e.ts, e.event_type, e.payload_json);
                }
            }
            ThreadCmd::Archive { thread } => {
                let db = open_db(&cli)?;
                Thread::archive(&db.conn, thread)?;
                println!("archived {}", thread);
            }
        },
        Commands::Session { c } => match c {
            SessionCmd::Stop { session } => {
                let db = open_db(&cli)?;
                db.conn.execute(
                    "UPDATE session SET status='stopped', ended_at=?1 WHERE id=?2",
                    rusqlite::params![chrono::Utc::now().to_rfc3339(), session],
                )?;
                println!("stopped {}", session);
            }
        },
        Commands::ContextDrip {
            project,
            out,
            task,
            question,
            budget,
        } => {
            let db = open_db(&cli)?;
            let pid = find_project(&db.conn, project)?;
            let source: String =
                db.conn
                    .query_row("SELECT path FROM project WHERE id=?1", [&pid], |r| r.get(0))?;
            let pack = run_drip(&DripRequest {
                source: PathBuf::from(source),
                out_dir: PathBuf::from(out),
                task: task.clone(),
                question: question.clone(),
                budget: *budget,
            })?;
            println!(
                "context drip wrote {} and {}",
                pack.markdown_path.display(),
                pack.json_path.display()
            );
        }
    }
    Ok(())
}

fn slug(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

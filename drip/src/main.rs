use clap::{Parser, Subcommand};
use iv::output::{
    drip_summary, parse_budget, recipe_summary, write_pack, write_pack_file, write_snapshot,
    Written,
};
use iv::pack::drip;
use iv::serve::{serve_stdio, ServeCtx, PROTOCOL_VERSION};
use iv::snapshot::{build as build_snapshot, snapshot_is_safe, snapshot_json};
use iv::textutil::expand_home;
use std::env;
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "iv",
    version = "0.1.0",
    about = "IV — the context drip: receipt-backed context packs within a token budget"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Emit context-pack.md and context-pack.json for one task or question within a token budget
    Drip(DripArgs),
    /// Write the pack markdown as one session-start recipe file
    Pack(PackArgs),
    /// Run the MCP server on stdio
    Serve(ServeArgs),
}

#[derive(Parser, Debug)]
struct DripArgs {
    #[arg(long, default_value = "")]
    task: String,
    #[arg(long, default_value = "", allow_hyphen_values = true)]
    question: String,
    #[arg(long, default_value = "")]
    budget: String,
    #[arg(long, default_value = "context-pack")]
    out: String,
    #[arg(long, default_value = "")]
    source: String,
    #[arg(long)]
    explain: bool,
    #[arg(long)]
    snapshot: bool,
}

#[derive(Parser, Debug)]
struct PackArgs {
    #[arg(long, default_value = "")]
    task: String,
    #[arg(long, default_value = "", allow_hyphen_values = true)]
    question: String,
    #[arg(long, default_value = "")]
    budget: String,
    #[arg(long, default_value = "")]
    out: String,
    #[arg(long, default_value = "")]
    source: String,
    #[arg(long)]
    force: bool,
}

#[derive(Parser, Debug)]
struct ServeArgs {
    #[arg(long, default_value = "")]
    source: String,
}

fn resolve_source(source: &str, home: &str) -> Result<String, u8> {
    if source.is_empty() && home.is_empty() {
        eprintln!("iv: HOME is not set; pass --source DIR");
        return Err(2);
    }
    if source.is_empty() {
        Ok(format!("{home}/Projects/studio"))
    } else {
        Ok(expand_home(source, home))
    }
}

fn resolve_selector(task: &str, question: &str) -> Result<(String, String), u8> {
    let task = task.trim().to_string();
    let question = question.trim().to_string();
    if !task.is_empty() && !question.is_empty() {
        eprintln!("iv: pass exactly one of --task or --question, not both");
        return Err(2);
    }
    if task.is_empty() && question.is_empty() {
        eprintln!("iv: --task is required (e.g. --task T-20261224-177) or pass --question \"...\"");
        return Err(2);
    }
    Ok((task, question))
}

fn run_drip(args: DripArgs) -> u8 {
    let (task, question) = match resolve_selector(&args.task, &args.question) {
        Ok(v) => v,
        Err(c) => return c,
    };
    let budget = match parse_budget(args.budget.trim()) {
        Some(v) => v,
        None => {
            eprintln!("iv: --budget is required and must be a non-negative integer");
            return 2;
        }
    };
    let home = env::var("HOME").unwrap_or_default();
    let source = match resolve_source(&args.source, &home) {
        Ok(s) => s,
        Err(c) => return c,
    };
    let out_dir = if args.out.is_empty() {
        "context-pack".to_string()
    } else {
        expand_home(&args.out, &home)
    };
    let question_mode = !question.is_empty();
    let res = drip(&source, &home, &task, &question, budget, args.explain, true);
    let snap = if args.snapshot {
        let s = build_snapshot(&source, &res.pack, question_mode);
        let text = match snapshot_json(&s) {
            Ok(t) => t,
            Err(_) => {
                eprintln!("iv: JSON error");
                return 1;
            }
        };
        if !snapshot_is_safe(&s, &text) {
            eprintln!("iv: refusing to write pack: snapshot failed safety check");
            return 1;
        }
        Some(s)
    } else {
        None
    };
    match write_pack(&res, &out_dir) {
        Ok(Written::Ok) => {}
        Ok(_) => {
            eprintln!("iv: refusing to write pack: output failed safety check");
            return 1;
        }
        Err(e) => {
            eprintln!("{e}");
            return 1;
        }
    }
    if let Some(s) = &snap {
        match write_snapshot(s, &out_dir) {
            Ok(Written::Ok) => {}
            Ok(_) => {
                eprintln!("iv: refusing to write snapshot: output failed safety check");
                return 1;
            }
            Err(e) => {
                eprintln!("{e}");
                return 1;
            }
        }
    }
    print!(
        "{}",
        drip_summary(&res.pack, &out_dir, question_mode, snap.as_ref())
    );
    0
}

fn run_pack(args: PackArgs) -> u8 {
    let (task, question) = match resolve_selector(&args.task, &args.question) {
        Ok(v) => v,
        Err(c) => return c,
    };
    let budget = match parse_budget(args.budget.trim()) {
        Some(v) => v,
        None => {
            eprintln!("iv: --budget is required and must be a non-negative integer");
            return 2;
        }
    };
    if args.out.trim().is_empty() {
        eprintln!("iv: --out FILE is required for pack (the one recipe file to write, e.g. --out AGENTS.md)");
        return 2;
    }
    let home = env::var("HOME").unwrap_or_default();
    let source = match resolve_source(&args.source, &home) {
        Ok(s) => s,
        Err(c) => return c,
    };
    let out_file = expand_home(&args.out, &home);
    let res = drip(&source, &home, &task, &question, budget, false, true);
    match write_pack_file(&res, &out_file, args.force) {
        Ok(Written::Ok) => {
            print!(
                "{}",
                recipe_summary(&res.pack, &out_file, !question.is_empty())
            );
            0
        }
        Ok(Written::Refused) => {
            eprintln!("iv: refusing to write recipe: output failed safety check");
            1
        }
        Ok(Written::Exists) => {
            eprintln!(
                "iv: refusing to write recipe: {out_file} already exists (pass --force to overwrite)"
            );
            1
        }
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

fn run_serve(args: ServeArgs) -> u8 {
    let home = env::var("HOME").unwrap_or_default();
    let source = match resolve_source(&args.source, &home) {
        Ok(s) => s,
        Err(c) => return c,
    };
    eprintln!(
        "iv: serving the drip over MCP on stdio (protocol {PROTOCOL_VERSION}; source {source})"
    );
    match serve_stdio(ServeCtx { source, home }) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("iv: io error: {e}");
            1
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let code = match cli.command {
        Command::Drip(a) => run_drip(a),
        Command::Pack(a) => run_pack(a),
        Command::Serve(a) => run_serve(a),
    };
    ExitCode::from(code)
}

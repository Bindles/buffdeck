//! buffdeck-mcp: stdio MCP server over the flock folder. See `src/flock_mcp.rs`.

#[path = "../flock_mcp.rs"]
mod flock_mcp;
#[cfg(not(windows))]
#[path = "../proc_stat.rs"]
mod proc_stat;
#[path = "../worker_tabs.rs"]
mod worker_tabs;

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut root: Option<PathBuf> = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" | "help" => {
                println!("{}", flock_mcp::HELP);
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("{} {}", flock_mcp::SERVER_NAME, flock_mcp::SERVER_VERSION);
                return ExitCode::SUCCESS;
            }
            "--root" => match args.next() {
                Some(p) => root = Some(PathBuf::from(p)),
                None => {
                    eprintln!("buffdeck-mcp: --root needs a path");
                    return ExitCode::from(2);
                }
            },
            other => {
                eprintln!("buffdeck-mcp: unknown argument: {other}");
                eprintln!("{}", flock_mcp::HELP);
                return ExitCode::from(2);
            }
        }
    }
    let ctx = flock_mcp::Ctx::from_env(root);
    match flock_mcp::serve(&ctx) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("buffdeck-mcp: {e}");
            ExitCode::FAILURE
        }
    }
}

//! Pure Rust CLI for syncing LLM agent/command/skill configurations (`llm-configurer`).

use clap::{Parser, Subcommand};
use doc_curation::llm::configurer::{run_skill_review, run_symlinks, run_sync};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "llm-configurer", about = "Sync and symlink doc_curation LLM harness configs")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    #[arg(long, global = true)]
    dry_run: bool,
    #[arg(long, global = true)]
    prune: bool,
}

#[derive(Subcommand)]
enum Commands {
    Sync {
        #[arg(long)]
        harnesses: Vec<String>,
    },
    Symlinks {
        #[arg(long)]
        private_root: Option<PathBuf>,
    },
    SkillReview {
        #[arg(long)]
        skills: Vec<String>,
        #[arg(long, default_value_t = 400)]
        max_line_len: usize,
        #[arg(long, default_value_t = 700)]
        max_desc_len: usize,
    },
    All,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let ddir = cli.data_dir.as_deref();
    let res = match cli.command.unwrap_or(Commands::All) {
        Commands::Sync { harnesses } => run_sync(ddir, &harnesses, cli.dry_run),
        Commands::Symlinks { private_root } => {
            run_symlinks(ddir, private_root.as_deref(), cli.dry_run, cli.prune)
        }
        Commands::SkillReview {
            skills,
            max_line_len,
            max_desc_len,
        } => run_skill_review(ddir, &skills, max_line_len, max_desc_len),
        Commands::All => {
            run_sync(ddir, &[], cli.dry_run)
                .and_then(|()| run_symlinks(ddir, None, cli.dry_run, cli.prune))
        }
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

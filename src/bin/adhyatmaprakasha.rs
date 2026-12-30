use clap::{Parser, Subcommand};
use doc_curation::scraping::misc_sites::adhyatmaprakasha;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "adhyatmaprakasha", about = "Adhyatmaprakasha magazine crawler, Colab OCR stager, and Markdown exporter")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Crawl volumes.php -> issue.php -> toc.php + magazineReader.php into a resumable JSON manifest
    CrawlManifest {
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        vol_start: Option<u32>,
        #[arg(long)]
        vol_end: Option<u32>,
        #[arg(long, default_value_t = 4)]
        workers: usize,
    },
    /// Stage a URL-backed Chitrapathak-2 Colab batch (zero local JPG downloads)
    StageColab {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        volumes: Option<String>,
        #[arg(long)]
        issues: Option<String>,
        #[arg(long)]
        staging_dir: PathBuf,
        #[arg(long)]
        batch_name: Option<String>,
        #[arg(long)]
        drive_upload: bool,
        #[arg(long)]
        google_key: Option<String>,
    },
    /// Export Chitrapathak-2 OCR results (.jsonl or _results.zip) to Devanagari Markdown
    ExportMd {
        #[arg(long)]
        manifest: PathBuf,
        #[arg(long)]
        results: PathBuf,
        #[arg(long)]
        dest_dir: PathBuf,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let res: Result<(), String> = match cli.command {
        Commands::CrawlManifest { out, vol_start, vol_end, workers } => {
            adhyatmaprakasha::crawl_manifest(&out, vol_start, vol_end, workers).map(|mf| {
                let total_issues: usize = mf.volumes.iter().map(|v| v.issues.len()).sum();
                let total_pages: usize = mf.volumes.iter().flat_map(|v| &v.issues).map(|i| i.page_urls.len()).sum();
                println!("Crawled {} volumes, {} issues, {} pages -> {}", mf.volumes.len(), total_issues, total_pages, out.display());
            })
        }
        Commands::StageColab { manifest, volumes, issues, staging_dir, batch_name, drive_upload, google_key } => {
            adhyatmaprakasha::stage_colab_batch(
                &manifest,
                volumes.as_deref(),
                issues.as_deref(),
                &staging_dir,
                batch_name.as_deref(),
                drive_upload,
                google_key.as_deref(),
            ).map(|batch| {
                println!("{}", serde_json::to_string_pretty(&batch).unwrap());
            })
        }
        Commands::ExportMd { manifest, results, dest_dir } => {
            adhyatmaprakasha::export_markdown(&manifest, &results, &dest_dir).map(|files| {
                println!("Exported {} issue Markdown file(s) under {}", files.len(), dest_dir.display());
            })
        }
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            ExitCode::FAILURE
        }
    }
}

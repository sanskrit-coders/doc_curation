//! Unified pure-Rust CLI for `doc_curation`.

use clap::{Parser, Subcommand};
use doc_curation::llm::configurer::{run_symlinks, run_sync};
use doc_curation::llm::session::{airsession_to_transcript, list_airsession_prompts};
use doc_curation::pdf::compressor::{clean_obsolete_double_pdfs, downsize_directory, find_exact_duplicate_pdfs};
use doc_curation::pdf::drive_ocr::split_and_ocr_on_drive;
use doc_curation::pdf::drive_viewonly::{download_drive_pdf, extract_file_id};
use doc_curation::pdf::font_decoder::{inspect_pdf_fonts, scan_decodable_pdfs};
use doc_curation::pdf::ocr::{
    chitrapathak_ocr, datalab_ocr, kaggle_common::PdfPageTarget, qwen_vl, sansar_ocr,
};
use doc_curation::pdf::splitter::{inventory_double_page_pdfs, split_all_double_page_pdfs};
use doc_curation::remote_jobs::{cancel_kaggle_session, run_on_kaggle_interactive};
use doc_curation::sanskrit::accent::auditor::audit_directory_trees_with_options;
use doc_curation::sanskrit::accent::backfill::backfill_corpora_in_directories;
use doc_curation::sanskrit::grammar_lookup;
use doc_curation::sanskrit::hyphenator::hyphene;
use doc_curation::sanskrit::proofread_check::check_markdown;
use doc_curation::scraping::misc_sites::{indike, indike_batch};
use doc_curation::scraping::telegram::channel_pdfs::{download_channel_pdfs, DEFAULT_EXTENSIONS};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "doc-curation", about = "Pure Rust Sanskrit document curation CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Sync and symlink LLM harness configurations
    LlmConfig {
        #[arg(default_value = "all")]
        action: String,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        prune: bool,
    },
    /// Inspect or transcribe JetBrains Air .airsession files
    LlmSession {
        session_path: PathBuf,
        #[arg(long)]
        list_prompts: bool,
        #[arg(long)]
        dest: Option<PathBuf>,
        #[arg(long)]
        all: bool,
        #[arg(long)]
        prompt_filter: Option<String>,
    },
    /// Pāṇini sūtra / svara / Monier-Williams lookup and citation verification
    Grammar {
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
    /// Check Markdown files for proofreading issues
    ProofreadCheck {
        paths: Vec<PathBuf>,
    },
    /// Hyphenate Sanskrit text or Markdown files
    Hyphenate {
        text_or_path: String,
        #[arg(long)]
        clause_newlines: bool,
    },
    /// Vedic accent audit & corpus backfill
    Accent {
        #[command(subcommand)]
        cmd: AccentCommands,
    },
    /// PDF spread splitting, downsizing, Drive OCR/download, and font inspection
    Pdf {
        #[command(subcommand)]
        cmd: PdfCommands,
    },
    /// Kaggle/Colab VLM OCR staging, kernel push, and Markdown export
    Ocr {
        #[command(subcommand)]
        cmd: OcrCommands,
    },
    /// Unattended Kaggle interactive session runner/canceller
    RemoteJobs {
        #[command(subcommand)]
        cmd: RemoteJobsCommands,
    },
    /// Download deduplicated PDFs from a Telegram channel
    TelegramPdfs {
        #[arg(long)]
        chat: String,
        #[arg(long)]
        out_dir: PathBuf,
        #[arg(long)]
        dedupe_dir: Vec<PathBuf>,
        #[arg(long)]
        index_file: Option<PathBuf>,
        #[arg(long)]
        unique_by_size: bool,
        #[arg(long, default_value_t = 0)]
        limit: usize,
        #[arg(long)]
        dry_run: bool,
    },
    /// Scan Pramāṇa (indike.org) subtrees into JSON manifest or ingest
    Indike {
        #[command(subcommand)]
        cmd: IndikeCommands,
    },
}

#[derive(Subcommand)]
enum AccentCommands {
    Audit {
        dirs: Vec<String>,
        #[arg(long)]
        with_reconciler: bool,
        #[arg(long)]
        check_vp_tiikaa_includes: bool,
    },
    Backfill {
        #[arg(long)]
        dir: Vec<PathBuf>,
        #[arg(long)]
        corpora: Vec<String>,
        #[arg(long)]
        forbid_self_corpus: Option<String>,
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum PdfCommands {
    InventoryDoubles {
        dir_path: PathBuf,
        #[arg(long)]
        state_jsonl: Option<PathBuf>,
        #[arg(long)]
        exclude_dir: Vec<String>,
    },
    SplitDoubles {
        dir_path: PathBuf,
        #[arg(long)]
        inventory_jsonl: Option<PathBuf>,
        #[arg(long)]
        state_jsonl: Option<PathBuf>,
        #[arg(long)]
        exclude_dir: Vec<String>,
    },
    Downsize {
        dir_path: PathBuf,
        #[arg(long, default_value_t = 5.0)]
        min_size_mb: f64,
        #[arg(long, default_value_t = 300)]
        target_dpi: u32,
        #[arg(long, default_value_t = 82)]
        jpeg_quality: u8,
        #[arg(long)]
        dry_run: bool,
    },
    CleanDoubles {
        root_dir: PathBuf,
        #[arg(long)]
        tsv_path: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
    },
    FindDupPdfs {
        root_dir: PathBuf,
        #[arg(long, default_value_t = 0)]
        min_size_bytes: u64,
    },
    DriveOcr {
        pdf_path: PathBuf,
        #[arg(long)]
        google_key: String,
        #[arg(long)]
        dest_md: Option<PathBuf>,
        #[arg(long, default_value_t = 10)]
        small_pdf_pages: usize,
    },
    DriveDownload {
        url_or_id: String,
        out_pdf: PathBuf,
    },
    InspectFonts {
        pdf_path: PathBuf,
    },
    ScanDecodable {
        dir_path: PathBuf,
    },
}

#[derive(Subcommand)]
enum OcrCommands {
    ChitrapathakStage {
        #[arg(long)]
        doc_id: String,
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        pages: Option<String>,
        #[arg(long)]
        staging_dir: PathBuf,
        #[arg(long, default_value = chitrapathak_ocr::DEFAULT_CHITRAPATHAK_DATASET_ID)]
        dataset_id: String,
        #[arg(long, default_value_t = 220)]
        dpi: u32,
        #[arg(long)]
        split_two_column: bool,
        #[arg(long)]
        push: bool,
    },
    ChitrapathakPushKernel {
        #[arg(long)]
        kernel_dir: PathBuf,
        #[arg(long, default_value = chitrapathak_ocr::DEFAULT_CHITRAPATHAK_DATASET_ID)]
        dataset_id: String,
        #[arg(long, default_value = chitrapathak_ocr::DEFAULT_CHITRAPATHAK_KERNEL_ID)]
        kernel_id: String,
        #[arg(long, default_value = "NvidiaTeslaT4")]
        machine_shape: String,
        #[arg(long)]
        dry_run: bool,
    },
    ChitrapathakExport {
        #[arg(long)]
        jsonl: PathBuf,
        #[arg(long)]
        dest: PathBuf,
        #[arg(long)]
        title: Option<String>,
    },
    DatalabStage {
        #[arg(long)]
        doc_id: String,
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        pages: Option<String>,
        #[arg(long, default_value = "surya")]
        model: String,
        #[arg(long)]
        staging_dir: PathBuf,
        #[arg(long, default_value = datalab_ocr::DEFAULT_DATALAB_DATASET_ID)]
        dataset_id: String,
        #[arg(long)]
        push: bool,
    },
    DatalabPushKernel {
        #[arg(long)]
        kernel_dir: PathBuf,
        #[arg(long, default_value = datalab_ocr::DEFAULT_DATALAB_DATASET_ID)]
        dataset_id: String,
        #[arg(long, default_value = datalab_ocr::DEFAULT_DATALAB_KERNEL_ID)]
        kernel_id: String,
        #[arg(long, default_value = "NvidiaTeslaT4")]
        machine_shape: String,
        #[arg(long)]
        dry_run: bool,
    },
    DatalabExport {
        #[arg(long)]
        jsonl: PathBuf,
        #[arg(long)]
        dest: PathBuf,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        keep_headers: bool,
    },
    SansarStage {
        #[arg(long)]
        doc_id: String,
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        pages: Option<String>,
        #[arg(long)]
        staging_dir: PathBuf,
        #[arg(long, default_value = sansar_ocr::DEFAULT_SANSAR_DATASET_ID)]
        dataset_id: String,
        #[arg(long)]
        split_two_column: bool,
        #[arg(long)]
        push: bool,
    },
    SansarPushKernel {
        #[arg(long)]
        kernel_dir: PathBuf,
        #[arg(long, default_value = sansar_ocr::DEFAULT_SANSAR_DATASET_ID)]
        dataset_id: String,
        #[arg(long, default_value = sansar_ocr::DEFAULT_SANSAR_KERNEL_ID)]
        kernel_id: String,
        #[arg(long, default_value = "NvidiaTeslaT4")]
        machine_shape: String,
        #[arg(long)]
        dry_run: bool,
    },
    QwenVlStage {
        #[arg(long)]
        task_id: String,
        #[arg(long)]
        source: PathBuf,
        #[arg(long)]
        pages: Option<String>,
        #[arg(long)]
        staging_dir: PathBuf,
        #[arg(long)]
        push: bool,
    },
}

#[derive(Subcommand)]
enum RemoteJobsCommands {
    KaggleRun {
        #[arg(long)]
        slug: String,
        #[arg(long)]
        script: PathBuf,
        #[arg(long)]
        out_dir: PathBuf,
        #[arg(long)]
        output_files: Vec<String>,
        #[arg(long, default_value = "NvidiaTeslaT4")]
        machine_shape: String,
        #[arg(long, default_value_t = 60.0)]
        poll_interval: f64,
        #[arg(long, default_value_t = 10800.0)]
        max_wait: f64,
    },
    KaggleCancel {
        #[arg(long)]
        session_id: i64,
    },
}

#[derive(Subcommand)]
enum IndikeCommands {
    Scan {
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 6)]
        workers: usize,
        roots: Vec<String>,
    },
    FetchJson {
        node: String,
    },
}

fn parse_pages_usize(spec: Option<&str>) -> Vec<usize> {
    chitrapathak_ocr::parse_pages_arg(spec)
        .into_iter()
        .filter_map(|p| usize::try_from(p).ok())
        .collect()
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.command {
        Commands::LlmConfig { action, dry_run, prune } => match action.as_str() {
            "sync" => run_sync(None, &[], dry_run),
            "symlinks" => run_symlinks(None, None, dry_run, prune),
            _ => run_sync(None, &[], dry_run)
                .and_then(|()| run_symlinks(None, None, dry_run, prune)),
        },
        Commands::LlmSession {
            session_path,
            list_prompts,
            dest,
            all,
            prompt_filter,
        } => {
            if list_prompts {
                let out = list_airsession_prompts(
                    &session_path,
                    false,
                    prompt_filter.as_deref(),
                    None,
                    None,
                    160,
                )?;
                println!("{out}");
            } else {
                let md = airsession_to_transcript(
                    &session_path,
                    true,
                    all,
                    all,
                    true,
                    false,
                    prompt_filter.as_deref(),
                    None,
                    None,
                    None,
                    None,
                )?;
                if let Some(d) = dest {
                    fs::write(&d, md).map_err(|e| e.to_string())?;
                } else {
                    println!("{md}");
                }
            }
            Ok(())
        }
        Commands::Grammar { args } => {
            let code = grammar_lookup::main(&args);
            if code == 0 {
                Ok(())
            } else {
                Err(format!("grammar lookup exited with {code}"))
            }
        }
        Commands::ProofreadCheck { paths } => {
            let mut total_issues = 0usize;
            for p in paths {
                let txt = fs::read_to_string(&p).map_err(|e| e.to_string())?;
                let issues = check_markdown(&txt);
                total_issues += issues.len();
                for iss in issues {
                    println!("{}:{}: [{}] {}", p.display(), iss.line, iss.kind, iss.message);
                }
            }
            if total_issues > 0 {
                return Err(format!("{total_issues} proofreading issue(s) found"));
            }
            Ok(())
        }
        Commands::Hyphenate { text_or_path, clause_newlines } => {
            let p = PathBuf::from(&text_or_path);
            let input = if p.is_file() {
                fs::read_to_string(&p).map_err(|e| e.to_string())?
            } else {
                text_or_path
            };
            println!("{}", hyphene(&input, clause_newlines));
            Ok(())
        }
        Commands::Accent { cmd } => match cmd {
            AccentCommands::Audit {
                dirs,
                with_reconciler,
                check_vp_tiikaa_includes,
            } => {
                let rep = audit_directory_trees_with_options(
                    dirs,
                    true,
                    with_reconciler,
                    check_vp_tiikaa_includes,
                    None,
                    None,
                    None,
                );
                println!("{}", rep.format_summary(20));
                Ok(())
            }
            AccentCommands::Backfill {
                dir,
                corpora,
                forbid_self_corpus,
                dry_run,
            } => {
                let stats = backfill_corpora_in_directories(
                    &dir,
                    &corpora,
                    None,
                    forbid_self_corpus.as_deref(),
                    true,
                    false,
                    &[],
                    doc_curation::hugo_site::VISHVASA_DIR,
                    true,
                    dry_run,
                )?;
                println!("{stats:?}");
                Ok(())
            }
        },
        Commands::Pdf { cmd } => match cmd {
            PdfCommands::InventoryDoubles {
                dir_path,
                state_jsonl,
                exclude_dir,
            } => {
                let val = inventory_double_page_pdfs(
                    &dir_path,
                    12,
                    0.5,
                    150,
                    1.2,
                    true,
                    "-double",
                    &exclude_dir,
                    state_jsonl.as_deref(),
                    false,
                )
                .map_err(|e| e.to_string())?;
                println!("{}", serde_json::to_string_pretty(&val).unwrap());
                Ok(())
            }
            PdfCommands::SplitDoubles {
                dir_path,
                inventory_jsonl,
                state_jsonl,
                exclude_dir,
            } => {
                let out = split_all_double_page_pdfs(
                    &dir_path,
                    "-double",
                    true,
                    0.5,
                    150,
                    false,
                    &exclude_dir,
                    state_jsonl.as_deref(),
                    inventory_jsonl.as_deref(),
                    false,
                )
                .map_err(|e| e.to_string())?;
                println!("{}", serde_json::to_string_pretty(&out).unwrap());
                Ok(())
            }
            PdfCommands::Downsize {
                dir_path,
                min_size_mb,
                target_dpi,
                jpeg_quality,
                dry_run,
            } => {
                let val = downsize_directory(
                    &dir_path,
                    min_size_mb,
                    target_dpi,
                    jpeg_quality,
                    true,
                    0.15,
                    256 * 1024,
                    2,
                    0,
                    None,
                    dry_run,
                    &[],
                )?;
                println!("{}", serde_json::to_string_pretty(&val).unwrap());
                Ok(())
            }
            PdfCommands::CleanDoubles {
                root_dir,
                tsv_path,
                dry_run,
            } => {
                let val = clean_obsolete_double_pdfs(&root_dir, tsv_path.as_deref(), None, dry_run)?;
                println!("{}", serde_json::to_string_pretty(&val).unwrap());
                Ok(())
            }
            PdfCommands::FindDupPdfs {
                root_dir,
                min_size_bytes,
            } => {
                let groups = find_exact_duplicate_pdfs(&root_dir, min_size_bytes)?;
                println!("{}", serde_json::to_string_pretty(&groups).unwrap());
                Ok(())
            }
            PdfCommands::DriveOcr {
                pdf_path,
                google_key,
                dest_md: _,
                small_pdf_pages,
            } => {
                split_and_ocr_on_drive(
                    &pdf_path,
                    PathBuf::from(&google_key).as_path(),
                    small_pdf_pages,
                    1,
                    None,
                    false,
                )?;
                println!("{}.txt", pdf_path.display());
                Ok(())
            }
            PdfCommands::DriveDownload { url_or_id, out_pdf } => {
                let fid = extract_file_id(&url_or_id)?;
                download_drive_pdf(&fid, Some(&out_pdf), 1600, 4, 3, 1, None, false, None)?;
                println!("Saved {}", out_pdf.display());
                Ok(())
            }
            PdfCommands::InspectFonts { pdf_path } => {
                let rep = inspect_pdf_fonts(&pdf_path, 12, None)?;
                println!("{}", serde_json::to_string_pretty(&rep).unwrap());
                Ok(())
            }
            PdfCommands::ScanDecodable { dir_path } => {
                let reps = scan_decodable_pdfs(&dir_path, None, 12, &[]);
                println!("{}", serde_json::to_string_pretty(&reps).unwrap());
                Ok(())
            }
        },
        Commands::Ocr { cmd } => match cmd {
            OcrCommands::ChitrapathakStage {
                doc_id,
                source,
                pages,
                staging_dir,
                dataset_id,
                dpi,
                split_two_column,
                push,
            } => {
                let tgt = PdfPageTarget {
                    doc_id,
                    source_path: source,
                    pages: parse_pages_usize(pages.as_deref()),
                };
                let p = chitrapathak_ocr::stage_chitrapathak_ocr_dataset(
                    &[tgt],
                    &staging_dir,
                    &dataset_id,
                    chitrapathak_ocr::DEFAULT_CHITRAPATHAK_MODEL,
                    chitrapathak_ocr::DEFAULT_PROMPT,
                    dpi,
                    split_two_column,
                    chitrapathak_ocr::DEFAULT_MAX_PIXELS,
                    chitrapathak_ocr::DEFAULT_MAX_NEW_TOKENS,
                    push,
                    true,
                    "Stage scan pages for Chitrapathak-2 Vision OCR",
                )?;
                println!("{}", p.display());
                Ok(())
            }
            OcrCommands::ChitrapathakPushKernel {
                kernel_dir,
                dataset_id,
                kernel_id,
                machine_shape,
                dry_run,
            } => {
                let p = chitrapathak_ocr::push_chitrapathak_kernel(
                    &kernel_dir,
                    &dataset_id,
                    &kernel_id,
                    &machine_shape,
                    !dry_run,
                )?;
                println!("{}", p.display());
                Ok(())
            }
            OcrCommands::ChitrapathakExport { jsonl, dest, title } => {
                let p = chitrapathak_ocr::export_results_to_markdown(
                    &jsonl,
                    &dest,
                    title.as_deref(),
                    true,
                    true,
                    true,
                )?;
                println!("{}", p.display());
                Ok(())
            }
            OcrCommands::DatalabStage {
                doc_id,
                source,
                pages,
                model,
                staging_dir,
                dataset_id,
                push,
            } => {
                let tgt = PdfPageTarget {
                    doc_id,
                    source_path: source,
                    pages: parse_pages_usize(pages.as_deref()),
                };
                let p = datalab_ocr::stage_datalab_ocr_dataset(
                    &[tgt],
                    &staging_dir,
                    &dataset_id,
                    &model,
                    "auto",
                    250,
                    false,
                    datalab_ocr::DEFAULT_MAX_PIXELS,
                    datalab_ocr::DEFAULT_MAX_NEW_TOKENS,
                    8192,
                    push,
                    true,
                    "Stage scan pages for Datalab Vision OCR",
                )?;
                println!("{}", p.display());
                Ok(())
            }
            OcrCommands::DatalabPushKernel {
                kernel_dir,
                dataset_id,
                kernel_id,
                machine_shape,
                dry_run,
            } => {
                let p = datalab_ocr::push_datalab_kernel(
                    &kernel_dir,
                    &dataset_id,
                    &kernel_id,
                    &machine_shape,
                    !dry_run,
                )?;
                println!("{}", p.display());
                Ok(())
            }
            OcrCommands::DatalabExport {
                jsonl,
                dest,
                title,
                keep_headers,
            } => {
                let p = datalab_ocr::export_results_to_markdown(
                    &jsonl,
                    &dest,
                    title.as_deref(),
                    !keep_headers,
                    true,
                )?;
                println!("{}", p.display());
                Ok(())
            }
            OcrCommands::SansarStage {
                doc_id,
                source,
                pages,
                staging_dir,
                dataset_id,
                split_two_column,
                push,
            } => {
                let tgt = PdfPageTarget {
                    doc_id,
                    source_path: source,
                    pages: parse_pages_usize(pages.as_deref()),
                };
                let p = sansar_ocr::stage_sansar_ocr_dataset(
                    &[tgt],
                    &staging_dir,
                    &dataset_id,
                    250,
                    true,
                    split_two_column,
                    sansar_ocr::DEFAULT_SANSAR_MODEL,
                    sansar_ocr::DEFAULT_SANSAR_REVISION,
                    sansar_ocr::DEFAULT_MAX_NEW_TOKENS,
                    "auto",
                    push,
                    "Stage Devanagari scan pages for Sansar OCR 2B",
                )?;
                println!("{}", p.display());
                Ok(())
            }
            OcrCommands::SansarPushKernel {
                kernel_dir,
                dataset_id,
                kernel_id,
                machine_shape,
                dry_run,
            } => {
                let p = sansar_ocr::push_sansar_kernel(
                    &kernel_dir,
                    &dataset_id,
                    &kernel_id,
                    &machine_shape,
                    !dry_run,
                )?;
                println!("{}", p.display());
                Ok(())
            }
            OcrCommands::QwenVlStage {
                task_id,
                source,
                pages,
                staging_dir,
                push,
            } => {
                let t = qwen_vl::QwenVlTask {
                    task_id,
                    source_path: source,
                    pages: parse_pages_usize(pages.as_deref()),
                    prompt: qwen_vl::DEFAULT_OCR_PROMPT.to_string(),
                    system_prompt: String::new(),
                    json_mode: false,
                    include_horizontal_halves: false,
                };
                let p = qwen_vl::stage_qwen_vl_dataset(
                    &[t],
                    &staging_dir,
                    qwen_vl::DEFAULT_QWEN_VL_DATASET_ID,
                    300,
                    qwen_vl::DEFAULT_QWEN_GGUF_REPO,
                    qwen_vl::DEFAULT_QWEN_GGUF_FILE,
                    qwen_vl::DEFAULT_QWEN_MMPROJ_REPO,
                    qwen_vl::DEFAULT_QWEN_MMPROJ_FILE,
                    2400,
                    3072,
                    "42,58",
                    push,
                    "Stage scan images for Kaggle Qwen3-VL OCR/QA",
                )?;
                println!("{}", p.display());
                Ok(())
            }
        },
        Commands::RemoteJobs { cmd } => match cmd {
            RemoteJobsCommands::KaggleRun {
                slug,
                script,
                out_dir,
                output_files,
                machine_shape,
                poll_interval,
                max_wait,
            } => {
                let val = run_on_kaggle_interactive(
                    &slug,
                    &script,
                    &out_dir,
                    &output_files,
                    &BTreeMap::new(),
                    &machine_shape,
                    "job.log",
                    poll_interval,
                    max_wait,
                    true,
                )?;
                println!("{}", serde_json::to_string_pretty(&val).unwrap());
                Ok(())
            }
            RemoteJobsCommands::KaggleCancel { session_id } => {
                let val = cancel_kaggle_session(session_id)?;
                println!("{}", serde_json::to_string_pretty(&val).unwrap());
                Ok(())
            }
        },
        Commands::TelegramPdfs {
            chat,
            out_dir,
            dedupe_dir,
            index_file,
            unique_by_size,
            limit,
            dry_run,
        } => {
            let exts: Vec<String> = DEFAULT_EXTENSIONS.iter().map(|s| (*s).to_string()).collect();
            let val = download_channel_pdfs(
                &chat,
                &out_dir,
                &dedupe_dir,
                None,
                &exts,
                index_file.as_deref(),
                None,
                unique_by_size,
                limit,
                4,
                120.0,
                Some(3600.0),
                dry_run,
                None,
            )?;
            println!("{}", serde_json::to_string_pretty(&val).unwrap());
            Ok(())
        }
        Commands::Indike { cmd } => match cmd {
            IndikeCommands::Scan { out, workers, roots } => {
                let recs = indike_batch::scan_pramana_roots(
                    &roots,
                    None,
                    indike_batch::DEFAULT_SKIP_SUBSTRINGS,
                    &HashSet::new(),
                    workers,
                );
                if let Some(p) = out.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                fs::write(&out, serde_json::to_string_pretty(&recs).unwrap())
                    .map_err(|e| e.to_string())?;
                println!("Wrote {} records to {}", recs.len(), out.display());
                Ok(())
            }
            IndikeCommands::FetchJson { node } => {
                let v = indike::fetch_doc_json(&node)?;
                println!("{}", serde_json::to_string_pretty(&v).unwrap());
                Ok(())
            }
        },
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

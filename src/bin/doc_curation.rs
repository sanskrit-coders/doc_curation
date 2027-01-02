//! Unified pure-Rust CLI for `doc_curation`.

use clap::{Parser, Subcommand};
use doc_curation::ebook::docx_to_md::{convert_docx_to_md, DocxToMdOptions};
use doc_curation::hugo_site::ocr_ingest::{
    ingest_ocr_books, IngestBookSpec, IngestOptions, DEFAULT_VV_ROOT,
};
use doc_curation::hugo_site::VISHVASA_DIR;
use doc_curation::colab_cdp::{
    run_colab_notebook_via_cdp, run_colab_with_account_rotation, ColabRunOptions, DEFAULT_CDP_URL,
};
use doc_curation::kaggle_accounts::{
    activate_kaggle_account_for_run, list_kaggle_account_quotas, load_kaggle_accounts,
    parse_account_spec, register_kaggle_token, rewrite_kaggle_owner, set_active_kaggle_token,
};
use doc_curation::legal;
use doc_curation::legal_redact;
use doc_curation::legal_rti;
use doc_curation::scraping::youtube_transcripts;
use doc_curation::llm::configurer::{run_symlinks, run_sync};
use doc_curation::llm::session::{airsession_to_transcript, list_airsession_prompts};
use doc_curation::llm::proofreader::guards::{
    clean_non_sanskrit_path, rejoin_merger_violations_in_dir, rejoin_merger_violations_in_pair,
    NonSanskritCleanConfig,
};
use doc_curation::llm::proofreader::kaggle_runner::{
    apply_colab_results, prepare_colab_batch as prepare_proofread_colab_batch,
    stage_batch_dataset_with_options, NON_SANSKRIT_EN_SYSTEM_PROMPT,
    NON_SANSKRIT_HI_SYSTEM_PROMPT,
};
use doc_curation::pdf::compressor::{clean_obsolete_double_pdfs, downsize_directory, find_exact_duplicate_pdfs};
use doc_curation::pdf::drive_ocr::{
    ocr_segment_paths, split_and_ocr_on_drive_with_options, DEFAULT_DRIVE_OAUTH_KEY,
};
use doc_curation::pdf::drive_viewonly::{
    download_drive_folder, download_drive_pdf, extract_file_id, DEFAULT_DRIVE_TOKEN_FILE,
};
use doc_curation::pdf::font_decoder::{
    extract_pdf_rtf, extract_pdf_text_bbox, inspect_pdf_fonts, scan_decodable_pdfs, PdfRtfOptions,
};
use doc_curation::pdf::ocr::{
    chitrapathak_ocr, datalab_ocr, kaggle_common::PdfPageTarget, qwen_vl, sansar_ocr,
};
use doc_curation::pdf::splitter::{inventory_double_page_pdfs, split_all_double_page_pdfs};
use doc_curation::remote_jobs::{cancel_kaggle_session, run_on_kaggle_interactive};
use doc_curation::ebook::projects as ebook_projects;
use doc_curation::mail_stream::{dedup as mail_dedup, indiadivine, projects as mail_projects, ramanuja_org};
use doc_curation::sanskrit::accent::auditor::audit_directory_trees_with_options;
use doc_curation::sanskrit::accent::backfill::backfill_corpora_in_directories;
use doc_curation::sanskrit::accent::stats::{
    collect_svara_parishkara_stats, render_svara_parishkara_markdown,
};
use doc_curation::sanskrit::bhagavad_vishayam;
use doc_curation::sanskrit::grammar_lookup;
use doc_curation::sanskrit::hyphenator::{hyphene, mahabharata_pm};
use doc_curation::sanskrit::proofread_check::check_markdown;
use doc_curation::sanskrit::veda::{
    dedup as veda_dedup, ks_ms, paippalada, rk as veda_rk, suutra_includer, taittiriya,
    vaajasaneyi_dedup,
};
use doc_curation::scraping::geni;
use doc_curation::scraping::instagram_web;
use doc_curation::scraping::whatsapp;
use doc_curation::scraping::{x_lists, x_web};
use doc_curation::scraping::misc_sites::{
    indike, indike_batch, meghamaalaa, muktabodha, nyasabhakti, pramana_sync, sanskrit_documents,
};
use doc_curation::scraping::telegram::audit as telegram_audit;
use doc_curation::scraping::telegram::channel_pdfs::{download_channel_pdfs, DEFAULT_EXTENSIONS};
use std::collections::{BTreeMap, HashMap, HashSet};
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
    /// Rejoin accidental dīrgha/guṇa/vṛddhi sandhi merger splits in proofread outputs using raw inputs
    RejoinMergers {
        /// Batch directory containing paired output files (and raw files unless --raw-dir is given)
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Optional separate directory containing raw input files
        #[arg(long)]
        raw_dir: Option<PathBuf>,
        #[arg(long, default_value = "in_")]
        raw_prefix: String,
        #[arg(long, default_value = ".txt")]
        raw_ext: String,
        #[arg(long, default_value = "out_")]
        out_prefix: String,
        #[arg(long, default_value = ".md")]
        out_ext: String,
        /// Single raw input file (pair with --out)
        #[arg(long)]
        raw: Option<PathBuf>,
        /// Single proofread output file (pair with --raw)
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Clean non-Sanskrit proofread Markdown (strip TODO/fences/watermarks, unwrap no-op brackets, normalize pipes/footnotes/pages, balance asterisks)
    CleanNonSanskrit {
        /// Input .md file or directory of proofread chunk files
        #[arg(long)]
        input: PathBuf,
        /// Optional output .md file (required when --input is a directory; defaults to in-place for a file)
        #[arg(long)]
        out: Option<PathBuf>,
        /// Optional raw OCR source file or directory to prune LLM-invented footnote definitions
        #[arg(long)]
        source: Option<PathBuf>,
        #[arg(long)]
        english_hyphens: bool,
        #[arg(long, default_value_t = 0)]
        max_page: usize,
        #[arg(long, default_value_t = 0)]
        initial_last_page: usize,
        #[arg(long)]
        skip_pages: bool,
        /// Strip Google Docs/Drive OCR markdown escapes, stray **, raw brackets, and punctuation-only junk lines
        #[arg(long)]
        drive_ocr_cleanup: bool,
        #[arg(long)]
        extra_drop_regex: Option<String>,
    },
    /// Deterministic OCR-to-Hugo-site batch ingest (clean, optional Tamil/Kannada Devanagarification, proofread-check, archive, git commit/push, map.tsv update)
    IngestOcr {
        /// JSON manifest file containing array of IngestBookSpec objects
        #[arg(long)]
        manifest: PathBuf,
        /// Target Hugo site repository directory (e.g. ~/gitland/vishvAsa/rAmAnujIyam)
        #[arg(long)]
        repo_dir: PathBuf,
        /// Local PDF archive root
        #[arg(long, default_value = DEFAULT_VV_ROOT)]
        vv_root: PathBuf,
        /// Skip copying source PDFs and .txt sidecars to --vv-root
        #[arg(long)]
        no_archive: bool,
        /// Label used in git commit messages
        #[arg(long, default_value = "OCR ingest")]
        commit_label: String,
        /// Pending task description inside <details><summary>TODO: Pending</summary>
        #[arg(long, default_value = "OCR proofreading pending.")]
        pending_note: String,
        /// Omit the <details><summary>TODO: Pending</summary> block
        #[arg(long)]
        no_pending: bool,
        /// Default author frontmatter when an item omits `author`
        #[arg(long, default_value = "")]
        author_default: String,
        /// Optional _index.md path relative to <repo_dir>/content/ to create if missing
        #[arg(long)]
        index_rel: Option<String>,
        #[arg(long)]
        index_title: Option<String>,
        #[arg(long)]
        index_author: Option<String>,
        /// Transliterate Tamil runs (incl. Maṇipravāḷam) to Devanāgarī and verify 0 Tamil chars remain
        #[arg(long)]
        devanagarify_tamil: bool,
        /// Transliterate Kannada runs to Devanāgarī
        #[arg(long)]
        devanagarify_kannada: bool,
        /// Transliterate Telugu runs (incl. Telugu-script Maṇipravāḷam) to Devanāgarī and verify 0 Telugu chars remain
        #[arg(long)]
        devanagarify_telugu: bool,
        /// Value for `map_source` column in map.tsv
        #[arg(long, default_value = "drive-ocr")]
        map_source: String,
        /// Value for `text_extraction_tools` frontmatter array
        #[arg(long, default_value = "drive-ocr")]
        extraction_tool: String,
        #[arg(long)]
        extra_drop_regex: Option<String>,
        /// Optional override path to map.tsv
        #[arg(long)]
        tsv: Option<PathBuf>,
        #[arg(long, default_value = VISHVASA_DIR)]
        vishvasa_dir: String,
        /// Commit and push content, parent repo, and map.tsv
        #[arg(long)]
        push: bool,
        /// Render and validate without archiving or writing files
        #[arg(long)]
        dry_run: bool,
    },
    /// Transliterate Tamil-script runs (incl. Maṇipravāḷam) inside Markdown files to Devanāgarī
    DevanagarifyTamil {
        /// Markdown files or directories to scan recursively
        paths: Vec<PathBuf>,
        /// Only modify files whose frontmatter contains `unicode_script = "devanagari"`
        #[arg(long)]
        only_if_devanagari: bool,
        /// Only modify files whose frontmatter contains `text_extraction_tools =`
        #[arg(long)]
        require_extraction_tools: bool,
        /// Report counts without writing changes
        #[arg(long)]
        dry_run: bool,
    },
    /// Transliterate Kannada-script Markdown files (and stray Indic OCR runs) to Devanāgarī
    DevanagarifyKannada {
        /// Markdown files or directories to scan recursively
        paths: Vec<PathBuf>,
        /// Report counts without writing changes
        #[arg(long)]
        dry_run: bool,
    },
    /// Transliterate Telugu-script Markdown files (and embedded Telugu runs) to Devanāgarī
    DevanagarifyTelugu {
        /// Markdown files or directories to scan recursively
        paths: Vec<PathBuf>,
        /// Report counts without writing changes
        #[arg(long)]
        dry_run: bool,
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
    /// Archive blogs (Substack etc.) into dated Markdown trees
    Blog {
        #[command(subcommand)]
        cmd: BlogCommands,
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
    /// Scrape and match srivaishnavan.com Meghamala texts against vishvAsa
    Meghamaalaa {
        #[command(subcommand)]
        cmd: MeghamaalaaCommands,
    },
    /// Scrape and ingest missing Kannada books from nyasabhakti.com
    Nyasabhakti {
        #[command(subcommand)]
        cmd: NyasabhaktiCommands,
    },
    /// Convert a .docx file to Markdown and extract/optimize embedded images as JPEGs
    DocxToMd {
        docx_path: PathBuf,
        #[arg(long)]
        out_md: PathBuf,
        #[arg(long)]
        images_dir: PathBuf,
        #[arg(long, default_value = "")]
        image_url_prefix: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long, default_value_t = 1800)]
        max_dim: u32,
        #[arg(long, default_value_t = 85)]
        jpeg_quality: u8,
        #[arg(long)]
        no_gallery_index: bool,
    },
    /// Search, fetch, convert, and audit court judgments
    Legal {
        #[command(subcommand)]
        cmd: LegalCommands,
    },
    /// Interleave a pre-paired bilingual JSON stream into a Markdown file or directory
    InterleaveBilingual {
        #[arg(long)]
        json_path: PathBuf,
        #[arg(long)]
        target_dir: PathBuf,
        #[arg(long, default_value = "English")]
        translation_title: String,
        #[arg(long)]
        no_hyphenate: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Convert Sanskrit Markdown into sense-unit विश्वास-प्रस्तुतिः + मूलम् blocks (Tests 1-5 + hyphene)
    TextToBlocks {
        /// Input Sanskrit Markdown file
        input: PathBuf,
        /// Optional output path (defaults to overwriting input)
        #[arg(long)]
        out: Option<PathBuf>,
        /// Optional marker line where Sanskrit body starts (everything up to this line stays intact)
        #[arg(long)]
        start_marker: Option<String>,
        /// Skip hyphene on विश्वास-प्रस्तुतिः
        #[arg(long)]
        no_hyphenate: bool,
        /// Keep [[OLD|NEW]] and [[P...]] verbatim in विश्वास-प्रस्तुतिः instead of resolving to NEW
        #[arg(long)]
        keep_vp_flags: bool,
        /// Wrap post-VP blocks inside <details><summary>सर्वाष् टीकाः</summary>
        #[arg(long)]
        wrap_sarvash_tikah: bool,
    },
    /// Clean OCR translation, convert Sanskrit to blocks (optional), align via local bilingual DP, bind footnotes, and wrap in सर्वाष् टीकाः
    InterleaveTranslation {
        /// Target Sanskrit Markdown file or directory of chapter .md files
        #[arg(long)]
        target: PathBuf,
        /// Plain or <details>-wrapped translation file or directory
        #[arg(long)]
        translation: PathBuf,
        /// Optional output file/directory path (defaults to overwriting --target)
        #[arg(long)]
        out: Option<PathBuf>,
        /// Translation block <summary> title
        #[arg(long, default_value = "Translation")]
        translation_title: String,
        /// Optional <summary> title to extract from --translation instead of treating it as plain text
        #[arg(long)]
        translation_source_summary: Option<String>,
        /// Optional marker line in --target where Sanskrit body starts
        #[arg(long)]
        start_marker: Option<String>,
        /// Run text-to-blocks before interleaving
        #[arg(long)]
        text_to_blocks: bool,
        /// Skip hyphene on विश्वास-प्रस्तुतिः when running text-to-blocks
        #[arg(long)]
        no_hyphenate: bool,
        /// Keep [[OLD|NEW]] and [[P...]] verbatim in विश्वास-प्रस्तुतिः
        #[arg(long)]
        keep_vp_flags: bool,
        /// Split both files at chapter/section boundaries (matching --chapter-regex in translation to `## ` headings in target)
        #[arg(long)]
        split_chapters: bool,
        /// Regex to split chapters in --translation when --split-chapters is set
        #[arg(
            long,
            default_value = r"(?i)\b(?:SECTION|SCECTION|CHAPTER)[\s.\-_]+(?:[IVXLCDM]+|\d+)\b_*"
        )]
        chapter_regex: String,
        /// Wrap non-विश्वास-प्रस्तुतिः cluster blocks inside <details><summary>सर्वाष् टीकाः</summary>
        #[arg(long)]
        wrap_sarvash_tikah: bool,
        /// Preview report without writing output
        #[arg(long)]
        dry_run: bool,
    },
    /// Scrape, query, and match Geni.com family genealogy trees
    Geni {
        #[command(subcommand)]
        cmd: GeniCommands,
    },
    /// Audit WhatsApp dumps (msgstore.db + wa.db + chats/) against janaH/ and scan ME-anchored salient events
    Whatsapp {
        #[command(subcommand)]
        cmd: WhatsappCommands,
    },
    /// Audit Telegram user DMs against janaH/ dossiers (single-session MTProto)
    Telegram {
        #[command(subcommand)]
        cmd: TelegramCommands,
    },
    /// Inspect live X (x.com) sessions in chrome-agent
    X {
        #[command(subcommand)]
        cmd: XCommands,
    },
    /// Post a short text to X and/or WhatsApp Status via chrome-agent CDP
    Social {
        #[command(subcommand)]
        cmd: SocialCommands,
    },
    /// Gather posts from curated X (x.com) lists and build Hugo reports under hindutva.github.io/xnews/
    XNews {
        /// X accounts whose /lists pages to scan (comma-separated or repeatable)
        #[arg(long, value_delimiter = ',', default_values_t = x_lists::DEFAULT_ACCOUNTS.iter().map(|s| s.to_string()).collect::<Vec<_>>())]
        accounts: Vec<String>,
        /// Lookback period (e.g. 7d, 1d, 12h, 2w)
        #[arg(long, default_value = x_lists::DEFAULT_PERIOD)]
        period: String,
        /// Page grouping cadence: weekly (Monday YYYY-MM-DD, default) or daily
        #[arg(long, default_value = "weekly")]
        cadence: String,
        /// Reference date YYYY-MM-DD (defaults to today local)
        #[arg(long)]
        date: Option<String>,
        /// Target Hugo site content directory
        #[arg(long, default_value = x_lists::DEFAULT_OUT_CONTENT_DIR)]
        out_content_dir: String,
        /// Chrome-agent CDP endpoint URL
        #[arg(long, default_value = DEFAULT_CDP_URL)]
        cdp_url: String,
        /// Filter lists by substring in slug, title, or list ID (comma-separated or repeatable)
        #[arg(long, value_delimiter = ',')]
        lists: Vec<String>,
        /// Only include lists owned by each target account (skip followed lists)
        #[arg(long)]
        owned_only: bool,
        /// Also write <LIST_NAME>/YYYY-MM-DD.md for lists with 0 posts in the window
        #[arg(long)]
        include_empty: bool,
        /// Maximum scroll steps per list timeline
        #[arg(long, default_value_t = 60)]
        max_scrolls: usize,
        /// Skip prefilling js_include blocks in overall/YYYY-MM-DD.md
        #[arg(long)]
        no_prefill: bool,
        /// Re-group and re-render existing on-disk reports + overall/ without scraping X
        #[arg(long)]
        reformat_only: bool,
        /// Scrape without writing output Markdown files
        #[arg(long)]
        dry_run: bool,
        /// Print full JSON run summary
        #[arg(long)]
        json: bool,
    },
    /// Build curated EPUB/PDF ebooks (vedAH_Rk, vedAH_yajuH, Apastamba, rAmAnujIyam)
    Ebook {
        #[command(subcommand)]
        cmd: EbookCommands,
    },
    /// Archive Hindu mail streams (Mailman, Google Groups, ramanuja.org Bhakti List)
    MailStream {
        #[command(subcommand)]
        cmd: MailStreamCommands,
    },
    /// Vedic dedup cascades, static inlining, mechanical padapāṭha pruning, Taittirīya & KS/MS tools
    Veda {
        #[command(subcommand)]
        cmd: VedaCommands,
    },
    /// Collect/apply Mahābhārata PM-extra long-token hyphenation maps
    MahabharataPm {
        #[command(subcommand)]
        cmd: MahabharataPmCommands,
    },
    /// Convert sanskritdocuments.org dump into Markdown etext tree
    SanskritDocs {
        #[arg(long, default_value = "/home/vvasuki/gitland/sanskrit/sanskrit-documents-dump/sanskritdocuments.org")]
        src_dir: PathBuf,
        #[arg(long, default_value = "/home/vvasuki/gitland/sanskrit/raw_etexts_private/mixed/sandocs-dump-markdown")]
        dest_dir: PathBuf,
        #[arg(long)]
        overwrite: bool,
    },
    /// Update Muktabodha etext mirror from a downloaded zip archive
    MuktabodhaUpdate {
        #[arg(long)]
        zip_path: PathBuf,
        #[arg(long, default_value = "/home/vvasuki/gitland/sanskrit/raw_etexts/mixed/mukta")]
        out_dir: PathBuf,
        #[arg(long)]
        update_existing: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Extract and interleave Tiruvāymoḻi Bhagavad Viṣayam commentaries (9k, 9k-Skt, 12k, 18k, 24k, 36k, Sīyar Arumpadavurai, Nūṟṟantādi)
    BhagavadVishayam {
        #[arg(long, default_value = "/home/vvasuki/gitland/vishvAsa/rAmAnujIya-kAvyam/content/drAviDam/4k-divya-prabandha/sarva-prastutiH/23_tiru-vAy-moLHi_namm-ALHvAr_2791-3892/sarva-prastutiH")]
        sarva_dir: PathBuf,
        #[arg(long, default_value = "/home/vvasuki/gitland/vishvAsa/rAmAnujIya-kAvyam/content/drAviDam/4k-divya-prabandha/sarva-prastutiH/23_tiru-vAy-moLHi_namm-ALHvAr_2791-3892/bhagavad-viShayam/aNNangarAchAryaH_1975")]
        pba75_dir: PathBuf,
        #[arg(long, default_value = "/home/vvasuki/gitland/vishvAsa/rAmAnujIya-kAvyam/content/drAviDam/4k-divya-prabandha/sarva-prastutiH/23_tiru-vAy-moLHi_namm-ALHvAr_2791-3892/bhagavad-viShayam/che-kRShNamAchAryaH_1925")]
        ck25_dir: PathBuf,
        #[arg(long, default_value = "/home/vvasuki/gitland/vishvAsa/rAmAnujIya-kAvyam/content/drAviDam/vara-vara-saumya-sundara-jAmAtR-muniH/tiruvAy-moLHi-nURRaNDAdi/sarva-prastutiH.md")]
        nrr_path: PathBuf,
        #[arg(long, default_value = "/home/vvasuki/gitland/vishvAsa/rAmAnujIya-kAvyam/content/drAviDam/4k-divya-prabandha/sarva-prastutiH/23_tiru-vAy-moLHi_namm-ALHvAr_2791-3892/bhagavad-viShayam/9k_rangarAmAnuja_sa")]
        rangaramanuja_dir: PathBuf,
        #[arg(long, default_value = "/home/vvasuki/gitland/vishvAsa/rAmAnujIya-kAvyam/content/drAviDam/4k-divya-prabandha/sarva-prastutiH/23_tiru-vAy-moLHi_namm-ALHvAr_2791-3892/bhagavad-viShayam/18k_periya-parakAla-svAmI")]
        parakala18k_dir: PathBuf,
        #[arg(long, value_delimiter = ',', default_values_t = [1usize, 2, 3, 4, 5, 6, 7, 8, 9, 10])]
        centums: Vec<usize>,
        #[arg(long, value_delimiter = ',', default_values_t = vec!["9k".to_string(), "9k_sa".to_string(), "12k".to_string(), "18k".to_string(), "24k".to_string(), "36k".to_string(), "arumpadam".to_string(), "nrr".to_string()])]
        layers: Vec<String>,
        #[arg(long)]
        no_prune_sources: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Assemble selective Telugu-script VLM OCR slices of 1941 Parakāla Maṭha Bhagavad Viṣayam into 9k_sa & 18k Devanāgarī volumes
    ParakalaAssemble {
        #[arg(long)]
        centum: usize,
        #[arg(long, num_args = 1..)]
        slices: Vec<PathBuf>,
        #[arg(long)]
        out_9k: PathBuf,
        #[arg(long)]
        out_18k: PathBuf,
        #[arg(long)]
        title: String,
        #[arg(long)]
        source_note: String,
        #[arg(long)]
        dry_run: bool,
    },
    /// Hyphenate Sanskrit glosses in bilingual 9k_rangarAmAnuja_sa Markdown files while preserving Tamil pratīkas
    ParakalaHyphenate9k {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Format YouTube transcripts (JSON dumps or VTT) into timestamped Hugo Markdown trees
    YoutubeTranscripts {
        #[command(subcommand)]
        cmd: YoutubeTranscriptsCommands,
    },
}

#[derive(Subcommand)]
enum YoutubeTranscriptsCommands {
    /// Render a directory of per-video transcript JSONs into Hugo Markdown subfolders
    Render {
        #[arg(long)]
        raw_dir: PathBuf,
        #[arg(long)]
        out_dir: PathBuf,
        #[arg(long)]
        catalog_json: Option<PathBuf>,
        #[arg(long)]
        rules: Option<PathBuf>,
        #[arg(long)]
        slugs: Option<PathBuf>,
        #[arg(long)]
        root_title: Option<String>,
        #[arg(long)]
        channel_label: Option<String>,
        #[arg(long, default_value_t = 8.0)]
        pause_gap: f64,
        #[arg(long)]
        clean: bool,
    },
    /// Convert a single WebVTT (.vtt) file into timestamped Hugo Markdown
    VttToMd {
        #[arg(long)]
        vtt: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        title: String,
        #[arg(long)]
        url: String,
        #[arg(long, default_value = "YouTube")]
        channel_label: String,
        #[arg(long, default_value_t = 8.0)]
        pause_gap: f64,
    },
}

#[derive(Subcommand)]
enum EbookCommands {
    VedahRk {
        #[arg(long, default_value = "never")]
        overwrite: String,
    },
    ApastambaDharma {
        #[arg(long, default_value = "never")]
        overwrite: String,
    },
    ApastambaGrhya {
        #[arg(long, default_value = "never")]
        overwrite: String,
    },
    EkAgnikanda {
        #[arg(long, default_value = "never")]
        overwrite: String,
        #[arg(long)]
        use_sa_sutra: bool,
    },
    VedahYajuhShukla {
        #[arg(long, default_value = "never")]
        overwrite: String,
    },
    Ramanujiiyam {
        #[arg(long, default_value = "never")]
        overwrite: String,
    },
}

#[derive(Subcommand)]
enum MailStreamCommands {
    Mailman {
        #[arg(long)]
        start_month: Option<String>,
        #[arg(long)]
        jobs: Option<usize>,
        #[arg(long)]
        dry_run: bool,
    },
    GoogleGroups {
        #[arg(long)]
        headless: bool,
        #[arg(long)]
        dry_run: bool,
        #[arg(long, default_value_t = 3)]
        max_attempts: usize,
        #[arg(long, default_value_t = 5)]
        recovery_delay_secs: u64,
    },
    RamanujaOrg {
        #[arg(long)]
        dest_base: Option<PathBuf>,
        #[arg(long, value_delimiter = ',')]
        streams: Option<Vec<String>>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Scrape an Invision Community (IPS4) forum on indiadivine.org into a mail_stream repo
    IndiaDivine {
        #[arg(long, default_value = indiadivine::DEFAULT_FORUM_URL)]
        forum_url: String,
        #[arg(long, default_value = indiadivine::DEST_BASE)]
        dest_base: PathBuf,
        #[arg(long, default_value = indiadivine::DEFAULT_CACHE_DIR)]
        cache_dir: PathBuf,
        #[arg(long, default_value_t = 16)]
        workers: usize,
        #[arg(long, default_value_t = 1)]
        start_page: usize,
        #[arg(long)]
        end_page: Option<usize>,
        #[arg(long)]
        max_topics: Option<usize>,
        #[arg(long)]
        refresh_index: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Deduplicate a mail_stream repo against canonical mail_stream repos and/or internally
    Dedup {
        #[arg(long, default_value = indiadivine::DEST_BASE)]
        target_dir: PathBuf,
        #[arg(long = "canonical-dir", default_values_t = vec![ramanuja_org::DEST_BASE.to_string()])]
        canonical_dirs: Vec<String>,
        #[arg(long)]
        no_internal: bool,
        #[arg(long, default_value_t = 0.85)]
        cross_min_jaccard: f64,
        #[arg(long, default_value_t = 0.88)]
        intra_min_jaccard: f64,
        #[arg(long, default_value_t = 2)]
        workers: usize,
        #[arg(long)]
        apply: bool,
        #[arg(long)]
        report: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum MahabharataPmCommands {
    Collect {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value_t = 40)]
        min_chars: usize,
        #[arg(long)]
        out: PathBuf,
    },
    Apply {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long)]
        token_map: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum VedaCommands {
    CascadeStage {
        #[arg(long)]
        src: String,
        #[arg(long, value_delimiter = ',', required = true)]
        targets: Vec<String>,
        #[arg(long, default_value = veda_dedup::cascade::DEFAULT_HUGO_BASE)]
        hugo_base_dir: String,
        #[arg(long)]
        no_inline_targets: bool,
        #[arg(long)]
        allow_self_static: bool,
        #[arg(long)]
        dry_run: bool,
    },
    SbDedup {
        #[arg(long, default_value = veda_dedup::cascade::DEFAULT_HUGO_BASE)]
        hugo_base_dir: String,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        no_self_static: bool,
    },
    VskVsmDedup {
        #[arg(long)]
        dry_run: bool,
    },
    VskVsmValidate {
        #[arg(long, default_value = veda_dedup::cascade::DEFAULT_HUGO_BASE)]
        hugo_base_dir: String,
    },
    PaippaladaDedup {
        #[arg(long)]
        hugo_base_dir: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        cleanup_single_caller: bool,
    },
    InlineSingleCaller {
        #[arg(long, value_delimiter = ',', required = true)]
        static_roots: Vec<PathBuf>,
        #[arg(long)]
        all_vishvasa_root: Option<PathBuf>,
        #[arg(long)]
        include_sutra: bool,
        #[arg(long)]
        no_prune_zero_caller: bool,
        #[arg(long, default_value = veda_dedup::cascade::DEFAULT_HUGO_BASE)]
        hugo_base_dir: String,
        #[arg(long)]
        dry_run: bool,
    },
    PruneMechanicalPadapatha {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        #[arg(long, default_value = "")]
        host_shakha: String,
        #[arg(long)]
        dry_run: bool,
    },
    UpgradeDetailsPatterns {
        #[arg(required = true)]
        roots: Vec<PathBuf>,
        #[arg(long, default_value = veda_dedup::cascade::DEFAULT_HUGO_BASE)]
        hugo_base_dir: String,
        #[arg(long)]
        no_prefill: bool,
        #[arg(long)]
        dry_run: bool,
    },
    DumpRkSarva {
        #[arg(long, default_value = veda_rk::SAMHITA_DIR_STATIC)]
        static_dir: PathBuf,
        #[arg(long, default_value = veda_rk::SAMHITA_DIR_CONTENT)]
        content_dir: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    EkagnikandaMerge {
        #[arg(long, default_value = taittiriya::ekagnikanda::DEFAULT_HUGO_BASE_DIR)]
        hugo_base_dir: String,
        #[arg(long)]
        dry_run: bool,
    },
    TaittiriyaRkInclude {
        #[arg(long)]
        target: PathBuf,
        #[arg(long)]
        src_dir: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
    },
    TaittiriyaViniyoga {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        #[arg(long, default_value = veda_dedup::cascade::DEFAULT_HUGO_BASE)]
        hugo_base_dir: String,
        #[arg(long)]
        dry_run: bool,
    },
    KsMsValidate {
        #[arg(long, default_value = ks_ms::DEFAULT_KS_SARVA_ROOT)]
        root: PathBuf,
    },
}

#[derive(Subcommand)]
enum TelegramCommands {
    /// Audit Telegram user DMs against janaH/ dossiers (by tg_id, @username, and phone)
    Audit {
        #[arg(long)]
        janah_dir: Option<PathBuf>,
        #[arg(long, default_value_t = 4)]
        min_dm: usize,
        #[arg(long, default_value_t = 10)]
        sample_limit: usize,
        #[arg(long, default_value_t = 0)]
        max_dialogs: usize,
        #[arg(long)]
        only_named: bool,
        #[arg(long, default_value_t = 100)]
        limit: usize,
        #[arg(long)]
        session_file: Option<String>,
        #[arg(long)]
        tokens_toml: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum WhatsappCommands {
    /// Audit WhatsApp DMs & active groups against janaH/ dossiers (including Notes-only phone numbers)
    Audit {
        #[arg(long)]
        dump_dir: Option<PathBuf>,
        #[arg(long)]
        janah_dir: Option<PathBuf>,
        #[arg(long, default_value_t = 50)]
        min_dm: i64,
        #[arg(long, default_value_t = 5)]
        min_me_group: i64,
        #[arg(long, default_value_t = 150)]
        min_group_peer: i64,
        #[arg(long, default_value_t = 100)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Scan WhatsApp chats anchored on ME: messages for emotionally salient / boundary interactions
    Salient {
        #[arg(long)]
        dump_dir: Option<PathBuf>,
        #[arg(long)]
        janah_dir: Option<PathBuf>,
        #[arg(long, default_value_t = 5)]
        min_me_group: i64,
        #[arg(long, default_value_t = 30)]
        min_dm: i64,
        #[arg(long, default_value_t = 3)]
        anchor_radius: usize,
        #[arg(long)]
        after: Option<String>,
        #[arg(long)]
        chat: Option<String>,
        #[arg(long, default_value_t = 3)]
        min_score: i32,
        #[arg(long)]
        exclude_politics: bool,
        #[arg(long, default_value_t = 60)]
        max_chats: usize,
        #[arg(long, default_value_t = 12)]
        max_windows: usize,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Extract all DM and shared-group threads for a person (phone, LID, or name)
    Person {
        #[arg(long)]
        dump_dir: Option<PathBuf>,
        #[arg(long)]
        query: String,
        #[arg(long)]
        anchor_only: bool,
        #[arg(long, default_value_t = 2)]
        anchor_radius: usize,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Audit live WhatsApp Web session in chrome-agent (IndexedDB + DOM chat extraction)
    Web {
        #[arg(long, default_value = DEFAULT_CDP_URL)]
        cdp_url: String,
        #[arg(long)]
        janah_dir: Option<PathBuf>,
        #[arg(long)]
        since: Option<String>,
        #[arg(long, default_value_t = 2)]
        min_dm: i64,
        #[arg(long, default_value_t = 2)]
        min_me_group: i64,
        #[arg(long, default_value_t = 40)]
        limit: usize,
        #[arg(long)]
        chat: Option<String>,
        #[arg(long, default_value_t = 2)]
        scrolls: usize,
        #[arg(long = "download-pattern")]
        download_patterns: Vec<String>,
        #[arg(long)]
        download_dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Send a WhatsApp DM text message and/or document attachments via live WhatsApp Web in chrome-agent
    Send {
        #[arg(long)]
        chat: String,
        #[arg(long, allow_hyphen_values = true)]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
        #[arg(long = "attach")]
        attachments: Vec<PathBuf>,
        #[arg(long, default_value = DEFAULT_CDP_URL)]
        cdp_url: String,
        #[arg(long)]
        llm_name: Option<String>,
        #[arg(long, allow_hyphen_values = true)]
        prompt: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum XCommands {
    /// Inspect live X (x.com) notifications, replies, and X Chat status via chrome-agent CDP
    Web {
        #[arg(long, default_value = "dyugangaa")]
        account: String,
        #[arg(long)]
        cdp_url: Option<String>,
        #[arg(long, default_value = "all")]
        mode: String,
        #[arg(long, default_value_t = 30)]
        limit: usize,
        #[arg(long, default_value_t = 2)]
        scrolls: usize,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum SocialCommands {
    /// Post --body-file text to X (default @dyugangaa), WhatsApp text Status, and optionally Instagram
    Post {
        #[arg(long)]
        body_file: PathBuf,
        #[arg(long, default_value = "dyugangaa")]
        x_account: String,
        #[arg(long)]
        x_cdp_url: Option<String>,
        #[arg(long, default_value = DEFAULT_CDP_URL)]
        whatsapp_cdp_url: String,
        #[arg(long)]
        skip_x: bool,
        #[arg(long)]
        skip_whatsapp: bool,
        /// Also post to Instagram Web UI (auto-renders a quote-card PNG when --instagram-image is omitted)
        #[arg(long)]
        instagram: bool,
        /// Explicit image file for Instagram (implies --instagram)
        #[arg(long)]
        instagram_image: Option<PathBuf>,
        #[arg(long, default_value = instagram_web::DEFAULT_INSTAGRAM_ACCOUNT)]
        instagram_account: String,
        #[arg(long)]
        instagram_cdp_url: Option<String>,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum GeniCommands {
    /// Expand and scrape Geni.com genealogy tree via chrome-agent CDP (capping non-brāhmaṇa branches)
    Scrape {
        #[arg(long, default_value = "6000000001408151471")]
        root_id: String,
        #[arg(long, default_value = "6000000008176366845")]
        spouse_root_id: Option<String>,
        #[arg(long, default_value = DEFAULT_CDP_URL)]
        cdp_url: String,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        cache: Option<PathBuf>,
        #[arg(long = "capped-seed")]
        capped_seeds: Vec<String>,
        #[arg(long = "capped-name")]
        capped_name_patterns: Vec<String>,
        #[arg(long, default_value_t = 2)]
        capped_max_hops: usize,
        #[arg(long, default_value_t = 100000)]
        max_profiles: usize,
    },
    /// Normalize an existing geni_cache.json into a queryable GeniGenealogy JSON file
    ImportCache {
        #[arg(long)]
        cache: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "6000000001408151471")]
        root_id: String,
        #[arg(long, default_value = "6000000008176366845")]
        spouse_root_id: Option<String>,
        #[arg(long = "capped-seed")]
        capped_seeds: Vec<String>,
        #[arg(long = "capped-name")]
        capped_name_patterns: Vec<String>,
        #[arg(long, default_value_t = 2)]
        capped_max_hops: usize,
    },
    /// Query a saved GeniGenealogy file (by name/ID/fuzzy/regex, n shortest paths, common ancestors, or lineage)
    Query {
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        search: Option<String>,
        #[arg(long)]
        id: Option<String>,
        #[arg(long, num_args = 2)]
        path: Vec<String>,
        #[arg(long, default_value_t = 3)]
        n: usize,
        #[arg(long)]
        detours: bool,
        #[arg(long, num_args = 2)]
        common_ancestors: Vec<String>,
        #[arg(long)]
        ancestors: Option<String>,
        #[arg(long)]
        descendants: Option<String>,
        #[arg(long, default_value_t = 8)]
        depth: usize,
        #[arg(long)]
        no_fuzzy: bool,
        #[arg(long)]
        regex: bool,
        #[arg(long)]
        brahmana_only: bool,
        #[arg(long)]
        stats: bool,
        #[arg(long)]
        json: bool,
    },
    /// Cross-reference a janaH/ dossier directory against a saved GeniGenealogy JSON file
    MatchJanah {
        #[arg(long)]
        file: PathBuf,
        #[arg(long)]
        janah_dir: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Convert a GeniGenealogy file between .json, .toml, and .toml.gz
    Convert {
        #[arg(long = "in")]
        in_path: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
}

#[derive(Subcommand)]
enum LegalCommands {
    /// Search Indian Kanoon for judgments matching a query
    SearchIk {
        query: String,
        #[arg(long)]
        doctypes: Option<String>,
        #[arg(long)]
        sort_recent: bool,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Fetch an Indian Kanoon document (ID or URL) and render as Markdown
    FetchIk {
        id_or_url: String,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        court_override: Option<String>,
        #[arg(long)]
        note: Option<String>,
    },
    /// Batch fetch Indian Kanoon documents from a JSON job list with polite rate-limiting and HTML caching
    BatchFetchIk {
        jobs_json: PathBuf,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        #[arg(long, default_value_t = 2500)]
        delay_ms: u64,
    },
    /// Convert a court PDF (local path or URL) to clean Markdown via pdftotext -layout
    PdfToMd {
        pdf_path_or_url: String,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        title: Option<String>,
        #[arg(long)]
        source_url: Option<String>,
    },
    /// Audit cited cases in a Markdown tree against saved judgment files
    AuditCitations {
        dir: PathBuf,
    },
    /// Submit URLs politely to the Wayback Machine Save Page Now endpoint
    ArchiveUrls {
        #[arg(long)]
        url: Vec<String>,
        #[arg(long)]
        urls_file: Option<PathBuf>,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, default_value_t = 2500)]
        delay_ms: u64,
    },
    /// Write a sha256sum-compatible SHA256SUMS.txt manifest over an evidence directory
    Sha256Manifest {
        dir: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Check Tamil Nadu RTI Online status (Unified Status or single --reg-no) via chrome-agent CDP
    TnRtiStatus {
        #[arg(long)]
        email: String,
        #[arg(long)]
        reg_no: Option<String>,
        #[arg(long)]
        mobile: Option<String>,
        #[arg(long, default_value = DEFAULT_CDP_URL)]
        cdp_url: String,
        #[arg(long, default_value = legal_rti::DEFAULT_CAPTCHA_MODEL)]
        model: String,
        #[arg(long, default_value = "gemini.vv")]
        api_key_path: String,
        #[arg(long)]
        captcha: Option<String>,
        #[arg(long)]
        otp: Option<String>,
        #[arg(long, default_value_t = 45)]
        otp_timeout_secs: u64,
        #[arg(long)]
        json: bool,
    },
    /// Detect and Gaussian-blur personal addresses, phone numbers, and IDs across scan images
    RedactImages {
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        #[arg(long)]
        out_dir: PathBuf,
        #[arg(long)]
        boxes_json: Option<PathBuf>,
        #[arg(long)]
        apply_only: bool,
        #[arg(long)]
        pii_hint: Vec<String>,
        #[arg(long)]
        prompt: Option<String>,
        #[arg(long, default_value = legal_redact::DEFAULT_REDACT_MODEL)]
        model: String,
        #[arg(long, default_value = "gemini")]
        api_key_path: Vec<String>,
        #[arg(long, default_value = "MEDIUM")]
        thinking_level: String,
        #[arg(long, default_value_t = 6.0)]
        pad_x: f64,
        #[arg(long, default_value_t = 4.0)]
        pad_y: f64,
        #[arg(long, default_value_t = 20.0)]
        blur_sigma: f32,
        #[arg(long, default_value_t = 2)]
        workers: usize,
        #[arg(long)]
        json: bool,
    },
    /// Audit .txt/.md OCR outputs for leaked PII regex patterns
    AuditLeaks {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        #[arg(long, required = true)]
        pattern: Vec<String>,
        #[arg(long)]
        ignore: Vec<String>,
        #[arg(long)]
        json: bool,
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
        /// Load VedicCorpusCounter (pada-svara + prakRti-svara dicts) to enable cross-corpus checks (incl. पा॰ ६.२.१/६.२.२ pūrvapada verification)
        #[arg(long)]
        with_corpus_counter: bool,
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
    /// Compute corpus-wide svara-pariShkAraH / svara-yoga statistics across vedAH* repos
    Stats {
        #[arg(long)]
        vishvasa_dir: Option<PathBuf>,
        #[arg(long)]
        write_to: Option<PathBuf>,
    },
    /// Reconcile विश्वास-प्रस्तुतिः blocks against canonical पद-पाठः (यान्त्रिकः) across files/dirs
    Reconcile {
        dirs: Vec<PathBuf>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Repair unhyphenated catch-all पा॰ ६.२.१–२ fallback bullets (esp. Vaikhānasa) and reconcile VP
    RepairVaikhanasa621 {
        dirs: Vec<PathBuf>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Generate missing mechanical US-accented `पद-पाठः (यान्त्रिकः)` blocks for Taittirīya Brāhmaṇa/Kāṭhaka files
    TaittiriyaPadapatha {
        paths: Vec<PathBuf>,
        #[arg(long)]
        write: bool,
        #[arg(long)]
        overwrite: bool,
        #[arg(long, default_value_t = 2)]
        workers: usize,
    },
    /// Pure-Rust rebuild of `kyv-tb-*` and/or `kyv-tk-*` Babylon dictionaries
    RebuildTbDicts {
        #[arg(long, default_value = "tb")]
        corpus: String,
        #[arg(long)]
        source_dir: Option<PathBuf>,
        #[arg(long)]
        padasvara_dest: Option<PathBuf>,
        #[arg(long)]
        prakrti_dest: Option<PathBuf>,
    },
    /// Upgrade bare `।`-separated `पद-पाठः (यान्त्रिकः)` blocks to justified bulleted blocks with Pāṇinian rules & cross-corpus counts
    JustifyPadapatha {
        paths: Vec<PathBuf>,
        #[arg(long)]
        forbid_corpus: Option<String>,
        #[arg(long)]
        write: bool,
    },
    /// Replace bare `(मूल-पाठः)` and no-parens bullets in `पद-पाठः (यान्त्रिकः)` blocks with vyākaraṇa/corpus/lexicon justifications
    RecoverMula {
        paths: Vec<PathBuf>,
        #[arg(long)]
        write: bool,
    },
    /// Repair flagged `सन्दिग्ध-विच्छेदः` / `उत्तरपद-खण्डः` split/sandhi fragments via exact rejoins, attested compound rejoins, and sandhi normalization
    RepairSplits {
        paths: Vec<PathBuf>,
        #[arg(long)]
        write: bool,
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
        #[arg(long, default_value = DEFAULT_DRIVE_OAUTH_KEY)]
        google_key: String,
        #[arg(long)]
        dest_md: Option<PathBuf>,
        #[arg(long, default_value_t = 10)]
        small_pdf_pages: usize,
        #[arg(long, default_value_t = 1)]
        start_page: usize,
        #[arg(long)]
        end_page: Option<usize>,
        #[arg(long)]
        detext: bool,
        /// Automatically detext if pdftotext finds an existing embedded text layer
        #[arg(long)]
        auto_detext: bool,
        /// Stitch consecutive pairs of pages horizontally before OCR (for 2-up slides)
        #[arg(long)]
        stitch_two_up: bool,
        /// Keep intermediate split PDFs (recommended for resumable large-book runs)
        #[arg(long)]
        keep_splits: bool,
        /// Skip writing <pdf>.txt (useful when OCR'ing a partial page range)
        #[arg(long)]
        no_assemble: bool,
    },
    /// Combine consecutive pairs of pages (1,2), (3,4), ... side-by-side into a detexted PDF
    StitchTwoUp {
        pdf_path: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, default_value_t = 150)]
        dpi: u32,
        #[arg(long, default_value_t = 82)]
        jpeg_quality: u8,
    },
    /// Batch Google Drive OCR over existing split PDFs/images or a _splits directory without deleting splits
    DriveOcrSegments {
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        #[arg(long, default_value = DEFAULT_DRIVE_OAUTH_KEY)]
        google_key: String,
        /// Delete segment files after OCR (default preserves segments for resumability)
        #[arg(long)]
        delete_splits: bool,
        /// Optional path to concatenate all segment .txt outputs into
        #[arg(long)]
        concat_out: Option<PathBuf>,
    },
    DriveDownload {
        url_or_id: String,
        out_pdf: PathBuf,
    },
    /// Recursively download all files from a Google Drive folder using OAuth tokens.json
    DriveDownloadFolder {
        url_or_id: String,
        out_dir: PathBuf,
        #[arg(long, default_value = DEFAULT_DRIVE_TOKEN_FILE)]
        token_file: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    InspectFonts {
        pdf_path: PathBuf,
    },
    ScanDecodable {
        dir_path: PathBuf,
    },
    /// Extract PDF to pdftortf-compatible RTF (preserving font runs and optional GIDs)
    ToRtf {
        pdf_path: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, default_value_t = 1)]
        first_page: usize,
        #[arg(long)]
        last_page: Option<usize>,
        #[arg(long, default_value_t = true)]
        trim_font_name: bool,
        #[arg(long)]
        glyphids: bool,
        #[arg(long)]
        gid_font: Vec<String>,
    },
    /// Decode a multi-font RTF (e.g. from pdftortf / xpdf-rtf) to Unicode text
    DecodeRtf {
        rtf_path: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Extract born-digital PDF text in bbox reading order (with optional drop-cap stitching)
    ExtractText {
        pdf_path: PathBuf,
        #[arg(long, default_value_t = 1)]
        start_page: usize,
        #[arg(long)]
        end_page: Option<usize>,
        /// Stitch split decorative drop-caps onto the topmost overlapping paragraph line
        #[arg(long)]
        drop_caps: bool,
        #[arg(long, default_value_t = 4.0)]
        y_tolerance: f64,
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum OcrCommands {
    ChitrapathakStage {
        #[arg(long)]
        doc_id: Option<String>,
        #[arg(long)]
        source: Option<PathBuf>,
        #[arg(long)]
        pages: Option<String>,
        #[arg(long)]
        targets_json: Option<PathBuf>,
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
        #[arg(long)]
        colab: bool,
        #[arg(long)]
        batch_name: Option<String>,
        #[arg(long)]
        drive_upload: bool,
        /// Rotate/select Kaggle account(s) (e.g. "all" or "default,alt1,alt2")
        #[arg(long)]
        kaggle_accounts: Option<String>,
        #[arg(long, default_value_t = 0.5)]
        min_gpu_hours: f64,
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
        /// Rotate/select Kaggle account(s) (e.g. "all" or "default,alt1,alt2")
        #[arg(long)]
        kaggle_accounts: Option<String>,
        #[arg(long, default_value_t = 0.5)]
        min_gpu_hours: f64,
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
        doc_id: Option<String>,
        #[arg(long)]
        source: Option<PathBuf>,
        #[arg(long)]
        pages: Option<String>,
        #[arg(long)]
        targets_json: Option<PathBuf>,
        #[arg(long, default_value = "surya")]
        model: String,
        #[arg(long)]
        staging_dir: PathBuf,
        #[arg(long, default_value = datalab_ocr::DEFAULT_DATALAB_DATASET_ID)]
        dataset_id: String,
        #[arg(long, default_value_t = 250)]
        dpi: u32,
        #[arg(long)]
        split_two_column: bool,
        #[arg(long)]
        push: bool,
        #[arg(long)]
        colab: bool,
        #[arg(long)]
        batch_name: Option<String>,
        #[arg(long)]
        drive_upload: bool,
        /// Rotate/select Kaggle account(s) (e.g. "all" or "default,alt1,alt2")
        #[arg(long)]
        kaggle_accounts: Option<String>,
        #[arg(long, default_value_t = 0.5)]
        min_gpu_hours: f64,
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
        /// Rotate/select Kaggle account(s) (e.g. "all" or "default,alt1,alt2")
        #[arg(long)]
        kaggle_accounts: Option<String>,
        #[arg(long, default_value_t = 0.5)]
        min_gpu_hours: f64,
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
        #[arg(long)]
        colab: bool,
        #[arg(long)]
        batch_name: Option<String>,
        #[arg(long)]
        drive_upload: bool,
        /// Rotate/select Kaggle account(s) (e.g. "all" or "default,alt1,alt2")
        #[arg(long)]
        kaggle_accounts: Option<String>,
        #[arg(long, default_value_t = 0.5)]
        min_gpu_hours: f64,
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
        /// Rotate/select Kaggle account(s) (e.g. "all" or "default,alt1,alt2")
        #[arg(long)]
        kaggle_accounts: Option<String>,
        #[arg(long, default_value_t = 0.5)]
        min_gpu_hours: f64,
    },
    QwenVlStage {
        #[arg(long)]
        task_id: Option<String>,
        #[arg(long)]
        source: Option<PathBuf>,
        #[arg(long)]
        pages: Option<String>,
        #[arg(long)]
        targets_json: Option<PathBuf>,
        #[arg(long)]
        prompt: Option<String>,
        #[arg(long)]
        staging_dir: PathBuf,
        #[arg(long)]
        push: bool,
        #[arg(long)]
        colab: bool,
        #[arg(long)]
        batch_name: Option<String>,
        #[arg(long)]
        drive_upload: bool,
        /// Rotate/select Kaggle account(s) (e.g. "all" or "default,alt1,alt2")
        #[arg(long)]
        kaggle_accounts: Option<String>,
        #[arg(long, default_value_t = 0.5)]
        min_gpu_hours: f64,
    },
}

#[derive(Subcommand)]
enum RemoteJobsCommands {
    /// Check GPU/TPU quota across configured Kaggle accounts
    KaggleQuota {
        /// Comma-separated aliases or "all"
        #[arg(long, default_value = "all")]
        accounts: String,
        #[arg(long)]
        json: bool,
    },
    /// Validate and store a Kaggle KGAT_... access token in kunchikA/tokens.toml
    KaggleRegisterToken {
        /// Account alias (e.g. default, alt1, ...)
        #[arg(long)]
        alias: String,
        /// Path to downloaded Kaggle access_token file
        #[arg(long)]
        token_file: Option<PathBuf>,
        /// Read token from X11 clipboard via xclip
        #[arg(long)]
        from_clipboard: bool,
        /// Read token from stdin
        #[arg(long)]
        from_stdin: bool,
    },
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
        /// Rotate/select Kaggle account(s) (e.g. "all" or "default,alt1,alt2")
        #[arg(long)]
        kaggle_accounts: Option<String>,
        #[arg(long, default_value_t = 0.5)]
        min_gpu_hours: f64,
    },
    KaggleCancel {
        #[arg(long)]
        session_id: i64,
        /// Optional Kaggle account alias owning the session
        #[arg(long)]
        kaggle_account: Option<String>,
    },
    /// Drive a staged Colab notebook via logged-in chrome-agent CDP (auto-approves Drive OAuth)
    ColabRun {
        /// Colab Drive file ID or full URL
        #[arg(long)]
        notebook: String,
        #[arg(long, default_value = DEFAULT_CDP_URL)]
        cdp_url: String,
        /// Optional 1-based code-cell indices (e.g. "1-5" or "4,5")
        #[arg(long)]
        cells: Option<String>,
        #[arg(long, default_value_t = 1800)]
        per_cell_timeout_s: u64,
        #[arg(long, default_value_t = 4000)]
        poll_interval_ms: u64,
        #[arg(long)]
        account_hint: Option<String>,
        /// Rotate through chrome-agent account aliases (e.g. "all" or "default,kashcid,sb")
        #[arg(long)]
        accounts: Option<String>,
        /// Directory for BrowserDownloadGuard (defaults to ~/Downloads)
        #[arg(long)]
        download_dir: Option<PathBuf>,
        /// Optional filename expected in download_dir before disconnecting runtime
        #[arg(long)]
        wait_download: Option<String>,
        #[arg(long, default_value_t = 300)]
        wait_download_timeout_s: u64,
        #[arg(long)]
        rerun_completed: bool,
        #[arg(long)]
        keep_runtime: bool,
        #[arg(long)]
        keep_tab: bool,
    },
    /// Stage a Markdown directory (English, Hindi/Nepali, or Sanskrit) for Google Colab batch proofreading
    ProofreadColabStage {
        #[arg(long)]
        src_dir: PathBuf,
        #[arg(long)]
        staging_dir: PathBuf,
        #[arg(long)]
        batch_name: Option<String>,
        #[arg(long, default_value = "unsloth/Qwen3-14B-bnb-4bit")]
        base_model: String,
        /// Language mode: en (non-Sanskrit English+IAST), hi (Hindi/Nepali+Sanskrit), sa (Sanskrit LoRA)
        #[arg(long, default_value = "en")]
        language: String,
        #[arg(long)]
        no_adapter: bool,
        #[arg(long, default_value_t = 1500)]
        max_chunk_chars: usize,
        #[arg(long, default_value_t = 2048)]
        max_new_tokens: usize,
        #[arg(long)]
        drive_upload: bool,
    },
    /// Apply downloaded Colab proofreader_results.zip back onto source .md files with post-guards
    ProofreadColabApply {
        #[arg(long)]
        results_zip: PathBuf,
        #[arg(long)]
        src_dir: PathBuf,
        #[arg(long, default_value_t = true)]
        allow_suggestions: bool,
    },
}

#[derive(Subcommand)]
enum BlogCommands {
    /// Scrape free articles from a Substack archive index (repeat --url for mirrors)
    SubstackDump {
        #[arg(long = "url", required = true)]
        urls: Vec<String>,
        #[arg(long)]
        dir_path: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
    /// Deduplicate a Substack archive and correct dates/titles from the archive API
    SubstackFix {
        #[arg(long = "url", required = true)]
        urls: Vec<String>,
        #[arg(long)]
        dir_path: PathBuf,
        #[arg(long)]
        dry_run: bool,
        #[arg(long)]
        quarantine_dir: Option<PathBuf>,
    },
    /// Run a section of a targets TOML (doc_curation_projects/blog/targets.toml)
    DumpTargets {
        #[arg(long)]
        config: PathBuf,
        /// wordpress|wordpress-monthly|blogspot|rss|substack|substack-fix|mags|word-clouds (default: all scrape sections)
        #[arg(long)]
        section: Option<String>,
        #[arg(long)]
        dry_run: bool,
        /// Print enabled/total counts per section and exit (no scraping)
        #[arg(long)]
        list: bool,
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
    /// Mirror/sync Pramāṇa markdown/release dumps locally
    Sync {
        #[command(subcommand)]
        cmd: IndikeSyncCommands,
    },
}

#[derive(Subcommand)]
enum IndikeSyncCommands {
    Init {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value = pramana_sync::DEFAULT_PRAMANA_BASE)]
        base: String,
        #[arg(long, value_delimiter = ',')]
        parts: Vec<String>,
        #[arg(long)]
        release: Option<String>,
        #[arg(long, default_value = "md")]
        form: String,
        #[arg(long, default_value = "dumps")]
        dumps: String,
        #[arg(long)]
        keep: bool,
        #[arg(long)]
        open_only: bool,
    },
    Update {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long)]
        base: Option<String>,
    },
    Mirror {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value = pramana_sync::DEFAULT_PRAMANA_BASE)]
        base: String,
        #[arg(long)]
        path: String,
        #[arg(long)]
        passages: bool,
        #[arg(long)]
        open_only: bool,
    },
    Plan {
        #[arg(long, default_value = pramana_sync::DEFAULT_PRAMANA_BASE)]
        base: String,
        #[arg(long, default_value = "")]
        path: String,
        #[arg(long, default_value_t = 2)]
        depth: usize,
        #[arg(long, default_value_t = 12)]
        top: usize,
    },
    Status {
        #[arg(long)]
        dir: PathBuf,
        #[arg(long)]
        base: Option<String>,
    },
}

#[derive(Subcommand)]
enum MeghamaalaaCommands {
    MatchVishvasa {
        #[arg(long)]
        catalog: PathBuf,
        #[arg(long)]
        posts: PathBuf,
        #[arg(long, default_value = "/home/vvasuki/gitland/vishvAsa")]
        vishvasa_root: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    DumpText {
        url: String,
        dest: PathBuf,
        #[arg(long, default_value = "devanagari")]
        source_script: String,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        dry_run: bool,
    },
    DumpSeries {
        url: String,
        dest: PathBuf,
        #[arg(long)]
        start_index: Option<usize>,
        #[arg(long)]
        end_index: Option<usize>,
        #[arg(long, default_value = "devanagari")]
        source_script: String,
        #[arg(long)]
        overwrite: bool,
    },
    DumpFromPosts {
        #[arg(long)]
        posts: PathBuf,
        #[arg(long)]
        spec: PathBuf,
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum NyasabhaktiCommands {
    Ingest {
        #[arg(long, default_value = nyasabhakti::DEFAULT_CACHE_DIR)]
        cache_dir: PathBuf,
        #[arg(long, default_value = "/home/vvasuki/gitland/vishvAsa")]
        vishvasa_dir: PathBuf,
        #[arg(long, default_value_t = 12)]
        workers: usize,
        /// Optional book_root_id filter (default: all 3 missing Kannada books)
        #[arg(long)]
        book: Option<String>,
    },
    /// Interleave Devanāgarified Gītābhāṣya Kannada (NSA) into sarvASh_TIkAH + prefill host js_includes
    InterleaveGitabhashya {
        #[arg(long, default_value = nyasabhakti::DEFAULT_CACHE_DIR)]
        cache_dir: PathBuf,
        #[arg(long, default_value = "/home/vvasuki/gitland/vishvAsa")]
        vishvasa_dir: PathBuf,
        #[arg(long, default_value_t = 12)]
        workers: usize,
    },
    /// Interleave Devanāgarified Tiruppāvai Kannada into 02_tirup-pAvai_ANDAL_474-503/_index.md (and fix -+ faux headings)
    InterleaveTiruppavai {
        #[arg(long, default_value = nyasabhakti::DEFAULT_CACHE_DIR)]
        cache_dir: PathBuf,
        #[arg(long, default_value = "/home/vvasuki/gitland/vishvAsa")]
        vishvasa_dir: PathBuf,
        #[arg(long, default_value_t = 12)]
        workers: usize,
    },
}

fn parse_pages_usize(spec: Option<&str>) -> Vec<usize> {
    chitrapathak_ocr::parse_pages_arg(spec)
        .into_iter()
        .filter_map(|p| usize::try_from(p).ok())
        .collect()
}

fn resolve_kaggle_owner_override(
    kaggle_accounts: Option<&str>,
    min_gpu_hours: f64,
) -> Result<Option<String>, String> {
    let spec = kaggle_accounts
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("KAGGLE_ACCOUNTS")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        });
    let Some(spec_str) = spec else {
        return Ok(None);
    };
    let chosen = activate_kaggle_account_for_run(&spec_str, min_gpu_hours)?;
    Ok(Some(chosen.username))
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
        Commands::RejoinMergers {
            dir,
            raw_dir,
            raw_prefix,
            raw_ext,
            out_prefix,
            out_ext,
            raw,
            out,
            dry_run,
        } => {
            if let (Some(r), Some(o)) = (raw.as_ref(), out.as_ref()) {
                let changed = rejoin_merger_violations_in_pair(r, o, dry_run)?;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "checked_files": 1,
                        "modified_files": usize::from(changed),
                        "modified_paths": if changed { vec![o] } else { vec![] },
                        "dry_run": dry_run,
                    }))
                    .unwrap()
                );
                Ok(())
            } else if let Some(d) = dir.as_ref() {
                let rep = rejoin_merger_violations_in_dir(
                    d,
                    raw_dir.as_deref(),
                    &raw_prefix,
                    &raw_ext,
                    &out_prefix,
                    &out_ext,
                    dry_run,
                )?;
                println!("{}", serde_json::to_string_pretty(&rep).unwrap());
                Ok(())
            } else {
                Err("Pass either --dir <DIR> or both --raw <FILE> --out <FILE>".to_string())
            }
        }
        Commands::CleanNonSanskrit {
            input,
            out,
            source,
            english_hyphens,
            max_page,
            initial_last_page,
            skip_pages,
            drive_ocr_cleanup,
            extra_drop_regex,
        } => {
            let cfg = NonSanskritCleanConfig {
                rejoin_english_hyphen_space: english_hyphens,
                max_page,
                initial_last_page,
                skip_pages,
                strip_drive_ocr_artifacts: drive_ocr_cleanup,
                extra_drop_regex,
                ..Default::default()
            };
            let rep = clean_non_sanskrit_path(&input, out.as_deref(), source.as_deref(), &cfg)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "chars": rep.text.chars().count(),
                    "last_page": rep.last_page,
                    "kept_footnotes": rep.kept_footnotes,
                    "dropped_hallucinated_footnotes": rep.dropped_hallucinated_footnotes,
                }))
                .unwrap()
            );
            Ok(())
        }
        Commands::IngestOcr {
            manifest,
            repo_dir,
            vv_root,
            no_archive,
            commit_label,
            pending_note,
            no_pending,
            author_default,
            index_rel,
            index_title,
            index_author,
            devanagarify_tamil,
            devanagarify_kannada,
            devanagarify_telugu,
            map_source,
            extraction_tool,
            extra_drop_regex,
            tsv,
            vishvasa_dir,
            push,
            dry_run,
        } => {
            let raw = fs::read_to_string(&manifest)
                .map_err(|e| format!("Failed reading manifest {}: {e}", manifest.display()))?;
            let specs: Vec<IngestBookSpec> = serde_json::from_str(&raw)
                .map_err(|e| format!("Invalid manifest JSON {}: {e}", manifest.display()))?;
            let opts = IngestOptions {
                repo_dir,
                vv_root,
                no_archive,
                commit_label,
                pending_note,
                no_pending,
                author_default,
                index_rel,
                index_title,
                index_author,
                devanagarify_tamil,
                devanagarify_kannada,
                devanagarify_telugu,
                map_source,
                extraction_tool,
                extra_drop_regex,
                tsv_path: tsv,
                vishvasa_dir,
                push,
                dry_run,
            };
            let summary = ingest_ocr_books(&specs, &opts)?;
            println!("{}", serde_json::to_string_pretty(&summary).unwrap());
            Ok(())
        }
        Commands::DevanagarifyTamil {
            paths,
            only_if_devanagari,
            require_extraction_tools,
            dry_run,
        } => {
            let (scanned, changed) = meghamaalaa::devanagarify_tamil_paths(
                &paths,
                only_if_devanagari,
                require_extraction_tools,
                dry_run,
            )?;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "scanned_md": scanned,
                    "changed_md": changed,
                    "dry_run": dry_run,
                }))
                .unwrap()
            );
            Ok(())
        }
        Commands::DevanagarifyKannada { paths, dry_run } => {
            let (scanned, changed, skipped_legacy_font) =
                doc_curation::sanskrit::fixer::devanagarify_kannada_paths(&paths, dry_run)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "scanned_md": scanned,
                    "changed_md": changed,
                    "skipped_legacy_font": skipped_legacy_font,
                    "dry_run": dry_run,
                }))
                .unwrap()
            );
            Ok(())
        }
        Commands::DevanagarifyTelugu { paths, dry_run } => {
            let (scanned, changed) =
                doc_curation::sanskrit::fixer::devanagarify_telugu_paths(&paths, dry_run)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "scanned_md": scanned,
                    "changed_md": changed,
                    "dry_run": dry_run,
                }))
                .unwrap()
            );
            Ok(())
        }
        Commands::Accent { cmd } => match cmd {
            AccentCommands::Audit {
                dirs,
                with_reconciler,
                check_vp_tiikaa_includes,
                with_corpus_counter,
            } => {
                let vc = if with_corpus_counter {
                    Some(
                        doc_curation::sanskrit::accent::provenance::VedicCorpusCounter::load_or_build(
                            None, None, None, false,
                        ),
                    )
                } else {
                    None
                };
                let counter_ref: Option<&dyn doc_curation::sanskrit::accent::auditor::CounterLike> =
                    vc.as_ref().map(|c| c as &dyn doc_curation::sanskrit::accent::auditor::CounterLike);
                let rep = audit_directory_trees_with_options(
                    dirs,
                    true,
                    with_reconciler,
                    check_vp_tiikaa_includes,
                    None,
                    counter_ref,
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
            AccentCommands::Stats {
                vishvasa_dir,
                write_to,
            } => {
                let root = vishvasa_dir.unwrap_or_else(|| {
                    PathBuf::from(doc_curation::hugo_site::expanduser(
                        doc_curation::hugo_site::VISHVASA_DIR,
                    ))
                });
                let stats = collect_svara_parishkara_stats(&root);
                let md = render_svara_parishkara_markdown(&stats);
                if let Some(dest) = write_to {
                    if let Some(parent) = dest.parent() {
                        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    std::fs::write(&dest, &md).map_err(|e| e.to_string())?;
                    println!(
                        "Wrote {} ({} parishkara rows, {} yoga rows)",
                        dest.display(),
                        stats.parishkara.len(),
                        stats.yoga.len()
                    );
                } else {
                    print!("{md}");
                }
                Ok(())
            }
            AccentCommands::Reconcile { dirs, dry_run } => {
                let empty = std::collections::HashSet::new();
                let mut files_scanned = 0usize;
                let mut files_changed = 0usize;
                let mut total_ops = 0usize;
                for dir in dirs {
                    let iter: Box<dyn Iterator<Item = PathBuf>> = if dir.is_file() {
                        Box::new(std::iter::once(dir))
                    } else {
                        Box::new(
                            walkdir::WalkDir::new(&dir)
                                .into_iter()
                                .filter_map(|e| e.ok())
                                .filter(|e| e.file_type().is_file())
                                .map(|e| e.into_path())
                                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md")),
                        )
                    };
                    for p in iter {
                        let Ok(txt) = std::fs::read_to_string(&p) else { continue };
                        if !txt.contains("पद-पाठः (यान्त्रिकः") || !txt.contains("विश्वास-प्रस्तुतिः") {
                            continue;
                        }
                        files_scanned += 1;
                        let (new_md, logs) = doc_curation::sanskrit::accent::reconciler::reconcile_markdown_blocks(
                            &txt, &empty, true, None, true, true, false, false, 1,
                        );
                        if new_md != txt {
                            files_changed += 1;
                            total_ops += logs.len();
                            println!("{} ({} ops): {}", p.display(), logs.len(), logs.iter().take(3).cloned().collect::<Vec<_>>().join("; "));
                            if !dry_run {
                                std::fs::write(&p, &new_md).map_err(|e| e.to_string())?;
                            }
                        }
                    }
                }
                println!("Reconcile summary: scanned={files_scanned}, changed={files_changed}, ops={total_ops}, dry_run={dry_run}");
                Ok(())
            }
            AccentCommands::RepairVaikhanasa621 { dirs, dry_run } => {
                let st = doc_curation::sanskrit::accent::vaikhanasa_621::repair_vaikhanasa_621_dirs(&dirs, dry_run)?;
                println!("{st:?} (dry_run={dry_run})");
                Ok(())
            }
            AccentCommands::TaittiriyaPadapatha {
                paths,
                write,
                overwrite,
                workers,
            } => {
                for p in &paths {
                    let mut val = doc_curation::sanskrit::accent::taittiriya_padapatha::process_directory(
                        p, write, overwrite, workers,
                    )?;
                    if let Some(obj) = val.as_object_mut() {
                        obj.remove("per_file");
                    }
                    println!("{}: {}", p.display(), val);
                }
                Ok(())
            }
            AccentCommands::RebuildTbDicts {
                corpus,
                source_dir,
                padasvara_dest,
                prakrti_dest,
            } => {
                if corpus.eq_ignore_ascii_case("all") {
                    for cp in ["tb", "tk"] {
                        let st = doc_curation::sanskrit::accent::tb_dicts::rebuild_taittiriya_dicts(
                            cp, None, None, None,
                        )?;
                        println!("{cp}: {st:?}");
                    }
                } else if corpus.eq_ignore_ascii_case("kyv") {
                    for cp in ["tb", "tk", "ms", "ks"] {
                        let st = doc_curation::sanskrit::accent::tb_dicts::rebuild_taittiriya_dicts(
                            cp, None, None, None,
                        )?;
                        println!("{cp}: {st:?}");
                    }
                } else {
                    let st = doc_curation::sanskrit::accent::tb_dicts::rebuild_taittiriya_dicts(
                        &corpus,
                        source_dir.as_deref(),
                        padasvara_dest.as_deref(),
                        prakrti_dest.as_deref(),
                    )?;
                    println!("{corpus}: {st:?}");
                }
                Ok(())
            }
            AccentCommands::JustifyPadapatha {
                paths,
                forbid_corpus,
                write,
            } => {
                let st = doc_curation::sanskrit::accent::taittiriya_padapatha::justify_paths(
                    &paths,
                    forbid_corpus.as_deref(),
                    write,
                )?;
                println!("{st}");
                Ok(())
            }
            AccentCommands::RecoverMula { paths, write } => {
                let st = doc_curation::sanskrit::accent::mula_recovery::recover_mula_paths(
                    &paths, write,
                )?;
                println!("{st}");
                Ok(())
            }
            AccentCommands::RepairSplits { paths, write } => {
                let st = doc_curation::sanskrit::accent::split_repair::repair_splits_paths(
                    &paths, write,
                )?;
                println!("{st}");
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
                start_page,
                end_page,
                detext,
                auto_detext,
                stitch_two_up,
                keep_splits,
                no_assemble,
            } => {
                let effective_detext = detext
                    || (auto_detext && doc_curation::pdf::has_text_layer(&pdf_path, 10, 80));
                let input_pdf = if stitch_two_up {
                    doc_curation::pdf::stitch_two_up_pdf(&pdf_path, None, 150, 82)?
                } else {
                    pdf_path.clone()
                };
                let segs = split_and_ocr_on_drive_with_options(
                    &input_pdf,
                    PathBuf::from(&google_key).as_path(),
                    small_pdf_pages,
                    start_page,
                    end_page,
                    effective_detext && !stitch_two_up,
                    keep_splits,
                    !no_assemble,
                )?;
                if stitch_two_up && !no_assemble {
                    let stitched_txt = PathBuf::from(format!("{}.txt", input_pdf.display()));
                    let final_txt = PathBuf::from(format!("{}.txt", pdf_path.display()));
                    if stitched_txt.is_file() {
                        fs::rename(&stitched_txt, &final_txt).map_err(|e| e.to_string())?;
                    }
                    if !keep_splits {
                        let _ = fs::remove_file(&input_pdf);
                    }
                }
                if !no_assemble {
                    println!("{}.txt", pdf_path.display());
                } else {
                    println!("OCR'd {} segment(s)", segs.len());
                }
                Ok(())
            }
            PdfCommands::StitchTwoUp {
                pdf_path,
                out,
                dpi,
                jpeg_quality,
            } => {
                let dest = doc_curation::pdf::stitch_two_up_pdf(
                    &pdf_path,
                    out.as_deref(),
                    dpi,
                    jpeg_quality,
                )?;
                println!("{}", dest.display());
                Ok(())
            }
            PdfCommands::DriveOcrSegments {
                inputs,
                google_key,
                delete_splits,
                concat_out,
            } => {
                let segs = ocr_segment_paths(
                    PathBuf::from(&google_key).as_path(),
                    &inputs,
                    !delete_splits,
                    concat_out.as_deref(),
                )?;
                println!("Processed {} segment(s)", segs.len());
                Ok(())
            }
            PdfCommands::DriveDownload { url_or_id, out_pdf } => {
                let fid = extract_file_id(&url_or_id)?;
                download_drive_pdf(&fid, Some(&out_pdf), 1600, 4, 3, 1, None, false, None)?;
                println!("Saved {}", out_pdf.display());
                Ok(())
            }
            PdfCommands::DriveDownloadFolder {
                url_or_id,
                out_dir,
                token_file,
                dry_run,
            } => {
                let items = download_drive_folder(&url_or_id, &out_dir, Some(&token_file), dry_run)?;
                println!("{}", serde_json::to_string_pretty(&items).unwrap());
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
            PdfCommands::ToRtf {
                pdf_path,
                out,
                first_page,
                last_page,
                trim_font_name,
                glyphids,
                gid_font,
            } => {
                let rtf = extract_pdf_rtf(
                    &pdf_path,
                    &PdfRtfOptions {
                        start_page: first_page,
                        end_page: last_page,
                        trim_font_name,
                        text_as_glyph_ids: glyphids,
                        gid_fonts: gid_font,
                        ..Default::default()
                    },
                )?;
                if let Some(out_path) = out {
                    std::fs::write(&out_path, rtf).map_err(|e| e.to_string())?;
                } else {
                    print!("{rtf}");
                }
                Ok(())
            }
            PdfCommands::DecodeRtf { rtf_path, out } => {
                let raw = std::fs::read_to_string(&rtf_path).map_err(|e| e.to_string())?;
                let decoded = font_converter::decode_rtf(&raw, &font_converter::RtfDecodeOptions::default());
                if let Some(out_path) = out {
                    std::fs::write(&out_path, decoded).map_err(|e| e.to_string())?;
                } else {
                    print!("{decoded}");
                }
                Ok(())
            }
            PdfCommands::ExtractText {
                pdf_path,
                start_page,
                end_page,
                drop_caps,
                y_tolerance,
                out,
            } => {
                let txt = extract_pdf_text_bbox(
                    &pdf_path,
                    start_page,
                    end_page,
                    drop_caps,
                    y_tolerance,
                )?;
                if let Some(out_path) = out {
                    if let Some(parent) = out_path.parent() {
                        if !parent.as_os_str().is_empty() {
                            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                        }
                    }
                    std::fs::write(&out_path, &txt).map_err(|e| e.to_string())?;
                    println!("Wrote {} ({} chars)", out_path.display(), txt.chars().count());
                } else {
                    print!("{txt}");
                }
                Ok(())
            }
        },
        Commands::Ocr { cmd } => match cmd {
            OcrCommands::ChitrapathakStage {
                doc_id,
                source,
                pages,
                targets_json,
                staging_dir,
                mut dataset_id,
                dpi,
                split_two_column,
                push,
                colab,
                batch_name,
                drive_upload,
                kaggle_accounts,
                min_gpu_hours,
            } => {
                if !colab {
                    if let Some(owner) =
                        resolve_kaggle_owner_override(kaggle_accounts.as_deref(), min_gpu_hours)?
                    {
                        dataset_id = rewrite_kaggle_owner(&dataset_id, &owner);
                    }
                }
                let targets = if let Some(tj) = targets_json.as_ref() {
                    let raw = fs::read_to_string(tj).map_err(|e| e.to_string())?;
                    serde_json::from_str::<Vec<PdfPageTarget>>(&raw).map_err(|e| e.to_string())?
                } else {
                    let doc_id = doc_id.ok_or("Pass --doc-id or --targets-json")?;
                    let source = source.ok_or("Pass --source or --targets-json")?;
                    vec![PdfPageTarget {
                        doc_id,
                        source_path: source,
                        pages: parse_pages_usize(pages.as_deref()),
                    }]
                };
                let p = chitrapathak_ocr::stage_chitrapathak_ocr_dataset(
                    &targets,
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
                if colab {
                    let batch = chitrapathak_ocr::prepare_colab_batch(
                        &p,
                        batch_name.as_deref(),
                        drive_upload,
                        None,
                    )?;
                    println!("{}", serde_json::to_string_pretty(&batch).unwrap());
                } else {
                    println!("{}", p.display());
                }
                Ok(())
            }
            OcrCommands::ChitrapathakPushKernel {
                kernel_dir,
                mut dataset_id,
                mut kernel_id,
                machine_shape,
                dry_run,
                kaggle_accounts,
                min_gpu_hours,
            } => {
                if let Some(owner) =
                    resolve_kaggle_owner_override(kaggle_accounts.as_deref(), min_gpu_hours)?
                {
                    dataset_id = rewrite_kaggle_owner(&dataset_id, &owner);
                    kernel_id = rewrite_kaggle_owner(&kernel_id, &owner);
                }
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
                targets_json,
                model,
                staging_dir,
                mut dataset_id,
                dpi,
                split_two_column,
                push,
                colab,
                batch_name,
                drive_upload,
                kaggle_accounts,
                min_gpu_hours,
            } => {
                if !colab {
                    if let Some(owner) =
                        resolve_kaggle_owner_override(kaggle_accounts.as_deref(), min_gpu_hours)?
                    {
                        dataset_id = rewrite_kaggle_owner(&dataset_id, &owner);
                    }
                }
                let targets = if let Some(tj) = targets_json.as_ref() {
                    let raw = fs::read_to_string(tj).map_err(|e| e.to_string())?;
                    serde_json::from_str::<Vec<PdfPageTarget>>(&raw).map_err(|e| e.to_string())?
                } else {
                    let doc_id = doc_id.ok_or("Pass --doc-id or --targets-json")?;
                    let source = source.ok_or("Pass --source or --targets-json")?;
                    vec![PdfPageTarget {
                        doc_id,
                        source_path: source,
                        pages: parse_pages_usize(pages.as_deref()),
                    }]
                };
                let p = datalab_ocr::stage_datalab_ocr_dataset(
                    &targets,
                    &staging_dir,
                    &dataset_id,
                    &model,
                    "auto",
                    dpi,
                    split_two_column,
                    datalab_ocr::DEFAULT_MAX_PIXELS,
                    datalab_ocr::DEFAULT_MAX_NEW_TOKENS,
                    8192,
                    push,
                    true,
                    "Stage scan pages for Datalab Vision OCR",
                )?;
                if colab {
                    let batch = datalab_ocr::prepare_colab_batch(
                        &p,
                        batch_name.as_deref(),
                        drive_upload,
                        None,
                    )?;
                    println!("{}", serde_json::to_string_pretty(&batch).unwrap());
                } else {
                    println!("{}", p.display());
                }
                Ok(())
            }
            OcrCommands::DatalabPushKernel {
                kernel_dir,
                mut dataset_id,
                mut kernel_id,
                machine_shape,
                dry_run,
                kaggle_accounts,
                min_gpu_hours,
            } => {
                if let Some(owner) =
                    resolve_kaggle_owner_override(kaggle_accounts.as_deref(), min_gpu_hours)?
                {
                    dataset_id = rewrite_kaggle_owner(&dataset_id, &owner);
                    kernel_id = rewrite_kaggle_owner(&kernel_id, &owner);
                }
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
                mut dataset_id,
                split_two_column,
                push,
                colab,
                batch_name,
                drive_upload,
                kaggle_accounts,
                min_gpu_hours,
            } => {
                if !colab {
                    if let Some(owner) =
                        resolve_kaggle_owner_override(kaggle_accounts.as_deref(), min_gpu_hours)?
                    {
                        dataset_id = rewrite_kaggle_owner(&dataset_id, &owner);
                    }
                }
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
                if colab {
                    let batch = sansar_ocr::prepare_colab_batch(
                        &p,
                        batch_name.as_deref(),
                        drive_upload,
                        None,
                    )?;
                    println!("{}", serde_json::to_string_pretty(&batch).unwrap());
                } else {
                    println!("{}", p.display());
                }
                Ok(())
            }
            OcrCommands::SansarPushKernel {
                kernel_dir,
                mut dataset_id,
                mut kernel_id,
                machine_shape,
                dry_run,
                kaggle_accounts,
                min_gpu_hours,
            } => {
                if let Some(owner) =
                    resolve_kaggle_owner_override(kaggle_accounts.as_deref(), min_gpu_hours)?
                {
                    dataset_id = rewrite_kaggle_owner(&dataset_id, &owner);
                    kernel_id = rewrite_kaggle_owner(&kernel_id, &owner);
                }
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
                targets_json,
                prompt,
                staging_dir,
                push,
                colab,
                batch_name,
                drive_upload,
                kaggle_accounts,
                min_gpu_hours,
            } => {
                let mut ds_id = qwen_vl::DEFAULT_QWEN_VL_DATASET_ID.to_string();
                if !colab {
                    if let Some(owner) =
                        resolve_kaggle_owner_override(kaggle_accounts.as_deref(), min_gpu_hours)?
                    {
                        ds_id = rewrite_kaggle_owner(&ds_id, &owner);
                    }
                }
                let prompt_str = prompt.unwrap_or_else(|| qwen_vl::DEFAULT_OCR_PROMPT.to_string());
                let tasks = if let Some(tj) = targets_json.as_ref() {
                    let raw = fs::read_to_string(tj).map_err(|e| e.to_string())?;
                    let tgts = serde_json::from_str::<Vec<PdfPageTarget>>(&raw).map_err(|e| e.to_string())?;
                    tgts.into_iter()
                        .map(|tgt| qwen_vl::QwenVlTask {
                            task_id: tgt.doc_id,
                            source_path: tgt.source_path,
                            pages: tgt.pages,
                            prompt: prompt_str.clone(),
                            system_prompt: String::new(),
                            json_mode: false,
                            include_horizontal_halves: false,
                        })
                        .collect::<Vec<_>>()
                } else {
                    let task_id = task_id.ok_or("Pass --task-id or --targets-json")?;
                    let source = source.ok_or("Pass --source or --targets-json")?;
                    vec![qwen_vl::QwenVlTask {
                        task_id,
                        source_path: source,
                        pages: parse_pages_usize(pages.as_deref()),
                        prompt: prompt_str,
                        system_prompt: String::new(),
                        json_mode: false,
                        include_horizontal_halves: false,
                    }]
                };
                let p = qwen_vl::stage_qwen_vl_dataset(
                    &tasks,
                    &staging_dir,
                    &ds_id,
                    300,
                    qwen_vl::DEFAULT_QWEN_GGUF_REPO,
                    qwen_vl::DEFAULT_QWEN_GGUF_FILE,
                    qwen_vl::DEFAULT_QWEN_MMPROJ_REPO,
                    qwen_vl::DEFAULT_QWEN_MMPROJ_FILE,
                    2400,
                    3072,
                    "42,58",
                    push,
                    "Stage scan images for Kaggle/Colab Qwen3-VL OCR/QA",
                )?;
                if colab {
                    let batch = qwen_vl::prepare_colab_batch(
                        &p,
                        batch_name.as_deref(),
                        drive_upload,
                        None,
                    )?;
                    println!("{}", serde_json::to_string_pretty(&batch).unwrap());
                } else {
                    println!("{}", p.display());
                }
                Ok(())
            }
        },
        Commands::RemoteJobs { cmd } => match cmd {
            RemoteJobsCommands::KaggleQuota { accounts, json } => {
                let rows = list_kaggle_account_quotas(&accounts)?;
                if json {
                    println!("{}", serde_json::to_string_pretty(&rows).unwrap());
                } else {
                    println!(
                        "{:<14} {:<20} {:<18} {:<18} {}",
                        "ALIAS", "USERNAME", "GPU_REMAIN/TOTAL", "TPU_REMAIN/TOTAL", "REFRESH_AT"
                    );
                    for r in &rows {
                        let gpu = r
                            .quota
                            .gpu
                            .as_ref()
                            .map(|q| format!("{:.2}h/{:.2}h", q.remaining_h, q.total_h))
                            .unwrap_or_else(|| "-".to_string());
                        let tpu = r
                            .quota
                            .tpu
                            .as_ref()
                            .map(|q| format!("{:.2}h/{:.2}h", q.remaining_h, q.total_h))
                            .unwrap_or_else(|| "-".to_string());
                        let ref_at = r
                            .quota
                            .gpu
                            .as_ref()
                            .or(r.quota.tpu.as_ref())
                            .map(|q| q.refresh_at.as_str())
                            .unwrap_or("-");
                        println!(
                            "{:<14} {:<20} {:<18} {:<18} {}",
                            r.alias, r.username, gpu, tpu, ref_at
                        );
                    }
                }
                Ok(())
            }
            RemoteJobsCommands::KaggleRegisterToken {
                alias,
                token_file,
                from_clipboard,
                from_stdin,
            } => {
                let raw_tok = if let Some(fp) = token_file {
                    fs::read_to_string(&fp)
                        .map_err(|e| format!("Failed to read {}: {e}", fp.display()))?
                } else if from_clipboard {
                    let out = std::process::Command::new("xclip")
                        .args(["-o", "-selection", "clipboard"])
                        .output()
                        .map_err(|e| format!("Failed to run xclip: {e}"))?;
                    if !out.status.success() {
                        return Err("xclip failed to read clipboard".to_string());
                    }
                    String::from_utf8_lossy(&out.stdout).into_owned()
                } else if from_stdin {
                    use std::io::Read;
                    let mut buf = String::new();
                    std::io::stdin()
                        .read_to_string(&mut buf)
                        .map_err(|e| e.to_string())?;
                    buf
                } else {
                    return Err(
                        "Pass one of --token-file <path>, --from-clipboard, or --from-stdin"
                            .to_string(),
                    );
                };
                let status = register_kaggle_token(&alias, &raw_tok)?;
                println!("{}", serde_json::to_string_pretty(&status).unwrap());
                Ok(())
            }
            RemoteJobsCommands::KaggleRun {
                mut slug,
                script,
                out_dir,
                output_files,
                machine_shape,
                poll_interval,
                max_wait,
                kaggle_accounts,
                min_gpu_hours,
            } => {
                if let Some(owner) =
                    resolve_kaggle_owner_override(kaggle_accounts.as_deref(), min_gpu_hours)?
                {
                    slug = rewrite_kaggle_owner(&slug, &owner);
                }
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
            RemoteJobsCommands::KaggleCancel {
                session_id,
                kaggle_account,
            } => {
                if let Some(spec) = kaggle_account {
                    let all = load_kaggle_accounts()?;
                    let picked = parse_account_spec(&all, &spec)?;
                    if let Some(first) = picked.first() {
                        set_active_kaggle_token(Some(first.token.clone()));
                    }
                }
                let val = cancel_kaggle_session(session_id)?;
                println!("{}", serde_json::to_string_pretty(&val).unwrap());
                Ok(())
            }
            RemoteJobsCommands::ColabRun {
                notebook,
                cdp_url,
                cells,
                per_cell_timeout_s,
                poll_interval_ms,
                account_hint,
                accounts,
                download_dir,
                wait_download,
                wait_download_timeout_s,
                rerun_completed,
                keep_runtime,
                keep_tab,
            } => {
                let mut opts = ColabRunOptions {
                    notebook,
                    cdp_url,
                    cells,
                    per_cell_timeout_s,
                    poll_interval_ms,
                    account_hint,
                    skip_completed: !rerun_completed,
                    disconnect_runtime: !keep_runtime,
                    close_tab: !keep_tab,
                    wait_download_file: wait_download,
                    wait_download_timeout_s,
                    ..Default::default()
                };
                if let Some(d) = download_dir {
                    opts.download_dir = Some(d);
                }
                if let Some(acct_spec) = accounts {
                    let (used_alias, res) = run_colab_with_account_rotation(&opts, &acct_spec)?;
                    let out = serde_json::json!({
                        "account": used_alias,
                        "result": res,
                    });
                    println!("{}", serde_json::to_string_pretty(&out).unwrap());
                } else {
                    let res = run_colab_notebook_via_cdp(&opts)?;
                    println!("{}", serde_json::to_string_pretty(&res).unwrap());
                }
                Ok(())
            }
            RemoteJobsCommands::ProofreadColabStage {
                src_dir,
                staging_dir,
                batch_name,
                base_model,
                language,
                no_adapter,
                max_chunk_chars,
                max_new_tokens,
                drive_upload,
            } => {
                let (use_adapter, custom_prompt) = match language.to_ascii_lowercase().as_str() {
                    "en" => (false, Some(NON_SANSKRIT_EN_SYSTEM_PROMPT)),
                    "hi" | "ne" => (false, Some(NON_SANSKRIT_HI_SYSTEM_PROMPT)),
                    "sa" => (!no_adapter, None),
                    other => {
                        return Err(format!("Unsupported --language '{other}' (use en, hi, or sa)"))
                    }
                };
                let ds_id = format!(
                    "vishvasvasuki/{}",
                    doc_curation::remote_jobs::batch_slug(
                        batch_name.as_deref().unwrap_or("proofread_batch"),
                        "proofread_batch",
                    )
                );
                let staged = stage_batch_dataset_with_options(
                    &src_dir,
                    &staging_dir,
                    &ds_id,
                    language == "sa",
                    true,
                    "",
                    &base_model,
                    use_adapter,
                    custom_prompt,
                    max_chunk_chars,
                    max_new_tokens,
                )?;
                let batch = prepare_proofread_colab_batch(
                    &staged,
                    batch_name.as_deref(),
                    None,
                    drive_upload,
                    None,
                )?;
                println!("{}", serde_json::to_string_pretty(&batch).unwrap());
                Ok(())
            }
            RemoteJobsCommands::ProofreadColabApply {
                results_zip,
                src_dir,
                allow_suggestions,
            } => {
                let updated = apply_colab_results(&results_zip, &src_dir, allow_suggestions)?;
                println!("{}", serde_json::to_string_pretty(&updated).unwrap());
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
        Commands::Blog { cmd } => match cmd {
            BlogCommands::SubstackDump {
                urls,
                dir_path,
                dry_run,
            } => doc_curation::blog::substack::scrape_free_articles_from_index_anchors(
                &urls,
                &dir_path,
                dry_run,
            ),
            BlogCommands::SubstackFix {
                urls,
                dir_path,
                dry_run,
                quarantine_dir,
            } => {
                let stats = doc_curation::blog::substack::fix_archive(
                    &urls,
                    &dir_path,
                    dry_run,
                    quarantine_dir.as_deref(),
                )?;
                println!("{}", serde_json::to_string_pretty(&stats).unwrap());
                Ok(())
            }
            BlogCommands::DumpTargets {
                config,
                section,
                dry_run,
                list,
            } => {
                let targets = doc_curation::blog::targets::BlogTargets::load(&config)?;
                if list {
                    print!("{}", targets.list_summary());
                    return Ok(());
                }
                match section.as_deref() {
                    Some(s) => targets.dump_section(s, dry_run),
                    None => {
                        for s in doc_curation::blog::targets::SECTIONS {
                            if *s == "word-clouds" {
                                continue;
                            }
                            targets.dump_section(s, dry_run)?;
                        }
                        Ok(())
                    }
                }
            }
        },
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
            IndikeCommands::Sync { cmd } => match cmd {
                IndikeSyncCommands::Init {
                    dir,
                    base,
                    parts,
                    release,
                    form,
                    dumps,
                    keep,
                    open_only,
                } => pramana_sync::sync_init(
                    &dir,
                    &base,
                    &parts,
                    release.as_deref(),
                    &form,
                    &dumps,
                    keep,
                    open_only,
                ),
                IndikeSyncCommands::Update { dir, base } => {
                    let (old_r, new_r, u_cnt, d_cnt) =
                        pramana_sync::sync_update(&dir, base.as_deref())?;
                    println!("Updated {old_r} -> {new_r}: {u_cnt} updated, {d_cnt} deleted");
                    Ok(())
                }
                IndikeSyncCommands::Mirror {
                    dir,
                    base,
                    path,
                    passages,
                    open_only,
                } => {
                    let (n, rel) =
                        pramana_sync::sync_mirror(&dir, &base, &path, passages, open_only)?;
                    println!("Mirrored {n} node(s) at release {rel}");
                    Ok(())
                }
                IndikeSyncCommands::Plan {
                    base,
                    path,
                    depth,
                    top,
                } => {
                    let out = pramana_sync::sync_plan(&base, &path, depth, top)?;
                    print!("{out}");
                    Ok(())
                }
                IndikeSyncCommands::Status { dir, base } => {
                    let out = pramana_sync::sync_status(&dir, base.as_deref())?;
                    print!("{out}");
                    Ok(())
                }
            },
        },
        Commands::Meghamaalaa { cmd } => match cmd {
            MeghamaalaaCommands::MatchVishvasa {
                catalog,
                posts,
                vishvasa_root,
                out,
            } => {
                let rep = meghamaalaa::match_catalog_against_vishvasa(
                    &catalog,
                    &posts,
                    &vishvasa_root,
                )?;
                if let Some(p) = out.parent() {
                    fs::create_dir_all(p).map_err(|e| e.to_string())?;
                }
                fs::write(&out, serde_json::to_string_pretty(&rep).unwrap())
                    .map_err(|e| e.to_string())?;
                for b in &rep {
                    let st = if b.matched == b.non_empty && b.non_empty > 0 {
                        "FULL"
                    } else if b.matched > 0 {
                        "PART"
                    } else {
                        "MISS"
                    };
                    let dirs = b
                        .top_dirs
                        .iter()
                        .map(|(d, c)| format!("{d} ({c})"))
                        .collect::<Vec<_>>()
                        .join("; ");
                    println!(
                        "[{st}] {:62} | {:3}/{:3} | {dirs}",
                        b.bucket, b.matched, b.non_empty
                    );
                }
                Ok(())
            }
            MeghamaalaaCommands::DumpText {
                url,
                dest,
                source_script,
                overwrite,
                dry_run,
            } => meghamaalaa::dump_text(&url, &dest, &source_script, overwrite, dry_run),
            MeghamaalaaCommands::DumpSeries {
                url,
                dest,
                start_index,
                end_index,
                source_script,
                overwrite,
            } => meghamaalaa::dump_series(
                &url,
                &dest,
                start_index,
                end_index,
                &source_script,
                overwrite,
            ),
            MeghamaalaaCommands::DumpFromPosts {
                posts,
                spec,
                dry_run,
            } => {
                let n = meghamaalaa::dump_from_posts_json(&posts, &spec, dry_run)?;
                println!("Dumped {n} file(s)");
                Ok(())
            }
        },
        Commands::Nyasabhakti { cmd } => match cmd {
            NyasabhaktiCommands::Ingest {
                cache_dir,
                vishvasa_dir,
                workers,
                book,
            } => match book.as_deref() {
                None => nyasabhakti::ingest_all_missing(&cache_dir, &vishvasa_dir, workers)
                    .map_err(|e| e.to_string()),
                Some("gitabhashya-nsa-kannada") => {
                    nyasabhakti::ingest_gitabhashya_nsa_kannada(&cache_dir, &vishvasa_dir, workers)
                        .map_err(|e| e.to_string())
                }
                Some("sribhashya-nsa-kannada-editor") => {
                    nyasabhakti::ingest_sribhashya_nsa_kannada(&cache_dir, &vishvasa_dir, workers)
                        .map_err(|e| e.to_string())
                }
                Some("tiruppavai-kannada-single-page") => {
                    nyasabhakti::ingest_tiruppavai_kannada(&cache_dir, &vishvasa_dir, workers)
                        .map_err(|e| e.to_string())
                }
                Some(other) => Err(format!("Unsupported book for ingest: {other}")),
            },
            NyasabhaktiCommands::InterleaveGitabhashya {
                cache_dir,
                vishvasa_dir,
                workers,
            } => nyasabhakti::interleave_gitabhashya_to_sarvash_tikah(
                &cache_dir,
                &vishvasa_dir,
                workers,
            )
            .map_err(|e| e.to_string()),
            NyasabhaktiCommands::InterleaveTiruppavai {
                cache_dir,
                vishvasa_dir,
                workers,
            } => nyasabhakti::interleave_tiruppavai_into_sarva(&cache_dir, &vishvasa_dir, workers)
                .map_err(|e| e.to_string()),
        },
        Commands::DocxToMd {
            docx_path,
            out_md,
            images_dir,
            image_url_prefix,
            title,
            max_dim,
            jpeg_quality,
            no_gallery_index,
        } => {
            let mut opts = DocxToMdOptions::new(images_dir, image_url_prefix);
            opts.title = title;
            opts.max_dim = max_dim;
            opts.jpeg_quality = jpeg_quality;
            opts.write_gallery_index = !no_gallery_index;
            let rep = convert_docx_to_md(&docx_path, &out_md, &opts)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "out_md": rep.out_md,
                    "images_dir": rep.images_dir,
                    "unique_images": rep.unique_images,
                    "total_image_refs": rep.total_image_refs,
                }))
                .unwrap()
            );
            Ok(())
        }
        Commands::Legal { cmd } => match cmd {
            LegalCommands::SearchIk {
                query,
                doctypes,
                sort_recent,
                limit,
            } => {
                let res = legal::search_indian_kanoon(
                    &query,
                    doctypes.as_deref(),
                    sort_recent,
                    limit,
                )?;
                println!("{}", serde_json::to_string_pretty(&res).unwrap());
                Ok(())
            }
            LegalCommands::FetchIk {
                id_or_url,
                out,
                title,
                court_override,
                note,
            } => {
                let doc = legal::fetch_indian_kanoon_doc(&id_or_url)?;
                let md = legal::format_ik_markdown_with_options(
                    &doc,
                    title.as_deref(),
                    court_override.as_deref(),
                    note.as_deref(),
                );
                if let Some(p) = out {
                    if let Some(parent) = p.parent() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    fs::write(&p, md).map_err(|e| e.to_string())?;
                    println!("Saved {}", p.display());
                } else {
                    println!("{md}");
                }
                Ok(())
            }
            LegalCommands::BatchFetchIk {
                jobs_json,
                cache_dir,
                delay_ms,
            } => {
                let summary = legal::batch_fetch_indian_kanoon(
                    &jobs_json,
                    cache_dir.as_deref(),
                    delay_ms,
                )?;
                println!("{}", serde_json::to_string_pretty(&summary).unwrap());
                Ok(())
            }
            LegalCommands::PdfToMd {
                pdf_path_or_url,
                out,
                title,
                source_url,
            } => {
                let p = legal::pdf_to_markdown(
                    &pdf_path_or_url,
                    &out,
                    title.as_deref(),
                    source_url.as_deref(),
                )?;
                println!("Saved {}", p.display());
                Ok(())
            }
            LegalCommands::AuditCitations { dir } => {
                let rep = legal::audit_citations(&dir)?;
                println!("{}", serde_json::to_string_pretty(&rep).unwrap());
                Ok(())
            }
            LegalCommands::ArchiveUrls {
                url,
                urls_file,
                out,
                delay_ms,
            } => {
                let mut all_urls = url;
                if let Some(p) = urls_file {
                    let txt = fs::read_to_string(&p).map_err(|e| e.to_string())?;
                    for u in legal::extract_urls_from_text(&txt) {
                        if !all_urls.contains(&u) {
                            all_urls.push(u);
                        }
                    }
                }
                let rows = legal::submit_wayback_urls(&all_urls, out.as_deref(), delay_ms)?;
                println!("{}", serde_json::to_string_pretty(&rows).unwrap());
                Ok(())
            }
            LegalCommands::Sha256Manifest { dir, out } => {
                let lines = legal::write_sha256_manifest(&dir, out.as_deref())?;
                println!("Wrote {} entries", lines.len());
                Ok(())
            }
            LegalCommands::TnRtiStatus {
                email,
                reg_no,
                mobile,
                cdp_url,
                model,
                api_key_path,
                captcha,
                otp,
                otp_timeout_secs,
                json: as_json,
            } => {
                let opts = legal_rti::TnRtiOptions {
                    email,
                    mobile,
                    reg_no: reg_no.clone(),
                    cdp_url,
                    model,
                    api_key_path,
                    captcha,
                    otp,
                    otp_timeout_secs,
                };
                if reg_no.is_some() {
                    let st = legal_rti::check_tn_rti_single(&opts)?;
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&st).unwrap());
                    } else {
                        println!("## {}\n", st.reg_no);
                        for (k, v) in st.fields {
                            println!("- **{k}:** {v}");
                        }
                    }
                } else {
                    let rep = legal_rti::check_tn_rti_unified(&opts)?;
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&rep).unwrap());
                    } else {
                        println!("## TN RTI Status ({}, as of {})\n", rep.email, rep.status_as_of);
                        println!("### RTI Requests ({})", rep.requests.len());
                        for r in &rep.requests {
                            println!(
                                "- `{}` | {} | {} | {} | {}",
                                r.reg_no, r.filed_on, r.public_authority, r.status, r.extra_details
                            );
                        }
                        println!("\n### First Appeals ({})", rep.appeals.len());
                        for a in &rep.appeals {
                            println!(
                                "- `{}` (for `{}`) | {} | {} | {}",
                                a.reg_no,
                                a.rti_request_no.as_deref().unwrap_or(""),
                                a.filed_on,
                                a.public_authority,
                                a.status
                            );
                        }
                    }
                }
                Ok(())
            }
            LegalCommands::RedactImages {
                inputs,
                out_dir,
                boxes_json,
                apply_only,
                pii_hint,
                prompt,
                model,
                api_key_path,
                thinking_level,
                pad_x,
                pad_y,
                blur_sigma,
                workers,
                json: as_json,
            } => {
                let opts = legal_redact::RedactImagesOptions {
                    model,
                    api_key_paths: api_key_path,
                    thinking_level,
                    pii_hints: pii_hint,
                    custom_prompt: prompt,
                    pad_x,
                    pad_y,
                    blur_sigma,
                    workers,
                    apply_only,
                    boxes_json,
                    cred_path: None,
                };
                let summary = legal_redact::redact_images(&inputs, &out_dir, &opts)?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
                } else {
                    println!(
                        "Redacted {} images ({} boxes blurred, {} box anomalies, {} failed)",
                        summary.processed,
                        summary.blurred_boxes,
                        summary.anomalies.len(),
                        summary.failed_files.len()
                    );
                    for a in &summary.anomalies {
                        println!(
                            "  ANOMALY {}: {:?} ({}) text={:?}",
                            a.file, a.box_2d, a.reason, a.text
                        );
                    }
                    for f in &summary.failed_files {
                        println!("  FAILED: {f}");
                    }
                }
                Ok(())
            }
            LegalCommands::AuditLeaks {
                paths,
                pattern,
                ignore,
                json: as_json,
            } => {
                let hits = legal_redact::audit_text_for_leaks(&paths, &pattern, &ignore)?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&hits).unwrap());
                } else {
                    println!("Leak audit: {} hit(s)", hits.len());
                    for h in &hits {
                        println!("  {}:{} [{}] {}", h.file, h.line_no, h.pattern, h.snippet);
                    }
                }
                Ok(())
            }
        },
        Commands::InterleaveBilingual {
            json_path,
            target_dir,
            translation_title,
            no_hyphenate,
            dry_run,
        } => {
            let cfg = doc_curation::translation::bilingual_interleaver::InterleaveConfig {
                translation_title,
                hyphenate_vp: !no_hyphenate,
            };
            let rep = doc_curation::translation::bilingual_interleaver::interleave_bilingual_json_into_dir(
                &json_path,
                &target_dir,
                &cfg,
                dry_run,
            )?;
            println!("{}", serde_json::to_string_pretty(&rep).unwrap());
            Ok(())
        }
        Commands::TextToBlocks {
            input,
            out,
            start_marker,
            no_hyphenate,
            keep_vp_flags,
            wrap_sarvash_tikah,
        } => {
            let raw = fs::read_to_string(&input).map_err(|e| e.to_string())?;
            let cfg = doc_curation::translation::plain_interleaver::TextToBlocksConfig {
                start_marker,
                hyphenate_vp: !no_hyphenate,
                resolve_vp_flags: !keep_vp_flags,
                wrap_sarvash_tikah,
            };
            let rendered = doc_curation::translation::plain_interleaver::text_to_vipra_mula_blocks_md(&raw, &cfg)?;
            let dest = out.as_deref().unwrap_or(&input);
            fs::write(dest, &rendered).map_err(|e| e.to_string())?;
            println!("Wrote {} ({} lines)", dest.display(), rendered.lines().count());
            Ok(())
        }
        Commands::InterleaveTranslation {
            target,
            translation,
            out,
            translation_title,
            translation_source_summary,
            start_marker,
            text_to_blocks,
            no_hyphenate,
            keep_vp_flags,
            split_chapters,
            chapter_regex,
            wrap_sarvash_tikah,
            dry_run,
        } => {
            let cfg = doc_curation::translation::plain_interleaver::PlainInterleaveConfig {
                translation_title,
                translation_source_summary,
                start_marker,
                text_to_blocks,
                hyphenate_vp: !no_hyphenate,
                resolve_vp_flags: !keep_vp_flags,
                split_chapters,
                chapter_regex,
                wrap_sarvash_tikah,
            };
            let rep = doc_curation::translation::plain_interleaver::interleave_plain_translation_paths(
                &target,
                &translation,
                out.as_deref(),
                &cfg,
                dry_run,
            )?;
            println!("{}", serde_json::to_string_pretty(&rep).unwrap());
            Ok(())
        }
        Commands::Geni { cmd } => match cmd {
            GeniCommands::Scrape {
                root_id,
                spouse_root_id,
                cdp_url,
                out,
                cache,
                capped_seeds,
                capped_name_patterns,
                capped_max_hops,
                max_profiles,
            } => {
                let mut opts = geni::GeniScrapeOptions {
                    root_id,
                    spouse_root_id,
                    cdp_url,
                    out_path: out,
                    cache_path: cache,
                    capped_max_hops,
                    max_profiles,
                    ..Default::default()
                };
                if !capped_seeds.is_empty() {
                    opts.capped_seeds = capped_seeds;
                }
                if !capped_name_patterns.is_empty() {
                    opts.capped_name_patterns = capped_name_patterns;
                }
                let gen = geni::scrape_geni_via_cdp(&opts)?;
                println!(
                    "Saved {} people and {} unions to {}",
                    gen.total_people,
                    gen.unions.len(),
                    opts.out_path.display()
                );
                Ok(())
            }
            GeniCommands::ImportCache {
                cache,
                out,
                root_id,
                spouse_root_id,
                capped_seeds,
                capped_name_patterns,
                capped_max_hops,
            } => {
                let raw = fs::read_to_string(&cache).map_err(|e| e.to_string())?;
                let val: serde_json::Value =
                    serde_json::from_str(&raw).map_err(|e| e.to_string())?;
                let mut gen = geni::build_genealogy_from_cache_value(
                    &val,
                    &root_id,
                    spouse_root_id.as_deref(),
                );
                let seeds: HashSet<String> = if capped_seeds.is_empty() {
                    geni::GeniScrapeOptions::default()
                        .capped_seeds
                        .into_iter()
                        .collect()
                } else {
                    capped_seeds.into_iter().collect()
                };
                let pats: Vec<String> = capped_name_patterns
                    .into_iter()
                    .map(|s| s.to_ascii_lowercase())
                    .collect();
                geni::apply_capped_branch_tags(&mut gen, &seeds, &pats, capped_max_hops);
                geni::save_genealogy(&gen, &out)?;
                println!(
                    "Imported {} people and {} unions to {}",
                    gen.total_people,
                    gen.unions.len(),
                    out.display()
                );
                Ok(())
            }
            GeniCommands::Query {
                file,
                search,
                id,
                path,
                n,
                detours,
                common_ancestors,
                ancestors,
                descendants,
                depth,
                no_fuzzy,
                regex,
                brahmana_only,
                stats,
                json: as_json,
            } => {
                let gen = geni::load_genealogy(&file)?;
                let search_opts = geni::SearchOptions {
                    fuzzy: !no_fuzzy,
                    regex,
                };
                if stats {
                    let deceased = gen.people.values().filter(|p| p.deceased).count();
                    let capped = gen
                        .people
                        .values()
                        .filter(|p| p.capped_branch_hop.is_some())
                        .count();
                    let with_parents = gen.people.values().filter(|p| !p.parents.is_empty()).count();
                    let obj = serde_json::json!({
                        "root_id": gen.root_id,
                        "total_people": gen.total_people,
                        "unions": gen.unions.len(),
                        "deceased": deceased,
                        "living": gen.total_people - deceased,
                        "with_parents": with_parents,
                        "capped_branch_people": capped,
                    });
                    println!("{}", serde_json::to_string_pretty(&obj).unwrap());
                    return Ok(());
                }
                if common_ancestors.len() == 2 {
                    let a = geni::find_people_with_options(&gen, &common_ancestors[0], false, search_opts)?;
                    let b = geni::find_people_with_options(&gen, &common_ancestors[1], false, search_opts)?;
                    let pa = a.first().ok_or_else(|| format!("Not found: {}", common_ancestors[0]))?;
                    let pb = b.first().ok_or_else(|| format!("Not found: {}", common_ancestors[1]))?;
                    let res = geni::find_common_ancestors(&gen, &pa.id, &pb.id, depth);
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&res).unwrap());
                    } else {
                        println!(
                            "{} common ancestor(s) between {} [{}] and {} [{}] within {} generations:",
                            res.common.len(),
                            pa.name,
                            pa.id,
                            pb.name,
                            pb.id,
                            res.max_generations
                        );
                        for c in &res.common {
                            let nm = gen.people.get(&c.id).map(|p| p.name.as_str()).unwrap_or(&c.id);
                            let tag = if c.is_lowest { " [MRCA]" } else { "" };
                            println!("  genA={}, genB={}{} | {} [{}]", c.gen_a, c.gen_b, tag, nm, c.id);
                        }
                    }
                    return Ok(());
                }
                if path.len() == 2 {
                    let a = geni::find_people_with_options(&gen, &path[0], false, search_opts)?;
                    let b = geni::find_people_with_options(&gen, &path[1], false, search_opts)?;
                    let pa = a.first().ok_or_else(|| format!("Not found: {}", path[0]))?;
                    let pb = b.first().ok_or_else(|| format!("Not found: {}", path[1]))?;
                    let res = geni::find_kinship_paths_detailed(
                        &gen,
                        &pa.id,
                        &pb.id,
                        n.max(1),
                        geni::PathOptions {
                            chordless: !detours,
                            ..Default::default()
                        },
                    );
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&res).unwrap());
                    } else if res.paths.is_empty() {
                        println!("No kinship path found between {} and {}", pa.name, pb.name);
                    } else {
                        println!(
                            "Found {} path(s) between {} [{}] and {} [{}] (n={}):",
                            res.paths.len(),
                            pa.name,
                            pa.id,
                            pb.name,
                            pb.id,
                            n.max(1)
                        );
                        for (idx, steps) in res.paths.iter().enumerate() {
                            println!("Path {} ({} hops):", idx + 1, steps.len().saturating_sub(1));
                            for s in steps {
                                let nm = gen
                                    .people
                                    .get(&s.id)
                                    .map(|x| x.name.as_str())
                                    .unwrap_or(&s.id);
                                println!("  --[{}]--> {} [{}]", s.edge, nm, s.id);
                            }
                        }
                    }
                    return Ok(());
                }
                if let Some(q) = ancestors.as_deref().or(descendants.as_deref()) {
                    let is_anc = ancestors.is_some();
                    let hits = geni::find_people_with_options(&gen, q, false, search_opts)?;
                    let start = hits.first().ok_or_else(|| format!("Not found: {q}"))?;
                    let walked = geni::walk_lineage(&gen, &start.id, is_anc, depth);
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&walked).unwrap());
                    } else {
                        println!(
                            "{} of {} [{}] (depth <= {depth}):",
                            if is_anc { "Ancestors" } else { "Descendants" },
                            start.name,
                            start.id
                        );
                        for (d, pid) in walked {
                            if let Some(p) = gen.people.get(&pid) {
                                let yr = p.birth_year.as_deref().unwrap_or("?");
                                println!("  gen {d}: {} [{pid}] (b. {yr})", p.name);
                            }
                        }
                    }
                    return Ok(());
                }
                if let Some(pid) = id {
                    let p = gen
                        .people
                        .get(&pid)
                        .ok_or_else(|| format!("Profile not found: {pid}"))?;
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(p).unwrap());
                    } else {
                        println!("{}", geni::format_person_summary(&gen, p));
                    }
                    return Ok(());
                }
                if let Some(q) = search {
                    let hits = geni::find_people_with_options(&gen, &q, brahmana_only, search_opts)?;
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&hits).unwrap());
                    } else {
                        println!("Found {} match(es):", hits.len());
                        for p in hits.iter().take(40) {
                            println!("{}\n", geni::format_person_summary(&gen, p));
                        }
                    }
                    return Ok(());
                }
                Err("Pass --stats, --search, --id, --path A B, --common-ancestors A B, --ancestors, or --descendants".into())
            }
            GeniCommands::MatchJanah {
                file,
                janah_dir,
                json: as_json,
            } => {
                let gen = geni::load_genealogy(&file)?;
                let matches = geni::match_janah_against_geni(&gen, &janah_dir)?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&matches).unwrap());
                } else {
                    println!("Matched {} janaH files:", matches.len());
                    for m in matches {
                        println!(
                            "- {} ({}) [unit: {}] => {} [{}] ({}) | {} | {}",
                            m.file,
                            m.title,
                            m.family_unit,
                            m.geni_name,
                            m.geni_id,
                            m.rel_to_root.as_deref().unwrap_or("-"),
                            m.genealogy_url,
                            m.kinship_url,
                        );
                    }
                }
                Ok(())
            }
            GeniCommands::Convert { in_path, out } => {
                let gen = geni::load_genealogy(&in_path)?;
                geni::save_genealogy(&gen, &out)?;
                println!(
                    "Converted {} people and {} unions to {}",
                    gen.total_people,
                    gen.unions.len(),
                    out.display()
                );
                Ok(())
            }
        },
        Commands::Whatsapp { cmd } => match cmd {
            WhatsappCommands::Audit {
                dump_dir,
                janah_dir,
                min_dm,
                min_me_group,
                min_group_peer,
                limit,
                json: as_json,
            } => {
                let ddir = whatsapp::resolve_dump_dir(dump_dir.as_deref())?;
                let jdir = janah_dir.unwrap_or_else(whatsapp::default_janah_dir);
                let rep = whatsapp::audit_whatsapp(
                    &ddir,
                    &jdir,
                    min_dm,
                    min_me_group,
                    min_group_peer,
                    limit,
                )?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&rep).unwrap());
                } else {
                    print!("{}", whatsapp::format_audit_report(&rep));
                }
                Ok(())
            }
            WhatsappCommands::Salient {
                dump_dir,
                janah_dir,
                min_me_group,
                min_dm,
                anchor_radius,
                after,
                chat,
                min_score,
                exclude_politics,
                max_chats,
                max_windows,
                out,
                json: as_json,
            } => {
                let ddir = whatsapp::resolve_dump_dir(dump_dir.as_deref())?;
                let jdir = janah_dir.unwrap_or_else(whatsapp::default_janah_dir);
                let reports = whatsapp::scan_salient_anchored(
                    &ddir,
                    Some(&jdir),
                    min_me_group,
                    min_dm,
                    anchor_radius,
                    after.as_deref(),
                    chat.as_deref(),
                    min_score,
                    exclude_politics,
                )?;
                let rendered = if as_json {
                    serde_json::to_string_pretty(&reports).unwrap()
                } else {
                    whatsapp::format_salient_reports(&reports, max_chats, max_windows)
                };
                if let Some(p) = out {
                    fs::write(&p, &rendered).map_err(|e| format!("write {}: {e}", p.display()))?;
                    println!("Wrote {} salient chat(s) to {}", reports.len(), p.display());
                } else {
                    print!("{rendered}");
                }
                Ok(())
            }
            WhatsappCommands::Person {
                dump_dir,
                query,
                anchor_only,
                anchor_radius,
                out,
                json: as_json,
            } => {
                let ddir = whatsapp::resolve_dump_dir(dump_dir.as_deref())?;
                let rep = whatsapp::inspect_person(&ddir, &query, anchor_only, anchor_radius)?;
                let rendered = if as_json {
                    serde_json::to_string_pretty(&rep).unwrap()
                } else {
                    let mut s = format!(
                        "Person query '{}' in {} | matched JIDs: {:?} | chats: {}\n",
                        rep.query, rep.dump_dir, rep.matched_jids, rep.chats.len()
                    );
                    for c in &rep.chats {
                        let kind = if c.is_dm { "DM" } else { "GRP" };
                        s.push_str(&format!(
                            "\n=== [{kind} {}] {} | hits={} | windows={} | {} ===\n",
                            c.cid,
                            c.title,
                            c.matched_msgs,
                            c.windows.len(),
                            c.rel_path
                        ));
                        for w in c.windows.iter().take(25) {
                            s.push_str(&format!(
                                "  --- L{}..L{} ({}) ---\n",
                                w.start_line, w.end_line, w.date_hint
                            ));
                            for l in &w.lines {
                                s.push_str(&format!("  {l}\n"));
                            }
                        }
                    }
                    s
                };
                if let Some(p) = out {
                    fs::write(&p, &rendered).map_err(|e| format!("write {}: {e}", p.display()))?;
                    println!("Wrote {} chat(s) to {}", rep.chats.len(), p.display());
                } else {
                    print!("{rendered}");
                }
                Ok(())
            }
            WhatsappCommands::Web {
                cdp_url,
                janah_dir,
                since,
                min_dm,
                min_me_group,
                limit,
                chat,
                scrolls,
                download_patterns,
                download_dir,
                json: as_json,
            } => {
                let jdir = janah_dir.unwrap_or_else(whatsapp::default_janah_dir);
                let rep = whatsapp::audit_whatsapp_web(
                    &cdp_url,
                    &jdir,
                    since.as_deref(),
                    min_dm,
                    min_me_group,
                    limit,
                    chat.as_deref(),
                    scrolls,
                    &download_patterns,
                    download_dir.as_deref(),
                )?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&rep).unwrap());
                } else {
                    print!("{}", whatsapp::format_web_report(&rep));
                }
                Ok(())
            }
            WhatsappCommands::Send {
                chat,
                body,
                body_file,
                attachments,
                cdp_url,
                llm_name,
                prompt,
                dry_run,
                json: as_json,
            } => {
                let rep = whatsapp::send_whatsapp_web(
                    &cdp_url,
                    &chat,
                    body.as_deref(),
                    body_file.as_deref(),
                    &attachments,
                    llm_name.as_deref(),
                    prompt.as_deref(),
                    dry_run,
                )?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&rep).unwrap());
                } else {
                    print!("{}", whatsapp::format_wa_send_report(&rep));
                }
                Ok(())
            }
        },
        Commands::X { cmd } => match cmd {
            XCommands::Web {
                account,
                cdp_url,
                mode,
                limit,
                scrolls,
                json: as_json,
            } => {
                let rep = x_web::scrape_x_web(&account, cdp_url.as_deref(), &mode, limit, scrolls)?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&rep).unwrap());
                } else {
                    print!("{}", x_web::format_x_web_report(&rep));
                }
                Ok(())
            }
        },
        Commands::Social { cmd } => match cmd {
            SocialCommands::Post {
                body_file,
                x_account,
                x_cdp_url,
                whatsapp_cdp_url,
                skip_x,
                skip_whatsapp,
                instagram,
                instagram_image,
                instagram_account,
                instagram_cdp_url,
                dry_run,
                json: as_json,
            } => {
                let want_instagram = instagram || instagram_image.is_some();
                if skip_x && skip_whatsapp && !want_instagram {
                    return Err(
                        "nothing to do: --skip-x and --skip-whatsapp set without --instagram"
                            .to_string(),
                    );
                }
                let text = fs::read_to_string(&body_file)
                    .map_err(|e| format!("read {}: {e}", body_file.display()))?;
                let mut x_rep = None;
                let mut wa_rep = None;
                let mut ig_rep = None;
                let mut errs: Vec<String> = Vec::new();
                if !skip_x {
                    match x_web::post_x_web(&x_account, x_cdp_url.as_deref(), &text, dry_run) {
                        Ok(r) => x_rep = Some(r),
                        Err(e) => errs.push(format!("X: {e}")),
                    }
                }
                if !skip_whatsapp {
                    match whatsapp::post_whatsapp_status(&whatsapp_cdp_url, &text, dry_run) {
                        Ok(r) => wa_rep = Some(r),
                        Err(e) => errs.push(format!("WhatsApp Status: {e}")),
                    }
                }
                if want_instagram {
                    match instagram_web::post_instagram_web(
                        &instagram_account,
                        instagram_cdp_url.as_deref(),
                        &text,
                        instagram_image.as_deref(),
                        dry_run,
                    ) {
                        Ok(r) => ig_rep = Some(r),
                        Err(e) => errs.push(format!("Instagram: {e}")),
                    }
                }
                if as_json {
                    let payload = serde_json::json!({
                        "x": x_rep,
                        "whatsapp_status": wa_rep,
                        "instagram": ig_rep,
                        "errors": errs.clone(),
                    });
                    println!("{}", serde_json::to_string_pretty(&payload).unwrap());
                } else {
                    if let Some(ref r) = x_rep {
                        print!("{}", x_web::format_x_post_report(r));
                    }
                    if let Some(ref r) = wa_rep {
                        print!("{}", whatsapp::format_wa_status_post_report(r));
                    }
                    if let Some(ref r) = ig_rep {
                        print!("{}", instagram_web::format_instagram_post_report(r));
                    }
                }
                if errs.is_empty() {
                    Ok(())
                } else {
                    Err(errs.join("\n"))
                }
            }
        },
        Commands::Telegram { cmd } => match cmd {
            TelegramCommands::Audit {
                janah_dir,
                min_dm,
                sample_limit,
                max_dialogs,
                only_named,
                limit,
                session_file,
                tokens_toml,
                json: as_json,
            } => {
                let jdir = janah_dir.unwrap_or_else(whatsapp::default_janah_dir);
                let rep = telegram_audit::audit_telegram_dms(
                    &jdir,
                    min_dm,
                    sample_limit,
                    max_dialogs,
                    only_named,
                    limit,
                    session_file.as_deref(),
                    tokens_toml.as_deref(),
                )?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&rep).unwrap());
                } else {
                    print!("{}", telegram_audit::format_audit_report(&rep));
                }
                Ok(())
            }
        },
        Commands::XNews {
            accounts,
            period,
            cadence,
            date,
            out_content_dir,
            cdp_url,
            lists,
            owned_only,
            include_empty,
            max_scrolls,
            no_prefill,
            reformat_only,
            dry_run,
            json: as_json,
        } => {
            let defaults = x_lists::XNewsOptions::default();
            let opts = x_lists::XNewsOptions {
                accounts,
                period,
                cadence: x_lists::Cadence::parse(&cadence)?,
                date: date.unwrap_or(defaults.date),
                out_content_dir: PathBuf::from(doc_curation::hugo_site::expanduser(&out_content_dir)),
                cdp_url,
                list_filters: lists,
                owned_only,
                include_empty,
                max_scrolls,
                prefill: !no_prefill,
                reformat_only,
                dry_run,
            };
            let summary = x_lists::run_x_news(&opts)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&summary).unwrap());
            } else {
                println!(
                    "X News ({}, cadence {}, period {}): {} list(s) scanned, {} with posts, {} total post(s)",
                    summary.date,
                    summary.cadence.as_str(),
                    summary.period,
                    summary.lists_discovered,
                    summary.lists_with_posts,
                    summary.total_posts
                );
                for op in &summary.overall_paths {
                    println!("Overall digest: {}", op.display());
                }
                for l in &summary.lists {
                    if !l.pages_updated.is_empty() || include_empty {
                        let pages_str = l
                            .pages_updated
                            .iter()
                            .map(|(k, v)| format!("{k}:{v}"))
                            .collect::<Vec<_>>()
                            .join(", ");
                        println!(
                            "  @{}/{} ({} scraped; pages: [{}])",
                            l.account, l.slug, l.post_count, pages_str
                        );
                    }
                }
            }
            Ok(())
        }
        Commands::Ebook { cmd } => match cmd {
            EbookCommands::VedahRk { overwrite } => ebook_projects::make_vedah_rk(&overwrite),
            EbookCommands::ApastambaDharma { overwrite } => {
                ebook_projects::make_apastamba_dharma_sutram(&overwrite)
            }
            EbookCommands::ApastambaGrhya { overwrite } => {
                ebook_projects::make_apastamba_grhyam(&overwrite)
            }
            EbookCommands::EkAgnikanda {
                overwrite,
                use_sa_sutra,
            } => ebook_projects::make_ek_agnikandam(&overwrite, use_sa_sutra),
            EbookCommands::VedahYajuhShukla { overwrite } => {
                ebook_projects::make_vedah_yajuh_shukla(&overwrite)
            }
            EbookCommands::Ramanujiiyam { overwrite } => {
                ebook_projects::make_ramanujiiyam(&overwrite)
            }
        },
        Commands::MailStream { cmd } => match cmd {
            MailStreamCommands::Mailman {
                start_month,
                jobs,
                dry_run,
            } => mail_projects::scrape_mailman_groups(start_month.as_deref(), jobs, dry_run),
            MailStreamCommands::GoogleGroups {
                headless,
                dry_run,
                max_attempts,
                recovery_delay_secs,
            } => mail_projects::dump_google_groups(
                headless,
                dry_run,
                max_attempts,
                recovery_delay_secs,
            ),
            MailStreamCommands::RamanujaOrg {
                dest_base,
                streams,
                dry_run,
            } => {
                let st_refs: Option<Vec<&str>> = streams
                    .as_ref()
                    .map(|v| v.iter().map(String::as_str).collect());
                let n = ramanuja_org::archive_bhakti_list(
                    dest_base.as_deref(),
                    st_refs.as_deref(),
                    dry_run,
                )?;
                println!("Processed {n} ramanuja.org messages");
                Ok(())
            }
            MailStreamCommands::IndiaDivine {
                forum_url,
                dest_base,
                cache_dir,
                workers,
                start_page,
                end_page,
                max_topics,
                refresh_index,
                dry_run,
            } => {
                let cfg = indiadivine::IndiaDivineConfig {
                    forum_url,
                    dest_base,
                    cache_dir,
                    workers,
                    start_page,
                    end_page,
                    max_topics,
                    refresh_index,
                    dry_run,
                };
                let stats = indiadivine::archive_forum(&cfg)?;
                println!("{}", serde_json::to_string_pretty(&stats).unwrap());
                Ok(())
            }
            MailStreamCommands::Dedup {
                target_dir,
                canonical_dirs,
                no_internal,
                cross_min_jaccard,
                intra_min_jaccard,
                workers,
                apply,
                report,
            } => {
                let cfg = mail_dedup::DedupConfig {
                    target_dir,
                    canonical_dirs: canonical_dirs.into_iter().map(PathBuf::from).collect(),
                    dedup_internal: !no_internal,
                    cross_min_jaccard,
                    intra_min_jaccard,
                    workers,
                    apply,
                    report_path: report,
                };
                let rep = mail_dedup::run_dedup(&cfg)?;
                println!("{}", serde_json::to_string_pretty(&rep).unwrap());
                Ok(())
            }
        },
        Commands::MahabharataPm { cmd } => match cmd {
            MahabharataPmCommands::Collect {
                dir,
                min_chars,
                out,
            } => {
                let toks = mahabharata_pm::collect_long_tokens_in_extra_pm_blocks(&dir, min_chars)?;
                fs::write(&out, serde_json::to_string_pretty(&toks).unwrap())
                    .map_err(|e| e.to_string())?;
                println!("Collected {} token(s) to {}", toks.len(), out.display());
                Ok(())
            }
            MahabharataPmCommands::Apply {
                dir,
                token_map,
                dry_run,
            } => {
                let raw = fs::read_to_string(&token_map).map_err(|e| e.to_string())?;
                let map: HashMap<String, String> =
                    serde_json::from_str(&raw).map_err(|e| e.to_string())?;
                let rep = mahabharata_pm::apply_token_map_to_extra_pm_blocks(
                    &dir,
                    &map,
                    true,
                    !dry_run,
                )?;
                println!(
                    "Updated {} file(s), blocks={} (dry_run={dry_run})",
                    rep.files_modified, rep.blocks_modified
                );
                Ok(())
            }
        },
        Commands::SanskritDocs {
            src_dir,
            dest_dir,
            overwrite,
        } => sanskrit_documents::markdownify_all(&src_dir, &dest_dir, overwrite),
        Commands::MuktabodhaUpdate {
            zip_path,
            out_dir,
            update_existing,
            dry_run,
        } => {
            let v = muktabodha::update_from_download(&zip_path, &out_dir, update_existing, dry_run)?;
            println!("{}", serde_json::to_string_pretty(&v).unwrap());
            Ok(())
        }
        Commands::Veda { cmd } => match cmd {
            VedaCommands::CascadeStage {
                src,
                targets,
                hugo_base_dir,
                no_inline_targets,
                allow_self_static,
                dry_run,
            } => {
                let roots = veda_dedup::cascade::default_caller_roots(None);
                let tgts: Vec<&str> = targets.iter().map(String::as_str).collect();
                let st = veda_dedup::cascade::run_stage_cascade(
                    &src,
                    &tgts,
                    &roots,
                    &hugo_base_dir,
                    !no_inline_targets,
                    allow_self_static,
                    dry_run,
                )?;
                println!(
                    "Stage {}: us_fixed={}, swept={}, static_exact={}, static_var={}, deleted={}, content_exact={}, content_var={}, promoted={}",
                    st.stage, st.us_fixed, st.partial_swept, st.static_exact, st.static_variant, st.static_deleted, st.content_exact, st.content_variant, st.promoted_targets
                );
                Ok(())
            }
            VedaCommands::SbDedup {
                hugo_base_dir,
                dry_run,
                no_self_static,
            } => {
                let upstreams = ["RV", "AV", "VS-M", "TS", "TB", "TK", "MS", "KS"];
                let stages = veda_dedup::cascade::run_sb_dedup_cascade(
                    None,
                    &upstreams,
                    &hugo_base_dir,
                    dry_run,
                    !no_self_static,
                )?;
                for st in stages {
                    println!(
                        "Stage {}: static_exact={}, static_var={}, content_exact={}, content_var={}, promoted={}",
                        st.stage, st.static_exact, st.static_variant, st.content_exact, st.content_variant, st.promoted_targets
                    );
                }
                Ok(())
            }
            VedaCommands::VskVsmDedup { dry_run } => {
                let rep =
                    vaajasaneyi_dedup::pipeline::run_full_vsk_vsm_dedup(None, None, None, None, None, dry_run)?;
                println!(
                    "rk_exact={}, rk_var={}, hemistichs={}, rk_sarva={}, yajuh_shared={}, vsk_yajuh={}, prefilled_files={}",
                    rep.rk_exact_blocks, rep.rk_variant_blocks, rep.hemistich_pairs_merged, rep.rk_sarva_files_updated, rep.yajuh_shared_files, rep.vsk_yajuh_blocks_linked, rep.prefilled_files
                );
                Ok(())
            }
            VedaCommands::VskVsmValidate { hugo_base_dir } => {
                let rep = vaajasaneyi_dedup::pipeline::validate_dedup_integrity(
                    None,
                    None,
                    None,
                    None,
                    &hugo_base_dir,
                );
                println!(
                    "Checked {} files, {} includes, {} issue(s)",
                    rep.checked_files,
                    rep.checked_includes,
                    rep.issues.len()
                );
                for iss in rep.issues.iter().take(50) {
                    println!("  {iss}");
                }
                if rep.issues.is_empty() {
                    Ok(())
                } else {
                    Err(format!("{} validation issue(s)", rep.issues.len()))
                }
            }
            VedaCommands::PaippaladaDedup {
                hugo_base_dir,
                dry_run,
                cleanup_single_caller,
            } => {
                let rep = paippalada::run_paippalada_dedup(
                    hugo_base_dir.as_deref(),
                    dry_run,
                    cleanup_single_caller,
                )?;
                println!(
                    "AV-P cross: static_exact={}, content_exact={}, promoted={}; self_repeat clusters={}, new_static={}",
                    rep.cross_veda.static_exact,
                    rep.cross_veda.content_exact,
                    rep.cross_veda.promoted_targets,
                    rep.self_repeat.self_repeat_clusters,
                    rep.self_repeat.promoted_new_static
                );
                Ok(())
            }
            VedaCommands::InlineSingleCaller {
                static_roots,
                all_vishvasa_root,
                include_sutra,
                no_prune_zero_caller,
                hugo_base_dir,
                dry_run,
            } => {
                let rep = veda_dedup::static_fixer::inline_single_caller_veda_static(
                    &static_roots,
                    all_vishvasa_root.as_deref(),
                    include_sutra,
                    !no_prune_zero_caller,
                    &hugo_base_dir,
                    dry_run,
                )?;
                println!(
                    "Scanned={}, forwarded={}, inlined={}, pruned_zero_caller={}",
                    rep.scanned_targets, rep.forwarded, rep.inlined, rep.pruned_zero_caller
                );
                Ok(())
            }
            VedaCommands::PruneMechanicalPadapatha {
                paths,
                host_shakha,
                dry_run,
            } => {
                let mut touched = 0usize;
                let mut pruned = 0usize;
                for p in paths {
                    let md_files: Vec<PathBuf> = if p.is_dir() {
                        walkdir::WalkDir::new(&p)
                            .into_iter()
                            .filter_map(|e| e.ok())
                            .filter(|e| e.file_type().is_file() && e.path().extension().and_then(|s| s.to_str()) == Some("md"))
                            .map(|e| e.into_path())
                            .collect()
                    } else {
                        vec![p]
                    };
                    for fp in md_files {
                        let raw = fs::read_to_string(&fp).map_err(|e| e.to_string())?;
                        let (new_txt, rem) =
                            veda_dedup::commentary_merger::prune_redundant_mechanical_padapathas(
                                &raw,
                                &host_shakha,
                                true,
                            );
                        if !rem.is_empty() && new_txt != raw {
                            touched += 1;
                            pruned += rem.len();
                            if !dry_run {
                                fs::write(&fp, new_txt).map_err(|e| e.to_string())?;
                            }
                        }
                    }
                }
                println!("Touched {touched} file(s), pruned {pruned} block(s) (dry_run={dry_run})");
                Ok(())
            }
            VedaCommands::UpgradeDetailsPatterns {
                roots,
                hugo_base_dir,
                no_prefill,
                dry_run,
            } => {
                let (files, cnt) = suutra_includer::upgrade_fragile_details_patterns(
                    &roots,
                    &hugo_base_dir,
                    !no_prefill,
                    dry_run,
                )?;
                println!("Upgraded {cnt} pattern(s) across {} file(s)", files.len());
                Ok(())
            }
            VedaCommands::DumpRkSarva {
                static_dir,
                content_dir,
                dry_run,
            } => {
                let n = veda_rk::dump_rk_sarva_prastuti_from_static(
                    &static_dir,
                    &content_dir,
                    "/vedAH_Rk/shAkalam/saMhitA",
                    None,
                    dry_run,
                )?;
                println!("Wrote {n} RV sarva-prastutiH file(s) (dry_run={dry_run})");
                Ok(())
            }
            VedaCommands::EkagnikandaMerge {
                hugo_base_dir,
                dry_run,
            } => {
                let rep = taittiriya::ekagnikanda::merge_ek_agnikandam_includes(&hugo_base_dir, dry_run)?;
                println!(
                    "modified_vp={}, modified_targets={}, modified_ek_st={}, errors={}",
                    rep.modified_ek_vp_files.len(),
                    rep.modified_target_files.len(),
                    rep.modified_ek_st_files.len(),
                    rep.errors.len()
                );
                Ok(())
            }
            VedaCommands::TaittiriyaRkInclude {
                target,
                src_dir,
                dry_run,
            } => {
                let ch = taittiriya::rk_includer::include_rk_in_taittiriya(
                    &target,
                    src_dir.as_deref(),
                    dry_run,
                )?;
                println!("Updated {} Taittirīya file(s)", ch.len());
                Ok(())
            }
            VedaCommands::TaittiriyaViniyoga {
                paths,
                hugo_base_dir,
                dry_run,
            } => {
                let mut cnt = 0usize;
                for p in paths {
                    if p.is_dir() {
                        for ent in walkdir::WalkDir::new(&p).into_iter().filter_map(|e| e.ok()) {
                            if ent.file_type().is_file()
                                && ent.path().extension().and_then(|s| s.to_str()) == Some("md")
                                && taittiriya::viniyoga::separate_viniyogas_file(
                                    ent.path(),
                                    &hugo_base_dir,
                                    dry_run,
                                )?
                            {
                                cnt += 1;
                            }
                        }
                    } else if taittiriya::viniyoga::separate_viniyogas_file(&p, &hugo_base_dir, dry_run)? {
                        cnt += 1;
                    }
                }
                println!("Updated viniyoga in {cnt} file(s)");
                Ok(())
            }
            VedaCommands::KsMsValidate { root } => {
                let (checked, total_issues, bad) = ks_ms::audit_ks_ms_tree(&root);
                println!("Checked {checked} KS/MS file(s), total_issues={total_issues}");
                for (fp, iss) in bad.iter().take(30) {
                    println!("  {fp}: {} issue(s) ({})", iss.len(), iss[0]);
                }
                if total_issues == 0 {
                    Ok(())
                } else {
                    Err(format!("{total_issues} KS/MS validation issue(s)"))
                }
            }
        },
        Commands::BhagavadVishayam {
            sarva_dir,
            pba75_dir,
            ck25_dir,
            nrr_path,
            rangaramanuja_dir,
            parakala18k_dir,
            centums,
            layers,
            no_prune_sources,
            dry_run,
        } => {
            let want_9k = layers.iter().any(|s| s == "9k");
            let want_9k_sa = layers.iter().any(|s| s == "9k_sa");
            let want_12k = layers.iter().any(|s| s == "12k");
            let want_18k = layers.iter().any(|s| s == "18k");
            let want_24k = layers.iter().any(|s| s == "24k");
            let want_36k = layers.iter().any(|s| s == "36k");
            let want_arumpadam = layers.iter().any(|s| s == "arumpadam");
            let want_nrr = layers.iter().any(|s| s == "nrr");
            let stats = bhagavad_vishayam::interleave_centums(
                &sarva_dir,
                &pba75_dir,
                &ck25_dir,
                Some(&nrr_path),
                Some(&rangaramanuja_dir),
                Some(&parakala18k_dir),
                &centums,
                want_9k,
                want_9k_sa,
                want_12k,
                want_18k,
                want_24k,
                want_36k,
                want_arumpadam,
                want_nrr,
                !no_prune_sources,
                dry_run,
            ).map_err(|e| e.to_string())?;
            println!(
                "files_modified={}, inserted_9k={} (ck_fb={}), inserted_9k_sa={}, inserted_12k={}, inserted_18k={}, inserted_24k={} (ck_fb={}), inserted_36k={}, inserted_arumpadam={}, inserted_nrr={}, pruned_pba={}/{}B, pruned_ck={}/{}L, missing_units={}",
                stats.files_modified,
                stats.inserted_9k,
                stats.fallback_9k_from_ck,
                stats.inserted_9k_sa,
                stats.inserted_12k,
                stats.inserted_18k,
                stats.inserted_24k,
                stats.fallback_24k_from_ck,
                stats.inserted_36k,
                stats.inserted_arumpadam,
                stats.inserted_nrr,
                stats.pruned_pba_files,
                stats.pruned_pba_bytes,
                stats.pruned_ck_files,
                stats.pruned_ck_lines,
                stats.missing_units.len()
            );
            for cs in &stats.per_centum {
                println!(
                    "  C{:02}: targets={}, 9k={}, 12k={}/{}, 24k={}, 36k={}, ar={}, nrr={}",
                    cs.centum,
                    cs.total_targets,
                    cs.inserted_9k,
                    cs.inserted_12k,
                    cs.c12k_extracted,
                    cs.inserted_24k,
                    cs.inserted_36k,
                    cs.inserted_arumpadam,
                    cs.inserted_nrr
                );
            }
            for m in &stats.missing_units {
                println!("  MISSING: {m}");
            }
            Ok(())
        }
        Commands::ParakalaAssemble {
            centum,
            slices,
            out_9k,
            out_18k,
            title,
            source_note,
            dry_run,
        } => {
            let st = doc_curation::sanskrit::parakala_selective::assemble_parakala_selective_centum(
                centum,
                &slices,
                &out_9k,
                &out_18k,
                &title,
                &source_note,
                dry_run,
            )
            .map_err(|e| e.to_string())?;
            println!(
                "anchors_9k={}, anchors_18k={}, pages_9k={}, pages_18k={}, telugu_left={}, tamil_left={}",
                st.anchors_9k, st.anchors_18k, st.pages_9k, st.pages_18k, st.telugu_left, st.tamil_left
            );
            Ok(())
        }
        Commands::ParakalaHyphenate9k { paths, dry_run } => {
            for p in &paths {
                let orig = std::fs::read_to_string(p)
                    .map_err(|e| format!("Failed reading {}: {e}", p.display()))?;
                let out = doc_curation::sanskrit::parakala_selective::hyphenate_parakala_9k_skt_text(&orig);
                if !dry_run {
                    std::fs::write(p, &out)
                        .map_err(|e| format!("Failed writing {}: {e}", p.display()))?;
                }
                println!(
                    "{}: orig={} -> new={} (dry_run={})",
                    p.display(),
                    orig.len(),
                    out.len(),
                    dry_run
                );
            }
            Ok(())
        }
        Commands::YoutubeTranscripts { cmd } => match cmd {
            YoutubeTranscriptsCommands::Render {
                raw_dir,
                out_dir,
                catalog_json,
                rules,
                slugs,
                root_title,
                channel_label,
                pause_gap,
                clean,
            } => {
                let summary = youtube_transcripts::render_transcript_tree(
                    &youtube_transcripts::RenderConfig {
                        raw_dir,
                        catalog_json,
                        out_dir,
                        rules_file: rules,
                        slugs_file: slugs,
                        root_title,
                        channel_label,
                        pause_gap_secs: pause_gap,
                        clean_out: clean,
                    },
                )
                .map_err(|e| e.to_string())?;
                println!(
                    "written={}/{} pending_videos={} non_en_pending={}",
                    summary.total_written,
                    summary.total_catalog,
                    summary.pending_videos,
                    summary.non_en_pending
                );
                for (f, n) in &summary.by_folder {
                    println!("  {f}: {n}");
                }
                Ok(())
            }
            YoutubeTranscriptsCommands::VttToMd {
                vtt,
                out,
                title,
                url,
                channel_label,
                pause_gap,
            } => youtube_transcripts::render_vtt_file(
                &vtt,
                &out,
                &title,
                &url,
                &channel_label,
                pause_gap,
            )
            .map_err(|e| e.to_string()),
        },
    }
}

fn main() -> ExitCode {
    curation_utils::google::api_helper::ensure_crypto_provider();
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

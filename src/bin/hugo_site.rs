//! CLI binary for `doc_curation::hugo_site` tooling (audit, catalog, repo ops, search console).

use clap::{Args, Parser, Subcommand};
use doc_curation::hugo_site::audit::{
  audit_catalog_site_paths, audit_catalog_sync, audit_duplicate_pramana_urls,
  audit_markdown_tree, audit_skipped_intros, find_vishvasa_content_duplicates_batch, find_vishvasa_duplicates,
  AuditReport,
};
use doc_curation::hugo_site::catalog_tsv::{get_catalog_source_path, TsvRow};
use doc_curation::hugo_site::indike_library::{
  discover_indike_mappings, sync_indike_to_sheet, DEFAULT_MAP_SOURCE,
};
use doc_curation::hugo_site::janah_denomination::{
  format_denomination_report, run_janah_denominations,
};
use doc_curation::hugo_site::janah_xetrasha::generate_xetrasha_indexes;
use doc_curation::hugo_site::page_index::generate_page_index;
use doc_curation::hugo_site::repo_ops::{
  enable_hugo_minify, rewrite_url_prefixes, scaffold_sister_repo, update_sibling_sidebars,
  DEFAULT_THEME_URL,
};
use doc_curation::hugo_site::search_console::{
  account_credentials_paths, account_for_sitemap, discover_all_sitemaps, discover_org_sitemaps,
  ensure_sitemaps, load_access_token, submit_indexnow, LiveGoogleClient, GITLAND_ROOT,
  INDEXNOW_MAX_URLS,
};
use doc_curation::hugo_site::tsv_store;
use doc_curation::hugo_site::vv_pdf_library::{
  find_new_pdf_mappings, sync_new_pdfs_to_sheet, DEFAULT_GS_DIR, DEFAULT_LLM_LABEL,
};
use doc_curation::hugo_site::{expanduser, md_to_site_path, SITE_BASE, VISHVASA_DIR};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "hugo-site", about = "Vishvasa Hugo site, catalog, repo, and Search Console tooling")]
struct Cli {
  #[command(subcommand)]
  command: Commands,
}

#[derive(Subcommand)]
enum Commands {
  /// Convert a vishvAsa MD path to its Hugo site URL
  MdToSitePath {
    md_path: String,
    #[arg(long, default_value = SITE_BASE)]
    site_base: String,
  },
  /// Audit Hugo content trees, Pramāṇa duplicates, and catalog drift
  Audit(AuditArgs),
  /// Discover, inspect, and submit Hugo sitemaps to Google Search Console & IndexNow
  SearchConsole(SearchConsoleArgs),
  /// Multi-repo scaffolding, sidebars, minify, and URL prefix rewrites
  Repo {
    #[command(subcommand)]
    cmd: RepoCommands,
  },
  /// Source-to-site-page catalog (`map.tsv`) and library sync tooling
  Catalog {
    #[command(subcommand)]
    cmd: CatalogCommands,
  },
  /// Generate location/channel compatibility indexes under `janaH/xetrashaH/`
  JanahXetrasha {
    #[arg(long, default_value = "~/gitland/vishvAsa/rahaShTippanyaH/content/janaH")]
    janah_dir: String,
    #[arg(long, default_value = "2026-12-28")]
    date: String,
    #[arg(long, default_value = "google/antigravity-gemini-4-hydrogen-xhigh")]
    scribe: String,
  },
  /// Classify and mark `denomination` metadata in `janaH/` profiles (Hebbar Śrīvaiṣṇava clansfolk via Geni, lineage, WhatsApp, and text)
  JanahDenominations {
    #[arg(long, default_value = "~/gitland/vishvAsa/rahaShTippanyaH/content/janaH")]
    janah_dir: String,
    #[arg(long)]
    geni_file: Option<String>,
    #[arg(long)]
    dump_dir: Option<String>,
    #[arg(long, default_value = "2026-12-29")]
    date: String,
    #[arg(long)]
    apply: bool,
    #[arg(long)]
    overwrite: bool,
    #[arg(long)]
    link_geni: bool,
    #[arg(long)]
    json: bool,
  },
  /// Generate `page_index.tsv` inside one or more static Markdown/archive repos
  PageIndex {
    #[arg(required = true)]
    dirs: Vec<String>,
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    json: bool,
  },
}

#[derive(Args)]
struct AuditArgs {
  dirs: Vec<String>,
  #[arg(long)]
  pramana_dups: bool,
  #[arg(long)]
  check_catalog: bool,
  #[arg(long)]
  check_catalog_urls: bool,
  #[arg(long)]
  check_intros: bool,
  #[arg(long, default_value = DEFAULT_GS_DIR)]
  gs_dir: String,
  #[arg(long, default_value_t = 4)]
  collision_threshold: usize,
  #[arg(long)]
  find_dup: Option<String>,
  #[arg(long)]
  find_content_dup: Option<String>,
  #[arg(long, default_value = VISHVASA_DIR)]
  vishvasa_dir: String,
  #[arg(long)]
  tsv: Option<String>,
  #[arg(long, num_args = 0..)]
  repos: Option<Vec<String>>,
}

#[derive(Args)]
struct SearchConsoleArgs {
  #[arg(long, default_value = "vishvAsa")]
  org: String,
  #[arg(long)]
  root: Option<PathBuf>,
  #[arg(long, default_value = "auto", value_parser = ["auto", "main", "kashcidv"])]
  account: String,
  #[arg(long)]
  verify: bool,
  #[arg(long)]
  dry_run: bool,
  #[arg(long)]
  list_only: bool,
  #[arg(long)]
  indexnow_key: Option<String>,
  #[arg(long)]
  indexnow_key_location: Option<String>,
  #[arg(long)]
  indexnow_only: bool,
  #[arg(long = "sitemap")]
  sitemaps: Vec<String>,
}

#[derive(Subcommand)]
enum RepoCommands {
  RewriteUrls {
    #[arg(long = "replace", required = true)]
    replacements: Vec<String>,
    #[arg(required = true)]
    dirs: Vec<PathBuf>,
  },
  EnableMinify {
    repo_dir: PathBuf,
  },
  UpdateSidebars {
    #[arg(long = "replace", required = true)]
    replacements: Vec<String>,
    #[arg(long, default_value = VISHVASA_DIR)]
    vishvasa_dir: String,
    #[arg(long, default_value = "Update sibling sidebars")]
    message: String,
    #[arg(long)]
    push: bool,
  },
  Scaffold {
    repo_name: String,
    #[arg(long)]
    template: PathBuf,
    #[arg(long)]
    site_title: String,
    #[arg(long)]
    root_title: String,
    #[arg(long, default_value = "")]
    root_body: String,
    #[arg(long)]
    template_slug: Option<String>,
    #[arg(long)]
    template_site_title: Option<String>,
    #[arg(long, default_value = VISHVASA_DIR)]
    base_dir: String,
    #[arg(long, default_value = "vishvAsa")]
    github_org: String,
    #[arg(long, default_value = "")]
    desc: String,
    #[arg(long, default_value = DEFAULT_THEME_URL)]
    theme_url: String,
    #[arg(long)]
    create_remote: bool,
    #[arg(long)]
    push: bool,
  },
}

#[derive(Subcommand)]
enum CatalogCommands {
  SourcePath {
    source_path: String,
  },
  Check {
    #[arg(long)]
    tsv: Option<PathBuf>,
    #[arg(long)]
    q: Option<String>,
    #[arg(long, default_value_t = 5)]
    tail: usize,
    #[arg(long)]
    json: bool,
  },
  Read {
    #[arg(long)]
    tsv: Option<PathBuf>,
  },
  Append {
    #[arg(long)]
    tsv: Option<PathBuf>,
    #[arg(long, default_value = "add")]
    pending: String,
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    rows_json: Option<String>,
  },
  UpdateSitePaths {
    #[arg(long)]
    tsv: Option<PathBuf>,
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    updates_json: Option<String>,
  },
  UpdateMapSources {
    #[arg(long)]
    tsv: Option<PathBuf>,
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    replacements_json: Option<String>,
  },
  DeleteRows {
    #[arg(long)]
    tsv: Option<PathBuf>,
    #[arg(long)]
    dry_run: bool,
    source_paths: Vec<String>,
  },
  ClearPending {
    #[arg(long)]
    tsv: Option<PathBuf>,
    #[arg(long)]
    dry_run: bool,
  },
  MigratePairs {
    #[arg(long)]
    tsv: Option<PathBuf>,
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    pairs_json: Option<String>,
  },
  IndikeSync {
    #[arg(long, default_value = VISHVASA_DIR)]
    vishvasa_dir: String,
    #[arg(long)]
    tsv: Option<PathBuf>,
    #[arg(long, default_value = DEFAULT_MAP_SOURCE)]
    map_source: String,
    #[arg(long)]
    update_moved: bool,
    #[arg(long)]
    apply: bool,
    #[arg(long)]
    discover_only: bool,
    #[arg(long)]
    json: bool,
  },
  VvPdfs {
    #[arg(long, default_value = DEFAULT_GS_DIR)]
    gs_dir: PathBuf,
    #[arg(long, default_value = VISHVASA_DIR)]
    vishvasa_dir: String,
    #[arg(long)]
    tsv: Option<PathBuf>,
    #[arg(long, default_value = DEFAULT_LLM_LABEL)]
    map_source: String,
    #[arg(long)]
    apply: bool,
    #[arg(long)]
    json: bool,
  },
}

fn parse_eq_pairs(raw: &[String]) -> Result<Vec<(String, String)>, String> {
  raw
    .iter()
    .map(|item| {
      item
        .split_once('=')
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .ok_or_else(|| format!("Expected OLD=NEW pair, got: {item}"))
    })
    .collect()
}

fn read_json_input(arg: Option<&str>) -> Result<String, String> {
  match arg {
    Some(s) if s != "-" => Ok(s.to_string()),
    _ => {
      let mut buf = String::new();
      std::io::stdin()
        .read_to_string(&mut buf)
        .map_err(|e| format!("Failed reading stdin: {e}"))?;
      Ok(buf)
    }
  }
}

fn run_audit(args: AuditArgs) -> Result<bool, String> {
  let vdir = expanduser(&args.vishvasa_dir);
  if let Some(q) = args.find_dup {
    let dups = find_vishvasa_duplicates(&[q.clone()], &vdir, 4, 30);
    println!("Found {} cross-repo match(es) for {:?}:", dups.len(), q);
    for (rel, title, url) in dups {
      println!("  {rel} | title={:?} | {url}", title);
    }
    return Ok(true);
  }
  if let Some(q) = args.find_content_dup {
    let batch = find_vishvasa_content_duplicates_batch(&[q.clone()], &vdir, args.repos.as_deref(), 5, 48, 20);
    let dups = batch.into_iter().next().unwrap_or_default();
    println!("Found {} content match(es) for query ({} chars):", dups.len(), q.chars().count());
    for (rel, title, url, score, total) in dups {
      println!("  [score={score}/{total}] {rel} | title={:?} | {url}", title);
    }
    return Ok(true);
  }

  let mut report = if args.dirs.is_empty() {
    AuditReport::default()
  } else {
    let dirs: Vec<String> = args.dirs.iter().map(|d| expanduser(d)).collect();
    audit_markdown_tree(&dirs, true, true, true)
  };
  if args.pramana_dups {
    report.duplicate_pramana = audit_duplicate_pramana_urls(&vdir, args.repos.as_deref());
  }
  if args.check_catalog {
    let (new_rows, moved) = audit_catalog_sync(&vdir, args.tsv.as_deref());
    report.catalog_new = new_rows;
    report.catalog_moved = moved;
  }
  if args.check_catalog_urls {
    let (multi, dead, collisions) =
      audit_catalog_site_paths(&vdir, args.tsv.as_deref(), None, args.collision_threshold);
    report.catalog_multi_url = multi;
    report.catalog_dead_urls = dead;
    report.catalog_collisions = collisions;
  }
  if args.check_intros {
    report.skipped_intros = audit_skipped_intros(&vdir, &expanduser(&args.gs_dir), args.tsv.as_deref());
  }

  println!(
    "Audit: collisions={}, missing_index={}, bad_frontmatter={}, unbalanced_details={}, duplicate_pramana={}, catalog_new={}, catalog_moved={}, catalog_multi_url={}, catalog_dead_urls={}, catalog_collisions={}, skipped_intros={}",
    report.collisions.len(),
    report.missing_index.len(),
    report.bad_frontmatter.len(),
    report.unbalanced_details.len(),
    report.duplicate_pramana.len(),
    report.catalog_new.len(),
    report.catalog_moved.len(),
    report.catalog_multi_url.len(),
    report.catalog_dead_urls.len(),
    report.catalog_collisions.len(),
    report.skipped_intros.len()
  );
  for (d, f) in &report.collisions {
    println!("  COLLISION: {d} <-> {f}");
  }
  for d in &report.missing_index {
    println!("  MISSING _index.md: {d}");
  }
  for (f, msg) in &report.bad_frontmatter {
    println!("  FRONTMATTER: {f}: {msg}");
  }
  for (f, o, c) in &report.unbalanced_details {
    println!("  UNBALANCED <details>: {f} ({o} open vs {c} close)");
  }
  let mut dup_keys: Vec<&String> = report.duplicate_pramana.keys().collect();
  dup_keys.sort();
  for node in dup_keys {
    println!("  DUP PRAMANA {node}: {:?}", report.duplicate_pramana[node]);
  }
  for r in &report.catalog_new {
    println!(
      "  CATALOG NEW {} -> {}",
      r.get("source_path").map(String::as_str).unwrap_or(""),
      r.get("site_path").map(String::as_str).unwrap_or("")
    );
  }
  let mut moved_keys: Vec<&String> = report.catalog_moved.keys().collect();
  moved_keys.sort();
  for sp in moved_keys {
    let (old_u, new_u) = &report.catalog_moved[sp];
    println!("  CATALOG MOVED {sp}: {old_u} -> {new_u}");
  }
  for (sp, url) in &report.catalog_multi_url {
    println!("  CATALOG MULTI-URL {sp}: {url}");
  }
  for (sp, url) in &report.catalog_dead_urls {
    println!("  CATALOG DEAD URL {sp}: {url}");
  }
  let mut col_keys: Vec<&String> = report.catalog_collisions.keys().collect();
  col_keys.sort();
  for url in col_keys {
    let sps = &report.catalog_collisions[url];
    let preview: Vec<&String> = sps.iter().take(4).collect();
    println!("  CATALOG COLLISION [{}] {url}: {:?}", sps.len(), preview);
  }
  for hit in &report.skipped_intros {
    println!("  SKIPPED INTRO [{}] {} -> {}", hit.keyword, hit.source_path, hit.site_path);
    println!("    sample: {}", hit.sample);
  }

  let ok = report.collisions.is_empty()
    && report.missing_index.is_empty()
    && report.bad_frontmatter.is_empty()
    && report.unbalanced_details.is_empty()
    && report.duplicate_pramana.is_empty()
    && report.catalog_new.is_empty()
    && report.catalog_moved.is_empty()
    && report.catalog_multi_url.is_empty()
    && report.catalog_dead_urls.is_empty()
    && report.catalog_collisions.is_empty()
    && report.skipped_intros.is_empty();
  Ok(ok)
}

fn run_search_console(args: SearchConsoleArgs) -> Result<(), String> {
  let sitemaps = if !args.sitemaps.is_empty() {
    args.sitemaps.clone()
  } else if args.org.eq_ignore_ascii_case("all") {
    discover_all_sitemaps(&PathBuf::from(GITLAND_ROOT), true)
  } else {
    discover_org_sitemaps(&args.org, args.root.as_deref(), &[], true)
  };

  if args.list_only {
    for u in &sitemaps {
      println!("{u}");
    }
    return Ok(());
  }

  let mut res = serde_json::Map::new();
  if !args.indexnow_only {
    let mut by_acct: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for sm in &sitemaps {
      let acct = if args.account == "auto" {
        account_for_sitemap(sm).to_string()
      } else {
        args.account.clone()
      };
      by_acct.entry(acct).or_default().push(sm.clone());
    }
    let mut gsc_out = serde_json::Map::new();
    for (acct, acct_sitemaps) in by_acct {
      let (_key_p, tok_p) = account_credentials_paths(&acct);
      let tok = load_access_token(&tok_p)?;
      let mut client = LiveGoogleClient::new(tok.clone());
      let mut vclient = LiveGoogleClient::new(tok);
      let verif_opt: Option<&mut dyn doc_curation::hugo_site::search_console::SiteVerificationClient> =
        if args.verify { Some(&mut vclient) } else { None };
      let rep = ensure_sitemaps(&acct_sitemaps, &mut client, verif_opt, args.verify, args.dry_run)?;
      gsc_out.insert(acct, serde_json::to_value(rep).map_err(|e| e.to_string())?);
    }
    if gsc_out.len() > 1 || args.account == "auto" {
      res.insert("google_search_console".to_string(), Value::Object(gsc_out));
    } else if let Some((_, first_v)) = gsc_out.into_iter().next() {
      res.insert("google_search_console".to_string(), first_v);
    }
  }
  if let Some(key) = args.indexnow_key.as_deref() {
    let in_res = submit_indexnow(
      &sitemaps,
      key,
      args.indexnow_key_location.as_deref(),
      args.dry_run,
      INDEXNOW_MAX_URLS,
      3.0,
    )?;
    res.insert(
      "indexnow".to_string(),
      serde_json::to_value(in_res).map_err(|e| e.to_string())?,
    );
  }
  println!(
    "{}",
    serde_json::to_string_pretty(&Value::Object(res)).map_err(|e| e.to_string())?
  );
  Ok(())
}

fn run_repo(cmd: RepoCommands) -> Result<(), String> {
  match cmd {
    RepoCommands::RewriteUrls { replacements, dirs } => {
      let pairs = parse_eq_pairs(&replacements)?;
      let n = rewrite_url_prefixes(&dirs, &pairs)?;
      println!("Updated {n} file(s).");
    }
    RepoCommands::EnableMinify { repo_dir } => {
      let changed = enable_hugo_minify(&repo_dir)?;
      println!("Updated {} file(s).", changed.len());
    }
    RepoCommands::UpdateSidebars {
      replacements,
      vishvasa_dir,
      message,
      push,
    } => {
      let pairs = parse_eq_pairs(&replacements)?;
      let vdir = PathBuf::from(expanduser(&vishvasa_dir));
      let changed = update_sibling_sidebars(&vdir, &pairs, None, &message, push)?;
      for p in &changed {
        println!("{}", p.display());
      }
      eprintln!("Updated {} sidebar file(s).", changed.len());
    }
    RepoCommands::Scaffold {
      repo_name,
      template,
      site_title,
      root_title,
      root_body,
      template_slug,
      template_site_title,
      base_dir,
      github_org,
      desc,
      theme_url,
      create_remote,
      push,
    } => {
      let bdir = PathBuf::from(expanduser(&base_dir));
      let out = scaffold_sister_repo(
        &repo_name,
        &template,
        &site_title,
        &root_title,
        &root_body,
        template_slug.as_deref(),
        template_site_title.as_deref(),
        &bdir,
        &github_org,
        &desc,
        &theme_url,
        create_remote,
        push,
      )?;
      println!("{}", out.display());
    }
  }
  Ok(())
}

fn run_catalog(cmd: CatalogCommands) -> Result<(), String> {
  match cmd {
    CatalogCommands::SourcePath { source_path } => {
      println!("{}", get_catalog_source_path(&source_path));
    }
    CatalogCommands::Check { tsv, q, tail, json } => {
      let rep = tsv_store::check_sheet(tsv.as_deref(), q.as_deref(), tail)?;
      if json {
        println!("{}", serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())?);
      } else {
        println!("header: {:?}", rep.header);
        println!("rows: {}", rep.total_rows);
        println!("Pending counts: {:?}", rep.pending_counts);
        if let Some(pat) = q {
          println!("q={:?}: {} matches", pat, rep.matched_count);
        }
        for r in &rep.rows {
          println!(
            "  row {}: {} map_source={} Pending={}",
            r.get("__row").map(String::as_str).unwrap_or(""),
            r.get("source_path").map(String::as_str).unwrap_or(""),
            r.get("map_source").map(String::as_str).unwrap_or(""),
            r.get("Pending").map(String::as_str).unwrap_or(""),
          );
        }
      }
    }
    CatalogCommands::Read { tsv } => {
      let res = tsv_store::read_tsv(tsv.as_deref())?;
      println!("{}", serde_json::to_string(&res).map_err(|e| e.to_string())?);
    }
    CatalogCommands::Append {
      tsv,
      pending,
      dry_run,
      rows_json,
    } => {
      let raw = read_json_input(rows_json.as_deref())?;
      let rows: Vec<TsvRow> =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid rows JSON: {e}"))?;
      let res = tsv_store::append_rows(&rows, tsv.as_deref(), &pending, dry_run)?;
      println!("{}", serde_json::to_string(&res).map_err(|e| e.to_string())?);
    }
    CatalogCommands::UpdateSitePaths {
      tsv,
      dry_run,
      updates_json,
    } => {
      let raw = read_json_input(updates_json.as_deref())?;
      let updates: HashMap<String, String> =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid updates JSON: {e}"))?;
      let res = tsv_store::update_site_paths(&updates, tsv.as_deref(), dry_run)?;
      println!("{}", serde_json::to_string(&res).map_err(|e| e.to_string())?);
    }
    CatalogCommands::UpdateMapSources {
      tsv,
      dry_run,
      replacements_json,
    } => {
      let raw = read_json_input(replacements_json.as_deref())?;
      let reps: HashMap<String, String> =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid replacements JSON: {e}"))?;
      let res = tsv_store::update_map_sources(&reps, tsv.as_deref(), dry_run)?;
      println!("{}", serde_json::to_string(&res).map_err(|e| e.to_string())?);
    }
    CatalogCommands::DeleteRows {
      tsv,
      dry_run,
      source_paths,
    } => {
      let res = tsv_store::delete_rows_by_source_path(&source_paths, tsv.as_deref(), dry_run)?;
      println!("{}", serde_json::to_string(&res).map_err(|e| e.to_string())?);
    }
    CatalogCommands::ClearPending { tsv, dry_run } => {
      let res = tsv_store::clear_pending(tsv.as_deref(), dry_run)?;
      println!("{}", serde_json::to_string(&res).map_err(|e| e.to_string())?);
    }
    CatalogCommands::MigratePairs {
      tsv,
      dry_run,
      pairs_json,
    } => {
      let raw = read_json_input(pairs_json.as_deref())?;
      let pairs: Vec<(String, String)> =
        serde_json::from_str(&raw).map_err(|e| format!("Invalid pairs JSON: {e}"))?;
      let res = tsv_store::migrate_double_pairs(&pairs, tsv.as_deref(), dry_run)?;
      println!("{}", serde_json::to_string(&res).map_err(|e| e.to_string())?);
    }
    CatalogCommands::IndikeSync {
      vishvasa_dir,
      tsv,
      map_source,
      update_moved,
      apply,
      discover_only,
      json,
    } => {
      let vdir = PathBuf::from(expanduser(&vishvasa_dir));
      if discover_only {
        let mappings = discover_indike_mappings(Some(&vdir), None);
        if json {
          println!(
            "{}",
            serde_json::to_string(&mappings).map_err(|e| e.to_string())?
          );
        } else {
          println!("Discovered {} indike: mappings", mappings.len());
        }
        return Ok(());
      }
      let res = sync_indike_to_sheet(
        Some(&vdir),
        tsv.as_deref(),
        &map_source,
        update_moved,
        !apply,
      )?;
      if json {
        println!("{}", serde_json::to_string_pretty(&res).map_err(|e| e.to_string())?);
      } else {
        println!(
          "Discovered {} indike: mappings (already in sheet: {}, new: {}, moved: {}).",
          res.discovered, res.already_in_sheet, res.new_rows, res.moved_rows
        );
        for r in res.rows.iter().take(10) {
          println!("  {:?}", r);
        }
        if res.new_rows > 10 {
          println!("  ... ({} more)", res.new_rows - 10);
        }
        for (sp, (old_u, new_u)) in res.moved.iter().take(10) {
          println!("  MOVED {sp}: {old_u} -> {new_u}");
        }
        if res.moved_rows > 10 {
          println!("  ... ({} more moved)", res.moved_rows - 10);
        }
      }
    }
    CatalogCommands::VvPdfs {
      gs_dir,
      vishvasa_dir,
      tsv,
      map_source,
      apply,
      json,
    } => {
      let vdir = PathBuf::from(expanduser(&vishvasa_dir));
      if apply {
        let (rows, app_res) =
          sync_new_pdfs_to_sheet(tsv.as_deref(), false, &map_source, Some(&gs_dir), Some(&vdir))?;
        if json {
          println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "rows": rows, "append": app_res }))
              .map_err(|e| e.to_string())?
          );
        } else {
          println!("Synced {} new PDFs to sheet: {:?}", rows.len(), app_res);
        }
      } else {
        let rows = find_new_pdf_mappings(tsv.as_deref(), Some(&gs_dir), Some(&vdir), &map_source, None)?;
        if json {
          println!("{}", serde_json::to_string_pretty(&rows).map_err(|e| e.to_string())?);
        } else {
          println!("Found {} local PDFs missing from map.tsv", rows.len());
          for r in rows.iter().take(15) {
            println!("  {:?}", r);
          }
        }
      }
    }
  }
  Ok(())
}

fn run() -> Result<ExitCode, String> {
  let cli = Cli::parse();
  match cli.command {
    Commands::MdToSitePath { md_path, site_base } => {
      println!("{}", md_to_site_path(&md_path, &site_base));
    }
    Commands::Audit(args) => {
      let ok = run_audit(args)?;
      return Ok(if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    Commands::SearchConsole(args) => {
      run_search_console(args)?;
    }
    Commands::Repo { cmd } => {
      run_repo(cmd)?;
    }
    Commands::Catalog { cmd } => {
      run_catalog(cmd)?;
    }
    Commands::JanahXetrasha {
      janah_dir,
      date,
      scribe,
    } => {
      let jdir = PathBuf::from(expanduser(&janah_dir));
      let files = generate_xetrasha_indexes(&jdir, &date, &scribe)?;
      println!("Generated {} xetrashaH index file(s).", files.len());
    }
    Commands::JanahDenominations {
      janah_dir,
      geni_file,
      dump_dir,
      date,
      apply,
      overwrite,
      link_geni,
      json: as_json,
    } => {
      let jdir = PathBuf::from(expanduser(&janah_dir));
      let gpath = geni_file.map(|s| PathBuf::from(expanduser(&s)));
      let dpath = dump_dir.map(|s| PathBuf::from(expanduser(&s)));
      let rep = run_janah_denominations(
        &jdir,
        gpath.as_deref(),
        dpath.as_deref(),
        &date,
        apply,
        overwrite,
        link_geni,
      )?;
      if as_json {
        println!("{}", serde_json::to_string_pretty(&rep).unwrap());
      } else {
        print!("{}", format_denomination_report(&rep, apply));
      }
    }
    Commands::PageIndex {
      dirs,
      dry_run,
      json: as_json,
    } => {
      let mut all_stats = Vec::new();
      for d in dirs {
        let p = PathBuf::from(expanduser(&d));
        let stats = generate_page_index(&p, dry_run)?;
        if !as_json {
          println!(
            "{} -> {} entries ({} bytes)",
            stats.repo_dir, stats.entry_count, stats.bytes_written
          );
        }
        all_stats.push(stats);
      }
      if as_json {
        println!("{}", serde_json::to_string_pretty(&all_stats).unwrap());
      }
    }
  }
  Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
  match run() {
    Ok(code) => code,
    Err(err) => {
      eprintln!("Error: {err}");
      ExitCode::FAILURE
    }
  }
}

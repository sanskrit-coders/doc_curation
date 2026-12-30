//! Pure Rust CI verifier replacing `scripts/verify_clean_ci.py`.

use std::env;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};
use walkdir::WalkDir;

fn check_assets(repo_root: &Path) -> Result<(), String> {
    let required = [
        "doc_curation/data/book_data/vedaH/vAjasaneyi/mAdhyandina/shatapatha.json",
        "doc_curation/data/book_data/vedaH/taittirIya/bhAShya/bhaTTa-bhAskara/saMhitA.json",
        "doc_curation/data/ocr_typos/sa/iast/manual.tsv",
        "doc_curation/ebook/epub_style.css",
        "doc_curation/ebook/pdf_book/data/template.tex",
        "doc_curation/llm/translation_matcher_prompt.md",
        "doc_curation/llm/configurer/data/opencode/skills/review/SKILL.md",
        "doc_curation/llm/proofreader/data/vocabulary/padas.trie",
        "data/kaggle_workers/infer_batch.py",
        "data/kaggle_workers/infer_chitrapathak_ocr.py",
        "data/kaggle_workers/infer_datalab_ocr.py",
        "data/kaggle_workers/infer_qwen_vl.py",
        "data/kaggle_workers/infer_sansar_ocr.py",
        "data/kaggle_workers/infer_vlm_footnotes.py",
        "data/kaggle_workers/train_distill_slp1.py",
        "data/kaggle_workers/train_qwen3_14b.py",
    ];
    for rel in required {
        let p = repo_root.join(rel);
        if !p.is_file() {
            return Err(format!("Missing required asset: {}", p.display()));
        }
    }

    let pkg_dir = repo_root.join("doc_curation");
    let projects_dir = repo_root.join("doc_curation_projects");
    let mut leftover_py = Vec::new();
    for scan_root in [&pkg_dir, &projects_dir] {
        if !scan_root.exists() {
            continue;
        }
        for entry in WalkDir::new(scan_root).into_iter().filter_map(|e| e.ok()) {
            if entry.file_type().is_file()
                && entry.path().extension().and_then(|s| s.to_str()) == Some("py")
            {
                leftover_py.push(entry.path().display().to_string());
            }
        }
    }
    if !leftover_py.is_empty() {
        return Err(format!(
            "Leftover Python files under doc_curation/ or doc_curation_projects/: {}",
            leftover_py.join(", ")
        ));
    }
    if repo_root.join("python").exists() || repo_root.join("pyproject.toml").exists() {
        return Err("Python packaging artifacts (python/ or pyproject.toml) still present".into());
    }
    doc_curation::llm::configurer::run_skill_review(None, &[], 400, 700)?;
    Ok(())
}

fn run(cmd: &[&str], repo_root: &Path) -> Result<(), String> {
    println!("+ {}", cmd.join(" "));
    let st = Command::new(cmd[0])
        .args(&cmd[1..])
        .current_dir(repo_root)
        .status()
        .map_err(|e| e.to_string())?;
    if !st.success() {
        return Err(format!("Command failed ({:?}): {}", st.code(), cmd.join(" ")));
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let assets_only = args.iter().any(|a| a == "--assets-only");
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Err(e) = check_assets(repo_root) {
        eprintln!("CI check failed: {e}");
        return ExitCode::FAILURE;
    }
    println!("Verified pure-Rust layout & all required assets.");
    if !assets_only {
        for cmd in [
            vec!["cargo", "test", "--lib", "--bins"],
            vec!["cargo", "build", "--release", "--bins"],
        ] {
            if let Err(e) = run(&cmd, repo_root) {
                eprintln!("CI check failed: {e}");
                return ExitCode::FAILURE;
            }
        }
    }
    let _ = fs::metadata(repo_root);
    ExitCode::SUCCESS
}

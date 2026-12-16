//! Harvest curated `विश्वास-प्रस्तुतिः` passages and uncurated `मूलम्` passages
//! into SLP1 boundary-tagging JSONL files (`doc_curation.llm.proofreader.distill.build_distill_data`).

use rand::rngs::StdRng;
use rand::seq::{IndexedRandom, SliceRandom};
use rand::{Rng, SeedableRng};
use regex::Regex;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use walkdir::WalkDir;

use super::text_normalizer::{
    clean_prastuti_target, extract_detail_title_body_pairs, has_meaningful_prose_clause_breaks,
};
use crate::sanskrit::hyphenator::lexicon::{data_dir, list_ramanuj_iya_source_files};
use crate::sanskrit::hyphenator::slp1_codec::encode_curated_sentence;

const UNCURATED_SEARCH_ROOTS: &[&str] = &[
    "/home/vvasuki/gitland/vishvAsa/rAmAnujIyaM/content",
    "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content",
    "/home/vvasuki/gitland/vishvAsa/advEtam/content",
    "/home/vvasuki/gitland/vishvAsa/kAvyam/content",
    "/home/vvasuki/gitland/vishvAsa/purANam/content",
    "/home/vvasuki/gitland/vishvAsa/vyAkaraNam/content",
    "/home/vvasuki/gitland/vishvAsa/nyAyaH/content",
];

fn load_heldout_reference_keys(hyp_toml_path: &Path) -> HashSet<String> {
    let Ok(raw) = fs::read_to_string(hyp_toml_path) else {
        return HashSet::new();
    };
    let Ok(cfg) = raw.parse::<toml::Table>() else {
        return HashSet::new();
    };
    let strip_re = Regex::new(r"[\s\-–—]+").unwrap();
    let mut keys = HashSet::new();
    if let Some(cases) = cfg
        .get("reference_sentences")
        .and_then(|v| v.get("cases"))
        .and_then(|v| v.as_array())
    {
        for c in cases {
            if let Some(txt) = c.get("text").and_then(|v| v.as_str()) {
                let norm = strip_re.replace_all(txt, "");
                if norm.chars().count() >= 20 {
                    keys.insert(norm.chars().take(40).collect());
                }
            }
        }
    }
    keys
}

fn collect_curated_files() -> Vec<String> {
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for fp in list_ramanuj_iya_source_files() {
        if Path::new(&fp).is_file() && seen.insert(fp.clone()) {
            files.push(fp);
        }
    }
    files
}

fn extract_curated_paragraphs(md_path: &str, heldout_keys: &HashSet<String>) -> Vec<String> {
    let Ok(text) = fs::read_to_string(md_path) else {
        return Vec::new();
    };
    let head: String = text.chars().take(600).collect();
    if head.contains("[यान्त्रिकम्]") {
        return Vec::new();
    }
    let mp_re = Regex::new(r"[\u{090e}\u{0912}\u{0929}\u{0931}\u{0934}]").unwrap();
    let para_re = Regex::new(r"\n\s*\n+").unwrap();
    let dev_word_re = Regex::new(r"[\u{0900}-\u{097f}]+").unwrap();
    let strip_re = Regex::new(r"[\s\-–—]+").unwrap();

    let mut blocks: Vec<String> = extract_detail_title_body_pairs(&text)
        .into_iter()
        .filter(|(title, _)| {
            (title.starts_with("विश्वास-प्रस्तुतिः") || title.starts_with("विश्वास-टिप्पनी"))
                && !title.contains("यान्त्रिक")
        })
        .map(|(_, body)| body)
        .collect();
    if blocks.is_empty() && !text.contains("<details") {
        blocks.push(text);
    }

    let mut out = Vec::new();
    for body in blocks {
        let cleaned = clean_prastuti_target(&body);
        if cleaned.is_empty() || mp_re.is_match(&cleaned) {
            continue;
        }
        for para in para_re.split(&cleaned) {
            let p = para.trim();
            let plen = p.chars().count();
            if !(10..=850).contains(&plen) {
                continue;
            }
            if !p.contains('-')
                && !p.contains('–')
                && dev_word_re
                    .find_iter(p)
                    .any(|m| m.as_str().chars().count() >= 22)
            {
                continue;
            }
            let norm_key = strip_re.replace_all(p, "");
            if heldout_keys.iter().any(|hk| norm_key.contains(hk.as_str())) {
                continue;
            }
            out.push(p.to_string());
        }
    }
    out
}

fn collect_uncurated_for_teacher<R: Rng + ?Sized>(max_passages: usize, rng: &mut R) -> Vec<String> {
    let mp_re = Regex::new(r"[\u{090e}\u{0912}\u{0929}\u{0931}\u{0934}]").unwrap();
    let para_re = Regex::new(r"\n\s*\n+").unwrap();
    let ws_re = Regex::new(r"\s+").unwrap();
    let dev_re = Regex::new(r"[\u{0905}-\u{0939}]").unwrap();

    let mut cand_files: Vec<String> = Vec::new();
    let mut seen_roots = HashSet::new();
    for root in UNCURATED_SEARCH_ROOTS {
        let rp = Path::new(root);
        if rp.is_dir() && seen_roots.insert(root) {
            for e in WalkDir::new(rp).into_iter().filter_map(|e| e.ok()) {
                if e.file_type().is_file() {
                    let s = e.path().to_string_lossy().into_owned();
                    if s.ends_with(".md") && !s.ends_with("_index.md") {
                        cand_files.push(s);
                    }
                }
            }
        }
    }
    cand_files.shuffle(rng);

    let mut passages = Vec::new();
    let mut seen = HashSet::new();
    for fp in cand_files {
        if passages.len() >= max_passages {
            break;
        }
        let Ok(txt) = fs::read_to_string(&fp) else {
            continue;
        };
        if txt.contains("विश्वास-प्रस्तुतिः") || mp_re.is_match(&txt) {
            continue;
        }
        let mut blocks: Vec<String> = extract_detail_title_body_pairs(&txt)
            .into_iter()
            .filter(|(title, _)| title.starts_with("मूलम्"))
            .map(|(_, body)| body)
            .collect();
        if blocks.is_empty() {
            blocks.push(txt);
        }
        for blk in blocks {
            for para in para_re.split(&blk) {
                let p = ws_re.replace_all(para, " ").trim().to_string();
                let plen = p.chars().count();
                if !(35..=380).contains(&plen) {
                    continue;
                }
                if p.contains('<') || p.contains('[') || p.contains('#') || p.contains('+') {
                    continue;
                }
                let dev_n = dev_re.find_iter(&p).count();
                if (dev_n as f64) < (plen as f64) * 0.55 {
                    continue;
                }
                if !p.split_whitespace().any(|w| w.chars().count() >= 14) {
                    continue;
                }
                if seen.insert(p.clone()) {
                    passages.push(p);
                    if passages.len() >= max_passages {
                        break;
                    }
                }
            }
        }
    }
    passages
}

pub fn build_distillation_dataset(
    out_dir: &Path,
    max_train_examples: usize,
    max_eval_examples: usize,
    max_teacher_passages: usize,
    seed: u64,
) -> Result<Value, String> {
    let mut rng = StdRng::seed_from_u64(seed);
    fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;
    let hyp_toml = data_dir().join("hyphenations.toml");
    let heldout_keys = load_heldout_reference_keys(&hyp_toml);

    let mut all_files = collect_curated_files();
    all_files.shuffle(&mut rng);
    let n_eval_files = 15.max((all_files.len() as f64 * 0.06) as usize).min(all_files.len());
    let eval_files: HashSet<String> = all_files.iter().take(n_eval_files).cloned().collect();

    let mut train_recs: Vec<Value> = Vec::new();
    let mut eval_recs: Vec<Value> = Vec::new();
    let ws_re = Regex::new(r"\s+").unwrap();

    for fp in &all_files {
        let is_eval = eval_files.contains(fp);
        for p in extract_curated_paragraphs(fp, &heldout_keys) {
            let has_cl = has_meaningful_prose_clause_breaks(&p);
            let n_aug = if is_eval {
                1
            } else if p.contains("ऽर्") || p.contains(" ऽर्") {
                4
            } else if p.contains('–') || p.contains('-') || has_cl {
                2
            } else {
                1
            };
            for _ in 0..n_aug {
                if let Some((slp, sep, clause)) = encode_curated_sentence(&p, &mut rng, has_cl) {
                    if slp.chars().count() <= 510 {
                        let rec = json!({
                            "slp": slp,
                            "sep": sep,
                            "clause": clause,
                            "has_clause": has_cl as u8,
                        });
                        if is_eval {
                            if eval_recs.len() < max_eval_examples {
                                eval_recs.push(rec);
                            }
                        } else {
                            train_recs.push(rec);
                        }
                    }
                }
            }
            if !is_eval {
                let words: Vec<String> = ws_re
                    .split(&p)
                    .map(|w| w.trim_matches(&['।', '॥', ',', ';', '.', '?', '!', '(', ')', '"'][..]).to_string())
                    .filter(|w| !w.is_empty())
                    .collect();
                for (idx_w, w) in words.iter().enumerate() {
                    let is_interesting = w.contains('-') || w.contains('–') || w.contains('ऽ') || w.chars().count() >= 8;
                    if is_interesting && rng.random::<f64>() < 0.35 {
                        let span_len = *[1usize, 1, 2].choose(&mut rng).unwrap();
                        let span_w = words[idx_w..words.len().min(idx_w + span_len)].join(" ");
                        if let Some((slp, sep, clause)) = encode_curated_sentence(&span_w, &mut rng, false) {
                            let slp_len = slp.chars().count();
                            if (4..=120).contains(&slp_len) {
                                train_recs.push(json!({
                                    "slp": slp,
                                    "sep": sep,
                                    "clause": clause,
                                    "has_clause": 0,
                                }));
                            }
                        }
                    }
                }
            }
        }
    }

    train_recs.shuffle(&mut rng);
    train_recs.truncate(max_train_examples);
    let teacher_passages = collect_uncurated_for_teacher(max_teacher_passages, &mut rng);

    for (name, recs) in [("train_slp1.jsonl", &train_recs), ("eval_slp1.jsonl", &eval_recs)] {
        let mut w = BufWriter::new(File::create(out_dir.join(name)).map_err(|e| e.to_string())?);
        for r in recs {
            writeln!(w, "{}", r).map_err(|e| e.to_string())?;
        }
    }
    {
        let mut w = BufWriter::new(
            File::create(out_dir.join("uncurated_for_teacher.jsonl")).map_err(|e| e.to_string())?,
        );
        for p in &teacher_passages {
            writeln!(w, "{}", json!({"text": p})).map_err(|e| e.to_string())?;
        }
    }
    if hyp_toml.is_file() {
        fs::copy(&hyp_toml, out_dir.join("hyphenations.toml")).map_err(|e| e.to_string())?;
    }

    let manifest = json!({
        "curated_files_scanned": all_files.len(),
        "train_slp1_examples": train_recs.len(),
        "eval_slp1_examples": eval_recs.len(),
        "uncurated_teacher_passages": teacher_passages.len(),
    });
    fs::write(
        out_dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .map_err(|e| e.to_string())?;
    Ok(manifest)
}

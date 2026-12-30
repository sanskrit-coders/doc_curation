//! Include matching Śākala Ṛgveda blocks inside Taittirīya Saṁhitā / Brāhmaṇa Markdown files
//! ported from `doc_curation_projects/veda/yajuH/taittiriiyam/Rk_includer.py`.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common::{parse_details, slice_chars};
use md_curation::content_processor::include::seeker;
use regex::Regex;
use unicode_normalization::UnicodeNormalization;
use walkdir::WalkDir;

use crate::sanskrit::accent::us_converter::split_frontmatter_verbatim;
use crate::sanskrit::veda::dedup::static_fixer::parse_frontmatter_title;

pub const DEFAULT_RK_STATIC_DIR: &str = "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA";
pub const URL_PREFIX: &str = "/vedAH_Rk/shAkalam/saMhitA";

fn normalize_deva_key(text: &str) -> String {
    let s = Regex::new(r"(?s)\+\+\+.*?\+\+\+").unwrap().replace_all(text, "");
    let s = Regex::new(r"<[^>]+>").unwrap().replace_all(&s, " ");
    let s = Regex::new(r"[^\u{0900}-\u{097F}]+").unwrap().replace_all(&s, "");
    let mut out = String::new();
    for c in s.nfkd() {
        let u = c as u32;
        // Strip combining marks (Mn/Mc/Me Devanagari accents/vowel signs? Python checks category not in Mn/Mc/Me).
        if (0x0300..=0x036F).contains(&u)
            || (0x0900..=0x0903).contains(&u)
            || (0x093A..=0x094F).contains(&u)
            || (0x0951..=0x0957).contains(&u)
            || (0x0962..=0x0963).contains(&u)
            || (0x1CD0..=0x1CFF).contains(&u)
            || (0xA8E0..=0xA8FF).contains(&u)
            || matches!(c, 'ं' | 'ँ' | 'ः' | 'ऽ' | '।' | '॥' | '०'..='९')
        {
            continue;
        }
        out.push(c);
    }
    out
}

fn build_index(src_dir: &Path) -> HashMap<String, Vec<PathBuf>> {
    let mut index: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let sarva = src_dir.join("sarvASh_TIkAH");
    let mut files: Vec<PathBuf> = WalkDir::new(&sarva)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_type().is_file()
                && e.path().extension().and_then(|s| s.to_str()) == Some("md")
                && e.path().file_name().and_then(|s| s.to_str()) != Some("_index.md")
        })
        .map(|e| e.into_path())
        .collect();
    files.sort();
    for path in files {
        let Ok(txt) = fs::read_to_string(&path) else { continue };
        let blks = parse_details(&txt, Some(&regex::escape("Thomson & Solcum")), false, true, false, true)
            .unwrap_or_default();
        if let Some(first) = blks.first() {
            let key = normalize_deva_key(&first.body_raw);
            if !key.is_empty() {
                index.entry(key).or_default().push(path);
            }
        }
    }
    index
}

fn find_next_marker(text: &str, start_char: usize) -> usize {
    let map = CharMap::new(text);
    let tail = slice_chars(text, &map, start_char, map.char_len());
    let mut end_pos = map.char_len();
    if let Ok(blks) = parse_details(
        &tail,
        Some(r"(?:विश्वास-प्रस्तुतिः|सायणोक्त-विनियोगः|भास्करोक्त-विनियोगः)"),
        false,
        false,
        false,
        true,
    ) {
        if let Some(first) = blks.first() {
            end_pos = start_char + first.start;
        }
    }
    if let Ok(incs) = seeker::parse_js_includes(&tail, false, None, None, false, true) {
        if let Some(first) = incs.first() {
            let inc_pos = start_char + first.start;
            if inc_pos < end_pos {
                return inc_pos;
            }
        }
    }
    end_pos
}

fn include_block(kind: &str, rel_path: &str, body: &str, title: &str) -> String {
    if kind == "vishvAsa-prastutiH" {
        format!(
            "<div class=\"js_include\" newlevelforh1=\"5\" title=\"विश्वास-प्रस्तुतिः\" unfilled url=\"{URL_PREFIX}/{kind}/{rel_path}\">\n\
             <details open><summary><h5>विश्वास-प्रस्तुतिः ...{{Loading}}...</h5></summary>\n\n{}\n\n</details>\n</div>",
            body.trim()
        )
    } else {
        let sum = if title.is_empty() { "सर्वाष् टीकाः" } else { title };
        format!(
            "<div class=\"js_include collapsed\" newlevelforh1=\"5\" title=\"सर्वाष् टीकाः\" unfilled url=\"{URL_PREFIX}/{kind}/{rel_path}\">\n\
             <details><summary><h5>{sum} ...{{Loading}}...</h5></summary>\n\n{}\n\n</details>\n</div>",
            body.trim()
        )
    }
}

fn ensure_block(text: &str, title: &str, body: &str, anchor_title: Option<&str>) -> String {
    if !parse_details(text, Some(&regex::escape(title)), false, false, false, true)
        .unwrap_or_default()
        .is_empty()
    {
        return text.to_string();
    }
    let block = format!("<details><summary>{title}</summary>\n\n{}\n</details>\n", body.trim());
    if let Some(anc) = anchor_title {
        let matches = parse_details(text, Some(&regex::escape(anc)), false, false, false, true)
            .unwrap_or_default();
        if let Some(m) = matches.first() {
            let map = CharMap::new(text);
            let pre = slice_chars(text, &map, 0, m.end);
            let post = slice_chars(text, &map, m.end, map.char_len());
            return format!("{pre}\n{block}{post}");
        }
    }
    format!("{}\n\n{block}", text.trim_end())
}

fn append_under(text: &str, title: &str, body: &str) -> String {
    let matches = parse_details(text, Some(&regex::escape(title)), false, false, false, true)
        .unwrap_or_default();
    if let Some(m) = matches.first() {
        let map = CharMap::new(text);
        let pre = slice_chars(text, &map, 0, m.close_start);
        let post = slice_chars(text, &map, m.end, map.char_len());
        format!("{pre}\n\n_____________\n{}\n</details>{post}", body.trim())
    } else {
        ensure_block(text, title, body, None)
    }
}

fn move_to_sarvashtikah(
    path: &Path,
    mula: &str,
    padapatha: &str,
    sayana: Option<&str>,
    bhaskara: Option<&str>,
) -> Result<(), String> {
    let mut text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    if !mula.is_empty() {
        text = ensure_block(&text, "तैत्तिरीयम् मूलम्", mula, Some("Thomson & Solcum"));
    }
    if !padapatha.is_empty() {
        text = ensure_block(&text, "पद-पाठः-तैत्तिरीयः", padapatha, Some("पद-पाठः"));
    }
    if let Some(s) = sayana {
        text = append_under(&text, "सायण-भाष्यम्", s);
    }
    if let Some(b) = bhaskara {
        text = append_under(&text, "भट्टभास्कर-टीका", b);
    }
    fs::write(path, text).map_err(|e| e.to_string())
}

pub fn include_rk_in_taittiriya(
    target_path: &Path,
    src_dir: Option<&Path>,
    dry_run: bool,
) -> Result<Vec<(PathBuf, usize)>, String> {
    let rk_dir = src_dir.unwrap_or_else(|| Path::new(DEFAULT_RK_STATIC_DIR));
    let index = build_index(rk_dir);
    let paths: Vec<PathBuf> = if target_path.is_dir() {
        let mut v: Vec<PathBuf> = WalkDir::new(target_path)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file() && e.path().extension().and_then(|s| s.to_str()) == Some("md"))
            .map(|e| e.into_path())
            .collect();
        v.sort();
        v
    } else {
        vec![target_path.to_path_buf()]
    };

    let mut changes = Vec::new();
    for path in paths {
        if path.file_name().and_then(|s| s.to_str()) == Some("_index.md") {
            continue;
        }
        let mut text = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let mula_blocks = parse_details(&text, Some(&regex::escape("मूलम्")), true, false, false, true)
            .unwrap_or_default();
        if mula_blocks.is_empty() {
            continue;
        }
        let mut used_starts = HashSet::new();
        let mut replacements: Vec<(usize, usize, String)> = Vec::new();
        let map = CharMap::new(&text);

        for mb in mula_blocks {
            let key = normalize_deva_key(&mb.body);
            let Some(targets) = index.get(&key) else { continue };
            let target = &targets[0];
            let rel = target
                .strip_prefix(rk_dir.join("sarvASh_TIkAH"))
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let vishvasa_path = rk_dir.join("vishvAsa-prastutiH").join(&rel);
            if !vishvasa_path.exists() {
                continue;
            }
            let prefix_txt = slice_chars(&text, &map, 0, mb.start);
            let vp_blocks = parse_details(
                &prefix_txt,
                Some(&regex::escape("विश्वास-प्रस्तुतिः")),
                true,
                false,
                false,
                true,
            )
            .unwrap_or_default();
            let Some(prev) = vp_blocks.last() else { continue };
            if !used_starts.insert(prev.start) {
                continue;
            }
            let group_end = find_next_marker(&text, mb.end);
            let group = slice_chars(&text, &map, prev.start, group_end);
            let local_mula = parse_details(&group, Some(&regex::escape("मूलम्")), true, false, false, true)
                .unwrap_or_default();
            if local_mula.is_empty() {
                continue;
            }
            let local_pada = parse_details(&group, Some(&regex::escape("पद-पाठः")), true, false, false, true)
                .unwrap_or_default();
            let local_sayana = parse_details(&group, Some(&regex::escape("सायण-टीका")), true, false, false, true)
                .unwrap_or_default();
            let local_bb = parse_details(&group, Some(&regex::escape("भट्टभास्कर-टीका")), true, false, false, true)
                .unwrap_or_default();
            let mula_txt = local_mula.into_iter().map(|b| b.body).collect::<Vec<_>>().join("\n\n");
            let pada_txt = local_pada.into_iter().map(|b| b.body).collect::<Vec<_>>().join("\n\n");
            let sayana_txt = if local_sayana.is_empty() {
                None
            } else {
                Some(local_sayana.into_iter().map(|b| b.body).collect::<Vec<_>>().join("\n\n"))
            };
            let bb_txt = if local_bb.is_empty() {
                None
            } else {
                Some(local_bb.into_iter().map(|b| b.body).collect::<Vec<_>>().join("\n\n"))
            };
            if !dry_run {
                move_to_sarvashtikah(
                    target,
                    &mula_txt,
                    &pada_txt,
                    sayana_txt.as_deref(),
                    bb_txt.as_deref(),
                )?;
            }
            let v_raw = fs::read_to_string(&vishvasa_path).map_err(|e| e.to_string())?;
            let s_raw = fs::read_to_string(target).map_err(|e| e.to_string())?;
            let v_body = split_frontmatter_verbatim(&v_raw).1;
            let s_body = split_frontmatter_verbatim(&s_raw).1;
            let s_title = parse_frontmatter_title(&s_raw);
            let rep = format!(
                "{}\n{}",
                include_block("vishvAsa-prastutiH", &rel, &v_body, "विश्वास-प्रस्तुतिः"),
                include_block("sarvASh_TIkAH", &rel, &s_body, &s_title)
            );
            replacements.push((prev.start, group_end, rep));
        }

        if !replacements.is_empty() {
            let cnt = replacements.len();
            let mut chars: Vec<char> = text.chars().collect();
            replacements.sort_by(|a, b| b.0.cmp(&a.0));
            for (s, e, r) in replacements {
                chars.splice(s..e, r.chars());
            }
            text = chars.into_iter().collect();
            if !dry_run {
                fs::write(&path, text).map_err(|e| e.to_string())?;
            }
            changes.push((path, cnt));
        }
    }
    Ok(changes)
}

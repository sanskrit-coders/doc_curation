//! Generic YouTube transcript-to-Markdown formatter & folder classifier.
//!
//! Converts either `youtube_transcript_api` JSON dumps (`raw_dir/*.json`) or raw WebVTT (`.vtt`)
//! captions into timestamped Hugo Markdown pages following the `archival-cataloging` skill layout.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::DocError;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Snippet {
    pub start: f64,
    #[serde(default)]
    pub duration: f64,
    pub text: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RawTrack {
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub is_generated: bool,
    #[serde(default)]
    pub has_variant: bool,
    #[serde(default)]
    pub snippets: Vec<Snippet>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RawVideoRecord {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub playlists: Vec<String>,
    #[serde(default)]
    pub tracks: HashMap<String, RawTrack>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CatalogEntry {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub playlists: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct FolderRule {
    pub folder: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub keywords: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct RulesConfig {
    #[serde(default)]
    pub root_title: Option<String>,
    #[serde(default)]
    pub default_folder: Option<String>,
    #[serde(default)]
    pub default_folder_title: Option<String>,
    #[serde(default)]
    pub rules: Vec<FolderRule>,
}

#[derive(Debug, Clone)]
pub struct RenderConfig {
    pub raw_dir: PathBuf,
    pub catalog_json: Option<PathBuf>,
    pub out_dir: PathBuf,
    pub rules_file: Option<PathBuf>,
    pub slugs_file: Option<PathBuf>,
    pub root_title: Option<String>,
    pub channel_label: Option<String>,
    pub pause_gap_secs: f64,
    pub clean_out: bool,
}

#[derive(Debug, Clone)]
pub struct RenderSummary {
    pub total_catalog: usize,
    pub total_written: usize,
    pub pending_videos: usize,
    pub non_en_pending: usize,
    pub by_folder: BTreeMap<String, usize>,
}

fn vtt_time_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"^(\d{1,2}:)?\d{2}:\d{2}[.,]\d{3}\s*-->\s*(\d{1,2}:)?\d{2}:\d{2}[.,]\d{3}")
            .unwrap()
    })
}

fn vtt_inline_tag_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"<[^>]+>").unwrap())
}

fn parse_vtt_secs(ts: &str) -> Option<f64> {
    let clean = ts.trim().replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    match parts.as_slice() {
        [m, s] => Some(m.parse::<f64>().ok()? * 60.0 + s.parse::<f64>().ok()?),
        [h, m, s] => Some(
            h.parse::<f64>().ok()? * 3600.0
                + m.parse::<f64>().ok()? * 60.0
                + s.parse::<f64>().ok()?,
        ),
        _ => None,
    }
}

/// Parse WebVTT (`.vtt`) captions into deduplicated `Snippet`s, stripping `<c>`/`<00:..>` tags
/// and YouTube rolling-line repeats.
pub fn parse_vtt_to_snippets(vtt_text: &str) -> Vec<Snippet> {
    let mut out: Vec<Snippet> = Vec::new();
    let mut seen_lines: Vec<String> = Vec::new();
    let mut cur_start: Option<f64> = None;
    let mut cur_end: Option<f64> = None;
    let mut buf: Vec<String> = Vec::new();

    let flush = |cur_start: &mut Option<f64>,
                 cur_end: &mut Option<f64>,
                 buf: &mut Vec<String>,
                 seen_lines: &mut Vec<String>,
                 out: &mut Vec<Snippet>| {
        if let (Some(st), Some(en)) = (*cur_start, *cur_end) {
            let mut fresh = Vec::new();
            for line in buf.iter() {
                let cleaned = vtt_inline_tag_re().replace_all(line, "");
                let norm = clean_snippet_text(&cleaned);
                if norm.is_empty() {
                    continue;
                }
                if seen_lines.last().is_some_and(|prev| prev == &norm) {
                    continue;
                }
                if seen_lines.iter().rev().take(3).any(|prev| prev == &norm) {
                    continue;
                }
                seen_lines.push(norm.clone());
                fresh.push(norm);
            }
            let joined = fresh.join(" ");
            if !joined.is_empty() {
                out.push(Snippet {
                    start: st,
                    duration: (en - st).max(0.0),
                    text: joined,
                });
            }
        }
        *cur_start = None;
        *cur_end = None;
        buf.clear();
    };

    for raw_line in vtt_text.lines() {
        let line = raw_line.trim_end_matches('\r');
        if vtt_time_re().is_match(line) {
            flush(&mut cur_start, &mut cur_end, &mut buf, &mut seen_lines, &mut out);
            let mut parts = line.split("-->");
            let st_str = parts.next().unwrap_or("");
            let rest = parts.next().unwrap_or("").split_whitespace().next().unwrap_or("");
            cur_start = parse_vtt_secs(st_str);
            cur_end = parse_vtt_secs(rest);
        } else if line.trim().is_empty() {
            flush(&mut cur_start, &mut cur_end, &mut buf, &mut seen_lines, &mut out);
        } else if cur_start.is_some() {
            buf.push(line.to_string());
        }
    }
    flush(&mut cur_start, &mut cur_end, &mut buf, &mut seen_lines, &mut out);
    out
}

pub fn fmt_ts(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("[[{h}:{m:02}:{s:02}]]")
    } else {
        format!("[[{m}:{s:02}]]")
    }
}

pub fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("\u{00a0}", " ")
}

pub fn clean_snippet_text(raw: &str) -> String {
    let unesc = html_unescape(raw);
    let mut parts = Vec::new();
    for tok in unesc.split_whitespace() {
        if matches!(tok, "[Music]" | "[Applause]" | "[Laughter]" | ">>") {
            continue;
        }
        parts.push(tok);
    }
    parts.join(" ")
}

pub fn format_transcript(snippets: &[Snippet], pause_gap_secs: f64) -> String {
    let mut paras: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut last_ts_marked: f64 = -100.0;
    let mut prev_end: f64 = 0.0;

    for sn in snippets {
        let speaker_turn = sn.text.trim_start().starts_with(">>");
        let txt = clean_snippet_text(&sn.text);
        if txt.is_empty() {
            prev_end = sn.start + sn.duration;
            continue;
        }
        let gap = sn.start - prev_end;
        let ends_sentence = cur.ends_with('.')
            || cur.ends_with('?')
            || cur.ends_with('!')
            || cur.ends_with('।');

        if !cur.is_empty()
            && (speaker_turn
                || gap > pause_gap_secs
                || (ends_sentence && cur.len() >= 360)
                || cur.len() >= 650)
        {
            paras.push(cur.trim().to_string());
            cur.clear();
        }

        let need_ts = cur.is_empty() || (sn.start - last_ts_marked >= 22.0 && ends_sentence);
        if !cur.is_empty() {
            cur.push(' ');
        }
        if need_ts {
            cur.push_str(&fmt_ts(sn.start));
            cur.push(' ');
            last_ts_marked = sn.start;
        }
        cur.push_str(&txt);
        prev_end = sn.start + sn.duration;
    }
    if !cur.trim().is_empty() {
        paras.push(cur.trim().to_string());
    }
    paras.join("\n\n")
}

pub fn looks_like_translit_english(snippets: &[Snippet]) -> bool {
    let sample: String = snippets
        .iter()
        .take(15)
        .map(|s| s.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let markers = ["इज़", "दिस", "एंड", "ऑफ़", "फॉर", "व्हाट", "बट", "यू", "दे", "आर"];
    markers.iter().filter(|m| sample.contains(*m)).count() >= 2
}

pub fn slugify_ascii(title: &str, id: &str) -> String {
    let mut out = String::new();
    let mut last_dash = true;
    for ch in title.chars() {
        let mapped = match ch {
            'ā' | 'Ā' => Some('A'),
            'ī' | 'Ī' => Some('I'),
            'ū' | 'Ū' => Some('U'),
            'ṛ' | 'Ṛ' => Some('R'),
            'ṅ' | 'Ṅ' | 'ñ' | 'Ñ' | 'ṇ' | 'Ṇ' => Some('n'),
            'ṭ' | 'Ṭ' => Some('t'),
            'ḍ' | 'Ḍ' => Some('d'),
            'ś' | 'Ś' | 'ṣ' | 'Ṣ' => Some('s'),
            'ṃ' | 'Ṃ' | 'ṁ' | 'Ṁ' => Some('m'),
            'ḥ' | 'Ḥ' => Some('h'),
            c if c.is_ascii_alphanumeric() => Some(c),
            _ => None,
        };
        if let Some(c) = mapped {
            out.push(c);
            last_dash = false;
        } else if !last_dash {
            out.push('_');
            last_dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        id.to_string()
    } else {
        format!("{trimmed}_{id}")
    }
}

pub fn classify_folder(
    title: &str,
    playlists: &[String],
    rules: &[FolderRule],
    default_folder: &str,
) -> String {
    let t = title.to_lowercase();
    let p = playlists.join(" | ").to_lowercase();
    for rule in rules {
        if rule
            .keywords
            .iter()
            .any(|kw| {
                let k = kw.to_lowercase();
                t.contains(&k) || p.contains(&k)
            })
        {
            return rule.folder.clone();
        }
    }
    default_folder.to_string()
}

fn toml_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn find_en_track(tracks: &HashMap<String, RawTrack>) -> Option<(&str, &RawTrack)> {
    if let Some(t) = tracks.get("en") {
        return Some(("en", t));
    }
    for (k, v) in tracks {
        if k.starts_with("en") {
            return Some((k.as_str(), v));
        }
    }
    None
}

pub fn render_video_markdown(
    rec: &RawVideoRecord,
    channel_label: &str,
    pause_gap_secs: f64,
) -> (String, Option<String>) {
    let mut body = String::new();
    body.push_str(&format!(
        "+++\ntitle = \"{}\"\n+++\n\n",
        toml_escape(rec.title.trim())
    ));
    body.push_str(&format!(
        "Source: [YouTube ({channel_label})](https://www.youtube.com/watch?v={})\n",
        rec.id
    ));
    if !rec.playlists.is_empty() {
        body.push_str(&format!("Playlists: {}\n", rec.playlists.join(", ")));
    }
    if rec.kind == "short" {
        body.push_str("Type: Short\n");
    }
    body.push('\n');

    let en_opt = find_en_track(&rec.tracks);
    let orig_non_en = rec
        .tracks
        .iter()
        .find(|(k, t)| !k.starts_with("en") && !t.has_variant && !t.snippets.is_empty())
        .map(|(k, t)| (k.as_str(), t));

    let mut non_en_note: Option<String> = None;

    if let Some((_, en_tr)) = en_opt {
        if let Some((lang, orig_tr)) = orig_non_en {
            let is_fake_hi = lang == "hi" && looks_like_translit_english(&orig_tr.snippets);
            if is_fake_hi {
                body.push_str("## Transcript\n\n");
                body.push_str(&format_transcript(&en_tr.snippets, pause_gap_secs));
                body.push('\n');
            } else {
                body.push_str("## Transcript\n\n");
                body.push_str("<details open><summary>मूलम्</summary>\n\n");
                body.push_str(&format_transcript(&orig_tr.snippets, pause_gap_secs));
                body.push_str("\n\n</details>\n\n");
                body.push_str("<details><summary>English</summary>\n\n");
                body.push_str(&format_transcript(&en_tr.snippets, pause_gap_secs));
                body.push_str("\n\n</details>\n");
            }
        } else {
            body.push_str("## Transcript\n\n");
            body.push_str(&format_transcript(&en_tr.snippets, pause_gap_secs));
            body.push('\n');
        }
    } else if let Some((lang, orig_tr)) = orig_non_en.or_else(|| {
        rec.tracks
            .iter()
            .find(|(_, t)| !t.snippets.is_empty())
            .map(|(k, v)| (k.as_str(), v))
    }) {
        let translit_note = if lang == "hi" && looks_like_translit_english(&orig_tr.snippets) {
            "YouTube ASR captured English speech as Devanagari (`hi`); English caption fetch/cleanup pending."
        } else {
            "English transcript/translation pending."
        };
        body.push_str("## Transcript\n\n");
        body.push_str("<details open><summary>मूलम्</summary>\n\n");
        body.push_str(&format_transcript(&orig_tr.snippets, pause_gap_secs));
        body.push_str("\n\n</details>\n\n");
        body.push_str(&format!(
            "<details><summary>TODO: Pending</summary>\n\n{translit_note}\n\n</details>\n"
        ));
        non_en_note = Some(lang.to_string());
    }

    (body, non_en_note)
}

pub fn render_transcript_tree(cfg: &RenderConfig) -> Result<RenderSummary, DocError> {
    if cfg.clean_out && cfg.out_dir.exists() {
        fs::remove_dir_all(&cfg.out_dir)?;
    }
    fs::create_dir_all(&cfg.out_dir)?;

    let rules_cfg: RulesConfig = if let Some(rf) = &cfg.rules_file {
        serde_json::from_str(&fs::read_to_string(rf)?)
            .map_err(|e| DocError::msg(format!("Invalid rules JSON {}: {e}", rf.display())))?
    } else {
        RulesConfig::default()
    };

    let slugs_map: HashMap<String, String> = if let Some(sf) = &cfg.slugs_file {
        serde_json::from_str(&fs::read_to_string(sf)?)
            .map_err(|e| DocError::msg(format!("Invalid slugs JSON {}: {e}", sf.display())))?
    } else {
        HashMap::new()
    };

    let mut folder_titles: HashMap<String, String> = HashMap::new();
    for r in &rules_cfg.rules {
        if !r.title.is_empty() {
            folder_titles.insert(r.folder.clone(), r.title.clone());
        }
    }
    let default_folder = rules_cfg
        .default_folder
        .clone()
        .unwrap_or_else(|| "misc".to_string());
    if let Some(dt) = &rules_cfg.default_folder_title {
        folder_titles.insert(default_folder.clone(), dt.clone());
    }

    let mut catalog: Vec<CatalogEntry> = Vec::new();
    if let Some(cat_path) = &cfg.catalog_json {
        catalog = serde_json::from_str(&fs::read_to_string(cat_path)?)
            .map_err(|e| DocError::msg(format!("Invalid catalog JSON {}: {e}", cat_path.display())))?;
    } else {
        for entry in fs::read_dir(&cfg.raw_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                let rec: RawVideoRecord = serde_json::from_str(&fs::read_to_string(&path)?)
                    .map_err(|e| DocError::msg(format!("Invalid {}: {e}", path.display())))?;
                catalog.push(CatalogEntry {
                    id: rec.id,
                    title: rec.title,
                    kind: rec.kind,
                    channel: rec.channel,
                    playlists: rec.playlists,
                });
            }
        }
    }

    let mut seen = HashSet::new();
    let mut by_folder: BTreeMap<String, usize> = BTreeMap::new();
    let mut pending_videos: Vec<String> = Vec::new();
    let mut non_en_pending: Vec<String> = Vec::new();
    let mut total_written = 0usize;

    for item in &catalog {
        if !seen.insert(item.id.clone()) {
            continue;
        }
        let raw_path = cfg.raw_dir.join(format!("{}.json", item.id));
        if !raw_path.exists() {
            pending_videos.push(format!(
                "- `{}` ([YouTube](https://www.youtube.com/watch?v={})) — {}",
                item.id, item.id, item.title
            ));
            continue;
        }
        let mut rec: RawVideoRecord = serde_json::from_str(&fs::read_to_string(&raw_path)?)
            .map_err(|e| DocError::msg(format!("Invalid {}: {e}", raw_path.display())))?;
        if rec.title.is_empty() {
            rec.title = item.title.clone();
        }
        if rec.playlists.is_empty() {
            rec.playlists = item.playlists.clone();
        }
        if rec.kind.is_empty() {
            rec.kind = item.kind.clone();
        }
        if rec.tracks.values().all(|t| t.snippets.is_empty()) {
            pending_videos.push(format!(
                "- `{}` ([YouTube](https://www.youtube.com/watch?v={})) — {}",
                item.id, item.id, item.title
            ));
            continue;
        }

        let folder = if rules_cfg.rules.is_empty() {
            String::new()
        } else {
            classify_folder(&rec.title, &rec.playlists, &rules_cfg.rules, &default_folder)
        };
        let target_dir = if folder.is_empty() {
            cfg.out_dir.clone()
        } else {
            cfg.out_dir.join(&folder)
        };
        fs::create_dir_all(&target_dir)?;

        let stem = slugs_map
            .get(&rec.id)
            .cloned()
            .unwrap_or_else(|| slugify_ascii(&rec.title, &rec.id));
        let fname = format!("{stem}.md");
        let ch_label = cfg
            .channel_label
            .as_deref()
            .or(rec.channel.as_deref())
            .unwrap_or("YouTube");
        let (md, non_en_lang) = render_video_markdown(&rec, ch_label, cfg.pause_gap_secs);
        fs::write(target_dir.join(&fname), md)?;
        total_written += 1;

        let bucket = if folder.is_empty() { ".".to_string() } else { folder.clone() };
        *by_folder.entry(bucket.clone()).or_insert(0) += 1;
        if let Some(lang) = non_en_lang {
            let rel = if folder.is_empty() {
                fname.clone()
            } else {
                format!("{folder}/{fname}")
            };
            non_en_pending.push(format!("- `{rel}` (`{lang}`)"));
        }
    }

    for (folder, count) in &by_folder {
        if folder == "." {
            continue;
        }
        let title = folder_titles
            .get(folder)
            .cloned()
            .unwrap_or_else(|| format!("+{folder}"));
        let idx = format!(
            "+++\ntitle = \"{}\"\n+++\n\n{count} transcripts.\n",
            toml_escape(&title)
        );
        fs::write(cfg.out_dir.join(folder).join("_index.md"), idx)?;
    }

    let root_title = cfg
        .root_title
        .clone()
        .or(rules_cfg.root_title)
        .unwrap_or_else(|| "+YouTube Transcripts".to_string());
    let total_catalog = seen.len();
    let mut root_idx = format!(
        "+++\ntitle = \"{}\"\n+++\n\nArchived transcripts: **{total_written}** / **{total_catalog}**.\n\n",
        toml_escape(&root_title)
    );
    if !pending_videos.is_empty() || !non_en_pending.is_empty() {
        root_idx.push_str("<details><summary>TODO: Pending</summary>\n\n");
        if !pending_videos.is_empty() {
            root_idx.push_str(&format!(
                "Remaining {} video(s) pending transcript download:\n\n",
                pending_videos.len()
            ));
            for p in &pending_videos {
                root_idx.push_str(p);
                root_idx.push('\n');
            }
            root_idx.push('\n');
        }
        if !non_en_pending.is_empty() {
            root_idx.push_str(&format!(
                "Non-English / ASR-transliterated transcripts needing English pass ({}):\n\n",
                non_en_pending.len()
            ));
            for p in &non_en_pending {
                root_idx.push_str(p);
                root_idx.push('\n');
            }
            root_idx.push('\n');
        }
        root_idx.push_str("</details>\n");
    }
    fs::write(cfg.out_dir.join("_index.md"), root_idx)?;

    Ok(RenderSummary {
        total_catalog,
        total_written,
        pending_videos: pending_videos.len(),
        non_en_pending: non_en_pending.len(),
        by_folder,
    })
}

pub fn render_vtt_file(
    vtt_path: &Path,
    out_path: &Path,
    title: &str,
    url: &str,
    channel_label: &str,
    pause_gap_secs: f64,
) -> Result<(), DocError> {
    let raw = fs::read_to_string(vtt_path)?;
    let snippets = parse_vtt_to_snippets(&raw);
    let body_text = format_transcript(&snippets, pause_gap_secs);
    let md = format!(
        "+++\ntitle = \"{}\"\n+++\n\nSource: [YouTube ({channel_label})]({url})\n\n## Transcript\n\n{body_text}\n",
        toml_escape(title.trim())
    );
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(out_path, md)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_vtt_dedup_and_format() {
        let vtt = "WEBVTT\nKind: captions\nLanguage: en\n\n\
            00:00:00.160 --> 00:00:02.869\n \nYoga<00:00:00.560><c> of</c><00:00:01.000><c> love.</c>\n\n\
            00:00:02.869 --> 00:00:02.879\nYoga of love.\n\n\
            00:00:02.879 --> 00:00:05.000\nYoga of love.\nNext sentence here.\n";
        let snips = parse_vtt_to_snippets(vtt);
        assert_eq!(snips.len(), 2);
        assert_eq!(snips[0].text, "Yoga of love.");
        assert_eq!(snips[1].text, "Next sentence here.");
        let md = format_transcript(&snips, 8.0);
        assert!(md.contains("[[0:00]] Yoga of love. Next sentence here."));
    }

    #[test]
    fn test_looks_like_translit_english() {
        let snips = vec![Snippet {
            start: 0.0,
            duration: 2.0,
            text: "सो दिस फर्स्ट इज़ नॉट फॉर यू".into(),
        }];
        assert!(looks_like_translit_english(&snips));
    }

    #[test]
    fn test_classify_folder_rules() {
        let rules = vec![
            FolderRule {
                folder: "rAmAnujIyam".into(),
                title: "+रामानुजीयम्".into(),
                keywords: vec!["ramanuja".into(), "visistadvaita".into()],
            },
            FolderRule {
                folder: "gauDIyam".into(),
                title: "+गौडीयम्".into(),
                keywords: vec!["iskcon".into()],
            },
        ];
        assert_eq!(
            classify_folder("Why Ramanuja Fails", &[], &rules, "misc"),
            "rAmAnujIyam"
        );
        assert_eq!(
            classify_folder("Other Talk", &["ISKCON Series".into()], &rules, "misc"),
            "gauDIyam"
        );
        assert_eq!(classify_folder("Unrelated", &[], &rules, "misc"), "misc");
    }
}

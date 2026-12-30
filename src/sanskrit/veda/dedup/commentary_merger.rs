//! Cross-śākhā commentary merging and mechanical padapāṭha redundancy pruning
//! ported from `doc_curation_projects/veda/dedup/commentary_merger.py` and `vaajasaneyi/dedup/tika_merger.py`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use indexmap::IndexMap;
use md_curation::content_processor::details::common::{
    self as details_common, parse_top_level_details, slice_chars,
};
use md_curation::content_processor::include::seeker;
use md_curation::content_processor::section_helper;
use md_curation::charmap::CharMap;
use regex::{Captures, Regex};
use walkdir::WalkDir;

use crate::sanskrit::accent::provenance::is_unqualified_sb_pp_header;
use crate::sanskrit::accent::reconciler::{
    apply_marks_to_token, get_inherited_padapatha_source, parse_padapatha_items,
    syllables_with_marks,
};
use crate::sanskrit::accent::samhita_splitter::{extract_padapatha_words, strip_vedic_accents};
use crate::sanskrit::accent::shatapatha_solver::{
    classical_padapatha_to_us, fast_scan_deva_syllables,
};
use crate::sanskrit::accent::us_converter::{split_frontmatter_verbatim, DEFAULT_US_PAUSES};
use crate::sanskrit::accent::validator::VALID_ANUDATTA_RULE_TAGS;
use crate::sanskrit::veda::block_parser::format_details_block;
use crate::sanskrit::veda::norm::{normalize_phonetic, to_ascii_digits};
use crate::sanskrit::veda::targets::{load_corpus_specs, VedaCorpusSpec};
use crate::scraping::misc_sites::titus::char_similarity;

fn re_yant_pp_title() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^पद-?पाठः\s*\(यान्त्रिकः(?:\s*-\s*(.+?))?\)\s*$").unwrap())
}

fn re_canon_pp_title() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^पद-?पाठः(?:\s*[-–(]\s*(.+?)\s*\)?)?\s*$").unwrap())
}

fn split_top_level_chunks(body: &str) -> Vec<(bool, String, String)> {
    // Returns Vec<(is_details, title_or_empty, inner_or_raw_inc)>
    let mut chunks = Vec::new();
    let incs = seeker::parse_js_includes(body, false, None, None, false, true).unwrap_or_default();
    let map = CharMap::new(body);
    let mut cursor = 0usize;
    for blk in incs {
        if blk.start > cursor {
            let seg = slice_chars(body, &map, cursor, blk.start);
            for (_, _, ttl, inner) in parse_top_level_details(&seg, false).unwrap_or_default() {
                chunks.push((true, ttl.trim().to_string(), inner.trim().to_string()));
            }
        }
        chunks.push((false, String::new(), blk.raw));
        cursor = blk.end;
    }
    if cursor < map.char_len() {
        let seg = slice_chars(body, &map, cursor, map.char_len());
        for (_, _, ttl, inner) in parse_top_level_details(&seg, false).unwrap_or_default() {
            chunks.push((true, ttl.trim().to_string(), inner.trim().to_string()));
        }
    }
    chunks
}

pub fn merge_author_bodies(
    bodies: &[String],
    strip_trivial_crossref: bool,
    include_accents: bool,
) -> String {
    let mut cleaned: Vec<String> = bodies
        .iter()
        .map(|b| b.trim().to_string())
        .filter(|b| !b.is_empty())
        .collect();
    if cleaned.is_empty() {
        return String::new();
    }
    if strip_trivial_crossref {
        let re_ws = Regex::new(r"\s+").unwrap();
        let re_triv = Regex::new(r"व्याख्यात|उक्तार्थ|गतम्").unwrap();
        let substantive: Vec<String> = cleaned
            .iter()
            .filter(|b| {
                let compact_len = re_ws.replace_all(b, "").chars().count();
                !(compact_len < 90 && re_triv.is_match(b))
            })
            .cloned()
            .collect();
        if !substantive.is_empty() {
            cleaned = substantive;
        }
    }
    let mut deduped = Vec::new();
    let mut seen = HashSet::new();
    for b in cleaned {
        let k = normalize_phonetic(&b, include_accents, true);
        let key = if k.is_empty() { b.clone() } else { k };
        if seen.insert(key) {
            deduped.push(b);
        }
    }
    deduped.join("  \n")
}

fn yan_i_char(v: &str) -> &'static str {
    match v {
        "अ" => "",
        "आ" => "ा",
        "उ" => "ु",
        "ऊ" => "ू",
        "ऋ" => "ृ",
        "ए" => "े",
        "ऐ" => "ै",
        "ओ" => "ो",
        "औ" => "ौ",
        _ => "",
    }
}

fn yan_u_char(v: &str) -> &'static str {
    match v {
        "अ" => "",
        "आ" => "ा",
        "इ" => "ि",
        "ई" => "ी",
        "ऋ" => "ृ",
        "ए" => "े",
        "ऐ" => "ै",
        "ओ" => "ो",
        "औ" => "ौ",
        _ => "",
    }
}

fn fold_orth_for_pada_redundancy(text: &str) -> String {
    let s = Regex::new(r"(?s)\+\+\+.*?\+\+\+").unwrap().replace_all(text, " ");
    let s = Regex::new(r"-\s*\n\s*-").unwrap().replace_all(&s, "");
    let s = Regex::new(r"\[\^[^\]]+\]").unwrap().replace_all(&s, "");
    let s = Regex::new(r"\[\[([^|\]]*)\|([^\]]*)\]\]").unwrap().replace_all(&s, "$1");
    let s = Regex::new(r"\[[^\]]*\]").unwrap().replace_all(&s, "");
    let s = Regex::new(r"[०-९0-9]+").unwrap().replace_all(&s, "");
    let s = Regex::new(r"[वय]्ँ").unwrap().replace_all(&s, "ं");
    let s = Regex::new(r"[ᳵᳶ]").unwrap().replace_all(&s, "ः").replace('ऽ', "");
    let mut p = normalize_phonetic(&s, false, true);
    p = p.replace('ळ', "ड").replace('ऽ', "");
    p = Regex::new(r"[िी]([अआउऊऋएऐओऔ])")
        .unwrap()
        .replace_all(&p, |c: &Captures| format!("्य{}", yan_i_char(&c[1])))
        .into_owned();
    p = Regex::new(r"[ुू]([अआइईऋएऐओऔ])")
        .unwrap()
        .replace_all(&p, |c: &Captures| format!("्व{}", yan_u_char(&c[1])))
        .into_owned();
    p = fancy_regex::Regex::new(r"[ङञणनम]्(?=[क-ह])")
        .unwrap()
        .replace_all(&p, "ं")
        .into_owned();
    p = p.replace('ँ', "ं");
    p = fancy_regex::Regex::new(r"[शषस]्(?=[क-ह])")
        .unwrap()
        .replace_all(&p, "ः")
        .into_owned();
    p = Regex::new(r"ः+").unwrap().replace_all(&p, "ः").into_owned();
    p = fancy_regex::Regex::new(r"ः(?=[अआइईउऊऋएऐओऔ])")
        .unwrap()
        .replace_all(&p, "")
        .into_owned();
    p = fancy_regex::Regex::new(r"([क-ह])्\1")
        .unwrap()
        .replace_all(&p, "$1")
        .into_owned();
    p = p.replace("ष्ट", "स्त").replace('ण', "न").replace('ष', "स");
    Regex::new(r"(?:ः|ं|म्)$")
        .unwrap()
        .replace_all(&p, "")
        .into_owned()
}

fn norm_canon_padapatha_padas(body: &str) -> Vec<String> {
    let cb = Regex::new(r"[०-९0-9]+").unwrap().replace_all(body, "");
    let re_iti = Regex::new(r"(?:इति|ित्य)\s*(.+)$").unwrap();
    let re_iti_sp = Regex::new(r"इति\s+").unwrap();
    let re_up_to_itya = Regex::new(r"^.*?ित्य").unwrap();
    let mut out = Vec::new();
    for seg in Regex::new(r"[।॥]+").unwrap().split(&cb).map(str::trim).filter(|s| !s.is_empty()) {
        if seg.chars().count() > 4 {
            if let Some(cap) = re_iti.captures(seg) {
                let mut rhs = cap[1].trim().to_string();
                if seg.contains("ित्य") && !re_iti_sp.is_match(seg) {
                    rhs = re_up_to_itya.replace(seg, "").trim().to_string();
                    if rhs.starts_with("प्") {
                        rhs = format!("अ{rhs}");
                    }
                }
                let n = fold_orth_for_pada_redundancy(&rhs.replace(['ऽ', '-'], ""));
                if out.last().map(String::as_str) == Some(n.as_str()) {
                    continue;
                }
                if !n.is_empty() {
                    out.push(n);
                }
                continue;
            }
        }
        for w in seg.split_whitespace() {
            let n = fold_orth_for_pada_redundancy(&w.replace(['ऽ', '-'], ""));
            if !n.is_empty() {
                out.push(n);
            }
        }
    }
    out
}

fn norm_yantrika_padapatha_padas(body: &str) -> Vec<String> {
    let re_b = Regex::new(r"^\s*-\s*([^\s(→]+)").unwrap();
    let mut out = Vec::new();
    for ln in body.lines() {
        if let Some(cap) = re_b.captures(ln) {
            let n = fold_orth_for_pada_redundancy(&cap[1].replace(['ऽ', '-'], ""));
            if !n.is_empty() {
                out.push(n);
            }
        }
    }
    if out.is_empty() {
        out = norm_canon_padapatha_padas(body);
    }
    out
}

fn canonical_padapatha_shakhas(canon_pps: &[(String, String)], host_shakha: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for (t, _) in canon_pps {
        if t == "पदपाठः" || t == "पद-पाठः" {
            if !host_shakha.is_empty() {
                out.insert(host_shakha.to_string());
            }
        } else if t.contains("तैत्तिरीय") {
            out.insert("तैत्तिरीयम्".to_string());
        } else if t.contains("काण्व") {
            out.insert("काण्वम्".to_string());
        } else if t.contains("दयानन्दादि") || t.contains("माध्यन्दिन") {
            out.insert("माध्यन्दिनम्".to_string());
        } else if t.contains("शाकल") {
            out.insert("शाकलम्".to_string());
        } else if t.contains("शौनक") {
            out.insert("शौनकम्".to_string());
        } else if t.contains("एकाग्निकाण्ड") {
            out.insert("एकाग्निकाण्डम्".to_string());
        }
    }
    out
}

pub fn is_redundant_mechanical_padapatha(
    pp_title: &str,
    pp_body: &str,
    sibling_blocks: &[(String, String)],
    host_shakha: &str,
) -> Option<&'static str> {
    let t = pp_title.trim();
    let ym = re_yant_pp_title().captures(t)?;
    let qual = ym.get(1).map(|m| m.as_str().trim()).unwrap_or("");
    if qual.is_empty() {
        return None;
    }
    let sh = qual.split(" - ").next().unwrap_or("").trim();
    if sh.is_empty() || matches!(sh, "माध्यन्दिन-ब्राह्मणम्" | "काण्व-ब्राह्मणम्") {
        return None;
    }
    if t.contains("व्यत्यस्त") || pp_body.contains('→') {
        return None;
    }

    let canon_pps: Vec<(String, String)> = sibling_blocks
        .iter()
        .filter(|(st, _)| {
            let st_t = st.trim();
            re_canon_pp_title().is_match(st_t) && !st_t.contains("यान्त्रिकः")
        })
        .map(|(st, sb)| (st.trim().to_string(), sb.clone()))
        .collect();
    if canon_pps.is_empty() {
        return None;
    }

    let canon_shs = canonical_padapatha_shakhas(&canon_pps, host_shakha);
    let mulas: Vec<(String, String)> = sibling_blocks
        .iter()
        .filter(|(st, _)| {
            let s = st.trim();
            s.starts_with("मूलम्") && !s.contains("विस्वर") && !s.contains("संयुक्तम्")
        })
        .map(|(st, sb)| (st.trim().to_string(), sb.clone()))
        .collect();

    let canon_mulas: Vec<&str> = mulas
        .iter()
        .filter(|(mt, _)| {
            (mt == "मूलम्" && canon_shs.contains(host_shakha))
                || canon_shs.iter().any(|cs| mt.contains(cs))
        })
        .map(|(_, mb)| mb.as_str())
        .collect();
    let q_mulas: Vec<&str> = mulas
        .iter()
        .filter(|(mt, _)| mt.contains(sh))
        .map(|(_, mb)| mb.as_str())
        .collect();

    if let (Some(&qm), false) = (q_mulas.first(), canon_mulas.is_empty()) {
        let qm_fold = fold_orth_for_pada_redundancy(qm);
        if canon_mulas
            .iter()
            .any(|cm| qm_fold == fold_orth_for_pada_redundancy(cm))
        {
            return Some("exact_canon_mula");
        }
    }

    let yp = norm_yantrika_padapatha_padas(pp_body);
    if !yp.is_empty() {
        let yp_joined = yp.join("");
        for (_, cb) in &canon_pps {
            let cp = norm_canon_padapatha_padas(cb);
            if cp == yp {
                return Some("same_canon_padas");
            }
            if cp.join("") == yp_joined {
                return Some("same_canon_joined");
            }
        }
    }
    if q_mulas.is_empty() && yp.is_empty() {
        return Some("no_mula");
    }
    None
}

fn prune_chunk_body(
    body_text: &str,
    host_shakha: &str,
    removed: &mut Vec<(String, String)>,
) -> String {
    let chunks = split_top_level_chunks(body_text);
    if chunks.is_empty() {
        return body_text.to_string();
    }
    let has_wrapper = chunks
        .iter()
        .any(|(is_det, ttl, _)| *is_det && ttl.trim() == "सर्वाष् टीकाः");
    if has_wrapper {
        let mut out_parts = Vec::new();
        let mut changed_any = false;
        for (is_det, ttl, inner) in chunks {
            if is_det && ttl.trim() == "सर्वाष् टीकाः" {
                let inner_new = prune_chunk_body(&inner, host_shakha, removed);
                if inner_new != inner {
                    changed_any = true;
                }
                out_parts.push(format_details_block("सर्वाष् टीकाः", &inner_new, false));
            } else if is_det {
                out_parts.push(format_details_block(&ttl, &inner, false));
            } else {
                out_parts.push(inner.trim().to_string());
            }
        }
        if !changed_any {
            return body_text.to_string();
        }
        return out_parts.join("\n\n").trim().to_string();
    }

    let sibling_blocks: Vec<(String, String)> = chunks
        .iter()
        .filter(|(is_det, _, _)| *is_det)
        .map(|(_, t, b)| (t.clone(), b.clone()))
        .collect();
    let mut kept = Vec::new();
    let mut changed = false;
    for (is_det, ttl, inner) in chunks {
        if is_det {
            if let Some(reason) =
                is_redundant_mechanical_padapatha(&ttl, &inner, &sibling_blocks, host_shakha)
            {
                removed.push((ttl.trim().to_string(), reason.to_string()));
                changed = true;
                continue;
            }
            kept.push(format_details_block(&ttl, &inner, false));
        } else {
            kept.push(inner.trim().to_string());
        }
    }
    if !changed {
        return body_text.to_string();
    }
    kept.join("\n\n").trim().to_string()
}

pub fn prune_redundant_mechanical_padapathas(
    markdown_text: &str,
    host_shakha: &str,
    skip_js_includes: bool,
) -> (String, Vec<(String, String)>) {
    if !markdown_text.contains("यान्त्रिकः") {
        return (markdown_text.to_string(), Vec::new());
    }
    let mut removed = Vec::new();
    let (fm, body) = split_frontmatter_verbatim(markdown_text);
    if skip_js_includes && body.contains("js_include") && body.contains("सर्वाष् टीकाः") {
        let removed_cell = std::cell::RefCell::new(Vec::new());
        let new_body = details_common::transform_outside_spans(
            &body,
            &|seg| {
                if !seg.contains("यान्त्रिकः -") || !seg.contains("सर्वाष् टीकाः") {
                    return seg.to_string();
                }
                let has_canon = details_common::parse_details(seg, None, true, false, false, true)
                    .unwrap_or_default()
                    .into_iter()
                    .any(|b| {
                        let pat = Regex::new(r"^पद-?पाठः(?:\s*[-–(][^या<]*)?$").unwrap();
                        pat.is_match(b.title.trim())
                    });
                if !has_canon {
                    return seg.to_string();
                }
                let local_rem = std::cell::RefCell::new(Vec::new());
                let res = details_common::replace_detail_blocks(
                    seg,
                    &|blk| {
                        let inner_new = prune_chunk_body(&blk.body, host_shakha, &mut local_rem.borrow_mut());
                        if inner_new == blk.body {
                            blk.raw.clone()
                        } else {
                            let open_head = &blk.raw[..blk.body_start - blk.start];
                            format!("{open_head}\n\n{inner_new}\n</details>")
                        }
                    },
                    Some("सर्वाष् टीकाः"),
                    false,
                    false,
                    true,
                )
                .unwrap_or_else(|_| seg.to_string());
                removed_cell.borrow_mut().extend(local_rem.into_inner());
                res
            },
            false,
            true,
        );
        removed = removed_cell.into_inner();
        if removed.is_empty() {
            return (markdown_text.to_string(), Vec::new());
        }
        return (format!("{fm}{new_body}"), removed);
    }

    let new_body = prune_chunk_body(&body, host_shakha, &mut removed);
    if removed.is_empty() {
        return (markdown_text.to_string(), Vec::new());
    }
    let trailing = if markdown_text.ends_with('\n') { "\n" } else { "" };
    if !fm.is_empty() {
        (format!("{}\n\n{new_body}{trailing}", fm.trim_end()), removed)
    } else {
        (format!("{new_body}{trailing}"), removed)
    }
}

pub fn resolve_corpus_spec_for_ref<'a>(
    url_or_path: &str,
    specs: &'a BTreeMap<String, VedaCorpusSpec>,
) -> Option<&'a VedaCorpusSpec> {
    let raw = url_or_path.replace('\\', "/");
    let mut best_score = 0usize;
    let mut best_spec: Option<&VedaCorpusSpec> = None;
    let mut consider = |needle: &str, spec: &'a VedaCorpusSpec| {
        if needle.is_empty() {
            return;
        }
        let norm = format!("{}/", needle.trim_end_matches('/'));
        if raw.contains(&norm) {
            let score = norm.len() + if raw.starts_with(&norm) { 10000 } else { 0 };
            if score > best_score {
                best_score = score;
                best_spec = Some(spec);
            }
        }
    };
    let re_rel = Regex::new(r"/(vedAH(?:_[^/]+)?/.+)$").unwrap();
    let re_tail = Regex::new(r"/(?:sarva-prastutiH|vishvAsa-prastutiH|sarvASh_TIkAH)/?$").unwrap();

    for spec in specs.values() {
        for u in [
            &spec.vp_url_prefix,
            &spec.sarva_url_prefix,
            &spec.yajuh_vp_url,
            &spec.yajuh_sarva_url,
            &spec.yajuh_sarva_prastuti_url,
            &spec.brahmana_vp_url,
            &spec.brahmana_sarva_url,
            &spec.brahmana_sarva_prastuti_url,
        ] {
            consider(u, spec);
        }
        for p_opt in [
            &spec.content_dir,
            &spec.vp_dir,
            &spec.sarva_dir,
            &spec.yajuh_vp_dir,
            &spec.yajuh_sarva_dir,
            &spec.yajuh_sarva_prastuti_dir,
            &spec.brahmana_vp_dir,
            &spec.brahmana_sarva_dir,
            &spec.brahmana_sarva_prastuti_dir,
        ] {
            let Some(p) = p_opt else { continue };
            let ps = p.to_string_lossy().replace('\\', "/");
            consider(&ps, spec);
            if let Some(cap) = re_rel.captures(&ps) {
                let rel_sub = format!("/{}", &cap[1]);
                consider(&rel_sub, spec);
                let url_base = re_tail
                    .replace(&rel_sub.replace("/content/", "/").replace("/static/", "/"), "/")
                    .into_owned();
                consider(&url_base, spec);
            }
        }
    }
    best_spec
}

fn qualify_cross_corpus_title(title: &str, src_spec: &VedaCorpusSpec) -> String {
    let t = title.trim();
    if t == "मूलम्" {
        return format!("मूलम् - {}", src_spec.shakha_label);
    }
    if let Some(cap) = Regex::new(r"^मूलम्\s*\(([A-Za-z0-9_-]+)\)$").unwrap().captures(t) {
        return format!("मूलम् - {} ({})", src_spec.shakha_label, &cap[1]);
    }
    if t == "मूलम् - विस्वरम्" {
        return format!("मूलम् - विस्वरम् ({})", src_spec.shakha_label);
    }
    if t == "पदपाठः" || t == "पद-पाठः" {
        if !src_spec.pada_label.contains("यान्त्रिकः")
            && (src_spec.pada_label.contains(" - ") || src_spec.pada_label.contains('('))
        {
            return src_spec.pada_label.clone();
        }
        return format!("पद-पाठः - {}", src_spec.shakha_label);
    }
    if is_unqualified_sb_pp_header(t) {
        return t.replacen(
            "पद-पाठः (यान्त्रिकः",
            &format!("पद-पाठः (यान्त्रिकः - {}", src_spec.shakha_label),
            1,
        );
    }
    t.to_string()
}

pub fn qualify_cross_corpus_sarva_tika(
    rendered_block: &str,
    src_url: &str,
    caller_fp: &Path,
) -> String {
    let Ok(specs) = load_corpus_specs(None) else {
        return rendered_block.to_string();
    };
    let Some(src_spec) = resolve_corpus_spec_for_ref(src_url, &specs) else {
        return rendered_block.to_string();
    };
    let caller_str = caller_fp.to_string_lossy();
    let Some(caller_spec) = resolve_corpus_spec_for_ref(&caller_str, &specs) else {
        return rendered_block.to_string();
    };
    if src_spec.name == caller_spec.name {
        return rendered_block.to_string();
    }
    let top_blocks = details_common::parse_details(rendered_block, None, false, false, false, true)
        .unwrap_or_default();
    let wrap_blk = if top_blocks.len() == 1 && top_blocks[0].title == "सर्वाष् टीकाः" {
        Some(&top_blocks[0])
    } else {
        None
    };
    let (open_tag, body) = match wrap_blk {
        Some(b) => {
            let map = CharMap::new(rendered_block);
            let bs = map.byte_index(b.start);
            let bbs = map.byte_index(b.body_start);
            (rendered_block[bs..bbs].to_string(), b.body.clone())
        }
        None => (String::new(), rendered_block.to_string()),
    };

    let mut norm_chunks: Vec<(bool, String, String)> = Vec::new();
    for (is_det, ttl, inner) in split_top_level_chunks(&body) {
        if !is_det {
            norm_chunks.push((false, String::new(), inner.trim().to_string()));
        } else {
            let new_ttl = qualify_cross_corpus_title(&ttl, src_spec);
            let blk = format_details_block(&new_ttl, &inner, false);
            norm_chunks.push((true, new_ttl, blk));
        }
    }

    if matches!(caller_spec.name.as_str(), "SB-M" | "SB-K") {
        let sb_side = if caller_spec.name == "SB-M" {
            "माध्यन्दिन"
        } else {
            "काण्व"
        };
        let is_caller_sb_pp =
            |ttl: &str| ttl.starts_with("पद-पाठः (यान्त्रिकः") && ttl.contains(sb_side);
        if norm_chunks.iter().any(|(d, t, _)| *d && is_caller_sb_pp(t)) {
            let trad_pada = if !src_spec.pada_label.contains("यान्त्रिकः")
                && (src_spec.pada_label.contains(" - ") || src_spec.pada_label.contains('('))
            {
                src_spec.pada_label.clone()
            } else {
                format!("पद-पाठः - {}", src_spec.shakha_label)
            };
            let mut foreign_mp = Vec::new();
            let mut kept = Vec::new();
            for item in std::mem::take(&mut norm_chunks) {
                let (d, ref t, _) = item;
                if d
                    && (t.starts_with("मूलम्") || t.starts_with("पदपाठः") || t.starts_with("पद-पाठः"))
                    && (t.contains(&src_spec.shakha_label) || t == &trad_pada)
                    && !is_caller_sb_pp(t)
                {
                    foreign_mp.push(item);
                } else {
                    kept.push(item);
                }
            }
            if !foreign_mp.is_empty() {
                let last_sb = kept
                    .iter()
                    .rposition(|(d, t, _)| *d && is_caller_sb_pp(t))
                    .unwrap_or(0);
                let mut rebuilt = Vec::new();
                rebuilt.extend_from_slice(&kept[..=last_sb]);
                rebuilt.extend(foreign_mp);
                rebuilt.extend_from_slice(&kept[last_sb + 1..]);
                norm_chunks = rebuilt;
            } else {
                norm_chunks = kept;
            }
        }
    }

    let rebuilt_body = norm_chunks
        .into_iter()
        .map(|(_, _, blk)| blk)
        .collect::<Vec<_>>()
        .join("\n\n")
        .trim()
        .to_string();
    if wrap_blk.is_some() {
        format!("{open_tag}\n\n{rebuilt_body}\n</details>")
    } else {
        rebuilt_body
    }
}

pub fn similar_text(a: &str, b: &str, threshold: f64) -> bool {
    let re_ws = Regex::new(r"\s+").unwrap();
    let na = re_ws.replace_all(a.trim(), " ").to_lowercase();
    let nb = re_ws.replace_all(b.trim(), " ").to_lowercase();
    if na.is_empty() || nb.is_empty() {
        return false;
    }
    if na == nb {
        return true;
    }
    let min_c = na.chars().count().min(nb.chars().count());
    if min_c > 400 {
        let sa: String = na.chars().take(400).collect();
        let sb: String = nb.chars().take(400).collect();
        return char_similarity(&sa, &sb) >= threshold;
    }
    char_similarity(&na, &nb) >= threshold
}

pub fn inline_nested_tika_includes(
    body: &str,
    container_path: &str,
    hugo_base_dir: &str,
) -> String {
    if !body.contains("js_include") {
        return body.trim().to_string();
    }
    let inc_blocks = seeker::parse_js_includes(body, false, None, None, false, true).unwrap_or_default();
    if inc_blocks.is_empty() {
        return body.trim().to_string();
    }
    let mut chars: Vec<char> = body.chars().collect();
    let map = CharMap::new(body);
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for blk in inc_blocks {
        let mut replacement = None;
        if !blk.url.is_empty() {
            let cur_arg = if container_path.is_empty() {
                None
            } else {
                Some(container_path)
            };
            if let Some(fp) = seeker::resolve_include_file_path(&blk.url, hugo_base_dir, cur_arg) {
                if let Ok(txt) = fs::read_to_string(&fp) {
                    let (_, inc_body) = split_frontmatter_verbatim(&txt);
                    replacement = Some(inc_body.trim().to_string());
                }
            }
        }
        let rep = replacement
            .unwrap_or_else(|| slice_chars(body, &map, blk.body_start(), blk.body_end()).trim().to_string());
        edits.push((blk.start, blk.end, format!("\n\n{}\n\n", rep.trim())));
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0));
    for (s, e, rep) in edits {
        chars.splice(s..e, rep.chars());
    }
    let out: String = chars.into_iter().collect();
    Regex::new(r"\n{3,}")
        .unwrap()
        .replace_all(&out, "\n\n")
        .trim()
        .to_string()
}

fn extract_vyat_suffix(summary: &str) -> String {
    Regex::new(r"(\d+/\d+\s*व्यत्यस्त-स्वराः)")
        .unwrap()
        .captures(summary)
        .map(|c| c[1].to_string())
        .unwrap_or_default()
}

fn qualify_pada_label(pada_label: &str, inc_summary: &str) -> String {
    let vyat = extract_vyat_suffix(inc_summary);
    if vyat.is_empty() || pada_label.contains(&vyat) {
        return pada_label.to_string();
    }
    if let Some(stripped) = pada_label.strip_suffix(')') {
        format!("{stripped} - {vyat})")
    } else {
        format!("{pada_label} ({vyat})")
    }
}

const TRANSLATION_SUMMARY_PREFIXES: &[&str] = &[
    "Eggeling",
    "C R Swaminathan",
    "En - सिद्धार्थः",
    "सिद्धार्थः - En",
    "Griffith",
    "Ralph T H Griffith",
    "Keith",
    "Whitney",
    "Wilson",
    "Jamison Brereton",
    "Thomson & Solcum",
    "Thomson",
    "Gemini",
    "Geldner",
    "Hume",
    "Radhakrishnan",
];

pub fn is_translation_summary(summary: &str) -> bool {
    let s = summary.trim();
    TRANSLATION_SUMMARY_PREFIXES.iter().any(|p| {
        s == *p
            || s.starts_with(&format!("{p} "))
            || s.starts_with(&format!("{p}("))
            || s.starts_with(&format!("{p} ("))
            || s.starts_with(&format!("{p} -"))
    })
}

fn shakha_to_corpus_abbr(sh: &str) -> Option<&'static str> {
    match sh {
        "शौनकम्" => Some("AV"),
        "शाकलम्" => Some("RV"),
        "माध्यन्दिनम्" => Some("VS-M"),
        "काण्वम्" => Some("VS-K"),
        "तैत्तिरीयम्" => Some("TS"),
        _ => None,
    }
}

fn corpus_abbr_to_shakha(abbr: &str) -> Option<&'static str> {
    match abbr {
        "AV" => Some("शौनकम्"),
        "RV" => Some("शाकलम्"),
        "VS-M" => Some("माध्यन्दिनम्"),
        "VS-K" => Some("काण्वम्"),
        "TS" => Some("तैत्तिरीयम्"),
        _ => None,
    }
}

fn parse_leading_int(text: &str) -> Option<usize> {
    let cap = Regex::new(r"^\s*([0-9०-९]+)").unwrap().captures(text)?;
    to_ascii_digits(&cap[1]).parse::<usize>().ok()
}

pub fn extract_canon_ref_from_path(path_str: &str, canon_sh: &str) -> Option<String> {
    if path_str.is_empty() || canon_sh.is_empty() {
        return None;
    }
    let p = path_str.replace('\\', "/");
    if canon_sh == "शौनकम्" {
        let cap = Regex::new(r"/atharva/shaunakam/rUDha-saMhitA/sarvASh_TIkAH/(\d+)/(\d+)[^/]*/(\d+)[^/]*\.md$").unwrap().captures(&p)?;
        return Some(format!(
            "AV-{}.{}.{}",
            cap[1].parse::<usize>().ok()?,
            cap[2].parse::<usize>().ok()?,
            cap[3].parse::<usize>().ok()?,
        ));
    }
    if canon_sh == "शाकलम्" {
        let cap = Regex::new(r"/shAkalam/saMhitA/sarvASh_TIkAH/(\d+)/(\d+)[^/]*/(\d+)[^/]*\.md$").unwrap().captures(&p)?;
        return Some(format!(
            "RV-{}.{}.{}",
            cap[1].parse::<usize>().ok()?,
            cap[2].parse::<usize>().ok()?,
            cap[3].parse::<usize>().ok()?,
        ));
    }
    if matches!(canon_sh, "माध्यन्दिनम्" | "काण्वम्") {
        let cap = Regex::new(r"/vAjasaneyam/(mAdhyandinam|kANvam)/saMhitA/(?:Rk|yajuH)/sarvASh_TIkAH/(\d+)[^/]*/(\d+)[^/]*\.md$").unwrap().captures(&p)?;
        let kind = if &cap[1] == "mAdhyandinam" { "VS-M" } else { "VS-K" };
        if (kind == "VS-M" && canon_sh == "माध्यन्दिनम्") || (kind == "VS-K" && canon_sh == "काण्वम्") {
            return Some(format!(
                "{kind}-{}.{}",
                cap[2].parse::<usize>().ok()?,
                cap[3].parse::<usize>().ok()?,
            ));
        }
    }
    if canon_sh == "तैत्तिरीयम्" {
        if let Some(cap) = Regex::new(r"/taittirIyam/(?:sArasvata-vibhAgaH/)?saMhitA/(?:Rk|yajuH|brAhmaNam)/sarvASh_TIkAH/(\d+)[^/]*/(\d+)[^/]*/(\d+)[^/]*/(?:(\d+)[^/]*|[^/]+)\.md$").unwrap().captures(&p) {
            let base = format!(
                "TS-{}.{}.{}",
                cap[1].parse::<usize>().ok()?,
                cap[2].parse::<usize>().ok()?,
                cap[3].parse::<usize>().ok()?,
            );
            return Some(match cap.get(4) {
                Some(m) => format!("{base}.{}", m.as_str().parse::<usize>().ok()?),
                None => base,
            });
        }
        if let Some(md) = Regex::new(r"/taittirIyam/(?:sArasvata-vibhAgaH/)?saMhitA/(?:Rk|yajuH|brAhmaNam)/sarvASh_TIkAH/(\d+)[^/]*/(\d+)[^/]*/([^/]+)/([^/]+)/(?:(\d+)[^/]*|[^/]+)\.md$").unwrap().captures(&p) {
            let k = md[1].parse::<usize>().ok()?;
            let pr = md[2].parse::<usize>().ok()?;
            let (seg3, seg4) = (&md[3], &md[4]);
            if seg3.contains("ashvamedha") {
                if let Some(anuv) = parse_leading_int(seg4) {
                    let base = format!("TS-{k}.{pr}.{anuv}");
                    return Some(match md.get(5) {
                        Some(m) => format!("{base}.{}", m.as_str().parse::<usize>().ok()?),
                        None => base,
                    });
                }
            } else if let Some(anuv) = parse_leading_int(seg3) {
                return Some(format!("TS-{k}.{pr}.{anuv}"));
            }
        }
        if let Some(mc) = Regex::new(r"/taittirIyam/(?:sArasvata-vibhAgaH/)?saMhitA/sarva-prastutiH/(\d+)[^/]*/(\d+)[^/]*/([^/]+)(?:/([^/]+))?\.md$").unwrap().captures(&p) {
            let k = mc[1].parse::<usize>().ok()?;
            let pr = mc[2].parse::<usize>().ok()?;
            let seg3 = &mc[3];
            let anuv = if let Some(s4) = mc.get(4) {
                if seg3.contains("ashvamedha") {
                    parse_leading_int(s4.as_str())
                } else {
                    parse_leading_int(seg3)
                }
            } else {
                parse_leading_int(seg3)
            };
            if let Some(a) = anuv {
                return Some(format!("TS-{k}.{pr}.{a}"));
            }
        }
    }
    None
}

fn static_path_to_hugo_url(file_path: &str) -> Option<(String, String)> {
    if file_path.is_empty() {
        return None;
    }
    let p = file_path.replace('\\', "/");
    let cap = Regex::new(r"^(.+?)/(vedAH(?:_[^/]+)?|devaH|kalpAntaram)/static/(.+)$")
        .unwrap()
        .captures(&p)?;
    Some((cap[1].to_string(), format!("/{}/{}", &cap[2], &cap[3])))
}

pub fn build_reverse_canonical_ref_index(
    hugo_base_dir: &str,
) -> HashMap<(String, String), Vec<String>> {
    let mut raw_map: HashMap<(String, String), HashSet<String>> = HashMap::new();
    let base = Path::new(hugo_base_dir);
    if hugo_base_dir.is_empty() || !base.is_dir() {
        return HashMap::new();
    }
    let corpus_roots = [
        ("TS", base.join("vedAH_yajuH/content/taittirIyam/sArasvata-vibhAgaH/saMhitA/sarva-prastutiH")),
        ("VS-M", base.join("vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/saMhitA/sarva-prastutiH")),
        ("VS-K", base.join("vedAH_yajuH/content/vAjasaneyam/kANvam/saMhitA/sarva-prastutiH")),
    ];
    for (corpus_abbr, croot) in corpus_roots {
        if !croot.is_dir() {
            continue;
        }
        for ent in WalkDir::new(&croot).into_iter().filter_map(|e| e.ok()) {
            let fp = ent.path();
            let fname = fp.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !ent.file_type().is_file() || !fname.ends_with(".md") || fname == "_index.md" {
                continue;
            }
            let Ok(txt) = fs::read_to_string(fp) else {
                continue;
            };
            if !txt.contains("js_include") {
                continue;
            }
            let all_incs = seeker::parse_js_includes(&txt, true, None, None, true, true).unwrap_or_default();
            if corpus_abbr == "TS" {
                let Ok(rel_c) = fp.strip_prefix(&croot) else { continue };
                let rel_s = rel_c.to_string_lossy().replace('\\', "/");
                let segs: Vec<&str> = rel_s.split('/').collect();
                let k = segs.first().and_then(|s| parse_leading_int(s));
                let pr = segs.get(1).and_then(|s| parse_leading_int(s));
                let anuv = if segs.len() == 3 {
                    parse_leading_int(segs[2])
                } else if segs.len() == 4 {
                    parse_leading_int(if segs[2].contains("ashvamedha") { segs[3] } else { segs[2] })
                } else {
                    None
                };
                if let (Some(k), Some(pr), Some(anuv)) = (k, pr, anuv) {
                    let ts_ref = format!("TS-{k}.{pr}.{anuv}");
                    for inc in all_incs {
                        if inc.url.contains("/sarvASh_TIkAH/") || inc.url.contains("/sarva-prastutiH/") {
                            raw_map.entry((inc.url, "TS".to_string())).or_default().insert(ts_ref.clone());
                        }
                    }
                }
                continue;
            }
            let outer_incs: Vec<_> = all_incs.iter().filter(|i| i.depth == 0).collect();
            let headings: Vec<(usize, String)> = section_helper::find_headings(&txt, 1, 6, true, false, true, false, true)
                .unwrap_or_default()
                .into_iter()
                .map(|h| (h.start, h.title))
                .collect();
            let mut h_ptr = 0usize;
            let mut cur_h = String::new();
            let stem = fp.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            let adh = parse_leading_int(stem);
            for outer in outer_incs {
                while h_ptr < headings.len() && headings[h_ptr].0 < outer.start {
                    cur_h = headings[h_ptr].1.clone();
                    h_ptr += 1;
                }
                let Some(adh_n) = adh else { continue };
                let Some(kand_n) = parse_leading_int(&cur_h) else { continue };
                let vs_ref = format!("{corpus_abbr}-{adh_n}.{kand_n}");
                for inc in &all_incs {
                    if outer.start <= inc.start
                        && inc.end <= outer.end
                        && (inc.url.contains("/sarvASh_TIkAH/") || inc.url.contains("/sarva-prastutiH/"))
                    {
                        raw_map
                            .entry((inc.url.clone(), corpus_abbr.to_string()))
                            .or_default()
                            .insert(vs_ref.clone());
                    }
                }
            }
        }
    }
    let re_num = Regex::new(r"\d+").unwrap();
    raw_map
        .into_iter()
        .map(|(k, v)| {
            let mut list: Vec<String> = v.into_iter().collect();
            list.sort_by_cached_key(|s| {
                let nums: Vec<usize> = re_num.find_iter(s).filter_map(|m| m.as_str().parse().ok()).collect();
                if nums.is_empty() { vec![999999] } else { nums }
            });
            (k, list)
        })
        .collect()
}

pub fn infer_canonical_mantra_ref(
    file_path: &str,
    canon_pp_title: &str,
    host_shakha: &str,
    canon_pp_body: &str,
    ref_by_corpus: Option<&HashMap<String, String>>,
    hugo_base_dir: &str,
) -> String {
    let ct = canon_pp_title.trim();
    let p = file_path.replace('\\', "/");
    let canon_sh = if ct == "पदपाठः" || ct == "पद-पाठः" {
        if p.contains("/atharva/shaunakam/") {
            "शौनकम्"
        } else if p.contains("/shAkalam/") {
            "शाकलम्"
        } else if p.contains("/taittirIyam/") {
            "तैत्तिरीयम्"
        } else if p.contains("/vAjasaneyam/mAdhyandinam/") {
            "माध्यन्दिनम्"
        } else if p.contains("/vAjasaneyam/kANvam/") {
            "काण्वम्"
        } else {
            host_shakha
        }
    } else if ct.contains("दयानन्दादि") || ct.contains("माध्यन्दिन") {
        "माध्यन्दिनम्"
    } else if ct.contains("काण्व") {
        "काण्वम्"
    } else if ct.contains("तैत्तिरीय") {
        "तैत्तिरीयम्"
    } else if ct.contains("शाकल") {
        "शाकलम्"
    } else if ct.contains("शौनक") {
        "शौनकम्"
    } else {
        corpus_abbr_to_shakha(ct).unwrap_or("")
    };

    let abbr = shakha_to_corpus_abbr(canon_sh).unwrap_or("");
    if let Some(map) = ref_by_corpus {
        for key in [abbr, canon_sh] {
            if !key.is_empty() {
                if let Some(v) = map.get(key) {
                    if v.chars().any(|c| c.is_ascii_digit()) {
                        return v.clone();
                    }
                }
            }
        }
    }
    if !p.is_empty() && !canon_sh.is_empty() {
        if let Some(direct) = extract_canon_ref_from_path(&p, canon_sh) {
            return direct;
        }
    }
    if !p.is_empty() && !abbr.is_empty() {
        if let Some((inferred_base, static_url)) = static_path_to_hugo_url(&p) {
            let base_dir = if hugo_base_dir.is_empty() {
                inferred_base
            } else {
                hugo_base_dir.to_string()
            };
            if !static_url.is_empty() && !base_dir.is_empty() {
                let rev_idx = build_reverse_canonical_ref_index(&base_dir);
                if let Some(refs) = rev_idx.get(&(static_url, abbr.to_string())) {
                    if !refs.is_empty() {
                        if refs.len() > 1 && !canon_pp_body.is_empty() {
                            if let Some(m_end) = Regex::new(r"[।॥]\s*([0-9०-९]+)\s*[।॥]?\s*$").unwrap().captures(canon_pp_body.trim()) {
                                if let Ok(kand_num) = to_ascii_digits(&m_end[1]).parse::<usize>() {
                                    for r in refs {
                                        if let Some(mr) = Regex::new(r"-(\d+)\.(\d+)$").unwrap().captures(r) {
                                            if mr[2].parse::<usize>().ok() == Some(kand_num) {
                                                return r.clone();
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        return refs[0].clone();
                    }
                }
            }
        }
    }
    if !abbr.is_empty() {
        abbr.to_string()
    } else if !ct.is_empty() {
        ct.to_string()
    } else {
        "canonical padapāṭha".to_string()
    }
}

fn strict_pada_match_key(w: &str) -> String {
    let s = Regex::new(r"[\u{0951}\u{0952}\u{1cd0}-\u{1cff}\u{1ce1}\-ऽ।॥०-९0-9\s]")
        .unwrap()
        .replace_all(w, "")
        .replace('ळ', "ड")
        .replace('ऴ', "ढ")
        .replace('ँ', "ं")
        .replace("ध्द", "द्ध");
    let s = Regex::new(r"र्([क-ह])्\1")
        .unwrap()
        .replace_all(&s, "र्$1")
        .into_owned();
    s.replace("च्छ", "छ")
}

fn is_possible_dropped_final_anudatta(raw_tok: &str) -> bool {
    if raw_tok.contains('\u{0951}') || raw_tok.contains('\u{1ce1}') || !raw_tok.contains('\u{0952}') {
        return false;
    }
    let clean = raw_tok.replace(['ऽ', '-'], "");
    let scanned = fast_scan_deva_syllables(&clean);
    if scanned.len() < 2 {
        return false;
    }
    scanned[..scanned.len() - 1]
        .iter()
        .all(|(_, _, mks)| mks.contains('\u{0952}'))
        && !scanned.last().unwrap().2.contains('\u{0952}')
}

fn standalone_parigraha_map(bare: &str) -> Option<&'static str> {
    match bare {
        "वीति" => Some("वि"),
        "समिति" => Some("सम्"),
        "प्रेति" => Some("प्र"),
        "अन्विति" => Some("अनु॑"),
        "अधीति" => Some("अधि॑"),
        "अभीति" => Some("अ॒भि"),
        "प्रतीति" => Some("प्रति॑"),
        "अन्तरिति" => Some("अ॒न्तः"),
        "उपेति" => Some("उप॑"),
        "उदिति" => Some("उत्"),
        "परीति" => Some("परि॑"),
        "पुनरिति" => Some("पुनः॑"),
        "नीति" => Some("नि"),
        "अतीति" => Some("अति॑"),
        "अपीति" => Some("अपि॑"),
        "परेति" => Some("परा॑"),
        "स्विति" => Some("सु"),
        "अपेति" => Some("अप॑"),
        "निरिति" => Some("निः"),
        "अवेति" => Some("अव॑"),
        _ => None,
    }
}

fn expand_standalone_parigraha_units(body: &str) -> String {
    if !body.contains("ति") {
        return body.to_string();
    }
    let re = fancy_regex::Regex::new(r"(?:(?<=^)|(?<=[।॥\s]))([^\s।॥]+?ति[\u0951\u0952]*)(?=\s*[।॥])").unwrap();
    let re_strip = Regex::new(r"[\u{0951}\u{0952}\u{1cd0}-\u{1cff}\u{1ce1}]").unwrap();
    re.replace_all(body, |c: &fancy_regex::Captures| {
        let raw = &c[1];
        let bare = re_strip.replace_all(raw, "");
        if let Some(mapped) = standalone_parigraha_map(&bare) {
            if raw.contains('\u{0952}') && !raw.contains('\u{0951}') && raw.ends_with('\u{0952}') {
                format!("{}\u{0952}", Regex::new(r"[\u{0951}\u{0952}]").unwrap().replace_all(mapped, ""))
            } else {
                mapped.to_string()
            }
        } else {
            c[0].to_string()
        }
    })
    .into_owned()
}

struct CanonPpEntry {
    mks: Option<Vec<String>>,
    hyph: Option<String>,
    key: String,
    dropped_l: bool,
}

fn parse_canonical_padapatha_us(body: &str, canon_mula_bare: &str) -> Vec<CanonPpEntry> {
    let words = extract_padapatha_words(&expand_standalone_parigraha_units(body), true);
    let mula_key_pool = if canon_mula_bare.is_empty() {
        String::new()
    } else {
        strict_pada_match_key(canon_mula_bare)
    };
    let re_cons = Regex::new(r"[\u{0905}-\u{0939}]").unwrap();
    let re_strip = Regex::new(r"[\u{0951}\u{0952}\u{1cd0}-\u{1cff}\u{1ce1}।॥०-९0-9]").unwrap();
    let mut out = Vec::new();
    for w in words {
        if !re_cons.is_match(&w) {
            continue;
        }
        let dropped_l = is_possible_dropped_final_anudatta(&w);
        match classical_padapatha_to_us(&w) {
            None => {
                let mut key = strict_pada_match_key(&w);
                if key.contains('व') && !mula_key_pool.is_empty() {
                    let b_alt = key.replace('व', "ब");
                    if b_alt != key && mula_key_pool.contains(&b_alt) && !mula_key_pool.contains(&key) {
                        key = b_alt;
                    }
                }
                out.push(CanonPpEntry { mks: None, hyph: None, key, dropped_l });
            }
            Some((_, mks, mut hyph)) => {
                let base = hyph
                    .clone()
                    .unwrap_or_else(|| re_strip.replace_all(&w, "").replace('ऽ', "-"));
                let base = base.trim_matches('-');
                let mut key = strict_pada_match_key(base);
                if key.contains('व') && !mula_key_pool.is_empty() {
                    let b_alt = key.replace('व', "ब");
                    if b_alt != key && mula_key_pool.contains(&b_alt) && !mula_key_pool.contains(&key) {
                        key = b_alt;
                        hyph = hyph.map(|h| h.replace('व', "ब"));
                    }
                }
                out.push(CanonPpEntry {
                    mks: Some(mks),
                    hyph,
                    key,
                    dropped_l,
                });
            }
        }
    }
    out
}

fn word_sandhi_alts(y_bare_key: &str) -> HashSet<String> {
    let mut alts = HashSet::from([y_bare_key.to_string()]);
    if let Some(stem) = y_bare_key.strip_suffix('ः') {
        if !stem.is_empty() {
            alts.insert(format!("{stem}ो"));
            alts.insert(format!("{stem}स्"));
            alts.insert(format!("{stem}श्"));
            alts.insert(format!("{stem}ष्"));
            alts.insert(format!("{stem}र्"));
            alts.insert(stem.to_string());
        }
    } else if let Some(stem) = y_bare_key.strip_suffix("म्") {
        if !stem.is_empty() {
            alts.insert(format!("{stem}ं"));
            alts.insert(format!("{stem}न्"));
            alts.insert(format!("{stem}ञ्"));
            alts.insert(format!("{stem}ङ्"));
        }
    }
    alts
}

fn canon_mula_confirms_marks(canon_mula_us: &str, y_bare_key: &str, expected_mks: &[String]) -> bool {
    if canon_mula_us.is_empty() || y_bare_key.is_empty() {
        return false;
    }
    let alts = word_sandhi_alts(y_bare_key);
    for tok in Regex::new(r"[\s।॥,;]+").unwrap().split(canon_mula_us) {
        if tok.is_empty() {
            continue;
        }
        if alts.contains(&strict_pada_match_key(tok)) {
            let (_, mks) = syllables_with_marks(tok);
            if mks == expected_mks {
                return true;
            }
        }
    }
    false
}

fn canon_mula_contradicts_anudatta(canon_mula_us: &str, y_bare_key: &str) -> bool {
    if canon_mula_us.is_empty() || y_bare_key.is_empty() {
        return false;
    }
    let alts = word_sandhi_alts(y_bare_key);
    let mut saw_unacc = false;
    let mut saw_acc = false;
    for tok in Regex::new(r"[\s।॥,;]+").unwrap().split(canon_mula_us) {
        if tok.is_empty() {
            continue;
        }
        if alts.contains(&strict_pada_match_key(tok)) {
            let (_, mks) = syllables_with_marks(tok);
            if mks.iter().any(|m| !m.is_empty()) {
                saw_acc = true;
            } else {
                saw_unacc = true;
            }
        }
    }
    saw_acc && !saw_unacc
}

fn seq_lcs_opcodes(a: &[String], b: &[String]) -> Vec<(&'static str, usize, usize, usize, usize)> {
    let n = a.len();
    let m = b.len();
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut ops = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n || j < m {
        if i < n && j < m && a[i] == b[j] {
            let (i0, j0) = (i, j);
            while i < n && j < m && a[i] == b[j] {
                i += 1;
                j += 1;
            }
            ops.push(("equal", i0, i, j0, j));
        } else if i < n && (j == m || dp[i + 1][j] >= dp[i][j + 1]) {
            let i0 = i;
            let j0 = j;
            while i < n && (j == m || dp[i + 1][j] >= dp[i][j + 1]) && !(i < n && j < m && a[i] == b[j]) {
                i += 1;
            }
            ops.push(("delete", i0, i, j0, j));
        } else {
            let i0 = i;
            let j0 = j;
            while j < m && (i == n || dp[i][j + 1] > dp[i + 1][j]) && !(i < n && j < m && a[i] == b[j]) {
                j += 1;
            }
            ops.push(("insert", i0, i, j0, j));
        }
    }
    ops
}

fn seq_ratio(a: &[String], b: &[String]) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let total = a.len() + b.len();
    let matches: usize = seq_lcs_opcodes(a, b)
        .into_iter()
        .filter(|(t, ..)| *t == "equal")
        .map(|(_, i1, i2, ..)| i2 - i1)
        .sum();
    (2.0 * matches as f64) / (total as f64)
}

pub fn compact_variant_mechanical_padapatha(
    pp_title: &str,
    pp_body: &str,
    sibling_blocks: &[(String, String)],
    file_path: &str,
    host_shakha: &str,
    ref_by_corpus: Option<&HashMap<String, String>>,
    hugo_base_dir: &str,
    min_match_ratio: f64,
    min_copied_padas: usize,
    recompact: bool,
) -> (String, Option<String>) {
    let t = pp_title.trim();
    let Some(ym) = re_yant_pp_title().captures(t) else {
        return (pp_body.to_string(), None);
    };
    let qual = ym.get(1).map(|m| m.as_str().trim()).unwrap_or("");
    if qual.is_empty() {
        return (pp_body.to_string(), None);
    }
    let sh = qual.split(" - ").next().unwrap_or("").trim();
    if sh.is_empty() || matches!(sh, "माध्यन्दिन-ब्राह्मणम्" | "काण्व-ब्राह्मणम्") {
        return (pp_body.to_string(), None);
    }
    let existing_inh = get_inherited_padapatha_source(pp_body);
    if existing_inh.is_some() && !recompact {
        return (pp_body.to_string(), None);
    }

    let bullet_lines: Vec<String> = pp_body
        .lines()
        .map(str::trim)
        .filter(|ln| ln.starts_with("- "))
        .map(str::to_string)
        .collect();
    if bullet_lines.is_empty() {
        return (pp_body.to_string(), None);
    }
    let re_inh = Regex::new(r"^\(Non-differing pada-s from the almost identical ([^)]+)\)\s*$").unwrap();
    let has_non_bullet = pp_body.lines().map(str::trim).any(|ln| {
        !ln.is_empty()
            && !ln.starts_with("- ")
            && !(recompact && existing_inh.is_some() && re_inh.is_match(ln))
    });
    if has_non_bullet {
        return (pp_body.to_string(), None);
    }

    let parse_prefix = existing_inh
        .as_ref()
        .map(|s| format!("(Non-differing pada-s from the almost identical {s})\n"))
        .unwrap_or_default();
    let mut y_items = Vec::new();
    for ln in &bullet_lines {
        let its = parse_padapatha_items(&format!("{parse_prefix}{ln}"));
        if its.is_empty() {
            return (pp_body.to_string(), None);
        }
        y_items.push(its.into_iter().next().unwrap());
    }
    let y_keys: Vec<String> = y_items.iter().map(|it| strict_pada_match_key(&it.r#ref)).collect();

    let canon_pps: Vec<(String, String)> = sibling_blocks
        .iter()
        .filter(|(st, sb)| {
            let st_t = st.trim();
            re_canon_pp_title().is_match(st_t)
                && !st_t.contains("यान्त्रिकः")
                && !st_t.contains("एकाग्निकाण्ड")
                && !st_t.contains("आरण्यक")
                && (sb.contains('\u{0951}') || sb.contains('\u{0952}'))
        })
        .map(|(st, sb)| (st.trim().to_string(), sb.clone()))
        .collect();
    if canon_pps.is_empty() {
        return (pp_body.to_string(), None);
    }

    let mulas: Vec<(String, String)> = sibling_blocks
        .iter()
        .filter(|(st, _)| {
            let s = st.trim();
            s.starts_with("मूलम्") && !s.contains("विस्वर") && !s.contains("संयुक्तम्")
        })
        .map(|(st, sb)| (st.trim().to_string(), sb.clone()))
        .collect();
    let q_mulas: Vec<&str> = mulas
        .iter()
        .filter(|(mt, _)| mt.contains(sh))
        .map(|(_, mb)| mb.as_str())
        .collect();
    let mula_has_accents = q_mulas.first().is_some_and(|qm| {
        qm.contains('\u{0951}') || qm.contains('\u{0952}') || qm.contains('᳓') || qm.contains('᳙')
    });
    let q_mula_plain = q_mulas.first().map(|qm| strip_vedic_accents(qm)).unwrap_or_default();

    struct BestCand {
        ratio: f64,
        is_host: bool,
        ct: String,
        cb: String,
        entries: Vec<CanonPpEntry>,
        ops: Vec<(&'static str, usize, usize, usize, usize)>,
        c_mula_raw: String,
    }
    let mut best: Option<BestCand> = None;
    for (ct, cb) in canon_pps {
        let c_shs = canonical_padapatha_shakhas(&[(ct.clone(), cb.clone())], host_shakha);
        let c_mula_raw = mulas
            .iter()
            .find(|(mt, _)| {
                (mt == "मूलम्" && c_shs.contains(host_shakha))
                    || c_shs.iter().any(|cs| mt.contains(cs))
            })
            .map(|(_, mb)| mb.clone())
            .unwrap_or_default();
        let c_mula_bare = if c_mula_raw.is_empty() {
            String::new()
        } else {
            strip_vedic_accents(&c_mula_raw)
        };
        let entries = parse_canonical_padapatha_us(&cb, &c_mula_bare);
        if entries.is_empty() {
            continue;
        }
        let ck: Vec<String> = entries.iter().map(|e| e.key.clone()).collect();
        let ops = seq_lcs_opcodes(&ck, &y_keys);
        let ratio = seq_ratio(&ck, &y_keys);
        let is_host = ct == "पदपाठः" || ct == "पद-पाठः";
        let better = match &best {
            None => true,
            Some(prev) => (ratio > prev.ratio) || ((ratio - prev.ratio).abs() < 1e-12 && is_host && !prev.is_host),
        };
        if better {
            best = Some(BestCand { ratio, is_host, ct, cb, entries, ops, c_mula_raw });
        }
    }
    let Some(best) = best else {
        return (pp_body.to_string(), None);
    };
    if best.ratio < min_match_ratio {
        return (pp_body.to_string(), None);
    }
    let c_mula_us = if best.c_mula_raw.is_empty() {
        String::new()
    } else {
        sanscript::accent::to_us_accents(&best.c_mula_raw, &sanscript::accent::UsAccentParams::default())
    };
    let mut aligned_map: HashMap<usize, usize> = HashMap::new();
    for (tag, i1, i2, j1, j2) in &best.ops {
        if *tag == "equal" {
            for (ci, yi) in (*i1..*i2).zip(*j1..*j2) {
                aligned_map.insert(yi, ci);
            }
        }
    }

    let mut out_lines = Vec::new();
    let mut copied_count = 0usize;
    let q_mula_key = strict_pada_match_key(&q_mula_plain);
    for (yi, (raw_ln, it)) in bullet_lines.iter().zip(y_items.iter()).enumerate() {
        if it.vyat || raw_ln.contains('→') || raw_ln.contains("+++") {
            out_lines.push(raw_ln.clone());
            continue;
        }
        let Some(&ci) = aligned_map.get(&yi) else {
            out_lines.push(raw_ln.clone());
            continue;
        };
        let cent = &best.entries[ci];
        let (_, y_mks) = syllables_with_marks(&it.r#ref);
        let y_key = &y_keys[yi];
        let mut chosen_mks: Option<Vec<String>> = None;
        if let Some(c_mks) = &cent.mks {
            if c_mks.len() == y_mks.len() {
                if &y_mks == c_mks {
                    chosen_mks = Some(c_mks.clone());
                } else if cent.dropped_l && y_mks.iter().all(|m| m.is_empty()) {
                    let has_valid_anud = VALID_ANUDATTA_RULE_TAGS.iter().any(|tag| it.prov.contains(tag));
                    if has_valid_anud || canon_mula_confirms_marks(&c_mula_us, y_key, &y_mks) {
                        chosen_mks = Some(y_mks.clone());
                    }
                } else if !mula_has_accents {
                    if c_mks.iter().all(|m| m.is_empty()) && y_mks.iter().any(|m| !m.is_empty()) {
                        let pref: String = y_key.chars().take(4).collect();
                        let at_var_start = yi == 0
                            || (!q_mula_plain.is_empty()
                                && !pref.is_empty()
                                && Regex::new(&format!(r"(?:^|[।॥\n]\s*){}", regex::escape(&pref)))
                                    .unwrap()
                                    .is_match(&q_mula_key)
                                && !aligned_map.contains_key(&yi.saturating_sub(1)));
                        if !at_var_start && !canon_mula_contradicts_anudatta(&c_mula_us, y_key) {
                            chosen_mks = Some(c_mks.clone());
                        }
                    } else if y_mks.iter().all(|m| m.is_empty())
                        && c_mks.iter().filter(|m| !m.is_empty()).count() == 1
                        && !VALID_ANUDATTA_RULE_TAGS.iter().any(|tag| it.prov.contains(tag))
                        && (c_mula_us.is_empty() || canon_mula_confirms_marks(&c_mula_us, y_key, c_mks))
                    {
                        chosen_mks = Some(c_mks.clone());
                    }
                }
            }
        } else if canon_mula_confirms_marks(&c_mula_us, y_key, &y_mks) {
            chosen_mks = Some(y_mks.clone());
        }

        let Some(chosen) = chosen_mks else {
            out_lines.push(raw_ln.clone());
            continue;
        };
        let mut y_base = strip_vedic_accents(&it.r#ref);
        if let Some(c_hyph) = &cent.hyph {
            if c_hyph.contains('-')
                && !y_base.contains('-')
                && strict_pada_match_key(c_hyph) == strict_pada_match_key(&y_base)
                && c_hyph.replace('-', "") == y_base
            {
                y_base = c_hyph.clone();
            }
        }
        match apply_marks_to_token(&y_base, &chosen) {
            Ok(copied_tok) => {
                out_lines.push(format!("- {copied_tok}"));
                copied_count += 1;
            }
            Err(_) => out_lines.push(raw_ln.clone()),
        }
    }

    if copied_count < min_copied_padas || (copied_count as f64 / bullet_lines.len() as f64) < min_match_ratio {
        return (pp_body.to_string(), None);
    }

    let ref_label = infer_canonical_mantra_ref(
        file_path,
        &best.ct,
        host_shakha,
        &best.cb,
        ref_by_corpus,
        hugo_base_dir,
    );
    let new_body = format!(
        "(Non-differing pada-s from the almost identical {ref_label})\n\n{}",
        out_lines.join("\n")
    );
    (new_body, Some(ref_label))
}

fn disambiguate_incoming_entry(
    ttl: &str,
    body: &str,
    src_spec: &VedaCorpusSpec,
    target_spec: &VedaCorpusSpec,
    existing_by_title: &HashMap<String, Vec<String>>,
    is_exact_reading: bool,
) -> Option<(String, String)> {
    let t = ttl.trim();
    let b = body.trim().to_string();
    if b.is_empty() || matches!(t, "मूलम् (संयुक्तम्)" | "परिचयः") || t.starts_with("विस्तारः") {
        return None;
    }
    if t == "मूलम्" {
        let cand_norm = normalize_phonetic(&b, true, true);
        if existing_by_title.iter().any(|(k, vals)| {
            k.starts_with("मूलम्") && vals.iter().any(|v| normalize_phonetic(v, true, true) == cand_norm)
        }) {
            return None;
        }
        let cand_bare = normalize_phonetic(&b, false, true);
        if is_exact_reading
            && existing_by_title.iter().any(|(k, vals)| {
                k.starts_with("मूलम्") && vals.iter().any(|v| normalize_phonetic(v, false, true) == cand_bare)
            })
        {
            return None;
        }
        return Some((format!("मूलम् - {}", src_spec.shakha_label), b));
    }
    if t.starts_with("मूलम् - ") || t.starts_with("मूलम् (") {
        let out_t = if let Some(cap) = Regex::new(r"^मूलम्\s*\(([A-Za-z0-9_-]+)\)$").unwrap().captures(t) {
            if src_spec.name != target_spec.name {
                if is_exact_reading
                    && src_spec.name == "AV-P"
                    && existing_by_title.keys().any(|k| k.starts_with("मूलम्"))
                {
                    return None;
                }
                format!("मूलम् - {} ({})", src_spec.shakha_label, &cap[1])
            } else {
                t.to_string()
            }
        } else if t == "मूलम् - विस्वरम्"
            && matches!(src_spec.name.as_str(), "SB-M" | "SB-K")
            && !target_spec.name.starts_with("SB-")
        {
            format!("मूलम् - विस्वरम् ({})", src_spec.shakha_label)
        } else {
            t.to_string()
        };
        let cand_norm = normalize_phonetic(&b, true, true);
        if existing_by_title
            .get(&out_t)
            .is_some_and(|vals| vals.iter().any(|v| normalize_phonetic(v, true, true) == cand_norm))
        {
            return None;
        }
        return Some((out_t, b));
    }
    if t == "पदपाठः" || t == "पद-पाठः" {
        return Some((src_spec.pada_label.clone(), b));
    }
    if t.starts_with("पद-पाठः (यान्त्रिकः") {
        if src_spec.name == target_spec.name {
            if existing_by_title.keys().any(|k| k.starts_with("पद-पाठः (यान्त्रिकः")) {
                return None;
            }
            return Some((t.to_string(), b));
        }
        let qual_sh = re_yant_pp_title()
            .captures(t)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().split(" - ").next().unwrap_or("").trim().to_string())
            .unwrap_or_default();
        if !qual_sh.is_empty() && !qual_sh.contains("व्यत्यस्त") && qual_sh != src_spec.shakha_label {
            if qual_sh == target_spec.shakha_label {
                return None;
            }
            return Some((t.to_string(), b));
        }
        if is_exact_reading
            && !t.contains("व्यत्यस्त")
            && !matches!(src_spec.name.as_str(), "SB-M" | "SB-K")
            && existing_by_title
                .keys()
                .any(|k| k.starts_with("पदपाठः") || k.starts_with("पद-पाठः"))
        {
            return None;
        }
        if t.contains(&src_spec.shakha_label) {
            return Some((t.to_string(), b));
        }
        if matches!(src_spec.name.as_str(), "SB-M" | "SB-K") && src_spec.pada_label.starts_with("पद-पाठः (यान्त्रिकः") {
            return Some((qualify_pada_label(&src_spec.pada_label, t), b));
        }
        return Some((
            qualify_pada_label(&format!("पद-पाठः (यान्त्रिकः - {})", src_spec.shakha_label), t),
            b,
        ));
    }
    if t.starts_with("पदपाठः - ") || t.starts_with("पद-पाठः - ") {
        return Some((t.to_string(), b));
    }
    if t == "स्वर-व्युत्पत्तिः" {
        if is_exact_reading && existing_by_title.keys().any(|k| k.starts_with("स्वर-व्युत्पत्तिः")) {
            return None;
        }
        if existing_by_title.contains_key("स्वर-व्युत्पत्तिः") {
            return Some((format!("स्वर-व्युत्पत्तिः - {}", src_spec.shakha_label), b));
        }
        return Some((t.to_string(), b));
    }
    if t.starts_with("स्वर-व्युत्पत्तिः - ") {
        return Some((t.to_string(), b));
    }
    if matches!(t, "सायणः" | "सायण-टीका" | "सायणटीका") {
        if matches!(src_spec.name.as_str(), "SB-M" | "SB-K") {
            if target_spec.name == src_spec.name {
                if existing_by_title
                    .get("सायणः")
                    .is_some_and(|vals| vals.iter().any(|ex| similar_text(&b, ex, 0.88)))
                {
                    return None;
                }
                return Some(("सायणः".to_string(), b));
            }
            return Some((src_spec.sayana_variant_label.clone(), b));
        }
        if src_spec.name == "VS-K" {
            return Some((src_spec.sayana_variant_label.clone(), b));
        }
        if let Some(vals) = existing_by_title.get("सायण-टीका") {
            if vals.iter().any(|ex| similar_text(&b, ex, 0.88)) {
                return None;
            }
            return Some((src_spec.sayana_variant_label.clone(), b));
        }
        let lbl = if matches!(target_spec.name.as_str(), "VS-M" | "TS" | "TB" | "TK" | "MS" | "KS" | "EK" | "TA") {
            src_spec.sayana_variant_label.clone()
        } else {
            "सायण-टीका".to_string()
        };
        return Some((lbl, b));
    }
    if t == "भट्टभास्कर-टीका" {
        if let Some(vals) = existing_by_title.get("भट्टभास्कर-टीका") {
            if vals.iter().any(|ex| similar_text(&b, ex, 0.85)) {
                return None;
            }
            let lbl = if src_spec.bb_variant_label.is_empty() {
                format!("भट्टभास्कर-टीका ({})", src_spec.shakha_label)
            } else {
                src_spec.bb_variant_label.clone()
            };
            return Some((lbl, b));
        }
        return Some((t.to_string(), b));
    }
    if t == "अधिमन्त्रम् (VC)" {
        if let Some(vals) = existing_by_title.get("अधिमन्त्रम् (VC)") {
            if vals.iter().any(|ex| similar_text(&b, ex, 0.85)) {
                return None;
            }
            return Some((format!("अधिमन्त्रम् (VC - {})", src_spec.shakha_label), b));
        }
        return Some((t.to_string(), b));
    }
    if t == "Griffith" {
        if let Some(vals) = existing_by_title.get("Griffith") {
            if vals.iter().any(|ex| similar_text(&b, ex, 0.80)) {
                return None;
            }
            return Some((format!("Griffith ({})", src_spec.shakha_label), b));
        }
        return Some((t.to_string(), b));
    }
    if t == "Keith" {
        if let Some(vals) = existing_by_title.get("Keith") {
            if vals.iter().any(|ex| similar_text(&b, ex, 0.80)) {
                return None;
            }
            let lbl = if src_spec.keith_variant_label.is_empty() {
                format!("Keith ({})", src_spec.shakha_label)
            } else {
                src_spec.keith_variant_label.clone()
            };
            return Some((lbl, b));
        }
        return Some((t.to_string(), b));
    }
    if t == "Gemini 3.8 Flash" {
        if let Some(vals) = existing_by_title.get("Gemini 3.8 Flash") {
            if vals.iter().any(|ex| similar_text(&b, ex, 0.80)) {
                return None;
            }
            return Some((format!("Gemini 3.8 Flash ({})", src_spec.shakha_label), b));
        }
        return Some((t.to_string(), b));
    }
    if t.starts_with("दयानन्द-सरस्वती") {
        if let Some(vals) = existing_by_title.get(t) {
            if vals.iter().any(|ex| similar_text(&b, ex, 0.82)) {
                return None;
            }
            let qual = if src_spec.dayananda_qual.is_empty() {
                &src_spec.shakha_label
            } else {
                &src_spec.dayananda_qual
            };
            if let Some((head, rest)) = t.split_once(" - ") {
                let new_t = if let Some(stripped) = head.strip_suffix(')') {
                    format!("{stripped}, {qual}) - {rest}")
                } else {
                    format!("{head} ({qual}) - {rest}")
                };
                return Some((new_t, b));
            }
            return Some((format!("{t} ({qual})"), b));
        }
        return Some((t.to_string(), b));
    }
    Some((t.to_string(), b))
}

pub fn merge_tika_additions(
    target_sarva_text: &str,
    target_spec: &VedaCorpusSpec,
    additions: &[(&VedaCorpusSpec, bool, &[(String, String)], &str)],
    hugo_base_dir: &str,
    target_path: &str,
) -> String {
    let (fm, body) = split_frontmatter_verbatim(target_sarva_text);
    let has_variant = additions.iter().any(|(_, is_ex, _, _)| !*is_ex);
    let base_blocks: Vec<(bool, String, String)> = split_top_level_chunks(&body)
        .into_iter()
        .map(|(is_det, ttl, inner)| {
            if is_det {
                let nt = if has_variant && ttl == "मूलम्" {
                    format!("मूलम् - {}", target_spec.shakha_label)
                } else {
                    ttl
                };
                (true, nt, inner)
            } else {
                (false, String::new(), inner.trim().to_string())
            }
        })
        .collect();

    let mut existing_by_title: HashMap<String, Vec<String>> = HashMap::new();
    for (is_det, ttl, inner) in &base_blocks {
        if *is_det {
            existing_by_title.entry(ttl.clone()).or_default().push(inner.clone());
        }
    }

    let mut new_by_title: IndexMap<String, Vec<String>> = IndexMap::new();
    let mut ref_by_corpus: HashMap<String, String> = HashMap::new();
    for (src_spec, _, _, src_fp) in additions {
        if shakha_to_corpus_abbr(&src_spec.shakha_label).is_some() && !src_fp.is_empty() {
            if let Some(inferred_ref) = extract_canon_ref_from_path(src_fp, &src_spec.shakha_label) {
                ref_by_corpus
                    .entry(src_spec.name.clone())
                    .or_insert(inferred_ref);
            }
        }
    }

    for (src_spec, is_ex, items, src_fp) in additions {
        let mut ordered: Vec<&(String, String)> = items.iter().collect();
        ordered.sort_by_key(|kv| if kv.0.trim().starts_with("पद-पाठः (यान्त्रिकः") { 1 } else { 0 });
        for (ttl, raw_b) in ordered {
            let inlined = inline_nested_tika_includes(raw_b, src_fp, hugo_base_dir);
            let Some((dst_ttl, mut clean_b)) = disambiguate_incoming_entry(
                ttl,
                &inlined,
                src_spec,
                target_spec,
                &existing_by_title,
                *is_ex,
            ) else {
                continue;
            };
            if dst_ttl.starts_with("पद-पाठः (यान्त्रिकः") && !matches!(src_spec.name.as_str(), "SB-M" | "SB-K") {
                let sh_in = re_yant_pp_title()
                    .captures(&dst_ttl)
                    .and_then(|c| c.get(1))
                    .map(|m| m.as_str().split(" - ").next().unwrap_or("").trim().to_string())
                    .unwrap_or_default();
                if !sh_in.is_empty()
                    && !sh_in.contains("व्यत्यस्त")
                    && existing_by_title.keys().any(|k| {
                        k.starts_with("पद-पाठः (यान्त्रिकः")
                            && re_yant_pp_title()
                                .captures(k)
                                .and_then(|c| c.get(1))
                                .is_some_and(|m| m.as_str().split(" - ").next().unwrap_or("").trim() == sh_in)
                    })
                {
                    continue;
                }
                let sibling_blocks: Vec<(String, String)> = existing_by_title
                    .iter()
                    .flat_map(|(k, vals)| vals.iter().map(move |v| (k.clone(), v.clone())))
                    .collect();
                if is_redundant_mechanical_padapatha(&dst_ttl, &clean_b, &sibling_blocks, &target_spec.shakha_label).is_some() {
                    continue;
                }
                let (compacted_b, _) = compact_variant_mechanical_padapatha(
                    &dst_ttl,
                    &clean_b,
                    &sibling_blocks,
                    target_path,
                    &target_spec.shakha_label,
                    Some(&ref_by_corpus),
                    hugo_base_dir,
                    0.50,
                    2,
                    true,
                );
                clean_b = compacted_b;
            }
            let is_pada = dst_ttl.starts_with("पदपाठः") || dst_ttl.starts_with("पद-पाठः");
            let is_mula = dst_ttl.starts_with("मूलम्");
            if let Some(ex_vals) = existing_by_title.get(&dst_ttl) {
                if is_pada || (!is_mula && ex_vals.iter().any(|ex| similar_text(&clean_b, ex, 0.92))) {
                    continue;
                }
            }
            existing_by_title.entry(dst_ttl.clone()).or_default().push(clean_b.clone());
            new_by_title.entry(dst_ttl).or_default().push(clean_b);
        }
    }

    if new_by_title.is_empty() {
        let rendered_base: Vec<String> = base_blocks
            .into_iter()
            .map(|(d, ttl, inner)| if d { format_details_block(&ttl, &inner, false) } else { inner })
            .collect();
        let body_s = rendered_base.join("\n\n").trim().to_string();
        return if fm.is_empty() {
            format!("{body_s}\n")
        } else {
            format!("{}\n\n{body_s}\n", fm.trim_end())
        };
    }

    let mut rendered: Vec<(String, String)> = Vec::new();
    let mut inserted_keys: HashSet<String> = HashSet::new();
    for (d, ttl, inner) in base_blocks {
        if !d {
            rendered.push(("__inc__".to_string(), inner));
            continue;
        }
        if let Some(adds) = new_by_title.get(&ttl) {
            let mut bodies = vec![inner];
            bodies.extend(adds.iter().cloned());
            let merged = merge_author_bodies(&bodies, false, ttl.starts_with("मूलम्"));
            rendered.push((ttl.clone(), format_details_block(&ttl, &merged, false)));
            inserted_keys.insert(ttl);
        } else {
            rendered.push((ttl.clone(), format_details_block(&ttl, &inner, false)));
        }
    }

    let mut mula_new = Vec::new();
    let mut pada_new = Vec::new();
    let mut trans_new = Vec::new();
    let mut comm_new = Vec::new();
    for (t, vals) in &new_by_title {
        if inserted_keys.contains(t) {
            continue;
        }
        let is_mula = t.starts_with("मूलम्");
        let is_pada = t.starts_with("पदपाठः") || t.starts_with("पद-पाठः");
        let body_s = merge_author_bodies(vals, false, is_mula);
        let entry = (t.clone(), format_details_block(t, &body_s, false));
        if is_mula {
            mula_new.push(entry);
        } else if is_pada {
            pada_new.push(entry);
        } else if is_translation_summary(t) {
            trans_new.push(entry);
        } else {
            comm_new.push(entry);
        }
    }

    fn insert_after(mut seq: Vec<(String, String)>, add: Vec<(String, String)>, pred: impl Fn(&str) -> bool) -> Vec<(String, String)> {
        if add.is_empty() {
            return seq;
        }
        let pos = seq.iter().rposition(|(t, _)| pred(t)).map(|i| i + 1);
        match pos {
            Some(p) => {
                let tail = seq.split_off(p);
                seq.extend(add);
                seq.extend(tail);
                seq
            }
            None => {
                seq.extend(add);
                seq
            }
        }
    }

    fn insert_before(mut seq: Vec<(String, String)>, add: Vec<(String, String)>, pred: impl Fn(&str) -> bool) -> Vec<(String, String)> {
        if add.is_empty() {
            return seq;
        }
        let pos = seq.iter().position(|(t, _)| pred(t));
        match pos {
            Some(p) => {
                let tail = seq.split_off(p);
                seq.extend(add);
                seq.extend(tail);
                seq
            }
            None => {
                let mut out = add;
                out.extend(seq);
                out
            }
        }
    }

    if !trans_new.is_empty() {
        if rendered.iter().any(|(t, _)| is_translation_summary(t)) {
            rendered = insert_after(rendered, trans_new, is_translation_summary);
        } else {
            rendered = insert_before(rendered, trans_new, |t| {
                t.starts_with("मूलम्") || t.starts_with("पदपाठः") || t.starts_with("पद-पाठः")
            });
        }
    }
    rendered = insert_after(rendered, mula_new, |t| t.starts_with("मूलम्"));
    rendered = insert_after(rendered, pada_new, |t| {
        t.starts_with("पदपाठः") || t.starts_with("पद-पाठः") || t.starts_with("मूलम्")
    });
    rendered = insert_after(rendered, comm_new, |t| {
        [
            "उवट", "महीधर", "सायण", "हरिस्वामी", "शङ्कर", "श्रीमद्वासुदेव", "श्रीनारायण",
            "मानसतरङ्गिणी", "भट्टभास्कर", "आनन्दबोध", "अनन्ताचार्य", "Schroeder",
            "हरदत्त", "त्रिभुवन", "रङ्ग", "विश्वास-टिप्पनी",
        ]
        .iter()
        .any(|k| t.contains(k))
    });

    let new_body = rendered
        .into_iter()
        .map(|(_, blk)| blk)
        .collect::<Vec<_>>()
        .join("\n\n")
        .trim()
        .to_string();
    if fm.is_empty() {
        format!("{new_body}\n")
    } else {
        format!("{}\n\n{new_body}\n", fm.trim_end())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prunes_redundant_mechanical_padapatha_but_preserves_arrows_and_sb() {
        let md = "+++\ntitle=\"01\"\n+++\n\n<details><summary>सर्वाष् टीकाः</summary>\n\n\
                  <details><summary>मूलम् - शौनकम्</summary>\n\nअग्निमीळे पुरोहितम्\n</details>\n\n\
                  <details><summary>पदपाठः - शौनकः</summary>\n\nअग्निम् । ईळे । पुरोहितम् ।\n</details>\n\n\
                  <details><summary>पद-पाठः (यान्त्रिकः - शौनकम्)</summary>\n\n- अग्निम्\n- ईळे\n- पुरोहितम्\n</details>\n\n\
                  <details><summary>पद-पाठः (यान्त्रिकः - तैत्तिरीयम् - 1/3 व्यत्यस्त-स्वराः)</summary>\n\n- अग्निः → अग्निम्\n</details>\n\n\
                  <details><summary>पद-पाठः (यान्त्रिकः - माध्यन्दिन-ब्राह्मणम्)</summary>\n\n- अग्निम्\n</details>\n</details>\n";
        let (out, removed) = prune_redundant_mechanical_padapathas(md, "शौनकम्", true);
        assert_eq!(removed.len(), 1);
        assert_eq!(removed[0].0, "पद-पाठः (यान्त्रिकः - शौनकम्)");
        assert!(!out.contains("पद-पाठः (यान्त्रिकः - शौनकम्)"));
        assert!(out.contains("व्यत्यस्त-स्वराः"));
        assert!(out.contains("माध्यन्दिन-ब्राह्मणम्"));
    }
}

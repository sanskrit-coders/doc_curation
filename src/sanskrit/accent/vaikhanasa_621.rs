//! Targeted repair of Vaikhānasa Mantra-saṁhitā `बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२`
//! catch-all fallback bullets (both destructive `६.१.१५८` multi-accent strips on fused multi-word
//! sandhi chunks and bogus simplex/compound labels).

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::OnceLock;

use regex::Regex;
use walkdir::WalkDir;

use super::reconciler::{
    reconcile_markdown_blocks, syllables_with_marks, US_SVARITA, US_UDATTA,
};

fn strip_us_marks(s: &str) -> String {
    sanscript::accent::strip_accents(s)
}
use super::shatapatha_solver::lexicon::{AccentSourceMap, UnifiedVedicLexicon};
use super::shatapatha_solver::splitter::split_chunk_to_padas_dp;
use super::shatapatha_solver::{deva_to_slp, fast_apply_us_marks};

const CATCHALL_RULE: &str = "बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२";
const MULTI_ACC_RULE: &str = "अनेकोदात्त-दोषः पा॰ ६.१.१५८";

fn re_pp_block() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?s)(<details[^>]*><summary>)(पद-पाठः \(यान्त्रिकः[^<]*)(</summary>)(.*?)(</details>)")
            .unwrap()
    })
}

fn re_bullet() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(\s*-\s+)([^(\n]+?)\s*\(([^)\n]+)\)(\s*)$").unwrap())
}

fn re_np_tag() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(\d+)/(\d+)\s+व्यत्यस्त-स्वराः").unwrap())
}

fn re_vp_hdr() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(<details open><summary>विश्वास-प्रस्तुतिः[^<]*?)\((\d+/\d+) व्यत्यस्त-स्वराः\)(</summary>)")
            .unwrap()
    })
}

fn canonical_corpora_order() -> &'static [&'static str] {
    &["TS", "RV", "TB", "TK", "AV", "SB-M", "SB-K", "VS-M", "VS-K", "KS", "MS"]
}

fn pick_best_attested(acc_map: &AccentSourceMap) -> Option<(Vec<String>, String)> {
    let mut best_marks: Option<Vec<String>> = None;
    let mut best_score: i64 = 0;
    let mut best_prov = String::new();
    for (mks, srcs) in acc_map {
        let mut total: i64 = 0;
        let mut tags: Vec<String> = Vec::new();
        for &cp in canonical_corpora_order() {
            if let Some(&c) = srcs.get(cp) {
                if c > 0 {
                    total += c;
                    tags.push(format!("*{cp}*-{c}"));
                }
            }
        }
        if total > best_score {
            best_score = total;
            best_marks = Some(mks.clone());
            best_prov = tags.join(", ");
        }
    }
    best_marks.map(|m| (m, best_prov))
}

fn known_subpop_b_override(bare: &str) -> Option<(&'static str, &'static str)> {
    Some(match bare {
        "विश्वभूः" => ("विश्व-भूः᳓", "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "परिमृज्" => ("परि-मृ᳓ज्", "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "सर्वदेवेभ्यः" => ("सर्व-देवे᳓भ्यः", "समासस्य पा॰ ६.१.२२३"),
        "निराकरणाय" => ("निः-आ-क᳓रणाय", "ल्युट् लिति पा॰ ६.१.१९३, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "सन्धारणाय" => ("सम्-धा᳓रणाय", "ल्युट् लिति पा॰ ६.१.१९३, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "प्रवरणाय" => ("प्र-व᳓रणाय", "ल्युट् लिति पा॰ ६.१.१९३, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "आहिंसीः" => ("अहिंसीः", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८"),
        "स्नापया" => ("स्नापय", "तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८"),
        "शत्रुघ्नः" => ("शत्रु-घ्नः᳓", "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "सुशुद्धा" => ("सु-शुद्धा᳓", "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "संशीतः" => ("स᳓म्-शीतः", "गतिरनन्तरः पा॰ ६.२.४९"),
        "धर्मराजम्" => ("धर्म-राज᳓म्", "समासस्य पा॰ ६.१.२२३"),
        "सुखावहम्" => ("सुख-आवह᳓म्", "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "विद्येश्वराय" => ("विद्या-ईश्वरा᳓य", "षष्ठीतत्पुरुषः समासस्य पा॰ ६.१.२२३"),
        "विद्येश्वरा" => ("विद्या-ईश्वराः᳓", "षष्ठीतत्पुरुषः समासस्य पा॰ ६.१.२२३"),
        "सिद्धिराजा" => ("सिद्धि-राजा᳓", "समासस्य पा॰ ६.१.२२३"),
        "विनाशिभ्यः" => ("वि-नाशि᳓भ्यः", "णिनिः पा॰ ३.२.७८, गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "ब्रह्मदा" => ("ब्रह्म-दाः᳓", "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "सिसृक्षुः" => ("सिसृक्षुः᳓", "उः प्रत्ययस्वरः पा॰ ३.१.३"),
        "महात्मा" => ("महा᳓-आत्मा", "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१"),
        "निरीश्वरम्" => ("निः-ईश्वर᳓म्", "समासस्य पा॰ ६.१.२२३"),
        "उद्भवम्" => ("उद्-भव᳓म्", "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "सहाया" => ("सहा᳓या", "*TS*, *RV*, *TB*, *SB-M*, *VS-M*, *MS*"),
        "परिवथ्सरो" => ("परि-वत्सरः᳓", "*TS*-23, *TB*-15, *SB-M*-30, समासस्य पा॰ ६.१.२२३"),
        "प्रदायै" => ("प्र-दा᳓यै", "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "कामप्रदायै" => ("काम-प्र-दा᳓यै", "गतिकारकोपपदात् कृत् पा॰ ६.२.१३९"),
        "साधिन्यै" => ("साधि᳓न्यै", "णिनिः पा॰ ३.२.७८, प्रत्ययस्वरः पा॰ ३.१.३"),
        "परमे᳙श्व᳙रीम्" | "परमेश्वरीम्" => ("परम-ईश्वरी᳓म्", "समासस्य पा॰ ६.१.२२३"),
        "निमग्नः" => ("नि᳓-मग्नः", "गतिरनन्तरः पा॰ ६.२.४९"),
        "सुचिरम्" => ("सु-चिर᳓म्", "समासस्य पा॰ ६.१.२२३"),
        "सर्वान्तरात्मा" => ("सर्व-अन्तर्-आत्मा᳓", "समासस्य पा॰ ६.१.२२३"),
        _ => return None,
    })
}

fn is_valid_short_word(w: &str) -> bool {
    matches!(
        w,
        "सः" | "सा" | "तत्" | "तम्" | "ताम्" | "ते" | "ताः" | "यः" | "या" | "यत्" | "ये"
            | "च" | "वा" | "वै" | "हि" | "उ" | "ह" | "नु" | "तु" | "न" | "मा" | "मे"
            | "नः" | "वः" | "आ" | "वि" | "नि" | "प्र" | "परा" | "अप" | "उप" | "अव" | "अनु"
            | "अभि" | "अधि" | "अति" | "अपि" | "परि" | "प्रति" | "उत्" | "सम्" | "निः"
            | "इव" | "एव" | "इति" | "अथ" | "त्वम्" | "अहम्" | "इदम्" | "अयम्" | "इयम्"
    )
}

fn format_split_word(w: &str, lex: &mut UnifiedVedicLexicon, pref: &str) -> Option<String> {
    let bare = strip_us_marks(w).replace('-', "");
    if bare.is_empty() {
        return None;
    }
    let acc_map = lex.lookup_form(&bare);
    let disp_base = lex.get_canonical_hyphenation(&bare).unwrap_or_else(|| w.to_string());
    if let Some((mks, prov)) = pick_best_attested(&acc_map) {
        let rendered = apply_marks_hyphenated(&disp_base, &mks);
        let p_note = if prov.is_empty() { "प्रातिपदिकस्वरः पा॰ ३.१.४".to_string() } else { prov };
        return Some(format!("{pref}{rendered} ({p_note})\n"));
    }
    let slp = deva_to_slp(&bare);
    if lex.word_score_slp(&slp) > 0 || is_valid_short_word(&bare) {
        let m = lex.analyze_morph(&bare);
        if m.is_tinanta && !m.is_subanta {
            return Some(format!("{pref}{bare} (तिङन्तम् अनुदात्तम्, पा॰ ८.१.२८)\n"));
        }
        return Some(format!("{pref}{disp_base} (सन्दिग्ध-विच्छेदः / अस्वरित-मूलम्)\n"));
    }
    None
}

fn apply_marks_hyphenated(hyph: &str, mks: &[String]) -> String {
    if !hyph.contains('-') {
        return fast_apply_us_marks(hyph, mks);
    }
    let mut out_parts = Vec::new();
    let mut cursor = 0usize;
    for part in hyph.split('-') {
        let n = syllables_with_marks(part).0.len();
        let end = (cursor + n).min(mks.len());
        let sub = if cursor < end { &mks[cursor..end] } else { &[] };
        out_parts.push(fast_apply_us_marks(part, sub));
        cursor += n;
    }
    out_parts.join("-")
}

fn try_split_fused_chunk(bare_old: &str, lex: &mut UnifiedVedicLexicon, pref: &str) -> Option<Vec<String>> {
    // Normalize Vaikhānasa sandhi spelling थ्स -> त्स and optionally drop stray leading visarga-sandhi स्
    let norm0 = bare_old.replace("थ्स", "त्स").replace("ग्ं", "म्").replace("ँ", "म्");
    let mut candidates = vec![norm0.clone()];
    if let Some(rest) = norm0.strip_prefix("स्") {
        if rest.starts_with(|c: char| matches!(c, 'त' | 'प' | 'क' | 'च' | 'ट' | 'थ' | 'स')) {
            candidates.push(rest.to_string());
        }
    }
    for cand in candidates {
        let padas = split_chunk_to_padas_dp(&cand, lex, "", false, false);
        if padas.len() < 2 {
            continue;
        }
        // Require every split pada to be genuinely attested/recognized (no 1-char junk)
        let mut built = Vec::with_capacity(padas.len());
        let mut all_ok = true;
        for pw in &padas {
            let pb = strip_us_marks(pw).replace('-', "");
            if pb.chars().count() < 2 && !is_valid_short_word(&pb) {
                all_ok = false;
                break;
            }
            if let Some(b_ln) = format_split_word(pw, lex, pref) {
                built.push(b_ln);
            } else {
                all_ok = false;
                break;
            }
        }
        if all_ok && built.len() >= 2 {
            return Some(built);
        }
    }
    None
}

#[derive(Debug, Default)]
pub struct Vaikh621Stats {
    pub files_scanned: usize,
    pub files_changed: usize,
    pub split_fused: usize,
    pub attested_fixed: usize,
    pub override_fixed: usize,
    pub reverted_mula: usize,
    pub cleaned_non_arrow: usize,
}

pub fn repair_vaikhanasa_621_markdown(
    markdown_text: &str,
    lex: &mut UnifiedVedicLexicon,
) -> (String, Vaikh621Stats) {
    let mut st = Vaikh621Stats::default();
    if !markdown_text.contains(CATCHALL_RULE) {
        return (markdown_text.to_string(), st);
    }
    let cmap = md_curation::charmap::CharMap::new(markdown_text);
    let spans: Vec<(usize, usize)> =
        md_curation::content_processor::details::common::get_js_include_spans(markdown_text)
            .into_iter()
            .map(|(a, b)| (cmap.byte_index(a), cmap.byte_index(b)))
            .collect();
    let mut out = String::with_capacity(markdown_text.len());
    let mut last = 0usize;
    let mut any_change = false;
    let mut header_updates: Vec<(usize, String, String)> = Vec::new();

    for m in re_pp_block().captures_iter(markdown_text) {
        let full = m.get(0).unwrap();
        if spans.iter().any(|&(a, b)| a <= full.start() && full.start() < b) {
            continue;
        }
        let body = m.get(4).unwrap().as_str();
        if !body.contains(CATCHALL_RULE) {
            continue;
        }
        let hdr_open = m.get(1).unwrap().as_str();
        let hdr_title = m.get(2).unwrap().as_str();
        let hdr_close = m.get(3).unwrap().as_str();
        let blk_close = m.get(5).unwrap().as_str();

        let mut new_lines: Vec<String> = Vec::new();
        let mut blk_changed = false;

        for raw_ln in body.split_inclusive('\n') {
            let ln_no_nl = raw_ln.trim_end_matches('\n');
            let Some(bm) = re_bullet().captures(ln_no_nl) else {
                new_lines.push(raw_ln.to_string());
                continue;
            };
            let pref = bm.get(1).unwrap().as_str();
            let head = bm.get(2).unwrap().as_str().trim();
            let prov = bm.get(3).unwrap().as_str().trim();
            let trail = bm.get(4).unwrap().as_str();

            if !prov.contains(CATCHALL_RULE) {
                new_lines.push(raw_ln.to_string());
                continue;
            }
            let is_arrow = head.contains('→');
            let (old_tok, new_tok) = if is_arrow {
                let mut sp = head.splitn(2, '→');
                (
                    sp.next().unwrap().trim().trim_matches('*'),
                    sp.next().unwrap().trim().trim_matches('*'),
                )
            } else {
                (head.trim_matches('*'), head.trim_matches('*'))
            };
            if new_tok.contains('-') {
                new_lines.push(raw_ln.to_string());
                continue;
            }

            let bare_old = strip_us_marks(old_tok);
            let n_old_acc = old_tok
                .chars()
                .filter(|c| *c == US_UDATTA || *c == US_SVARITA)
                .count();
            let n_syl = syllables_with_marks(&bare_old).0.len();

            if is_arrow && prov.contains(MULTI_ACC_RULE) {
                // Sub-population A: destructive 6.1.158 + 6.2.1-2 strip
                if let Some((ov_tok, ov_prov)) = known_subpop_b_override(&bare_old) {
                    new_lines.push(format!("{pref}{old_tok} → **{ov_tok}** ({ov_prov}){trail}\n"));
                    st.override_fixed += 1;
                    blk_changed = true;
                } else if n_syl >= 4 && n_old_acc >= 2 {
                    if let Some(split_lines) = try_split_fused_chunk(&bare_old, lex, pref) {
                        new_lines.extend(split_lines);
                        st.split_fused += 1;
                        blk_changed = true;
                    } else {
                        // Revert destructive strip to preserve original accents!
                        new_lines.push(format!("{pref}{old_tok} (सन्दिग्ध-विच्छेदः){trail}\n"));
                        st.reverted_mula += 1;
                        blk_changed = true;
                    }
                } else {
                    // Shorter multi-accent token (<=3 syl) - check attested lexicon first
                    let acc_map = lex.lookup_form(&bare_old);
                    if let Some((mks, cprov)) = pick_best_attested(&acc_map) {
                        let disp = lex.get_canonical_hyphenation(&bare_old).unwrap_or_else(|| bare_old.clone());
                        let fixed = apply_marks_hyphenated(&disp, &mks);
                        new_lines.push(format!("{pref}{old_tok} → **{fixed}** ({cprov}){trail}\n"));
                        st.attested_fixed += 1;
                        blk_changed = true;
                    } else {
                        new_lines.push(format!("{pref}{old_tok} (सन्दिग्ध-विच्छेदः){trail}\n"));
                        st.reverted_mula += 1;
                        blk_changed = true;
                    }
                }
            } else if is_arrow {
                // Sub-population B: arrow without 6.1.158
                if let Some((ov_tok, ov_prov)) = known_subpop_b_override(&bare_old) {
                    new_lines.push(format!("{pref}{old_tok} → **{ov_tok}** ({ov_prov}){trail}\n"));
                    st.override_fixed += 1;
                    blk_changed = true;
                } else {
                    let acc_map = lex.lookup_form(&bare_old);
                    if let Some((mks, cprov)) = pick_best_attested(&acc_map) {
                        let disp = lex.get_canonical_hyphenation(&bare_old).unwrap_or_else(|| bare_old.clone());
                        let fixed = apply_marks_hyphenated(&disp, &mks);
                        new_lines.push(format!("{pref}{old_tok} → **{fixed}** ({cprov}){trail}\n"));
                        st.attested_fixed += 1;
                        blk_changed = true;
                    } else if let Some(split_lines) = try_split_fused_chunk(&bare_old, lex, pref) {
                        new_lines.extend(split_lines);
                        st.split_fused += 1;
                        blk_changed = true;
                    } else {
                        new_lines.push(format!("{pref}{old_tok} (सन्दिग्ध-विच्छेदः){trail}\n"));
                        st.reverted_mula += 1;
                        blk_changed = true;
                    }
                }
            } else {
                // Sub-population C: non-arrow unhyphenated bullet with catch-all 6.2.1-2
                if n_syl >= 4 {
                    if let Some(split_lines) = try_split_fused_chunk(&bare_old, lex, pref) {
                        new_lines.extend(split_lines);
                        st.split_fused += 1;
                        blk_changed = true;
                        continue;
                    }
                }
                if let Some(hyph) = lex.get_canonical_hyphenation(&bare_old) {
                    if hyph.contains('-') {
                        let (_, mks) = syllables_with_marks(old_tok);
                        let fixed = apply_marks_hyphenated(&hyph, &mks);
                        let acc_map = lex.lookup_form(&bare_old);
                        let note = pick_best_attested(&acc_map)
                            .filter(|(bm, _)| bm == &mks)
                            .map(|(_, p)| p)
                            .filter(|p| !p.is_empty())
                            .unwrap_or_else(|| "बहुव्रीहौ प्रकृत्या पूर्वपदम् पा॰ ६.२.१".to_string());
                        new_lines.push(format!("{pref}{fixed} ({note}){trail}\n"));
                        st.cleaned_non_arrow += 1;
                        blk_changed = true;
                        continue;
                    }
                }
                new_lines.push(format!("{pref}{old_tok} (सन्दिग्ध-विच्छेदः){trail}\n"));
                st.cleaned_non_arrow += 1;
                blk_changed = true;
            }
        }

        if blk_changed {
            any_change = true;
            out.push_str(&markdown_text[last..full.start()]);
            let new_body = new_lines.concat();
            let n_tot = new_body.lines().filter(|l| l.trim_start().starts_with("- ")).count();
            let n_vyat = new_body
                .lines()
                .filter(|l| l.trim_start().starts_with("- ") && l.contains(" → **"))
                .count();
            let new_hdr_title = if let Some(cm) = re_np_tag().captures(hdr_title) {
                let old_np = format!("{}/{}", &cm[1], &cm[2]);
                let new_np = format!("{n_vyat}/{n_tot}");
                if old_np != new_np {
                    header_updates.push((out.len(), old_np, new_np.clone()));
                }
                if n_vyat == 0 {
                    re_np_tag()
                        .replace(hdr_title, "")
                        .replace(" - )", ")")
                        .replace(" )", ")")
                } else {
                    re_np_tag()
                        .replace(hdr_title, format!("{n_vyat}/{n_tot} व्यत्यस्त-स्वराः"))
                        .into_owned()
                }
            } else {
                hdr_title.to_string()
            };
            out.push_str(hdr_open);
            out.push_str(&new_hdr_title);
            out.push_str(hdr_close);
            out.push_str(&new_body);
            out.push_str(blk_close);
            last = full.end();
        }
    }

    if !any_change {
        return (markdown_text.to_string(), st);
    }
    out.push_str(&markdown_text[last..]);

    // Sync paired VP summary headers for updated N/P counts (reverse order)
    let mut vp_edits: Vec<(usize, usize, String)> = Vec::new();
    for (pp_pos, old_np, new_np) in header_updates {
        let search_start = pp_pos.saturating_sub(3500);
        // find a valid char boundary
        let mut s = search_start;
        while s < pp_pos && !out.is_char_boundary(s) {
            s += 1;
        }
        let mut last_vm = None;
        for vm in re_vp_hdr().captures_iter(&out[s..pp_pos]) {
            last_vm = Some(vm);
        }
        if let Some(vm) = last_vm {
            if vm.get(2).unwrap().as_str() == old_np {
                let m2 = vm.get(2).unwrap();
                vp_edits.push((s + m2.start(), s + m2.end(), new_np));
            }
        }
    }
    vp_edits.sort_by(|a, b| b.0.cmp(&a.0));
    vp_edits.dedup_by_key(|x| x.0);
    for (a, b, rep) in vp_edits {
        if a <= b && b <= out.len() && out.is_char_boundary(a) && out.is_char_boundary(b) {
            out.replace_range(a..b, &rep);
        }
    }

    // Reconcile VP against repaired padapāṭhas (2 passes to unwrap stale 6.1.158/6.2.1-2 VP suggestions!)
    let empty: HashSet<String> = HashSet::new();
    let (rec1, _) = reconcile_markdown_blocks(&out, &empty, true, None, true, true, false, false, 1);
    let (rec2, _) = reconcile_markdown_blocks(&rec1, &empty, true, None, true, true, false, false, 1);
    (rec2, st)
}

pub fn repair_vaikhanasa_621_dirs(dirs: &[PathBuf], dry_run: bool) -> Result<Vaikh621Stats, String> {
    let mut lex = UnifiedVedicLexicon::load_or_build(true, false);
    let mut total = Vaikh621Stats::default();
    let mut per_cat: BTreeMap<&str, usize> = BTreeMap::new();
    for dir in dirs {
        let iter: Box<dyn Iterator<Item = PathBuf>> = if dir.is_file() {
            Box::new(std::iter::once(dir.clone()))
        } else {
            Box::new(
                WalkDir::new(dir)
                    .into_iter()
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().is_file())
                    .map(|e| e.into_path())
                    .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md")),
            )
        };
        for p in iter {
            let Ok(txt) = std::fs::read_to_string(&p) else { continue };
            if !txt.contains(CATCHALL_RULE) {
                continue;
            }
            total.files_scanned += 1;
            let (new_md, st) = repair_vaikhanasa_621_markdown(&txt, &mut lex);
            if new_md != txt {
                total.files_changed += 1;
                total.split_fused += st.split_fused;
                total.attested_fixed += st.attested_fixed;
                total.override_fixed += st.override_fixed;
                total.reverted_mula += st.reverted_mula;
                total.cleaned_non_arrow += st.cleaned_non_arrow;
                if !dry_run {
                    std::fs::write(&p, &new_md).map_err(|e| e.to_string())?;
                }
            }
        }
    }
    let _ = &mut per_cat;
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_repair_vaikhanasa_621_overrides_and_reverts_and_unwraps_vp() {
        let md = concat!(
            "<details open><summary>विश्वास-प्रस्तुतिः (2/3 व्यत्यस्त-स्वराः)</summary>\n\n",
            "[[महात्मा|म᳓हात्मा]] [[ख᳓र्गप᳓ट्टम्|ख᳓र्गपट्टम्]] आ᳓पश्शि ।\n",
            "</details>\n",
            "<details><summary>मूलम् - १९४५</summary>\n\n",
            "महात्मा खर्गपट्टम् आपश्शि ।\n",
            "</details>\n",
            "<details><summary>पद-पाठः (यान्त्रिकः - 2/3 व्यत्यस्त-स्वराः)</summary>\n\n",
            "- महात्मा → **म᳓हात्मा** (बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२)\n",
            "- ख᳓र्गप᳓ट्टम् → **ख᳓र्गपट्टम्** (अनेकोदात्त-दोषः पा॰ ६.१.१५८, बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२)\n",
            "- आ᳓पश्शि (बहुव्रीहौ/तत्पुरुषे पूर्वपदप्रकृतिस्वरः पा॰ ६.२.१–२)\n",
            "</details>\n",
        );
        let mut lex = UnifiedVedicLexicon::new();
        let (out, st) = repair_vaikhanasa_621_markdown(md, &mut lex);
        assert!(!out.contains(CATCHALL_RULE), "catch-all rule must be eliminated:\n{out}");
        assert!(out.contains("**महा᳓-आत्मा**"), "महात्मा should be fixed to महा᳓-आत्मा:\n{out}");
        assert!(out.contains("- ख᳓र्गप᳓ट्टम् (सन्दिग्ध-विच्छेदः)"), "unsplit fused chunk must revert rather than strip accents:\n{out}");
        assert!(out.contains("- आ᳓पश्शि (सन्दिग्ध-विच्छेदः)"), "unhyphenated non-arrow catch-all must clean to सन्दिग्ध-विच्छेदः:\n{out}");
        assert_eq!(st.override_fixed, 1);
        assert_eq!(st.reverted_mula, 1);
        assert_eq!(st.cleaned_non_arrow, 1);
    }
}

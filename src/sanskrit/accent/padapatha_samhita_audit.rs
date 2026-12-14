//! Three-way Vedic accent auditor and surgical fixer comparing canonical `पदपाठः`
//! against US-accented `मूलम्` (e.g. TITUS Śaunaka) and `विश्वास-प्रस्तुतिः`.

use regex::Regex;
use sanscript::accent as sa;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::provenance::VedicCorpusCounter;
use super::reconciler::{
    apply_marks_to_token, extract_vp_pieces, flatten_pp_syllables, map_pp_to_vp_syllables,
    merged_valid_marks, no_punct_between, pp_member_starts, skip_elided_avagraha_lead,
    syllables_with_marks, PadapathaItem, VpPiece, US_SVARITA, US_UDATTA,
};
use super::samhita_splitter::extract_padapatha_words;

const NON_AV_CORPORA: &[&str] = &["RV", "TS", "TB", "TK", "VS-M", "VS-K", "SB-M", "SB-K", "KS", "MS"];

fn re_deva_letter() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"[\u{0905}-\u{0939}\u{0960}\u{0961}ळ]").unwrap())
}

fn re_gloss() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"\+\+\+\([^)]*\)\+\+\+").unwrap())
}

fn re_open_shaunaka_mula() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"<details><summary>मूलम् - शौनकम्(?: \([^)]*\))?</summary>[ \t]*\n").unwrap()
    })
}

fn re_open_padapatha() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"<details><summary>पद-?पाठः(?:\s*-\s*शौनकः)?</summary>[ \t]*\n").unwrap()
    })
}

/// Find the `(start, end)` byte span of the body inside a `<details>` block whose opening
/// tag matches `open_re`, stopping at the first `</details>` (O(n), zero backtracking).
fn find_details_body_span(txt: &str, open_re: &Regex) -> Option<(usize, usize)> {
    let m = open_re.find(txt)?;
    let start = m.end();
    let rel_end = txt[start..].find("</details>")?;
    Some((start, start + rel_end))
}

fn re_frontmatter() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"(?s)^\+\+\+\s*\n.*?\n\+\+\+\s*\n?|^---\s*\n.*?\n---\s*\n?").unwrap()
    })
}

fn last_syllable_has_anudatta(no_av: &str) -> bool {
    // Walk from the end of `no_av`, inspecting characters belonging to the final syllable
    // (everything after the second-to-last vowel or after the consonant onset of the last vowel).
    let chars: Vec<char> = no_av.chars().collect();
    let mut i = chars.len();
    // Skip trailing punctuation/spaces
    while i > 0 && matches!(chars[i - 1], ' ' | '।' | '॥' | '.' | ',') {
        i -= 1;
    }
    // Walk back through trailing virama+consonants (coda), yogavahas, marks, and vowel sign
    while i > 0 {
        let c = chars[i - 1];
        if c == '\u{0952}' {
            return true;
        }
        if matches!(c, '\u{093E}'..='\u{094C}' | '\u{0962}' | '\u{0963}' | '\u{0905}'..='\u{0914}' | '\u{0960}' | '\u{0961}') {
            // After vowel sign / independent vowel, stop (any earlier ॒ belongs to previous syllable)
            break;
        }
        if ('\u{0915}'..='\u{0939}').contains(&c) || c == 'ळ' {
            // If this consonant is NOT followed by virama, it carries inherent 'अ' (our final syllable nucleus!)
            let followed_by_virama = i < chars.len() && chars[i] == '्';
            if !followed_by_virama {
                // Keep scanning ONLY if we haven't checked marks after it (we already walked past them), so stop here!
                break;
            }
        }
        i -= 1;
    }
    false
}

/// Extract padas from a canonical AV `पदपाठः` block, preserving standalone `। इति॑ ।`
/// (quotative particle) while still stripping pragṛhya/parigraha `X इति॑` / `X इति॑ Y`.
pub fn extract_canonical_av_padapatha_words(pp_body: &str) -> Vec<String> {
    // Replace standalone `। इति॑ ।` (a segment whose only word is `इति`) with a placeholder
    // so `extract_padapatha_words` doesn't mistake it for a pragṛhya marker.
    let mut rebuilt = String::with_capacity(pp_body.len() + 32);
    let mut placeholders: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    for seg in pp_body.split('।') {
        let t = seg.trim();
        if t.is_empty() {
            continue;
        }
        let bare = sa::strip_accents(t).replace(['॥', ' '], "");
        if bare == "इति" {
            placeholders.push_back(t.to_string());
            rebuilt.push_str("__ITI_TOK__ । ");
        } else {
            rebuilt.push_str(t);
            rebuilt.push_str(" । ");
        }
    }
    let words = extract_padapatha_words(&rebuilt, true);
    words
        .into_iter()
        .map(|w| {
            if w == "__ITI_TOK__" {
                if let Some(orig) = placeholders.pop_front() {
                    return orig;
                }
            }
            w
        })
        .collect()
}

fn us_params_single_word() -> sa::UsAccentParams {
    sa::UsAccentParams {
        pauses: r"[।॥,;]+".to_string(),
        ..sa::UsAccentParams::default()
    }
}

#[derive(Clone, Debug)]
pub struct ParsedPada {
    pub raw: String,
    pub us: String,
    pub is_compound: bool,
    pub multi_udatta: bool,
    pub unaccented_multisyll: bool,
    pub possible_dropped_final_anudatta: bool,
}

/// Convert a single classical-accented padapāṭha word (may contain `ऽ` compound avagraha)
/// into `ParsedPada`.
pub fn classical_pada_to_us(raw_word: &str) -> Option<ParsedPada> {
    let w = raw_word
        .trim()
        .replace('\u{1CE1}', "\u{0951}") // ᳡ -> ॑
        .replace('\u{200C}', "")
        .replace('\u{200D}', "");
    if w.is_empty() || !re_deva_letter().is_match(&w) {
        return None;
    }
    let has_compound_av = w.contains('ऽ') || w.contains('-');
    let no_av = w.replace(['ऽ', '-'], "");
    let has_cl = no_av.contains('\u{0951}') || no_av.contains('\u{0952}');
    let has_us = no_av.contains(US_UDATTA) || no_av.contains(US_SVARITA);

    let possible_dropped_final_anudatta = if has_cl && !has_us && !no_av.contains('\u{0951}') {
        let (ks, _) = syllables_with_marks(&no_av);
        ks.len() >= 2 && !last_syllable_has_anudatta(&no_av)
    } else {
        false
    };

    let (us_no_av, unaccented_multisyll) = if has_us {
        (no_av.clone(), false)
    } else if !has_cl {
        let (ks, _) = syllables_with_marks(&no_av);
        if ks.len() == 1 {
            let marked =
                apply_marks_to_token(&no_av, &[String::from("U")]).unwrap_or(no_av.clone());
            (marked, false)
        } else {
            (no_av.clone(), true)
        }
    } else {
        (sa::to_us_accents(&no_av, &us_params_single_word()), false)
    };

    let (_, mks) = syllables_with_marks(&us_no_av);
    let u_cnt = mks.iter().filter(|m| m.as_str() == "U").count();
    let multi_udatta = u_cnt >= 2;

    let us_final = if has_compound_av {
        let hyph_bare = sa::strip_accents(&w).replace('ऽ', "-");
        let (hks, _) = syllables_with_marks(&hyph_bare);
        if hks.len() == mks.len() {
            apply_marks_to_token(&hyph_bare, &mks).unwrap_or(us_no_av)
        } else {
            us_no_av
        }
    } else {
        us_no_av
    };

    Some(ParsedPada {
        raw: w,
        us: us_final,
        is_compound: has_compound_av,
        multi_udatta,
        unaccented_multisyll,
        possible_dropped_final_anudatta,
    })
}

/// Parse a canonical `पदपाठः` block body into `(items, parsed_padas)`.
pub fn parse_canonical_padapatha_items(pp_body: &str) -> (Vec<PadapathaItem>, Vec<ParsedPada>) {
    let words = extract_canonical_av_padapatha_words(pp_body);
    let mut items = Vec::with_capacity(words.len());
    let mut parsed = Vec::with_capacity(words.len());
    for w in words {
        if let Some(p) = classical_pada_to_us(&w) {
            let solid = !p.multi_udatta && !p.unaccented_multisyll;
            items.push(PadapathaItem {
                ar: p.us.clone(),
                r#ref: p.us.clone(),
                prov: "AV-PP".to_string(),
                vyat: false,
                solid,
            });
            parsed.push(p);
        }
    }
    (items, parsed)
}

#[derive(Clone, Debug)]
pub struct SylDiffInfo {
    pub pp_item_idx: usize,
    pub pp_syl_idx: usize,
    pub piece_idx: usize,
    pub piece_start: usize,
    pub piece_end: usize,
    pub actual_word: String,
    pub expected_word: String,
    pub actual_mk: String,
    pub expected_mk: String,
    pub is_merged_sandhi: bool,
}

/// Verify that the aligned `pp_item` shares enough phonetic substance with `samhita_piece`
/// (guarding against cross-word misalignment when `पदपाठः` drops or adds an entire word).
fn item_matches_piece_phonetically(pp_item_us: &str, piece_old: &str, is_merged: bool) -> bool {
    let (pks, _) = syllables_with_marks(pp_item_us);
    let (vks, _) = syllables_with_marks(piece_old);
    if pks.is_empty() || vks.is_empty() {
        return false;
    }
    if is_merged || pks.len() == 1 {
        // For monosyllables or merged sandhi, require either matching onset or vowel family in piece
        let (ref po, ref pv) = pks[0];
        if po.is_empty() {
            return true;
        }
        return vks.iter().any(|(vo, vv)| vo == po || (!po.is_empty() && vo.contains(po.as_str())) || (vv == pv && !vo.is_empty()));
    }
    // For multi-syllable pp_item: at least half of its syllables must match (onset or vowel+onset) in `piece_old`
    let mut hits = 0usize;
    for (po, pv) in &pks {
        if vks.iter().any(|(vo, vv)| vv == pv && (vo == po || (!po.is_empty() && vo.contains(po.as_str())) || (!vo.is_empty() && po.contains(vo.as_str())))) {
            hits += 1;
        }
    }
    hits * 2 >= pks.len()
}

fn prev_piece_ends_with_semivowel_halant(clean: &str, pc_start: usize) -> bool {
    let before = clean[..pc_start].trim_end();
    before.ends_with("य्") || before.ends_with("व्") || before.ends_with("र्") || before.ends_with("ल्")
}

/// Align `items` against a US-accented saṁhitā text and return:
/// `(diffs_by_pp_item, mapped_syls, total_syls)`.
pub fn compare_pp_to_samhita_per_item(
    items: &[PadapathaItem],
    samhita_raw: &str,
) -> (BTreeMap<usize, Vec<SylDiffInfo>>, usize, usize) {
    let clean = re_gloss()
        .replace_all(samhita_raw, "")
        .replace("**", "");
    let pieces: Vec<VpPiece> = extract_vp_pieces(&clean);
    if pieces.is_empty() || items.is_empty() {
        return (BTreeMap::new(), 0, 0);
    }

    let (pp_keys, pp_meta, pp_refs, _) = flatten_pp_syllables(items);
    let mut vp_keys: Vec<(String, String)> = Vec::new();
    let mut vp_meta: Vec<(usize, usize)> = Vec::new();
    for (pi, pc) in pieces.iter().enumerate() {
        for si in 0..pc.keys.len() {
            vp_keys.push(pc.keys[si].clone());
            vp_meta.push((pi, si));
        }
    }
    let total_syls = vp_keys.len();
    let pc_syl_sources = map_pp_to_vp_syllables(
        &clean,
        &pieces,
        &pp_keys,
        &pp_meta,
        &vp_keys,
        &vp_meta,
        &pp_member_starts(items),
    );

    // Track all mapped pp_si indices so we can detect unmapped (deleted) adjacent vowels in ekadesha/yan
    let mut mapped_pp_set: HashSet<usize> = HashSet::new();
    for p_srcs in &pc_syl_sources {
        for srcs in p_srcs {
            if let Some(first) = srcs.first() {
                for &psi in first {
                    mapped_pp_set.insert(psi);
                }
            }
        }
    }

    let mut mapped_syls = 0usize;
    let mut by_item: BTreeMap<usize, Vec<SylDiffInfo>> = BTreeMap::new();

    for (pi, pc) in pieces.iter().enumerate() {
        let next_starts_av = if pi + 1 < pieces.len() {
            pieces[pi + 1].old.starts_with('ऽ')
                && no_punct_between(&clean, pc.end, pieces[pi + 1].start)
        } else {
            false
        };
        let prev_semi_across_space = prev_piece_ends_with_semivowel_halant(&clean, pc.start);

        let mut target_mks = pc.old_mks.clone();
        let mut syl_records: Vec<(usize, usize, String, String, bool)> = Vec::new();

        for (vsi, srcs) in pc_syl_sources[pi].iter().enumerate() {
            if srcs.is_empty() {
                continue;
            }
            mapped_syls += 1;
            let src = &srcs[0];
            let actual_mk = &pc.old_mks[vsi];

            if src.len() == 1 {
                let pp_si = src[0];
                let (ii, si) = pp_meta[pp_si];
                if skip_elided_avagraha_lead(pc, &items[ii], si, vsi) {
                    continue;
                }
                let ref_mk = &pp_refs[pp_si];
                if actual_mk != ref_mk {
                    // Check 1: spaced yaṇ-svarita (पा॰ ८.२.४), e.g. `व्य् अ᳙न्त᳓र्`, `उर्व् अ᳙न्त᳓रिक्षम्`
                    // where previous syllable pp_si-1 was an unmapped i/u/r/l with U, and pc starts with an onsetless vowel carrying S.
                    if vsi == 0
                        && actual_mk == "S"
                        && ref_mk.is_empty()
                        && pp_si > 0
                        && prev_semi_across_space
                        && pp_keys[pp_si].0.is_empty()
                        && !mapped_pp_set.contains(&(pp_si - 1))
                        && pp_refs[pp_si - 1] == "U"
                        && matches!(pp_keys[pp_si - 1].1.as_str(), "i" | "u" | "r" | "l")
                    {
                        continue;
                    }
                    // Also check inline yaṇ where pp_si-1 was unmapped i/u/r/l with U and pc.keys[vsi].0 contains य/व/र/ल
                    if actual_mk == "S"
                        && ref_mk.is_empty()
                        && pp_si > 0
                        && !mapped_pp_set.contains(&(pp_si - 1))
                        && pp_refs[pp_si - 1] == "U"
                        && matches!(pp_keys[pp_si - 1].1.as_str(), "i" | "u" | "r" | "l")
                        && pc.keys[vsi].0.chars().any(|c| matches!(c, 'य' | 'व' | 'र' | 'ल'))
                    {
                        continue;
                    }
                    // Check 2: unmapped-next-vowel ekādeśa (पा॰ ८.२.५ / ८.२.६), e.g. `सी᳓साया᳓ध्याह`
                    // where pp_si+1 is an unmapped onsetless vowel whose accent merged into this syllable.
                    if pp_si + 1 < pp_refs.len()
                        && !mapped_pp_set.contains(&(pp_si + 1))
                        && pp_keys[pp_si + 1].0.is_empty()
                    {
                        let (valid_mks, _) = merged_valid_marks(
                            &pp_refs,
                            &pp_keys,
                            pc,
                            vsi,
                            pp_si,
                            pp_si + 1,
                            next_starts_av,
                            true,
                            false,
                            pp_meta[pp_si + 1].1 == 0,
                            &[],
                        );
                        if valid_mks.contains(actual_mk) {
                            continue;
                        }
                    }
                    // Check 3: unmapped-prev-vowel ekādeśa (e.g. `अ᳓धि + आह` where `अ` was mapped elsewhere or deleted)
                    if pp_si > 0
                        && !mapped_pp_set.contains(&(pp_si - 1))
                        && pp_keys[pp_si].0.is_empty()
                    {
                        let (valid_mks, _) = merged_valid_marks(
                            &pp_refs,
                            &pp_keys,
                            pc,
                            vsi,
                            pp_si - 1,
                            pp_si,
                            next_starts_av,
                            true,
                            false,
                            pp_meta[pp_si].1 == 0,
                            &[],
                        );
                        if valid_mks.contains(actual_mk) {
                            continue;
                        }
                    }
                    target_mks[vsi] = ref_mk.clone();
                    syl_records.push((ii, si, actual_mk.clone(), ref_mk.clone(), false));
                }
            } else if src.len() >= 2 {
                let s1 = src[src.len() - 2];
                let s2 = src[src.len() - 1];
                let (ii1, si1) = pp_meta[s1];
                let (_, si2) = pp_meta[s2];
                let extra_prev: Vec<usize> = src[..src.len() - 2].to_vec();
                let (valid_mks, pref_mk) = merged_valid_marks(
                    &pp_refs,
                    &pp_keys,
                    pc,
                    vsi,
                    s1,
                    s2,
                    next_starts_av,
                    true,
                    false,
                    si2 == 0,
                    &extra_prev,
                );
                if !valid_mks.contains(actual_mk) {
                    target_mks[vsi] = pref_mk.clone();
                    syl_records.push((ii1, si1, actual_mk.clone(), pref_mk, true));
                }
            }
        }

        if !syl_records.is_empty() {
            let expected_word =
                apply_marks_to_token(&pc.old, &target_mks).unwrap_or_else(|_| pc.old.clone());
            for (ii, si, amk, emk, is_m) in syl_records {
                if !item_matches_piece_phonetically(&items[ii].r#ref, &pc.old, is_m) {
                    continue;
                }
                by_item.entry(ii).or_default().push(SylDiffInfo {
                    pp_item_idx: ii,
                    pp_syl_idx: si,
                    piece_idx: pi,
                    piece_start: pc.start,
                    piece_end: pc.end,
                    actual_word: pc.old.clone(),
                    expected_word: expected_word.clone(),
                    actual_mk: amk,
                    expected_mk: emk,
                    is_merged_sandhi: is_m,
                });
            }
        }
    }

    (by_item, mapped_syls, total_syls)
}

#[derive(Clone, Debug, Serialize)]
pub struct ItemAuditFinding {
    pub rel_path: String,
    pub category: String,
    pub kind: String,
    pub pp_item_idx: usize,
    pub pp_raw: String,
    pub pp_us: String,
    pub pp_is_compound: bool,
    pub pp_multi_udatta: bool,
    pub pp_unaccented_multisyll: bool,
    pub pp_possible_dropped_final_anudatta: bool,
    pub pp_fake_svarita: bool,
    pub is_merged_sandhi: bool,
    pub mula_word: String,
    pub mula_expected: String,
    pub vp_word: String,
    pub vp_expected: String,
    pub non_av_pp_exact: i64,
    pub non_av_pp_stem: i64,
    pub non_av_mula_exact: i64,
    pub non_av_mula_stem: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct AuditSummary {
    pub files_scanned: usize,
    pub files_with_pp_and_mula: usize,
    pub low_alignment_files: Vec<String>,
    pub counts_by_category: BTreeMap<String, usize>,
    pub findings: Vec<ItemAuditFinding>,
}

fn collect_md_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let p = entry.path();
        if p.is_dir() {
            collect_md_files(&p, out)?;
        } else if p.extension().and_then(|s| s.to_str()) == Some("md")
            && !p
                .file_name()
                .and_then(|s| s.to_str())
                .map(|n| n.starts_with('_'))
                .unwrap_or(false)
        {
            out.push(p);
        }
    }
    Ok(())
}

fn diff_kind(diffs: &[SylDiffInfo]) -> String {
    let any_a = diffs.iter().any(|d| !d.actual_mk.is_empty());
    let any_e = diffs.iter().any(|d| !d.expected_mk.is_empty());
    let all_us_swap = diffs
        .iter()
        .all(|d| !d.actual_mk.is_empty() && !d.expected_mk.is_empty());
    if all_us_swap {
        "us_kind".to_string()
    } else if !any_a && any_e {
        "missing_in_samhita".to_string()
    } else if any_a && !any_e {
        "extra_in_samhita".to_string()
    } else {
        "shifted".to_string()
    }
}

fn same_syl_signature(a: &[SylDiffInfo], b: &[SylDiffInfo]) -> bool {
    let ma: HashMap<usize, (&str, &str)> = a
        .iter()
        .map(|d| (d.pp_syl_idx, (d.actual_mk.as_str(), d.expected_mk.as_str())))
        .collect();
    let mb: HashMap<usize, (&str, &str)> = b
        .iter()
        .map(|d| (d.pp_syl_idx, (d.actual_mk.as_str(), d.expected_mk.as_str())))
        .collect();
    ma == mb
}

/// Detect classical padapāṭha OCR corruption where a stray `॒` right before `॑` shifts an
/// udātta one syllable right into an impossible svarita (`ई॒शा॑नः` -> `ईशा᳙नः` vs `ई᳓शानः`,
/// `स॒ऽयो॑निः` -> `सयो᳙निः` vs `स᳓योनिः`, `आ॒ऽब॑ध्नन्` -> `आब᳙ध्नन्` vs `आ᳓बध्नन्`).
fn is_pp_fake_svarita(pp_us: &str, actual_word: &str) -> bool {
    let (pks, pmks) = syllables_with_marks(pp_us);
    let (_, amks) = syllables_with_marks(actual_word);
    if pmks.len() != amks.len() || pmks.len() < 2 {
        return false;
    }
    for i in 1..pmks.len() {
        if pmks[i] == "S"
            && amks[i].is_empty()
            && pmks[i - 1].is_empty()
            && amks[i - 1] == "U"
            && !pks[i].0.chars().any(|c| matches!(c, 'य' | 'व'))
        {
            return true;
        }
    }
    false
}

fn non_av_corpus_counts(counter: &VedicCorpusCounter, word: &str) -> (i64, i64) {
    let clean = word.replace('-', "");
    if clean.is_empty() || !re_deva_letter().is_match(&clean) {
        return (0, 0);
    }
    let mut exact = 0i64;
    let mut stem = 0i64;
    for &c in NON_AV_CORPORA {
        let (e, s) = counter.count_with_stem(&clean, c, true);
        exact += e;
        stem += s;
    }
    (exact, stem)
}

/// Audit a `sarvASh_TIkAH/` directory (and optional paired `vishvAsa-prastutiH/` directory)
/// by comparing `पदपाठः` against `मूलम् - शौनकम्` and `विश्वास-प्रस्तुतिः` at the padapāṭha-item level,
/// optionally enriching each finding with non-AV Vedic corpus counts.
pub fn audit_shaunaka_padapatha_vs_samhita(
    tika_dir: &str,
    vp_dir: Option<&str>,
    with_corpus_counts: bool,
) -> Result<AuditSummary, String> {
    let counter_opt = if with_corpus_counts {
        Some(VedicCorpusCounter::load_or_build(None, None, None, false))
    } else {
        None
    };

    let tika_root = Path::new(tika_dir);
    let vp_root = vp_dir.map(Path::new);
    let mut files = Vec::new();
    collect_md_files(tika_root, &mut files)?;
    files.sort();

    let mut summary = AuditSummary {
        files_scanned: files.len(),
        files_with_pp_and_mula: 0,
        low_alignment_files: Vec::new(),
        counts_by_category: BTreeMap::new(),
        findings: Vec::new(),
    };

    for fp in files {
        let rel = fp
            .strip_prefix(tika_root)
            .unwrap_or(&fp)
            .to_string_lossy()
            .into_owned();
        let txt = fs::read_to_string(&fp).map_err(|e| format!("{}: {e}", fp.display()))?;

        let Some((ms, me)) = find_details_body_span(&txt, re_open_shaunaka_mula()) else {
            continue;
        };
        let Some((ps, pe)) = find_details_body_span(&txt, re_open_padapatha()) else {
            continue;
        };
        summary.files_with_pp_and_mula += 1;

        let mula_body = txt[ms..me].trim();
        let pp_body = txt[ps..pe].trim();

        let (items, parsed) = parse_canonical_padapatha_items(pp_body);
        if items.is_empty() {
            continue;
        }

        let (mula_by_item, m_mapped, m_total) = compare_pp_to_samhita_per_item(&items, mula_body);
        if m_total > 0 && (m_mapped as f64) / (m_total as f64) < 0.85 {
            summary
                .low_alignment_files
                .push(format!("{rel} ({m_mapped}/{m_total})"));
            continue;
        }

        let vp_body_opt = vp_root.and_then(|vr| {
            let vp_fp = vr.join(&rel);
            fs::read_to_string(vp_fp)
                .ok()
                .map(|s| re_frontmatter().replace(&s, "").trim().to_string())
        });

        let (vp_by_item, has_vp) = if let Some(ref vp_body) = vp_body_opt {
            let (vd, vm, vt) = compare_pp_to_samhita_per_item(&items, vp_body);
            if vt > 0 && (vm as f64) / (vt as f64) >= 0.85 {
                (vd, true)
            } else {
                (BTreeMap::new(), false)
            }
        } else {
            (BTreeMap::new(), false)
        };

        let mut all_iis: Vec<usize> = mula_by_item
            .keys()
            .chain(vp_by_item.keys())
            .copied()
            .collect();
        all_iis.sort_unstable();
        all_iis.dedup();

        for ii in all_iis {
            let m_opt = mula_by_item.get(&ii);
            let v_opt = vp_by_item.get(&ii);
            let p = &parsed[ii];

            let (cat, kind, is_merged, mw, me, vw, ve) = match (m_opt, v_opt) {
                (Some(md), Some(vd)) => {
                    let k = diff_kind(md);
                    let merged = md.iter().any(|d| d.is_merged_sandhi)
                        || vd.iter().any(|d| d.is_merged_sandhi);
                    let c = if same_syl_signature(md, vd) {
                        format!("pp_vs_both_{k}")
                    } else {
                        "three_way".to_string()
                    };
                    (
                        c,
                        k,
                        merged,
                        md[0].actual_word.clone(),
                        md[0].expected_word.clone(),
                        vd[0].actual_word.clone(),
                        vd[0].expected_word.clone(),
                    )
                }
                (Some(md), None) => {
                    let k = diff_kind(md);
                    let merged = md.iter().any(|d| d.is_merged_sandhi);
                    let c = if has_vp {
                        format!("mula_only_{k}")
                    } else {
                        format!("mula_no_vp_{k}")
                    };
                    (
                        c,
                        k,
                        merged,
                        md[0].actual_word.clone(),
                        md[0].expected_word.clone(),
                        if has_vp {
                            "(matches_pp)".to_string()
                        } else {
                            String::new()
                        },
                        String::new(),
                    )
                }
                (None, Some(vd)) => {
                    let k = diff_kind(vd);
                    let merged = vd.iter().any(|d| d.is_merged_sandhi);
                    let c = format!("vp_only_{k}");
                    (
                        c,
                        k,
                        merged,
                        "(matches_pp)".to_string(),
                        String::new(),
                        vd[0].actual_word.clone(),
                        vd[0].expected_word.clone(),
                    )
                }
                (None, None) => continue,
            };

            let fake_sv = if !mw.is_empty() && mw != "(matches_pp)" {
                is_pp_fake_svarita(&p.us, &mw)
            } else {
                false
            };

            let (pp_ex, pp_st, mu_ex, mu_st) = if let Some(ref counter) = counter_opt {
                let (pe, ps) = non_av_corpus_counts(counter, &p.us);
                let (me_c, ms_c) = if !mw.is_empty() && mw != "(matches_pp)" {
                    non_av_corpus_counts(counter, &mw)
                } else {
                    (0, 0)
                };
                (pe, ps, me_c, ms_c)
            } else {
                (0, 0, 0, 0)
            };

            *summary.counts_by_category.entry(cat.clone()).or_insert(0) += 1;
            summary.findings.push(ItemAuditFinding {
                rel_path: rel.clone(),
                category: cat,
                kind,
                pp_item_idx: ii,
                pp_raw: p.raw.clone(),
                pp_us: p.us.clone(),
                pp_is_compound: p.is_compound,
                pp_multi_udatta: p.multi_udatta,
                pp_unaccented_multisyll: p.unaccented_multisyll,
                pp_possible_dropped_final_anudatta: p.possible_dropped_final_anudatta,
                pp_fake_svarita: fake_sv,
                is_merged_sandhi: is_merged,
                mula_word: mw,
                mula_expected: me,
                vp_word: vw,
                vp_expected: ve,
                non_av_pp_exact: pp_ex,
                non_av_pp_stem: pp_st,
                non_av_mula_exact: mu_ex,
                non_av_mula_stem: mu_st,
            });
        }
    }

    Ok(summary)
}

/// Convert a classical padapāṭha surface token (preserving any compound avagraha `ऽ`)
/// into canonical classical dependent-accent notation matching `us_marks` (`""` / `"U"` / `"S"` per syllable).
/// Returns `None` if syllable count mismatches, if `us_marks` has >1 accent (e.g. devatā-dvandva),
/// or if round-trip parsing via `classical_pada_to_us` does not match `us_marks`.
pub fn us_marks_to_classical_pada(pp_raw: &str, us_marks: &[String]) -> Option<String> {
    let bare: String = pp_raw
        .trim()
        .chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{0951}' | '\u{0952}' | '\u{1CE1}' | '\u{1CD3}' | '\u{1CD9}' | '\u{200C}' | '\u{200D}'
            )
        })
        .collect();
    if bare.is_empty() {
        return None;
    }

    // Locate byte offset immediately after each syllable's vowel nucleus + yogavāha (ं/ः/ँ).
    let chars: Vec<(usize, char)> = bare.char_indices().collect();
    let mut ins_offsets: Vec<usize> = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let (b, c) = chars[i];
        let is_indep_v = matches!(c, '\u{0905}'..='\u{0914}' | '\u{0960}' | '\u{0961}');
        let is_cons = ('\u{0915}'..='\u{0939}').contains(&c) || c == 'ळ';
        if is_indep_v {
            let mut end_b = b + c.len_utf8();
            let mut j = i + 1;
            while j < chars.len() && matches!(chars[j].1, 'ं' | 'ः' | 'ँ' | '\u{093C}') {
                end_b = chars[j].0 + chars[j].1.len_utf8();
                j += 1;
            }
            ins_offsets.push(end_b);
            i = j;
            continue;
        }
        if is_cons {
            let mut j = i + 1;
            if j < chars.len() && chars[j].1 == '\u{093C}' {
                j += 1;
            }
            if j < chars.len() && chars[j].1 == '्' {
                i = j + 1;
                continue;
            }
            let mut end_b = chars[j - 1].0 + chars[j - 1].1.len_utf8();
            if j < chars.len()
                && matches!(chars[j].1, '\u{093E}'..='\u{094C}' | '\u{0962}' | '\u{0963}')
            {
                end_b = chars[j].0 + chars[j].1.len_utf8();
                j += 1;
            }
            while j < chars.len() && matches!(chars[j].1, 'ं' | 'ः' | 'ँ' | '\u{093C}') {
                end_b = chars[j].0 + chars[j].1.len_utf8();
                j += 1;
            }
            ins_offsets.push(end_b);
            i = j;
            continue;
        }
        i += 1;
    }

    let n = ins_offsets.len();
    if n == 0 || n != us_marks.len() {
        return None;
    }

    let accented: Vec<(usize, &str)> = us_marks
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.is_empty())
        .map(|(idx, m)| (idx, m.as_str()))
        .collect();
    if accented.len() > 1 {
        return None;
    }

    let mut cl_marks: Vec<&str> = vec![""; n];
    if accented.is_empty() {
        for m in cl_marks.iter_mut() {
            *m = "\u{0952}";
        }
    } else {
        let (acc_idx, acc_kind) = accented[0];
        for m in cl_marks.iter_mut().take(acc_idx) {
            *m = "\u{0952}";
        }
        if acc_kind == "U" {
            if acc_idx + 1 < n {
                cl_marks[acc_idx + 1] = "\u{0951}";
            }
        } else if acc_kind == "S" {
            cl_marks[acc_idx] = "\u{0951}";
        } else {
            return None;
        }
    }

    let mut out = String::with_capacity(bare.len() + n * 3);
    let mut prev = 0usize;
    for (idx, &off) in ins_offsets.iter().enumerate() {
        out.push_str(&bare[prev..off]);
        out.push_str(cl_marks[idx]);
        prev = off;
    }
    out.push_str(&bare[prev..]);

    // Round-trip verification invariant
    let rt = classical_pada_to_us(&out)?;
    let (_, rt_mks) = syllables_with_marks(&rt.us);
    if rt_mks != us_marks {
        return None;
    }
    Some(out)
}

#[derive(Clone, Debug, Deserialize)]
pub struct TokenFixSpec {
    pub rel_path: String,
    pub target: String, // "mula" | "vp" | "both" | "pp"
    pub old_word: String,
    pub new_word: String,
}

/// Apply verified token-level accent fixes to `मूलम् - शौनकम् (...)` (`target="mula"|"both"`),
/// `पदपाठः` / `पदपाठः - शौनकः` (`target="pp"`) in `tika_dir`, and/or
/// `विश्वास-प्रस्तुतिः` (`target="vp"|"both"`) in `vp_dir`.
/// Returns sorted list of modified absolute file paths.
pub fn apply_shaunaka_token_fixes(
    tika_dir: &str,
    vp_dir: Option<&str>,
    fixes: &[TokenFixSpec],
    dry_run: bool,
) -> Result<Vec<String>, String> {
    let tika_root = Path::new(tika_dir);
    let vp_root = vp_dir.map(Path::new);
    let mut mula_by_file: BTreeMap<PathBuf, Vec<(String, String)>> = BTreeMap::new();
    let mut pp_by_file: BTreeMap<PathBuf, Vec<(String, String)>> = BTreeMap::new();
    let mut vp_by_file: BTreeMap<PathBuf, Vec<(String, String)>> = BTreeMap::new();

    for fx in fixes {
        if fx.old_word.is_empty() || fx.old_word == fx.new_word {
            continue;
        }
        if fx.target == "mula" || fx.target == "both" {
            mula_by_file
                .entry(tika_root.join(&fx.rel_path))
                .or_default()
                .push((fx.old_word.clone(), fx.new_word.clone()));
        }
        if fx.target == "pp" {
            pp_by_file
                .entry(tika_root.join(&fx.rel_path))
                .or_default()
                .push((fx.old_word.clone(), fx.new_word.clone()));
        }
        if (fx.target == "vp" || fx.target == "both") && vp_root.is_some() {
            vp_by_file
                .entry(vp_root.unwrap().join(&fx.rel_path))
                .or_default()
                .push((fx.old_word.clone(), fx.new_word.clone()));
        }
    }

    let mut changed: Vec<String> = Vec::new();

    for (fp, pairs) in mula_by_file {
        let txt = fs::read_to_string(&fp).map_err(|e| format!("{}: {e}", fp.display()))?;
        let Some((bs, be)) = find_details_body_span(&txt, re_open_shaunaka_mula()) else {
            continue;
        };
        let orig_body = &txt[bs..be];
        let mut body = orig_body.to_string();
        for (old_w, new_w) in pairs {
            body = replace_exact_devanagari_token(&body, &old_w, &new_w);
        }
        if body != orig_body {
            let mut out = String::with_capacity(txt.len() + 32);
            out.push_str(&txt[..bs]);
            out.push_str(&body);
            out.push_str(&txt[be..]);
            if out.matches("<details").count() != out.matches("</details>").count() {
                return Err(format!("Unbalanced <details> in {}", fp.display()));
            }
            if !dry_run {
                fs::write(&fp, &out).map_err(|e| format!("{}: {e}", fp.display()))?;
            }
            changed.push(fp.to_string_lossy().into_owned());
        }
    }

    for (fp, pairs) in pp_by_file {
        let txt = fs::read_to_string(&fp).map_err(|e| format!("{}: {e}", fp.display()))?;
        let Some((bs, be)) = find_details_body_span(&txt, re_open_padapatha()) else {
            continue;
        };
        let orig_body = &txt[bs..be];
        let mut body = orig_body.to_string();
        for (old_w, new_w) in pairs {
            body = replace_exact_devanagari_token(&body, &old_w, &new_w);
        }
        if body != orig_body {
            let mut out = String::with_capacity(txt.len() + 32);
            out.push_str(&txt[..bs]);
            out.push_str(&body);
            out.push_str(&txt[be..]);
            if out.matches("<details").count() != out.matches("</details>").count() {
                return Err(format!("Unbalanced <details> in {}", fp.display()));
            }
            if !dry_run {
                fs::write(&fp, &out).map_err(|e| format!("{}: {e}", fp.display()))?;
            }
            changed.push(fp.to_string_lossy().into_owned());
        }
    }

    for (fp, pairs) in vp_by_file {
        if !fp.exists() {
            continue;
        }
        let txt = fs::read_to_string(&fp).map_err(|e| format!("{}: {e}", fp.display()))?;
        let fm_end = re_frontmatter()
            .find(&txt)
            .map(|m| m.end())
            .unwrap_or(0);
        let orig_body = &txt[fm_end..];
        let mut body = orig_body.to_string();
        for (old_w, new_w) in pairs {
            body = replace_exact_devanagari_token(&body, &old_w, &new_w);
        }
        if body != orig_body {
            let mut out = String::with_capacity(txt.len() + 32);
            out.push_str(&txt[..fm_end]);
            out.push_str(&body);
            if !dry_run {
                fs::write(&fp, &out).map_err(|e| format!("{}: {e}", fp.display()))?;
            }
            changed.push(fp.to_string_lossy().into_owned());
        }
    }

    changed.sort();
    changed.dedup();
    Ok(changed)
}

fn is_deva_token_char(c: char) -> bool {
    matches!(
        c,
        '\u{0900}'..='\u{0963}' | '\u{0971}'..='\u{097F}' | '\u{1CD0}'..='\u{1CFF}' | '-'
    )
}

fn replace_exact_devanagari_token(text: &str, old_w: &str, new_w: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut pos = 0usize;
    while let Some(rel_idx) = text[pos..].find(old_w) {
        let start = pos + rel_idx;
        let end = start + old_w.len();
        let prev_ok = text[..start]
            .chars()
            .next_back()
            .map(|c| !is_deva_token_char(c))
            .unwrap_or(true);
        let next_ok = text[end..]
            .chars()
            .next()
            .map(|c| !is_deva_token_char(c))
            .unwrap_or(true);
        if prev_ok && next_ok {
            out.push_str(&text[pos..start]);
            out.push_str(new_w);
            pos = end;
        } else {
            let ch = text[start..].chars().next().unwrap();
            out.push_str(&text[pos..start + ch.len_utf8()]);
            pos = start + ch.len_utf8();
        }
    }
    out.push_str(&text[pos..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_av_1_33_3_bhavanti_mismatch() {
        let pp = "यासा॑म्। दे॒वाः। दि॒वि। कृ॒ण्वन्ति॑। भ॒क्षम्। याः। अ॒न्तरि॑क्षे। ब॒हु॒ऽधा। भव॑न्ति। याः। अ॒ग्निम्। गर्भ॑म्। द॒धि॒रे। सु॒ऽवर्णाः॑। ताः। नः॒। आपः॑। शम्। स्यो॒नाः। भ॒व॒न्तु॒।";
        let mula = "या᳓सां देवा᳓ दिवि᳓ कृण्व᳓न्ति भक्षं᳓ या᳓ अन्त᳓रिक्षे बहुधा᳓ भवन्ति ।  \nया᳓ अग्निं᳓ ग᳓र्भं दधिरे᳓ सुव᳓र्णास् ता᳓ न आ᳓पः शं᳓ स्योना᳓ भवन्तु ॥";
        let (items, parsed) = parse_canonical_padapatha_items(pp);
        let (by_item, mapped, total) = compare_pp_to_samhita_per_item(&items, mula);
        assert_eq!(mapped, total);
        assert_eq!(by_item.len(), 1);
        let (&ii, diffs) = by_item.iter().next().unwrap();
        assert_eq!(parsed[ii].us, "भ᳓वन्ति");
        assert_eq!(diffs[0].actual_word, "भवन्ति");
        assert_eq!(diffs[0].expected_word, "भ᳓वन्ति");
    }

    #[test]
    fn allows_spaced_yan_svarita_8_2_4() {
        let pp = "वि। अ॒न्तः।";
        let mula = "व्य् अ᳙न्त᳓र्";
        let (items, _) = parse_canonical_padapatha_items(pp);
        let (by_item, _, _) = compare_pp_to_samhita_per_item(&items, mula);
        assert!(by_item.is_empty(), "unexpected diffs: {by_item:?}");
    }

    #[test]
    fn detects_fake_svarita_in_padapatha() {
        let p = classical_pada_to_us("ई॒शा॑नः").unwrap();
        assert!(is_pp_fake_svarita(&p.us, "ई᳓शानो"));
    }

    #[test]
    fn replace_exact_token_respects_boundaries() {
        let s = "बहुधा᳓ भवन्ति । भवन्तिस्म ॥";
        let out = replace_exact_devanagari_token(s, "भवन्ति", "भ᳓वन्ति");
        assert_eq!(out, "बहुधा᳓ भ᳓वन्ति । भवन्तिस्म ॥");
    }

    #[test]
    fn preserves_standalone_iti_and_detects_dropped_final_anudatta_dadhmah() {
        let pp = "अ॒यम्। अ॒स्मि॒। इति॑।";
        let words = extract_canonical_av_padapatha_words(pp);
        assert_eq!(words, vec!["अ॒यम्", "अ॒स्मि॒", "इति॑"]);
        let p = classical_pada_to_us("द॒ध्मः").unwrap();
        assert!(p.possible_dropped_final_anudatta);
        let p_ok = classical_pada_to_us("द॒ध्मः॒").unwrap();
        assert!(!p_ok.possible_dropped_final_anudatta);
    }

    #[test]
    fn us_marks_to_classical_pada_roundtrips_all_cases() {
        assert_eq!(
            us_marks_to_classical_pada("द॒ध्मः", &["", ""].map(String::from)).as_deref(),
            Some("द॒ध्मः॒")
        );
        assert_eq!(
            us_marks_to_classical_pada("अ॒स्तु", &["", ""].map(String::from)).as_deref(),
            Some("अ॒स्तु॒")
        );
        assert_eq!(
            us_marks_to_classical_pada("ई॒शा॑नः", &["U", "", ""].map(String::from)).as_deref(),
            Some("ईशा॑नः")
        );
        assert_eq!(
            us_marks_to_classical_pada("अभिऽदास॑ति", &["", "", "U", "", ""].map(String::from)).as_deref(),
            Some("अ॒भि॒ऽदास॑ति")
        );
        assert_eq!(
            us_marks_to_classical_pada("वी॒र्याणि", &["", "S", ""].map(String::from)).as_deref(),
            Some("वी॒र्या॑णि")
        );
        assert_eq!(
            us_marks_to_classical_pada("भे॒ष॒ज॒म्", &["", "", "U"].map(String::from)).as_deref(),
            Some("भे॒ष॒जम्")
        );
        assert_eq!(
            us_marks_to_classical_pada("ते", &[""].map(String::from)).as_deref(),
            Some("ते॒")
        );
        assert_eq!(
            us_marks_to_classical_pada("ते॒", &["U"].map(String::from)).as_deref(),
            Some("ते")
        );
        assert_eq!(
            us_marks_to_classical_pada("बृ॒ह॒स्पतिः॑", &["U", "", "U", ""].map(String::from)),
            None
        );
    }

    #[test]
    fn empty_padapatha_block_does_not_bleed_into_next_details() {
        let md = "<details><summary>पदपाठः</summary>\n\n\n</details>\n\n<details><summary>पद-पाठः (यान्त्रिकः - पैप्पलादम्)</summary>\n\n- च (अनुदात्तम्)\n</details>\n";
        let (s, e) = find_details_body_span(md, re_open_padapatha()).unwrap();
        assert_eq!(md[s..e].trim(), "");
    }
}

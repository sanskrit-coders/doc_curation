//! Port of `doc_curation.sanskrit.accent.samasa`.
//! Hyphenator-backed samāsa & sandhi member decomposition for pada-svara lookup.
//!
//! The lexicon/hyphenator lookup is abstracted behind `SamasaLexicon` because the
//! Python implementation uses marisa-trie `.trie` files (MARISA C++ format) which
//! have no pure-Rust reader in this workspace. The Python shell wires the real
//! lexicon; this module ports all pure decomposition logic.

use fancy_regex::Regex as FRegex;
use sanscript::accent as sa;

fn split_seps_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    R.get_or_init(|| FRegex::new(r"[\s\-–—ऽ]+").unwrap())
}
fn parasavarna_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    R.get_or_init(|| FRegex::new(r"ङ्(?=[कखगघ])|ञ्(?=[चछजझ])|ण्(?=[टठडढ])|न्(?=[तथदध])|म्(?=[पफबभ])").unwrap())
}

/// Trait abstracting lexicon/hyphenator operations used by samasa decomposition.
pub trait SamasaLexicon {
    fn is_valid_member_slp1(&self, slp_w: &str, is_right: bool) -> bool;
    fn restore_left_member_slp1(&self, slp_left: &str) -> Vec<String>;
    fn split_vowel_merger_slp1(&self, slp_w: &str) -> Vec<(String, String)>;
    fn stem_base_slp1(&self, slp_w: &str) -> Option<String>;
    fn word_count_slp1(&self, slp_w: &str) -> i64;
    fn hyphenate_word(&self, word: &str) -> String;
}

/// Convert internal homorganic nasal + stop (``सङ्गत``) to anusvāra (``संगत``) for RV/AV/MW lookup.
pub fn normalize_anusvara_dev(word: &str) -> String {
    // fancy-regex replace_all works like regex
    parasavarna_re().replace_all(word, "ं").into_owned()
}

fn _slp(dev: &str) -> String {
    // Delegate transliteration to sanscript crate is not possible for SLP1 (not supported).
    // Use local mapping consistent with sandhi_check.
    super::sandhi_check::devanagari_to_slp1(dev)
}

fn _dev(slp: &str) -> String {
    super::sandhi_check::slp1_to_devanagari(slp)
}

fn _split_nan_slp1(slp_w: &str, lex: &dyn SamasaLexicon) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let chars: Vec<char> = slp_w.chars().collect();
    let cases: Vec<(&str, bool)> = vec![
        ("an", slp_w.len() >= 5 && chars.get(2).map(|c| "aAiIuUfFeEoO".contains(*c)).unwrap_or(false)),
        ("a",  slp_w.len() >= 4 && chars.get(1).map(|c| !"aAiIuUfFeEoO".contains(*c)).unwrap_or(false)),
    ];
    for (pref, cond) in cases {
        if slp_w.starts_with(pref) && cond {
            let rest = &slp_w[pref.len()..];
            // dict.fromkeys((rest, rest.replace("RR","nn")))
            let mut cands: Vec<String> = Vec::new();
            cands.push(rest.to_string());
            let rr = rest.replace("RR", "nn");
            if rr != rest { cands.push(rr); }
            for cand in cands {
                let starts_compound = ["nir","niS","niz","vi","sam","saM","pra","upa","apa","ava","pari","prati","aBi","aDi"].iter().any(|p| cand.starts_with(p));
                if lex.is_valid_member_slp1(&cand, true) || lex.stem_base_slp1(&cand).is_some() || (starts_compound && cand.len() >= 5) {
                    out.push((pref.to_string(), rest.to_string()));
                    if cand != rest {
                        out.push((pref.to_string(), cand));
                    }
                    break;
                }
            }
            if !out.is_empty() { return out; }
        }
    }
    out
}

/// Decompose a Devanagari word/compound into candidate lexical members for padasvara lookup.
pub fn decompose_samasa_for_padasvara(token: &str, lex: &dyn SamasaLexicon) -> Vec<String> {
    let bare0 = sa::strip_accents(token).trim().to_string();
    let bare = FRegex::new(r"[^\u0900-\u097f\-–—ऽ]").unwrap().replace_all(&bare0, "").into_owned();
    if bare.chars().count() < 3 {
        return if bare.is_empty() { vec![] } else { vec![bare] };
    }

    let hyph = if !bare.contains('ऽ') && !bare.contains('-') {
        lex.hyphenate_word(&bare)
    } else {
        bare.clone()
    };
    // split on seps
    let mut raw_pieces: Vec<String> = Vec::new();
    let mut last = 0usize;
    for m in split_seps_re().find_iter(&hyph) {
        if let Ok(mat) = m {
            let part = &hyph[last..mat.start()];
            if !part.is_empty() { raw_pieces.push(part.to_string()); }
            last = mat.end();
        }
    }
    let tail = &hyph[last..];
    if !tail.is_empty() { raw_pieces.push(tail.to_string()); }

    let mut members_dev: Vec<String> = Vec::new();
    let n = raw_pieces.len();
    for (idx, piece) in raw_pieces.iter().enumerate() {
        let slp_piece = _slp(piece);
        let is_last = idx == n - 1;

        if !is_last {
            for restored_slp in lex.restore_left_member_slp1(&slp_piece) {
                members_dev.push(_dev(&restored_slp));
            }
        } else {
            if slp_piece.starts_with('\'') && slp_piece.len() >= 2 {
                members_dev.push(_dev(&format!("a{}", &slp_piece[1..])));
            } else {
                members_dev.push(piece.clone());
            }
        }

        let mergers = lex.split_vowel_merger_slp1(&slp_piece);
        for (lu, ru) in mergers {
            members_dev.push(_dev(&lu));
            members_dev.push(_dev(&ru));
        }

        for (p_s, r_s) in _split_nan_slp1(&slp_piece, lex) {
            members_dev.push(_dev(&p_s));
            members_dev.push(_dev(&r_s));
        }
    }

    let bare_nosep = bare.replace("-", "").replace("ऽ", "");
    let slp_bare = _slp(&bare_nosep);
    let slp_chars: Vec<char> = slp_bare.chars().collect();
    let any_short = raw_pieces.iter().any(|p| _slp(p).chars().count() <= 2);
    if raw_pieces.len() == 1 || any_short {
        let mut broke = false;
        for cut in 2..(slp_chars.len().saturating_sub(1)) {
            if broke { break; }
            let l_s: String = slp_chars[..cut].iter().collect();
            let r_s: String = slp_chars[cut..].iter().collect();
            if !lex.is_valid_member_slp1(&r_s, true) { continue; }
            let l_last = l_s.chars().last().unwrap();
            let r_first = r_s.chars().next().unwrap();
            if l_s.chars().count() >= 3 && "aAiIuU".contains(l_last) && !"aAiIuUfFeEoO".contains(r_first) && lex.word_count_slp1(&l_s) >= 3 {
                members_dev.push(_dev(&l_s));
                members_dev.push(_dev(&r_s));
                broke = true; break;
            }
            if "yv".contains(l_last) && l_s.chars().count() >= 3 && "aAiIuUfFeEoO".contains(r_first) {
                let restored: Vec<String> = lex.restore_left_member_slp1(&l_s).into_iter().filter(|c| c != &l_s && lex.word_count_slp1(c) >= 3).collect();
                if !restored.is_empty() {
                    members_dev.push(_dev(&restored[0]));
                    members_dev.push(_dev(&r_s));
                    broke = true; break;
                }
            }
            if "rsSzdcjgtyvkpb".contains(l_last) && l_s.chars().count() >= 3 && !"aAiIuUfFeEoO".contains(r_first) {
                let restored: Vec<String> = lex.restore_left_member_slp1(&l_s).into_iter().filter(|c| lex.word_count_slp1(c) >= 3).collect();
                if !restored.is_empty() {
                    members_dev.push(_dev(&restored[0]));
                    members_dev.push(_dev(&r_s));
                    broke = true; break;
                }
            }
        }
    }

    let mut enriched: Vec<String> = Vec::new();
    for m in &members_dev {
        if m.is_empty() { continue; }
        enriched.push(m.clone());
        let anusv = normalize_anusvara_dev(m);
        if anusv != *m { enriched.push(anusv); }
        let base_s = lex.stem_base_slp1(&_slp(m));
        if let Some(base_s) = base_s {
            if base_s.chars().count() >= 2 {
                let b_dev = _dev(&base_s);
                enriched.push(b_dev.clone());
                let b_anusv = normalize_anusvara_dev(&b_dev);
                if b_anusv != b_dev { enriched.push(b_anusv); }
            }
        }
    }

    // Also include parasavarṇa-normalized whole token if different (e.g. सङ्गतोपस्थौ / सङ्गतानि -> संगतानि)
    let bare_anusv = normalize_anusvara_dev(&bare_nosep);
    if bare_anusv != bare_nosep {
        enriched.insert(0, bare_anusv);
    }

    // dict.fromkeys(enriched) preserving order, filter
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for x in enriched {
        if !x.is_empty() && x != bare && !seen.contains(&x) {
            seen.insert(x.clone());
            out.push(x);
        }
    }
    out
}

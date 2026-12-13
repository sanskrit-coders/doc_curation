//! Port of `doc_curation.sanskrit.accent.us_converter` (pure text logic).
//! File/tree traversal orchestration stays as Python glue in the shell.

use fancy_regex::Regex as FRegex;
use regex::Regex;
use std::path::Path;

use sanscript::accent as sa;

pub const DEFAULT_US_PAUSES: &str = r"[।॥\n,;]+";
pub const DEFAULT_SKIP_PATTERN: &str = r"\+\+\+\((.+?)\)\+\+\+";

const US_UDATTA: char = '\u{1CD3}'; // ᳓
const US_SVARITA: char = '\u{1CD9}'; // ᳙
const CLASSICAL_VEDIC_ACCENTS: &[char] = &['॒', '॑', '᳖', '᳚', '᳛', '᳡'];

fn frontmatter_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    // (?s:\A\ufeff?(?:\+\+\+[ \t]*\r?\n(?:.*?\r?\n)?\+\+\+|---[ \t]*\r?\n(?:.*?\r?\n)?---)[ \t]*(?:\r?\n|$))
    R.get_or_init(|| FRegex::new(r"(?s)\A\ufeff?(?:\+\+\+[ \t]*\r?\n(?:.*?\r?\n)?\+\+\+|---[ \t]*\r?\n(?:.*?\r?\n)?---)[ \t]*(?:\r?\n|$)").unwrap())
}

fn protected_or_break_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    // Mirrors Python _PROTECTED_OR_BREAK_RE with MULTILINE|DOTALL|IGNORECASE as needed.
    R.get_or_init(|| FRegex::new(r"(?s)(?m:^[ \t]*(?:```|~~~)[^\n]*\r?\n.*?^[ \t]*(?:```|~~~)[ \t]*$)|(?is:<script\b[^>]*>.*?</script>)|(?is:<style\b[^>]*>.*?</style>)|`[^`\r\n]+`|<[^>]+>|\r?\n(?:[ \t]*\r?\n)+|(?m:^[ \t]*#{1,6}[ \t]+[^\r\n]*)").unwrap())
}

fn whitespace_wrap_re() -> &'static FRegex {
    static R: std::sync::OnceLock<FRegex> = std::sync::OnceLock::new();
    R.get_or_init(|| FRegex::new(r"(?s)^(\s*)(.*?)(\s*)$").unwrap())
}

fn heading_prefix_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"^([ \t]*#{1,6}[ \t]+)(.*)$").unwrap())
}

/// Split leading Hugo TOML (``+++``) or YAML (``---``) frontmatter without altering its bytes.
pub fn split_frontmatter_verbatim(markdown_text: &str) -> (String, String) {
    if let Ok(Some(m)) = frontmatter_re().find(markdown_text) {
        let fm = markdown_text[m.start()..m.end()].to_string();
        let body = markdown_text[m.end()..].to_string();
        return (fm, body);
    }
    (String::new(), markdown_text.to_string())
}

fn has_classical_accents(text: &str) -> bool {
    text.chars().any(|c| CLASSICAL_VEDIC_ACCENTS.contains(&c))
}

// --- minimal syllable_char_spans for dependent_to_us_preserving ---
const CONS_DEVA: &str = "कखगघङचछजझञटठडढणतथदधनपफबभमयरलवशषसहळ";
const VOW_INDEP: &str = "अआइईउऊऋॠऌॡएऐओऔ";
const MATRAS: &str = "ािीुूृॄॢॣेैोौ";
const MODIFIER_MARKS: &str = "ँंः᳓᳙॒᳖॑᳚᳛᳡ऽ";

fn is_cons(c: char) -> bool { CONS_DEVA.contains(c) }
fn is_vow_indep(c: char) -> bool { VOW_INDEP.contains(c) }
fn is_matra(c: char) -> bool { MATRAS.contains(c) }
fn is_modifier(c: char) -> bool { MODIFIER_MARKS.contains(c) }

#[derive(Clone)]
struct SylSpan { start: usize, end: usize, us_marks: String }

fn syllable_char_spans(word: &str) -> Vec<SylSpan> {
    let chars: Vec<char> = word.chars().collect();
    // We need byte offsets? Python uses string indices (codepoint indices in terms of slicing behavior? No, Python str is unicode codepoints).
    // But easier to work with char indices and reconstruct. We'll return char-index spans.
    let mut out: Vec<SylSpan> = Vec::new();
    let n = chars.len();
    let mut i = 0usize;
    while i < n {
        let ch = chars[i];
        if is_vow_indep(ch) {
            let mut j = i + 1;
            let mut acc = String::new();
            while j < n && is_modifier(chars[j]) {
                if chars[j] == US_UDATTA || chars[j] == US_SVARITA { acc.push(chars[j]); }
                j += 1;
            }
            out.push(SylSpan { start: i, end: j, us_marks: acc });
            i = j;
        } else if is_cons(ch) {
            if i + 1 < n && chars[i + 1] == '्' {
                i += 2;
                continue;
            }
            let mut j = i + 1;
            if j < n && is_matra(chars[j]) {
                j += 1;
            }
            let mut acc = String::new();
            while j < n && is_modifier(chars[j]) {
                if chars[j] == US_UDATTA || chars[j] == US_SVARITA { acc.push(chars[j]); }
                j += 1;
            }
            out.push(SylSpan { start: i, end: j, us_marks: acc });
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

fn chars_to_string(chars: &[char]) -> String { chars.iter().collect() }

/// Convert dependent Vedic accents (``॒``/``॑``/``᳡``) to US notation while keeping existing ``᳓``/``᳙``.
pub fn dependent_to_us_preserving(text: &str, pauses: &str, skip_pattern: &str) -> String {
    if text.contains(US_UDATTA) || text.contains(US_SVARITA) {
        let syl_orig: Vec<String> = syllable_char_spans(text).into_iter().map(|s| s.us_marks).collect();
        let tmp = text.replace(US_SVARITA, "᳖").replace(US_UDATTA, "");
        if !has_classical_accents(&tmp) {
            return text.to_string();
        }
        let params = sa::UsAccentParams {
            udatta: "᳓".to_string(),
            svarita_new: "᳙".to_string(),
            pauses: pauses.to_string(),
            skip_pattern: skip_pattern.to_string(),
            sannatara_new: String::new(),
            dep_svarita_new: String::new(),
        };
        let us = sa::to_us_accents(&tmp, &params);
        let us_syls = syllable_char_spans(&us);
        if us_syls.len() != syl_orig.len() {
            return us;
        }
        let us_chars: Vec<char> = us.chars().collect();
        let mut out: Vec<char> = Vec::new();
        let mut prev = 0usize;
        for (syl, orig_acc) in us_syls.iter().zip(syl_orig.iter()) {
            let s = syl.start; let e = syl.end;
            if s > prev { out.extend_from_slice(&us_chars[prev..s]); }
            let mut seg: Vec<char> = us_chars[s..e].to_vec();
            let has_svarita = seg.contains(&US_SVARITA);
            let has_udatta = seg.contains(&US_UDATTA);
            if orig_acc.contains(US_SVARITA) && !has_svarita {
                seg.retain(|c| *c != US_UDATTA);
                seg.push(US_SVARITA);
            } else if orig_acc.contains(US_UDATTA) && !has_udatta {
                seg.retain(|c| *c != US_SVARITA);
                seg.push(US_UDATTA);
            }
            out.extend_from_slice(&seg);
            prev = e;
        }
        if prev < us_chars.len() { out.extend_from_slice(&us_chars[prev..]); }
        return chars_to_string(&out);
    }
    if has_classical_accents(text) {
        let params = sa::UsAccentParams {
            udatta: "᳓".to_string(),
            svarita_new: "᳙".to_string(),
            pauses: pauses.to_string(),
            skip_pattern: skip_pattern.to_string(),
            sannatara_new: String::new(),
            dep_svarita_new: String::new(),
        };
        return sa::to_us_accents(text, &params);
    }
    text.to_string()
}

fn _convert_core_text(text: &str, pauses: &str, skip_pattern: &str, preserve_existing_us: bool) -> String {
    if !has_classical_accents(text) { return text.to_string(); }
    let caps = match whitespace_wrap_re().captures(text) {
        Ok(Some(c)) => c,
        _ => return text.to_string(),
    };
    let lead = caps.get(1).map(|m| m.as_str()).unwrap_or("");
    let core = caps.get(2).map(|m| m.as_str()).unwrap_or("");
    let trail = caps.get(3).map(|m| m.as_str()).unwrap_or("");
    if core.is_empty() || !has_classical_accents(core) { return text.to_string(); }
    let converted = if preserve_existing_us {
        dependent_to_us_preserving(core, pauses, skip_pattern)
    } else {
        let params = sa::UsAccentParams {
            udatta: "᳓".to_string(),
            svarita_new: "᳙".to_string(),
            pauses: pauses.to_string(),
            skip_pattern: skip_pattern.to_string(),
            sannatara_new: String::new(),
            dep_svarita_new: String::new(),
        };
        sa::to_us_accents(core, &params)
    };
    format!("{}{}{}", lead, converted, trail)
}

fn _convert_plain_chunk(chunk: &str, pauses: &str, skip_pattern: &str, preserve_existing_us: bool, newlines_are_pauses: bool) -> String {
    if !has_classical_accents(chunk) { return chunk.to_string(); }
    if !newlines_are_pauses {
        return _convert_core_text(chunk, pauses, skip_pattern, preserve_existing_us);
    }
    // splitlines(keepends=True)
    let mut out_lines: Vec<String> = Vec::new();
    let mut start = 0usize;
    let bytes = chunk.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            let line_end_idx = i + 1;
            let line = &chunk[start..line_end_idx];
            let line_body = line.trim_end_matches(&['\r','\n'][..]);
            let line_end = &line[line_body.len()..];
            let converted = _convert_core_text(line_body, pauses, skip_pattern, preserve_existing_us);
            out_lines.push(format!("{}{}", converted, line_end));
            start = line_end_idx;
            i = line_end_idx;
        } else {
            i += 1;
        }
    }
    if start < chunk.len() {
        let line = &chunk[start..];
        let line_body = line.trim_end_matches(&['\r','\n'][..]);
        let line_end = &line[line_body.len()..];
        let converted = _convert_core_text(line_body, pauses, skip_pattern, preserve_existing_us);
        out_lines.push(format!("{}{}", converted, line_end));
    }
    out_lines.join("")
}

fn _convert_non_include_segment(segment: &str, pauses: &str, skip_pattern: &str, preserve_existing_us: bool, newlines_are_pauses: bool) -> String {
    if !has_classical_accents(segment) { return segment.to_string(); }

    // Split by protected_or_break_re, keeping tokens.
    let re = protected_or_break_re();
    let mut parts: Vec<String> = Vec::new();
    let mut tokens: Vec<String> = Vec::new();
    let mut last = 0usize;
    for m in re.find_iter(segment) {
        let m = match m { Ok(m) => m, Err(_) => continue };
        parts.push(segment[last..m.start()].to_string());
        tokens.push(segment[m.start()..m.end()].to_string());
        last = m.end();
    }
    parts.push(segment[last..].to_string());

    let mut out: Vec<String> = Vec::new();
    for idx in 0..parts.len() {
        let plain = &parts[idx];
        if !plain.is_empty() {
            out.push(_convert_plain_chunk(plain, pauses, skip_pattern, preserve_existing_us, newlines_are_pauses));
        }
        if idx < tokens.len() {
            let mut tok = tokens[idx].clone();
            if let Some(cap) = heading_prefix_re().captures(&tok) {
                let prefix = cap.get(1).map(|m| m.as_str()).unwrap_or("");
                let rest = cap.get(2).map(|m| m.as_str()).unwrap_or("");
                let converted = _convert_core_text(rest, pauses, skip_pattern, preserve_existing_us);
                tok = format!("{}{}", prefix, converted);
            }
            out.push(tok);
        }
    }
    out.join("")
}

/// Convert dependent Vedic accents in Markdown to US notation while preserving frontmatter and ``js_include`` divs.
pub fn to_us_accents_markdown(markdown_text: &str, pauses: &str, preserve_existing_us: bool, skip_pattern: &str) -> String {
    let (frontmatter, body) = split_frontmatter_verbatim(markdown_text);
    if !has_classical_accents(&body) { return markdown_text.to_string(); }

    let newlines_are_pauses = Regex::new(pauses).map(|r| r.is_match("\n")).unwrap_or(false);
    let include_spans_char = md_curation::content_processor::details::common::get_js_include_spans(&body);
    // md_curation returns char indices; convert to byte offsets for slicing.
    let mut include_spans: Vec<(usize, usize)> = Vec::new();
    {
        // build char-index -> byte-offset map
        let mut char_to_byte: Vec<usize> = body.char_indices().map(|(b,_)| b).collect();
        char_to_byte.push(body.len());
        for (cs, ce) in include_spans_char {
            let bs = *char_to_byte.get(cs).unwrap_or(&body.len());
            let be = *char_to_byte.get(ce).unwrap_or(&body.len());
            include_spans.push((bs, be));
        }
    }
    if include_spans.is_empty() {
        let converted_body = _convert_non_include_segment(&body, pauses, skip_pattern, preserve_existing_us, newlines_are_pauses);
        return format!("{}{}", frontmatter, converted_body);
    }

    let mut out: Vec<String> = Vec::new();
    out.push(frontmatter);
    let mut cursor = 0usize;
    for (start, end) in include_spans {
        if start > cursor {
            out.push(_convert_non_include_segment(&body[cursor..start], pauses, skip_pattern, preserve_existing_us, newlines_are_pauses));
        }
        out.push(body[start..end].to_string());
        cursor = end;
    }
    if cursor < body.len() {
        out.push(_convert_non_include_segment(&body[cursor..], pauses, skip_pattern, preserve_existing_us, newlines_are_pauses));
    }
    out.join("")
}

/// Convert a single Markdown file in place to US accent notation; return whether its content changed.
pub fn convert_file_to_us_accents(file_path: &Path, pauses: &str, preserve_existing_us: bool, skip_pattern: &str, dry_run: bool) -> std::io::Result<bool> {
    let original = std::fs::read_to_string(file_path)?;
    let converted = to_us_accents_markdown(&original, pauses, preserve_existing_us, skip_pattern);
    if converted == original { return Ok(false); }
    if !dry_run {
        std::fs::write(file_path, converted)?;
    }
    Ok(true)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_frontmatter_verbatim_toml_and_yaml() {
        let toml_doc = "+++\ntitle = \"अग्निमीळे\"\nunicode_script = \"devanagari\"\n\n+++\nअ॒ग्निमी॑ळे।\n";
        let (fm, body) = split_frontmatter_verbatim(toml_doc);
        assert_eq!(fm, "+++\ntitle = \"अग्निमीळे\"\nunicode_script = \"devanagari\"\n\n+++\n");
        assert_eq!(body, "अ॒ग्निमी॑ळे।\n");

        let yaml_doc = "---\ntitle: या राका\n---\n\nया राका।\n";
        let (fm_y, body_y) = split_frontmatter_verbatim(yaml_doc);
        assert_eq!(fm_y, "---\ntitle: या राका\n---\n");
        assert_eq!(body_y, "\nया राका।\n");

        let (fm2, body2) = split_frontmatter_verbatim("अ॒ग्निः\n");
        assert_eq!(fm2, "");
        assert_eq!(body2, "अ॒ग्निः\n");
    }

    #[test]
    fn test_to_us_accents_markdown_preserves_frontmatter_js_includes_and_tags() {
        let src = "+++\ntitle = \"०१ ध्रुव\"\n\n+++\n## शीर्षकम्\n\n<details open><summary>विश्वास-प्रस्तुतिः</summary>\nअ॒ग्निमी॑ळे  \n</details>\n\n<div class=\"js_include\" unfilled url=\"/repo/nested.md\">\n<div class=\"inner\">अ॒ग्निमी॑ळे</div>\n</div>\n\nअन्ते `अ॒ग्निः` इति।\n";
        let out = to_us_accents_markdown(src, DEFAULT_US_PAUSES, false, DEFAULT_SKIP_PATTERN);
        assert!(out.starts_with("+++\ntitle = \"०१ ध्रुव\"\n\n+++\n## शीर्षकम्\n\n"));
        assert!(out.contains("<details open><summary>विश्वास-प्रस्तुतिः</summary>\nअग्नि᳓मीळे  \n</details>"));
        assert!(out.contains("<div class=\"js_include\" unfilled url=\"/repo/nested.md\">\n<div class=\"inner\">अ॒ग्निमी॑ळे</div>\n</div>"));
        assert!(out.contains("अन्ते `अ॒ग्निः` इति।"));
        assert_eq!(to_us_accents_markdown(&out, DEFAULT_US_PAUSES, false, DEFAULT_SKIP_PATTERN), out);
    }

    #[test]
    fn test_to_us_accents_markdown_atharva_and_wrapped_padas() {
        let av_doc = "+++\ntitle = \"०१ शं नो देवीरभिष्टये\"\n+++\nशं नो॑ दे॒वीर॒भिष्ट॑य॒ आपो॑ भवन्तु पी॒तये॑ ।\nय॒ज्ञं या᳡मा॑हु॒र्भुव॑नस्य ।\nअ॒भि प्रेहि॑१॒ वाजि॑नि ओ३म् ।\n";
        let out = to_us_accents_markdown(av_doc, DEFAULT_US_PAUSES, false, DEFAULT_SKIP_PATTERN);
        assert!(out.contains("शं᳓ नो देवी᳓रभि᳓ष्टय आ᳓पो भवन्तु पीत᳓ये ।"));
        assert!(out.contains("यज्ञं᳓ या᳙माहुर्भु᳓वनस्य ।"));
        assert!(out.contains("अभि᳓ प्रे᳓हि᳙ वा᳓जिनि ओ३म् ।\n"));

        let wrapped = "+++\ntitle = \"पादाः\"\n+++\nइषे त्वा\nऊर्जे त्वा॑ ।\n\nअत्र अन्या टिप्पनी।\n";
        let out_wrapped = to_us_accents_markdown(wrapped, r"[।॥,;]+", false, DEFAULT_SKIP_PATTERN);
        assert!(out_wrapped.contains("इ᳓षे᳓ त्वा᳓\nऊ᳓र्जे᳓ त्वा ।"));
        assert!(out_wrapped.contains("\nअत्र अन्या टिप्पनी।\n"));
    }

    #[test]
    fn test_dependent_to_us_preserving_handles_av_svarita() {
        let mixed = "या᳓ या᳡मा॑हुः";
        let converted = dependent_to_us_preserving(mixed, DEFAULT_US_PAUSES, DEFAULT_SKIP_PATTERN);
        assert_eq!(converted, "या᳓ या᳙माहुः");
        let converted2 = dependent_to_us_preserving("या᳡मा॑हुः", DEFAULT_US_PAUSES, DEFAULT_SKIP_PATTERN);
        assert_eq!(converted2, "या᳙माहुः");
    }
}

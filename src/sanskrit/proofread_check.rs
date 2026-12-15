//! Mechanical proofread checks for Sanskrit Markdown files, extracted from the
//! dyuganga (द्युमत्स्याः) PR-review workflow: footnote definition/reference
//! integrity, `[[P…]]` page-marker sequence and placement, unresolved
//! `[[OLD|NEW]]` suggestion markup, and junk lines. Pure text logic; all
//! checks are advisory (loaders/reviewers decide which issues block merging).

use std::collections::{HashMap, HashSet};
use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofreadIssue {
    pub kind: String,
    pub line: usize,
    pub message: String,
}

fn issue(kind: &str, line: usize, message: String) -> ProofreadIssue {
    ProofreadIssue { kind: kind.to_string(), line, message }
}

fn footnote_def_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\[\^([^\]]+)\]:").unwrap())
}
fn page_marker_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[\[(P\d+)\]\]").unwrap())
}
fn suggestion_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[\[[^\]]*\|[^\]]*\]\]").unwrap())
}

/// Collect `(label, line)` for `[^label]` references (a following `:` marks a
/// definition, which is not counted as a reference).
fn footnote_refs(text: &str) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let mut rest = line;
        while let Some(pos) = rest.find("[^") {
            let after = &rest[pos + 2..];
            if let Some(end) = after.find(']') {
                let label = &after[..end];
                if after[end + 1..].starts_with(':') {
                    // definition marker, not a reference
                } else if !label.is_empty() {
                    out.push((label.to_string(), idx + 1));
                }
                rest = &after[end + 1..];
            } else {
                break;
            }
        }
    }
    out
}

/// Footnote integrity: duplicate definitions, dangling references (reference
/// with no definition), and definitions never referenced.
pub fn check_footnotes(text: &str) -> Vec<ProofreadIssue> {
    let def_re = footnote_def_re();
    let mut issues = Vec::new();
    let mut first_def_line: HashMap<String, usize> = HashMap::new();
    let mut defs: Vec<(String, usize)> = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        if let Some(caps) = def_re.captures(line) {
            let label = caps[1].to_string();
            let lineno = idx + 1;
            if let Some(&first) = first_def_line.get(&label) {
                issues.push(issue(
                    "duplicate_footnote_definition",
                    lineno,
                    format!("footnote label '{label}' redefined (first defined at line {first})"),
                ));
            } else {
                first_def_line.insert(label.clone(), lineno);
            }
            defs.push((label, lineno));
        }
    }
    let refs = footnote_refs(text);
    let defined: HashSet<&str> = defs.iter().map(|(l, _)| l.as_str()).collect();
    let referenced: HashSet<&str> = refs.iter().map(|(l, _)| l.as_str()).collect();
    for (label, lineno) in &refs {
        if !defined.contains(label.as_str()) {
            issues.push(issue(
                "dangling_footnote_ref",
                *lineno,
                format!("footnote reference '{label}' has no definition"),
            ));
        }
    }
    for (label, lineno) in &defs {
        if !referenced.contains(label.as_str()) {
            issues.push(issue(
                "unused_footnote_definition",
                *lineno,
                format!("footnote definition '{label}' is never referenced"),
            ));
        }
    }
    issues
}

/// Page-marker integrity for `[[Pnn]]` leaf markers: duplicate labels,
/// out-of-order numbers, and standalone markers that split a sentence
/// (Preserving_page_numbers convention: markers belong at paragraph breaks).
pub fn check_page_markers(text: &str) -> Vec<ProofreadIssue> {
    let re = page_marker_re();
    let mut issues = Vec::new();
    let mut seen: HashMap<u32, usize> = HashMap::new();
    let mut max_seen: Option<u32> = None;
    let lines: Vec<&str> = text.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        let lineno = idx + 1;
        for caps in re.captures_iter(line) {
            let label = &caps[1];
            let num: u32 = label[1..].parse().unwrap_or(0);
            if let Some(&first) = seen.get(&num) {
                issues.push(issue(
                    "duplicate_page_marker",
                    lineno,
                    format!("page marker [[{label}]] already used at line {first}"),
                ));
            } else {
                seen.insert(num, lineno);
            }
            if let Some(mx) = max_seen {
                if num < mx {
                    issues.push(issue(
                        "page_marker_out_of_order",
                        lineno,
                        format!("page marker [[{label}]] out of order (after P{mx})"),
                    ));
                }
            }
            max_seen = Some(max_seen.map_or(num, |m| m.max(num)));
        }
        // Standalone marker splitting a sentence.
        let trimmed = line.trim();
        if re.is_match(trimmed) && re.find(trimmed).map_or(false, |m| m.as_str() == trimmed) {
            if let Some(prev) = lines[..idx].iter().rev().find(|l| !l.trim().is_empty()) {
                let prev_trim = prev.trim_end();
                if let Some(last) = prev_trim.chars().last() {
                    let terminal = matches!(last, '।' | '॥' | '.' | '?' | '!' | ':' | ')' | ']' | '"' | '”' | '*');
                    if !terminal {
                        issues.push(issue(
                            "page_marker_mid_sentence",
                            lineno,
                            format!("page marker at line {lineno} splits a sentence (previous line ends with '{last}')"),
                        ));
                    }
                }
            }
        }
    }
    issues
}

/// Unresolved `[[OLD|NEW]]` suggestion markup left in the text (e.g. machine
/// accent suggestions that were never accepted/rejected).
pub fn find_unresolved_suggestions(text: &str) -> Vec<ProofreadIssue> {
    let re = suggestion_re();
    let mut issues = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        for m in re.find_iter(line) {
            let shown: String = m.as_str().chars().take(80).collect();
            issues.push(issue(
                "unresolved_suggestion",
                idx + 1,
                format!("unresolved [[OLD|NEW]] markup: {shown}"),
            ));
        }
    }
    issues
}

/// Junk lines consisting solely of `""` (empty-quote OCR residue).
pub fn find_junk_lines(text: &str) -> Vec<ProofreadIssue> {
    let mut issues = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        if line.trim() == "\"\"" {
            issues.push(issue(
                "junk_line",
                idx + 1,
                "junk line consisting only of \"\"".to_string(),
            ));
        }
    }
    issues
}

/// 1-based inclusive `(start_line, end_line)` spans for every `<div class="js_include" ...>...</div>`
/// block in `text` (delegating span detection to `md_curation`).
pub fn js_include_line_ranges(text: &str) -> Vec<(usize, usize)> {
    let spans_char = md_curation::content_processor::details::common::get_js_include_spans(text);
    if spans_char.is_empty() {
        return Vec::new();
    }
    let mut char_to_byte: Vec<usize> = text.char_indices().map(|(b, _)| b).collect();
    char_to_byte.push(text.len());
    let mut line_starts: Vec<usize> = vec![0];
    for (b, ch) in text.char_indices() {
        if ch == '\n' {
            line_starts.push(b + 1);
        }
    }
    let byte_to_line = |byte: usize| -> usize {
        match line_starts.binary_search(&byte) {
            Ok(i) => i + 1,
            Err(i) => i,
        }
    };
    let mut out = Vec::new();
    for (cs, ce) in spans_char {
        if ce <= cs {
            continue;
        }
        let bs = *char_to_byte.get(cs).unwrap_or(&text.len());
        let be_excl = *char_to_byte.get(ce).unwrap_or(&text.len());
        let be_incl = be_excl.saturating_sub(1).max(bs);
        out.push((byte_to_line(bs), byte_to_line(be_incl)));
    }
    out
}

/// Flag modified 1-based line numbers that fall inside a `<div class="js_include" ...>...</div>`
/// block (changes should generally be made in the included file instead).
pub fn find_js_include_edits(text: &str, changed_lines: &[usize]) -> Vec<ProofreadIssue> {
    let ranges = js_include_line_ranges(text);
    if ranges.is_empty() || changed_lines.is_empty() {
        return Vec::new();
    }
    let mut sorted_lines: Vec<usize> = changed_lines.to_vec();
    sorted_lines.sort_unstable();
    sorted_lines.dedup();
    let mut issues = Vec::new();
    for ln in sorted_lines {
        if let Some((s, e)) = ranges.iter().find(|&&(s, e)| ln >= s && ln <= e) {
            issues.push(issue(
                "js_include_edit",
                ln,
                format!("line {ln} edited inside js_include block (lines {s}..{e}); edit the included file instead"),
            ));
        }
    }
    issues
}

/// All proofread checks combined, sorted by (line, kind).
pub fn check_markdown(text: &str) -> Vec<ProofreadIssue> {
    let mut all = Vec::new();
    all.extend(check_footnotes(text));
    all.extend(check_page_markers(text));
    all.extend(find_unresolved_suggestions(text));
    all.extend(find_junk_lines(text));
    all.sort_by(|a, b| (a.line, &a.kind).cmp(&(b.line, &b.kind)));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(issues: &[ProofreadIssue]) -> Vec<&str> {
        issues.iter().map(|i| i.kind.as_str()).collect()
    }

    #[test]
    fn footnote_duplicate_dangling_unused() {
        let text = "word[^a] and other[^b].\n\n[^a]: first\n[^a]: second\n[^c]: unused\n";
        let issues = check_footnotes(text);
        assert_eq!(
            kinds(&issues),
            vec![
                "duplicate_footnote_definition",
                "dangling_footnote_ref",
                "unused_footnote_definition"
            ]
        );
        assert_eq!(issues[0].line, 4);
        assert_eq!(issues[1].line, 1);
        assert_eq!(issues[2].line, 5);
    }

    #[test]
    fn page_markers_duplicate_order_mid_sentence() {
        let text = "First sentence.\n\n[[P10]]\n\nmid sentence continues\n[[P12]]\n\n[[P11]]\n\n[[P12]]\n";
        let issues = check_page_markers(text);
        assert!(kinds(&issues).contains(&"page_marker_mid_sentence"));
        assert!(kinds(&issues).contains(&"page_marker_out_of_order"));
        assert!(kinds(&issues).contains(&"duplicate_page_marker"));
    }

    #[test]
    fn page_marker_at_paragraph_break_ok() {
        let text = "End of para.\n\n[[P10]]\n\nNext para starts.\n";
        assert!(check_page_markers(text).is_empty());
    }

    #[test]
    fn unresolved_and_junk() {
        let text = "clean line\n[[old|new]] here\n\"\"\n";
        let u = find_unresolved_suggestions(text);
        assert_eq!(u.len(), 1);
        assert_eq!(u[0].line, 2);
        let j = find_junk_lines(text);
        assert_eq!(j.len(), 1);
        assert_eq!(j[0].line, 3);
    }

    #[test]
    fn clean_text_no_issues() {
        let text = "# Heading\n\nText with footnote[^a].\n\n[[P10]]\n\n[^a]: note\n";
        // [[P10]] follows a non-terminal line here only in the sense that the
        // footnote line itself is a definition; ensure no footnote issues.
        let fs = check_footnotes(text);
        assert!(fs.is_empty(), "{fs:?}");
    }

    #[test]
    fn check_markdown_sorted() {
        let text = "\"\"\n[[old|new]]\nword[^x]\n";
        let issues = check_markdown(text);
        let lines: Vec<usize> = issues.iter().map(|i| i.line).collect();
        let mut sorted = lines.clone();
        sorted.sort();
        assert_eq!(lines, sorted);
        assert!(issues.len() >= 3);
    }

    #[test]
    fn js_include_edits_flagged() {
        let text = "before\n<div class=\"js_include\" url=\"/a/b.md\">\n<div>inner संस्कृत</div>\n</div>\nafter\n";
        let ranges = js_include_line_ranges(text);
        assert_eq!(ranges, vec![(2, 4)]);
        let issues = find_js_include_edits(text, &[1, 3, 5]);
        assert_eq!(kinds(&issues), vec!["js_include_edit"]);
        assert_eq!(issues[0].line, 3);
    }
}

//! Pure text helpers for `doc_curation.scraping.misc_sites.koil`.
//! Network/pandoc/BS4-heavy parsing stays in Python.

use fancy_regex::Regex;

fn re_replace(s: &str, pat: &str, rep: &str) -> String {
    Regex::new(pat).unwrap().replace_all(s, rep).to_string()
}
fn re_replace_fn(s: &str, pat: &str, f: impl Fn(&fancy_regex::Captures) -> String) -> String {
    Regex::new(pat).unwrap().replace_all(s, |caps: &fancy_regex::Captures| f(caps)).to_string()
}
fn re_is_match(s: &str, pat: &str) -> bool {
    Regex::new(pat).map(|r| r.is_match(s).unwrap_or(false)).unwrap_or(false)
}
fn re_find(s: &str, pat: &str) -> Option<(usize, usize)> {
    let re = Regex::new(pat).ok()?;
    let m = re.find(s).ok()??;
    Some((m.start(), m.end()))
}

pub fn unwrap_koyil_links_and_fake_newlines(text: &str) -> String {
    // 1. Drop image-wrapped or bare koyil/blogspot banner images
    let mut t = re_replace(text, r"\[!\[[^\]]*\]\([^)\n]+\)\]\([^)\n]+\)\s*", "");
    t = re_replace(&t, r"!\[[^\]]*\]\([^)\n]+\)\s*", "");

    // 2. Unwrap [text](https?://...koyil.org...) links
    let koyil_link_pat = r"\[([^\[\]]+)\]\((?:https?:/+)?[^()\s]*koyil\.org[^()]*\)";
    loop {
        if !re_is_match(&t, koyil_link_pat) { break; }
        t = re_replace_fn(&t, koyil_link_pat, |caps| {
            let inner = caps.get(1).map(|m| m.as_str()).unwrap_or("");
            re_replace(inner, r"\s*\n\s*", " ")
        });
    }

    let raw_lines: Vec<&str> = t.split('\n').collect();
    let mut trimmed: Vec<String> = Vec::new();
    let footer_start = r"^(?i)(?:In the next article|We shall (?:next consider|move on to)|adiy[eE]n\s+(?:sarathy|ramanuja|krishNa)|अडिये[न्ऩ]्\s+[^\n]*रामा[नऩ]ुज|அடியேன்|ಅಡಿಯೇನ್|అడియేన్|वलैत्तळम्\s*[–-]\s*<?https?://|(?:मूल|मूलमु|स्रोत|आधार|Source)\s*[-–:]\s*<?https?://|पॊंदुपरिचिन\s+स्थानमु|आर्कैव्\s+माडलागिदॆ|archived in |pramEyam \(goal\)|प्रमेय[मं]ु?\s*\()";
    for (idx_ln, ln) in raw_lines.iter().enumerate() {
        let s = ln.trim();
        if re_is_match(s, footer_start) {
            let tail_end = std::cmp::min(raw_lines.len(), idx_ln + 8);
            let tail_w = raw_lines[idx_ln + 1..tail_end].join("\n");
            let tail_ws = tail_w.trim();
            let has_koyilish = re_is_match(&tail_w, r"(?i)koyil\.org|archived in|pramEyam|वलैत्तळम्|प्रमेय|வலைத்தளம்|ப்ரமேயம்|ಪ್ರಮೇಯ|ప్రమేయ");
            let starts_next = re_is_match(s, r"(?i)^(?:In the next article|We shall )");
            if tail_ws.is_empty() || has_koyilish || starts_next {
                break;
            }
            continue;
        }
        trimmed.push((*ln).to_string());
    }

    t = re_replace(&trimmed.join("\n"), r"\s*<?(?:https?:/+)?[^\s>()\[\]]*koyil\.org[^\s>()\[\]]*>?", "");

    // Clean split bold spans like "**Highlights from ****piLLAn****‘s**" or stray "**  **"
    t = re_replace(&t, r"\*\*(\s*)\*\*", "$1");

    // Clean trailing spaces inside bold headings like "**Highlights ...  **"
    t = re_replace(&t, r"(?m)^(\*\*[^*\n]+?)\s+(\*\*)\s*$", "$1$2");

    // Unwrap fake newlines
    let mut out: Vec<String> = Vec::new();
    let block_start_re = r"^\s*(?:#{1,6}\s|[-*+]\s|\d+[.)]\s|>\s|</?details\b|---+$|\*\*\*+$)";
    let bold_line_re = r"^\*\*[^\n]+\*\*\s*$";
    for ln in t.split('\n') {
        if out.is_empty() {
            out.push(ln.to_string());
            continue;
        }
        let prev = out.last().cloned().unwrap_or_default();
        if ln.trim().is_empty() || prev.trim().is_empty() {
            out.push(ln.to_string());
            continue;
        }
        if prev.ends_with("  ") {
            out.push(ln.to_string());
            continue;
        }
        if re_is_match(ln, block_start_re) || re_is_match(ln.trim(), bold_line_re) || re_is_match(prev.trim(), bold_line_re) {
            out.push(ln.to_string());
            continue;
        }
        let merged = prev.trim_end().to_string() + " " + ln.trim_start();
        *out.last_mut().unwrap() = merged;
    }

    let res = out.join("\n").trim().to_string();
    re_replace(&res, r"\n{3,}", "\n\n")
}

pub fn clean_koyil_markdown(md: &str, convert_headings_to_bold: bool) -> String {
    let lines: Vec<&str> = md.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    for (idx, ln) in lines.iter().enumerate() {
        let s = ln.trim();
        if re_is_match(s, r"(?i)^(?:SrI:|srI:|श्री:|ஸ்ரீ:|ಶ್ರೀ:|శ్రీ:)\s*(?:SrImathE|srImathE|श्रीमते|ஸ்ரீமதே|ಶ್ರೀಮತೇ|శ్రీమతే|$)") { continue; }
        if re_is_match(s, r"(?i)^(?:srImathE|SrImathE|srImadh|SrImadh)\s+") && s.to_lowercase().contains("nama:") { continue; }
        if ["Previous", "Next", "Full Series", "iraNdAm Ayiram", "mudhalAyiram", "periyAzhwAr thirumozhi"].contains(&s) { continue; }
        if s.starts_with("[Full series]") || s.starts_with("[kOyil thiruvA") || s.starts_with("[कोयिल तिरुवाय्") || s.starts_with("[கோயில் திருவாய்") || s.starts_with("[ಕೋಯಿಲ್") || s.starts_with("[కోయిల్") || s.starts_with("[\\<\\<") || s.starts_with("[<<") || s.starts_with("[Previous Article]") || s.starts_with("[Next Article]") || s.starts_with("[Audio]") || s.starts_with("[Previous]") || s.starts_with("[Next]") { continue; }
        if re_is_match(s, r"^#{1,4}\s+\[Listen\]") || re_is_match(s, r"^\[Listen\]\(http") { continue; }
        if re_is_match(s, r"^#*\s*\[?\s*(?:<<|\<\<|\\<\\<)\s*[\d.]+\s*[–-]") { continue; }
        if re_is_match(s, r"(?i)^(?:In the next article|We shall (?:next consider|move on to))\b") { break; }
        if re_is_match(s, r"(?i)^(?:adiy[eE]n\s+(?:sarathy|krishNa|rAmAnuja|ramanuja)|अडियेन्|அடியேன்|ಅಡಿಯೇನ್|అడియేన్)\b") {
            let tail_end = std::cmp::min(lines.len(), idx + 8);
            let tail_window = lines[idx + 1..tail_end].join("\n");
            if tail_window.trim().is_empty() || re_is_match(&tail_window, r"(?i)koyil\.org|archived in|pramEyam|वलैत्तळम्|प्रमेय|வலைத்தளம்|ப்ரமேயம்|ಪ್ರಮೇಯ|ప్రమేయ") {
                break;
            }
            continue;
        }
        if s.starts_with("archived in ") || s.starts_with("pramEyam (goal)") || s.starts_with("Source: ") || s.starts_with("periyAzhwAr thirumozhi") || s.starts_with("[periyAzhwAr thirumozhi]") || s.starts_with("[periya thirumozhi]") {
            if s.starts_with("[periyAzhwAr thirumozhi]") || s.starts_with("[periya thirumozhi]") { continue; }
            if s == "periyAzhwAr thirumozhi" { continue; }
            break;
        }
        if re_is_match(s, r"^(?:https://divyaprabandham\.koyil\.org/|<https://divyaprabandham\.koyil\.org/|Source\s*[-–:])") { continue; }
        if re_is_match(s, r"^\[?!\[[^\]]*\]\(https?://[^)]+\)(?:\]\([^)]+\))?$") { continue; }
        if convert_headings_to_bold {
            if let Some(caps) = Regex::new(r"^#{1,6}(?:\s+(.*))?$").unwrap().captures(s).ok().flatten() {
                let htxt = caps.get(1).map(|m| m.as_str()).unwrap_or("").trim().to_string();
                if htxt.is_empty() || htxt == "Listen" { continue; }
                let mut htxt2 = htxt.clone();
                if !(htxt2.starts_with("**") && htxt2.ends_with("**")) {
                    let inner = htxt2.trim_matches('*').to_string();
                    htxt2 = format!("**{}**", inner);
                }
                out.push(htxt2);
                continue;
            }
        }
        out.push((*ln).to_string());
    }
    let res = out.join("\n").trim().to_string();
    unwrap_koyil_links_and_fake_newlines(&res)
}

pub fn strip_nav_bullets_from_centum_or_decad(md: &str) -> String {
    let lines: Vec<&str> = md.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    let mut i: usize = 0;
    while i < lines.len() {
        let ln = lines[i];
        let s = ln.trim();
        if s.starts_with("- ") && (s.contains("divyaprabandham.koyil.org") || s.to_lowercase().contains("e-book")) {
            let rest: Vec<&str> = lines[i..].iter().map(|r| r.trim()).filter(|r| !r.is_empty()).collect();
            let all_nav = rest.iter().all(|r| r.starts_with("- ") || r.starts_with("(e-book") || r.starts_with('[') || r.contains("http") || r.ends_with(')'));
            if all_nav {
                break;
            }
        }
        if re_is_match(s, r"(?i)^(?:Listen to|Audio:|e-book\s*[-–:])") {
            i += 1;
            continue;
        }
        out.push(ln.to_string());
        i += 1;
    }
    out.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unwrap_and_clean() {
        let raw = "SrI: SrImathE SatakOpAya nama: SrImathE rAmAnujAya nama: SrImath varavaramunayE nama:\n\n[Full series](https://divyaprabandham.koyil.org/?page_id=23) >> [First Centum](https://divyaprabandham.koyil.org/?p=1874)\n\n### Highlights from [piLLAn](http://acharyas.koyil.org/pillan/)  \n\n- In the 1st pAsuram,\n  [bhagavAn](https://granthams.koyil.org/iswara/)\n  is praised.\n\nuyarvu – greatness  \naRa – non-existing\n\n### [Listen](http://yourlisten.com/foo)\n\nIn the next article we will enjoy the next pAsuram.\n\nadiyen sarathy ramanuja dasan\n";
        let cleaned = clean_koyil_markdown(raw, true);
        assert!(!cleaned.contains("SrI:"));
        assert!(!cleaned.contains("[Full series]"));
        assert!(!cleaned.contains("koyil.org"));
        assert!(!cleaned.contains("Listen"));
        assert!(!cleaned.contains("adiyen"));
        assert!(cleaned.contains("**Highlights from piLLAn**"));
        assert!(cleaned.contains("SrIman nArAyaNan and nammAzhwAr") == false); // not in this input
    }
}

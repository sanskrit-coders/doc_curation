//! Extract Sāyaṇa / Bhaṭṭa-Bhāskara viniyoga from Taittirīya commentary blocks
//! ported from `doc_curation_projects/veda/yajuH/taittiriiyam/viniyoga.py`.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use md_curation::charmap::CharMap;
use md_curation::content_processor::details::common::parse_details;
use md_curation::content_processor::include::seeker;
use md_curation::file::MdFile;
use regex::Regex;

const NON_VINIYOGA_AHA: &[&str] = &[
    "विशेषणमाह",
    "दृष्टान्तमाह",
    "हेतुमाह",
    "अर्थमाह",
    "फलमाह",
    "तात्पर्यमाह",
    "उत्तरमाह",
    "किमित्याह",
];

const BAD_BEFORE_DASH: &[&str] = &[
    "यद्वा", "अथवा", "किञ्च", "किं च", "किंच", "किं बहुना", "अन्य आह", "केचित्",
    "इत्याह", "अर्थाः", "मित्यत्र", "इति वक्तव्ये", "पा.सू.", "उ.सू.", "तै.ब्रा.",
    "तदेवाह", "कस्माद", "कथमित्याह", "अत्रेदमुक्तम्", "सङ्गतिः", "उच्यते -", "मन्त्रार्थस्तु",
    "तत्राह", "विशेष्यते", "परोक्षम् उच्यते", "इति चेत्", "चेत्", "यथा", "यथोक्तम्", "उच्यते", "**",
    "अत्र ब्राह्मणम्", "ब्राह्मणं च भवति", "गतम् ।", "प्रत्यक्षेणाह",
    "महानुभावत्वमाह", "विधानार्थमाह", "भवतीत्याह", "दार्ष्टान्तिकः",
    "विधत्ते", "प्रशंसति",
];

fn re_pratika_part() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"(?:इति|[ेिी]ति|इत्य|त्याद|इत्माद|डति|गायत्र|त्रिष्टु|जगत|अनुष्टु|बृहत|पङ्क्त|उष्णि|विरा|शक्वर|अत्यष्ट|द्विपद|त्रिपद|चतुष्पद|एकपद|पञ्चपद|पाद|अर्धर्च|मन्त्र|अनुवाक|ऋग्भिः|भिः\s*$|व्याख्यात|निगद|ब्राह्मण|पुरोनुवाक्य|याज्य|सामिधेन|होम|यजु)",
        )
        .unwrap()
    })
}

fn re_viniyoga_verb() -> &'static fancy_regex::Regex {
    static R: OnceLock<fancy_regex::Regex> = OnceLock::new();
    R.get_or_init(|| {
        fancy_regex::Regex::new(
            r"(?:जुहोति|जुहुयात्|जपति|जपेत्|आदधाति|उपदधाति|उपतिष्ठते|अभिमन्त्रयते|अनुमन्त्रयते|आलभते|आलभेत|अभिमृशति|अभिमृशेत्|अभिजिघ्रति|अवजिघ्रति|प्रयच्छति|प्रतिगृह्णाति|गृह्णाति|निर्वपति|निर्वपेत्|अवद्यति|अवसिञ्चति|अभिषिञ्चति|प्रोक्षति|मार्जयन्ते|मार्जयति|वाचयति|ब्रूयात्|आह|पठति|विधत्ते|विनियुङ्क्ते|दर्शयति|उच्यते|उच्यन्ते|व्याख्यास्यते|प्रस्तौति|करोति|कुर्यात्|भवन्ति|स्तौति|यजति|यजेत|ददाति|दद्यात्|(?<!प्रति)बध्नाति|मुञ्चति|विमुञ्चति|संमार्ष्टि|नयति|हरति|सादयति|प्रतितपति|अभिदधाति|उपाकरोति|अन्वाह|उत्सृजति|प्रसर्पति|अवेक्षते|ईक्षते|संवेशयति|उच्छ्रयति|मिनोति|छिनत्ति|वृश्चति|कल्पः|ब्राह्मणम्|पुरोनुवाक्या|याज्या|याज्यानुवाक्या|सामिधेन्यः|होमाः|मन्त्राः|यजुः|यजूँषि|ऋचः|ऋचौ|अनुवाक|उत्तरस्यां श्रोण्यां|उत्तरे\s*ऽ?ंसे)",
        )
        .unwrap()
    })
}

pub fn extract_sayana_viniyoga(body_lines: &[String]) -> (Option<String>, Vec<String>) {
    let mut start = 0usize;
    while start < body_lines.len() && body_lines[start].trim().is_empty() {
        start += 1;
    }
    if start >= body_lines.len() {
        return (None, body_lines.to_vec());
    }

    let re_say1 = Regex::new(
        r"((?:पुरोनुवाक्याम्|याज्याम्|मन्त्रम्|मन्त्रान्|ऋचम्|यजुर्|शेषम्)\s+(?:आह|पठति)|माहः|माह|गाह|नाह|मृचं\s+पठति)(?:\s|[—–-])",
    )
    .unwrap();
    let re_say2 = Regex::new(
        r"(प्रतीक[ंे]\s+दशंयति|प्रतीक[ंे]\s+दर्शय[तप]ि|प्रतीकानि\s+दर्शय[तप]ि|मन्त्रं\s+विनियुङ्क्ते)",
    )
    .unwrap();
    let re_ord = Regex::new(r"^(प्रथमा|द्वितीया|तृतीया|चतुर्थी|पञ्चमी|षष्ठी|सप्तमी|अष्टमी|नवमी|दशमी)\b").unwrap();

    let mut marker_index = None;
    let mut marker = String::new();
    let mut marker_pos: isize = -1;
    let lim = body_lines.len().min(start + 9);
    for idx in start..lim {
        let line = &body_lines[idx];
        if idx > start {
            if line.trim_start().starts_with('-') {
                break;
            }
            let prev_text = body_lines[start..idx].join(" ");
            if !["अनुवाक", "कल्पः", "कल्पे", "प्रथमेनुवाके", "अथ ", "तत्र आदौ"]
                .iter()
                .any(|k| prev_text.contains(k))
            {
                break;
            }
        }
        if NON_VINIYOGA_AHA.iter().any(|b| line.contains(b)) {
            continue;
        }
        if let Some(m) = re_say1.find(line) {
            let before = &line[..m.start()];
            if !before.contains('।')
                || before.contains("कल्प")
                || before.contains("अनुवाक")
                || before.contains("तत्र ")
            {
                marker_index = Some(idx);
                marker = re_say1.captures(line).unwrap()[1].to_string();
                marker_pos = m.start() as isize;
                break;
            }
        }
        if let Some(m) = re_say2.find(line) {
            let before = &line[..m.start()];
            if !before.contains('।')
                || before.contains("कल्प")
                || before.contains("अनुवाक")
                || before.contains("हवींष्य्")
            {
                marker_index = Some(idx);
                marker = re_say2.captures(line).unwrap()[1].to_string();
                marker_pos = m.start() as isize;
                break;
            }
        }
        if line.contains("पाठस्तु") && !line.contains("कल्पः") && !line.contains("हे ") && !line.contains('!') {
            let p_pos = line.find("पाठस्तु").unwrap();
            let before = &line[..p_pos];
            if (idx > start || !before.trim().is_empty())
                && (!before.contains('।') || before.contains("कल्प") || before.contains("अनुवाक"))
            {
                marker_index = Some(idx);
                marker = "पाठस्तु".to_string();
                marker_pos = p_pos as isize;
                break;
            }
        }
    }

    if marker_index.is_none() {
        for idx in start..body_lines.len().min(start + 7) {
            if idx > start {
                let prev_text = body_lines[start..idx].join(" ");
                if !["अनुवाक", "अथ ", "तत्र "].iter().any(|k| prev_text.contains(k)) {
                    break;
                }
            }
            if body_lines[idx].contains("कल्पः") || body_lines[idx].contains("इति कल्पे") {
                let k_pos = body_lines[idx].find("कल्प").unwrap();
                let before = &body_lines[idx][..k_pos];
                if !before.contains('।') || before.split_whitespace().count() <= 5 || before.contains("अनुवाक") {
                    marker_index = Some(idx);
                    marker = "कल्पः".to_string();
                    marker_pos = k_pos as isize;
                    break;
                }
            }
        }
    }

    if marker_index.is_none() {
        let first_line = body_lines[start].trim();
        if (first_line.starts_with('(') && first_line.contains("अनुवाक"))
            || (re_ord.is_match(first_line) && Regex::new(r"[—–-]").unwrap().is_match(first_line))
        {
            marker_index = Some(start);
        } else {
            return (None, body_lines.to_vec());
        }
    }

    let m_idx = marker_index.unwrap();
    let mut end_index = m_idx;
    let mut danda_index: Option<usize> = None;

    if marker == "कल्पः" {
        let mp = marker_pos.max(0) as usize;
        let re_q = Regex::new(r#"["”’']\s*इति\s*।"#).unwrap();
        if let Some(m) = re_q.find(&body_lines[m_idx][mp..]) {
            danda_index = Some(mp + m.end() - '।'.len_utf8());
        } else if m_idx + 1 < body_lines.len() {
            if let Some(m2) = re_q.find(&body_lines[m_idx + 1]) {
                end_index = m_idx + 1;
                danda_index = Some(m2.end() - '।'.len_utf8());
            } else if let Some(d) = body_lines[m_idx][mp..].find('।') {
                danda_index = Some(mp + d);
            } else if let Some(d2) = body_lines[m_idx + 1].find('।') {
                end_index = m_idx + 1;
                danda_index = Some(d2);
            }
        } else if let Some(d) = body_lines[m_idx][mp..].find('।') {
            danda_index = Some(mp + d);
        }
        if end_index + 1 < body_lines.len() && body_lines[end_index + 1].contains("पाठस्तु") {
            let pp = body_lines[end_index + 1].find("पाठस्तु").unwrap();
            if let Some(pd) = body_lines[end_index + 1][pp..].find('।') {
                end_index += 1;
                danda_index = Some(pp + pd);
            }
        }
    } else {
        if marker_pos >= 0 {
            let mp = marker_pos as usize;
            danda_index = body_lines[m_idx][mp..].find('।').map(|d| mp + d);
            if danda_index.is_none() {
                if let Some(dd) = body_lines[m_idx][mp..].find('॥') {
                    let slice = &body_lines[m_idx][mp..mp + dd];
                    if marker.contains("दर्शय") || slice.contains("व्याख्यात") {
                        danda_index = Some(mp + dd);
                    }
                }
            }
        } else {
            danda_index = body_lines[m_idx].find('।');
        }
        if let (Some(di), true) = (danda_index, marker.contains("दर्शयति") || marker.contains("दशंयति") || marker.contains("विनियुङ्क्ते")) {
            let after = &body_lines[end_index][di + '।'.len_utf8()..];
            let re_ex = Regex::new(r"^(\s*[^।]*इति\s+(?:पुरोनुवाक्या|याज्या)\s*।(?:\s*एतच्चोभयं[^।]*व्याख्यातम्\s*।)?)").unwrap();
            if let Some(m) = re_ex.find(after) {
                danda_index = Some(di + m.end());
            }
        }
    }

    let Some(di) = danda_index else {
        return (None, body_lines.to_vec());
    };
    if end_index - start > 9 {
        return (None, body_lines.to_vec());
    }
    let ch_len = body_lines[end_index][di..]
        .chars()
        .next()
        .map(|c| c.len_utf8())
        .unwrap_or(0);
    let prefix = body_lines[end_index][..di + ch_len].to_string();
    let remainder = body_lines[end_index][di + ch_len..].trim_start().to_string();
    let mut segment: Vec<String> = body_lines[start..end_index].to_vec();
    segment.push(prefix);
    let mut remaining: Vec<String> = body_lines[..start].to_vec();
    if !remainder.is_empty() {
        remaining.push(remainder);
    }
    remaining.extend_from_slice(&body_lines[end_index + 1..]);
    (Some(segment.join("\n").trim_matches('\n').to_string()), remaining)
}

pub fn extract_bhaskara_viniyoga(body_lines: &[String]) -> (Option<String>, Vec<String>) {
    let mut start = 0usize;
    while start < body_lines.len() && body_lines[start].trim().is_empty() {
        start += 1;
    }
    if start >= body_lines.len() {
        return (None, body_lines.to_vec());
    }
    let end_w = body_lines.len().min(start + 8);
    let window = &body_lines[start..end_w];
    let joined = window.join("\n");

    if let Some(dm) = Regex::new(r"\s+[—–-]\s+").unwrap().find(&joined) {
        let before_dash = joined[..dm.start()].trim();
        let after_dash = &joined[dm.end()..];
        let valid_before = (!before_dash.contains('॥')
            || before_dash.contains("अतः पर")
            || before_dash.contains("समाप्तमनुवाक"))
            && !BAD_BEFORE_DASH.iter().any(|b| before_dash.contains(b))
            && (!before_dash.contains('।')
                || ["(SB)", "अतः पर", "अतःपर", "अनुवाक", "ब्राह्मणम्", "सूक्त", "कल्प"]
                    .iter()
                    .any(|k| before_dash.contains(k)));
        if valid_before {
            if let Some(dd_pos) = after_dash.find('॥') {
                if dd_pos < 220 {
                    let pratika = after_dash[..dd_pos].trim();
                    if !pratika.contains(" - ")
                        && !pratika.contains('\n')
                        && !pratika.contains('।')
                        && pratika.split_whitespace().count() <= 12
                        && !Regex::new(r"(?:आह|माह|नाह|गाह|दर्शयति|उच्यते|अभिधीयते)$")
                            .unwrap()
                            .is_match(before_dash)
                        && re_pratika_part().is_match(pratika)
                        && !pratika.contains("हे ")
                    {
                        let mut end_pos = dm.end() + dd_pos + '॥'.len_utf8();
                        if let Some(m) = Regex::new(r"^\*{1,2}").unwrap().find(&joined[end_pos..]) {
                            end_pos += m.end();
                        }
                        let vin = joined[..end_pos].trim().to_string();
                        let rem_t = joined[end_pos..].trim_start_matches([' ', '\t']);
                        let rem_t = rem_t.strip_prefix('\n').unwrap_or(rem_t);
                        let mut rem_lines: Vec<String> = if rem_t.is_empty() {
                            Vec::new()
                        } else {
                            rem_t.split('\n').map(str::to_string).collect()
                        };
                        rem_lines.extend_from_slice(&body_lines[end_w..]);
                        return (Some(vin), rem_lines);
                    }
                }
            }
            if let Some(d_pos) = after_dash.find('।') {
                if d_pos < 180 {
                    let pratika = after_dash[..d_pos].trim();
                    if re_pratika_part().is_match(pratika)
                        && !pratika.contains("हे ")
                        && !pratika.contains(" - ")
                        && !pratika.contains('\n')
                        && pratika.split_whitespace().count() <= 10
                    {
                        let mut end_pos = dm.end() + d_pos + '।'.len_utf8();
                        if let Some(m) = Regex::new(r"^\*{1,2}").unwrap().find(&joined[end_pos..]) {
                            end_pos += m.end();
                        }
                        let vin = joined[..end_pos].trim().to_string();
                        let rem_t = joined[end_pos..].trim_start_matches([' ', '\t']);
                        let rem_t = rem_t.strip_prefix('\n').unwrap_or(rem_t);
                        let mut rem_lines: Vec<String> = if rem_t.is_empty() {
                            Vec::new()
                        } else {
                            rem_t.split('\n').map(str::to_string).collect()
                        };
                        rem_lines.extend_from_slice(&body_lines[end_w..]);
                        return (Some(vin), rem_lines);
                    }
                }
            }
            if re_viniyoga_verb().is_match(before_dash).unwrap_or(false) && before_dash.chars().count() < 250 {
                let end_pos = dm.end();
                let vin = joined[..end_pos].trim().to_string();
                let rem_t = joined[end_pos..].trim_start_matches([' ', '\t']);
                let rem_t = rem_t.strip_prefix('\n').unwrap_or(rem_t);
                let mut rem_lines: Vec<String> = if rem_t.is_empty() {
                    Vec::new()
                } else {
                    rem_t.split('\n').map(str::to_string).collect()
                };
                rem_lines.extend_from_slice(&body_lines[end_w..]);
                return (Some(vin), rem_lines);
            }
        }
    }
    (None, body_lines.to_vec())
}

pub fn extract_viniyoga(body_lines: &[String], commentary_label: &str) -> (Option<String>, Vec<String>) {
    if commentary_label == "भट्टभास्कर-टीका" {
        return extract_bhaskara_viniyoga(body_lines);
    }
    let (vin, rem) = extract_sayana_viniyoga(body_lines);
    if vin.is_none() {
        return extract_bhaskara_viniyoga(body_lines);
    }
    (vin, rem)
}

fn details_by_start_line(text: &str) -> HashMap<usize, (String, usize)> {
    let map = CharMap::new(text);
    let mut by_line = HashMap::new();
    for blk in parse_details(text, None, false, true, false, true).unwrap_or_default() {
        let bs = map.byte_index(blk.start);
        let be = map.byte_index(blk.end.saturating_sub(1).max(blk.start));
        let sl = text[..bs].bytes().filter(|&b| b == b'\n').count();
        let el = text[..be].bytes().filter(|&b| b == b'\n').count();
        by_line.entry(sl).or_insert((blk.title, el));
    }
    by_line
}

fn includes_by_start_line(text: &str) -> HashMap<usize, (String, String, usize)> {
    let map = CharMap::new(text);
    let mut by_line = HashMap::new();
    for blk in seeker::parse_js_includes(text, true, None, None, false, true).unwrap_or_default() {
        let bs = map.byte_index(blk.start);
        let be = map.byte_index(blk.end.saturating_sub(1).max(blk.start));
        let sl = text[..bs].bytes().filter(|&b| b == b'\n').count();
        let el = text[..be].bytes().filter(|&b| b == b'\n').count();
        by_line.entry(sl).or_insert((blk.open_tag, blk.url, el));
    }
    by_line
}

fn remove_empty_commentaries(lines: &[String]) -> Vec<String> {
    let text = lines.join("\n");
    let dets = details_by_start_line(&text);
    let mut out = Vec::new();
    let mut idx = 0usize;
    while idx < lines.len() {
        if let Some((ttl, end)) = dets.get(&idx) {
            if matches!(ttl.as_str(), "सायण-टीका" | "भट्टभास्कर-टीका")
                && !lines[idx + 1..*end].iter().any(|l| !l.trim().is_empty())
            {
                idx = end + 1;
                while idx < lines.len() && lines[idx].trim().is_empty() {
                    idx += 1;
                }
                continue;
            }
        }
        out.push(lines[idx].clone());
        idx += 1;
    }
    out
}

pub fn separate_viniyogas_file(md_path: &Path, hugo_base_dir: &str, dry_run: bool) -> Result<bool, String> {
    let path_str = md_path.to_string_lossy().into_owned();
    if md_path.file_name().and_then(|s| s.to_str()).unwrap_or("").contains("brAhmaNam") {
        return Ok(false);
    }
    let mut mf = MdFile::new(path_str.clone(), None);
    let (meta, content) = mf.read().map_err(|e| e.to_string())?;
    let lines: Vec<String> = content.split('\n').map(str::to_string).collect();
    let details_by_line = details_by_start_line(&content);
    let inc_by_line = includes_by_start_line(&content);

    let mut output: Vec<String> = Vec::new();
    let mut index = 0usize;
    let mut div_stack: Vec<(String, usize)> = Vec::new();
    let mut sangraha_texts: Vec<String> = Vec::new();
    let mut current_vp_idx: Option<usize> = None;
    let mut current_unit_vins: HashMap<String, (usize, usize)> = HashMap::new();
    let mut seen_body = false;
    let is_br_path = path_str.contains("brAhmaNam");

    while index < lines.len() {
        let line = &lines[index];
        if let Some((open_tag, url, end_ln)) = inc_by_line.get(&index) {
            let top_tag = div_stack.last().map(|x| x.0.as_str()).unwrap_or("");
            let normal = div_stack.is_empty() || top_tag.contains("01_kumbheShTakA__");
            if normal && !open_tag.contains("01_kumbheShTakA__") {
                if url.contains("vishvAsa-prastutiH") || url.contains("sarva-prastutiH") {
                    if seen_body {
                        current_unit_vins.clear();
                        current_vp_idx = Some(output.len());
                        seen_body = false;
                    } else if current_vp_idx.is_none() {
                        current_vp_idx = Some(output.len());
                    }
                } else if url.contains("sarvASh_TIkAH") {
                    seen_body = true;
                }
            }
            div_stack.push((open_tag.clone(), *end_ln));
            output.push(line.clone());
            index += 1;
            continue;
        }
        if let Some((top_div, top_end)) = div_stack.last().cloned() {
            if index >= top_end {
                div_stack.pop();
                output.push(line.clone());
                index += 1;
                continue;
            }
            if !top_div.contains("01_kumbheShTakA__") {
                let is_same_kind = top_div.contains("/sarvASh_TIkAH/") && (is_br_path == top_div.contains("brAhmaNam"));
                let is_comm = details_by_line
                    .get(&index)
                    .is_some_and(|(t, _)| matches!(t.as_str(), "सायण-टीका" | "भट्टभास्कर-टीका"));
                if !(is_same_kind && is_comm) {
                    output.push(line.clone());
                    index += 1;
                    continue;
                }
            }
        }

        let blk_ttl = details_by_line.get(&index).map(|(t, _)| t.as_str());
        if blk_ttl == Some("मूलम् (संयुक्तम्)") && seen_body {
            current_unit_vins.clear();
            current_vp_idx = None;
            seen_body = false;
        }
        if let Some((ttl, v_end_idx)) = details_by_line.get(&index) {
            if matches!(ttl.as_str(), "सायणोक्त-विनियोगः" | "भास्करोक्त-विनियोगः") {
                if seen_body {
                    current_unit_vins.clear();
                    current_vp_idx = None;
                    seen_body = false;
                }
                let v_start = output.len();
                output.extend_from_slice(&lines[index..=*v_end_idx]);
                let v_end = output.len() - 1;
                current_unit_vins.insert(ttl.clone(), (v_start, v_end));
                index = v_end_idx + 1;
                continue;
            }
            if ttl.starts_with("विश्वास-प्रस्तुतिः") {
                if seen_body {
                    current_unit_vins.clear();
                    current_vp_idx = Some(output.len());
                    seen_body = false;
                } else if current_vp_idx.is_none() {
                    current_vp_idx = Some(output.len());
                }
                output.push(line.clone());
                index += 1;
                continue;
            }
            if matches!(ttl.as_str(), "मूलम्" | "पद-पाठः") {
                seen_body = true;
            }
            if matches!(ttl.as_str(), "सायण-टीका" | "भट्टभास्कर-टीका") {
                seen_body = true;
                let end = *v_end_idx;
                let in_sarva_inc = div_stack
                    .last()
                    .is_some_and(|(td, _)| td.contains("/sarvASh_TIkAH/") && lines[index + 1..end].join("\n").contains("_____"));
                if !in_sarva_inc {
                    let (viniyoga, mut rem) = extract_viniyoga(&lines[index + 1..end], ttl);
                    let mut s_lines = Vec::new();
                    if let Some(si) = rem.iter().position(|l| l.trim().starts_with("अत्र विनियोगसंग्रहः")) {
                        s_lines = rem.split_off(si);
                    }
                    if let Some(vin) = viniyoga {
                        if let Some((td, _)) = div_stack.last() {
                            if td.contains("/sarvASh_TIkAH/") {
                                if let Some(u) = seeker::get_tag_attr(&seeker::parse_open_tag_attrs(td), "url") {
                                    if let Some(tp) = seeker::resolve_include_file_path(&u, hugo_base_dir, Some(&path_str)) {
                                        if let Ok(t_text) = fs::read_to_string(&tp) {
                                            let t_lines: Vec<String> = t_text.split('\n').map(str::to_string).collect();
                                            let t_dets = details_by_start_line(&t_text);
                                            let mut t_out = Vec::new();
                                            let mut ti = 0usize;
                                            let mut ch = false;
                                            while ti < t_lines.len() {
                                                if let Some((tt, te)) = t_dets.get(&ti) {
                                                    if tt == ttl && !t_lines[ti + 1..*te].join("\n").contains("_____") {
                                                        let (tv, tr) = extract_viniyoga(&t_lines[ti + 1..*te], ttl);
                                                        if tv.is_some() {
                                                            ch = true;
                                                            t_out.push(t_lines[ti].clone());
                                                            if tr.first().is_some_and(|l| !l.trim().is_empty()) {
                                                                t_out.push(String::new());
                                                            }
                                                            t_out.extend(tr);
                                                            t_out.push(t_lines[*te].clone());
                                                            ti = te + 1;
                                                            continue;
                                                        }
                                                    }
                                                }
                                                t_out.push(t_lines[ti].clone());
                                                ti += 1;
                                            }
                                            if ch && !dry_run {
                                                let t_out = remove_empty_commentaries(&t_out);
                                                let _ = fs::write(&tp, t_out.join("\n"));
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        let v_title = if ttl == "भट्टभास्कर-टीका" {
                            "भास्करोक्त-विनियोगः"
                        } else {
                            "सायणोक्त-विनियोगः"
                        };
                        if !current_unit_vins.contains_key(v_title) {
                            if let Some(ins_at) = current_vp_idx {
                                let insert_lines = vec![
                                    format!("<details><summary>{v_title}</summary>"),
                                    String::new(),
                                    vin,
                                    "</details>".to_string(),
                                    String::new(),
                                ];
                                let delta = insert_lines.len();
                                output.splice(ins_at..ins_at, insert_lines);
                                current_vp_idx = Some(ins_at + delta);
                                for (ks, ke) in current_unit_vins.values_mut() {
                                    if *ks >= ins_at {
                                        *ks += delta;
                                        *ke += delta;
                                    }
                                }
                                current_unit_vins.insert(v_title.to_string(), (ins_at, ins_at + 3));
                                output.push(line.clone());
                                if rem.first().is_some_and(|l| !l.trim().is_empty()) {
                                    output.push(String::new());
                                }
                                output.extend(rem);
                                output.push(lines[end].clone());
                                index = end + 1;
                                if !s_lines.is_empty() {
                                    sangraha_texts.push(s_lines.join("\n").trim_matches('\n').to_string());
                                }
                                continue;
                            }
                        }
                    }
                }
            }
        }

        output.push(line.clone());
        index += 1;
    }

    output = remove_empty_commentaries(&output);
    if !sangraha_texts.is_empty() {
        output.extend([
            String::new(),
            "<details><summary>विनियोगसङ्ग्रहः</summary>".to_string(),
            String::new(),
            sangraha_texts.join("\n\n"),
            "</details>".to_string(),
        ]);
    }
    let new_content = output.join("\n");
    if new_content == content {
        return Ok(false);
    }
    if !dry_run {
        mf.replace_content_metadata(Some(&new_content), Some(&meta), false, false)
            .map_err(|e| e.to_string())?;
    }
    Ok(true)
}

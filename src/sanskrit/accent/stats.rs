//! Corpus-wide statistics for `## स्वर-परिष्कार-भाजः` (audited accented texts with average
//! pada correction fractions) and `## स्वर-योग-भाजः` (de-novo `(यन्त्र-स्वरः)` texts).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use walkdir::WalkDir;

use super::auditor::strip_js_includes;

#[derive(Debug, Clone)]
pub struct ParishkaraRow {
    pub label: String,
    pub path_hint: String,
    pub dict_note: String,
    pub files: usize,
    pub blocks: usize,
    pub vyat_blocks: usize,
    pub vyat_padas: usize,
    pub total_padas: usize,
}

impl ParishkaraRow {
    pub fn pct(&self) -> f64 {
        if self.total_padas == 0 {
            0.0
        } else {
            100.0 * (self.vyat_padas as f64) / (self.total_padas as f64)
        }
    }
}

#[derive(Debug, Clone)]
pub struct YogaRow {
    pub label: String,
    pub path_hint: String,
    pub files: usize,
    pub blocks: usize,
    pub total_padas: usize,
}

#[derive(Debug, Clone)]
pub struct CorpusAccentStats {
    pub parishkara: Vec<ParishkaraRow>,
    pub yoga: Vec<YogaRow>,
}

fn re_vp_sum() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"<details open><summary>([^<]*)</summary>").unwrap())
}
fn re_pp_block() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)<details[^>]*><summary>(पद-पाठः \(यान्त्रिकः[^<]*)</summary>(.*?)</details>").unwrap())
}
fn re_mula_block() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?s)<details[^>]*><summary>मूलम्[^<]*</summary>(.*?)</details>").unwrap())
}
fn has_accent_mark(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '\u{0951}'..='\u{0954}'
                | '\u{0957}'
                | '\u{1CD0}'..='\u{1CFF}'
                | '\u{A8E0}'..='\u{A8FF}'
        )
    })
}

const SHAKHA_CUES: &[(&str, &str)] = &[
    ("तैत्तिरीयारण्यकम्", "तैत्तिरीयारण्यकम् (TA)"),
    ("एकाग्निकाण्डम्", "एकाग्निकाण्डम् (EK)"),
    ("वैखानस", "वैखानस-मन्त्रसंहिता"),
    ("माध्यन्दिन-ब्राह्मणम्", "माध्यन्दिन-शतपथ-ब्राह्मणम् (ŚB-M)"),
    ("काण्व-ब्राह्मणम्", "काण्व-शतपथ-ब्राह्मणम् (ŚB-K)"),
    ("तैत्तिरीय-ब्राह्मणम्", "तैत्तिरीय-ब्राह्मणम् (TB)"),
    ("तैत्तिरीय-काठकम्", "तैत्तिरीय-काठकम् (TK)"),
    ("काठकम्", "काठक-संहिता (KS)"),
    ("मैत्रायणीयम्", "मैत्रायणी-संहिता (MS)"),
    ("पैप्पलादम्", "पैप्पलाद-संहिता (AV-P)"),
    ("खिलम्", "शाकल-खिलम्"),
    ("आश्वलायनी", "आश्वलायनी-अधिकमन्त्राः"),
];

fn corpus_meta(label: &str) -> (&'static str, &'static str) {
    match label {
        "तैत्तिरीयारण्यकम् (TA)" => ("`vedAH_yajuH/{content,static}/taittirIyam/sArasvata-vibhAgaH/AraNyakam/`", "न (सन्दिग्ध-स्वरात्)"),
        "वैखानस-मन्त्रसंहिता" => ("`vedAH_yajuH/content/taittirIyam/sUtram/vaikhAnasaH/mantra-saMhitA/sarva-prastutiH/`", "न"),
        "ताण्ड्य-परवस्तु-साम" => ("`vedAH_sAma/content/tANDyam/paravastu-sAma/`", "न"),
        "शाकल-खिलम्" => ("`vedAH_Rk/content/shAkalam/khilam/sarva-prastutiH/`", "न"),
        "काण्व-शतपथ-ब्राह्मणम् (ŚB-K)" => ("`vedAH_yajuH/{content,static}/vAjasaneyam/kANvam/`", "आम् (`SB-K`)"),
        "एकाग्निकाण्डम् (EK)" => ("`vedAH_yajuH/{content,static}/taittirIyam/sUtram/ApastambaH/gRhyam/ekAgnikANDam/`", "न"),
        "आश्वलायनी-अधिकमन्त्राः" => ("`vedAH_Rk/content/AshvalAyanI/shAkala-bhedaH/adhika-mantrAH/sarva-prastutiH/`", "न"),
        "तैत्तिरीय-आर्षेयकाण्ड-विभागः" => ("`vedAH_yajuH/content/taittirIyam/ArSheya-kANDa-vibhAgaH/`", "न"),
        "काठक-संहिता (KS)" => ("`vedAH_yajuH/{content,static}/kAThakam/kaTha-kapiShTalAH/saMhitA/`", "आम् (`KS`, सस्वरांशाः एव)"),
        "माध्यन्दिन-शतपथ-ब्राह्मणम् (ŚB-M)" => ("`vedAH_yajuH/{content,static}/vAjasaneyam/mAdhyandinam/`", "आम् (`SB-M`)"),
        "मैत्रायणी-संहिता (MS)" => ("`vedAH_yajuH/{content,static}/maitrAyaNIyam/saMhitA/`", "आम् (`MS`, सस्वरांशाः एव)"),
        "पैप्पलाद-संहिता (AV-P)" => ("`vedAH/{content,static}/atharva/paippalAdam/` (+ साझाश्रित-`पैप्पलादम्`-पाठाः)", "न"),
        "अथर्व-कल्पजाः (पवित्रं शतधारम्)" => ("`vedAH/content/atharva/paippalAdam/paddhatiH/mantrAH/kalpajAH_pavitraM_shatadhAram.md`", "न"),
        "बौधायन-गृह्य-मन्त्रादि (आयुष्य-घृत-सूक्तम्)" => ("`vedAH_yajuH/content/taittirIyam/sUtram/baudhAyanaH/gRhyam/mantrAdi/AyuShya-ghRta-sUktam__yo_brahmA.md`", "न"),
        _ => ("`vedAH*/`", "न"),
    }
}

fn classify_by_path(p: &str) -> String {
    if p.contains("atharva/paippalAdam/paddhatiH/mantrAH/kalpajAH_pavitraM_shatadhAram.md") {
        return "अथर्व-कल्पजाः (पवित्रं शतधारम्)".to_string();
    }
    if p.contains("atharva/paippalAdam/") { return "पैप्पलाद-संहिता (AV-P)".to_string(); }
    if p.contains("taittirIyam/sArasvata-vibhAgaH/AraNyakam/") { return "तैत्तिरीयारण्यकम् (TA)".to_string(); }
    if p.contains("taittirIyam/sArasvata-vibhAgaH/brAhmaNam/") { return "तैत्तिरीय-ब्राह्मणम् (TB)".to_string(); }
    if p.contains("taittirIyam/sArasvata-vibhAgaH/kAThakam/") { return "तैत्तिरीय-काठकम् (TK)".to_string(); }
    if p.contains("taittirIyam/ArSheya-kANDa-vibhAgaH/") { return "तैत्तिरीय-आर्षेयकाण्ड-विभागः".to_string(); }
    if p.contains("taittirIyam/sUtram/ApastambaH/gRhyam/ekAgnikANDam/") { return "एकाग्निकाण्डम् (EK)".to_string(); }
    if p.contains("taittirIyam/sUtram/vaikhAnasaH/mantra-saMhitA/") { return "वैखानस-मन्त्रसंहिता".to_string(); }
    if p.contains("baudhAyanaH/gRhyam/mantrAdi/AyuShya-ghRta-sUktam") { return "बौधायन-गृह्य-मन्त्रादि (आयुष्य-घृत-सूक्तम्)".to_string(); }
    if p.contains("kAThakam/kaTha-kapiShTalAH/saMhitA/") { return "काठक-संहिता (KS)".to_string(); }
    if p.contains("maitrAyaNIyam/saMhitA/") { return "मैत्रायणी-संहिता (MS)".to_string(); }
    if p.contains("vAjasaneyam/mAdhyandinam/shatapatha") || p.contains("vAjasaneyam/mAdhyandinam/brAhmaNam") {
        return "माध्यन्दिन-शतपथ-ब्राह्मणम् (ŚB-M)".to_string();
    }
    if p.contains("vAjasaneyam/kANvam/shatapatha") || p.contains("vAjasaneyam/kANvam/brAhmaNam") {
        return "काण्व-शतपथ-ब्राह्मणम् (ŚB-K)".to_string();
    }
    if p.contains("shAkalam/khilam/") { return "शाकल-खिलम्".to_string(); }
    if p.contains("AshvalAyanI/shAkala-bhedaH/adhika-mantrAH/") { return "आश्वलायनी-अधिकमन्त्राः".to_string(); }
    if p.contains("tANDyam/paravastu-sAma") { return "ताण्ड्य-परवस्तु-साम".to_string(); }
    if p.contains("taittirIyam/sArasvata-vibhAgaH/saMhitA/") { return "तैत्तिरीय-संहिता (TS)".to_string(); }
    if p.contains("atharva/shaunakam/") { return "शौनक-संहिता (AV-Ś)".to_string(); }
    if p.contains("shAkalam/saMhitA/") { return "शाकल-संहिता (RV)".to_string(); }
    format!("OTHER:{}", p.split('/').take(4).collect::<Vec<_>>().join("/"))
}

fn classify_block(pp_sum: &str, repo_rel: &str) -> String {
    for &(cue, label) in SHAKHA_CUES {
        if pp_sum.contains(cue) {
            return label.to_string();
        }
    }
    classify_by_path(repo_rel)
}

fn split_clusters(clean: &str) -> Vec<&str> {
    let marker = "<details open><summary>विश्वास-प्रस्तुतिः";
    let mut out = Vec::new();
    let mut start = 0usize;
    for (idx, _) in clean.match_indices(marker) {
        if idx > start {
            out.push(&clean[start..idx]);
        }
        start = idx;
    }
    if start < clean.len() {
        out.push(&clean[start..]);
    }
    out
}

/// Process one Markdown file into the mutable parishkara / yoga accumulators.
pub fn accumulate_markdown_file(
    repo_rel: &str,
    txt: &str,
    parishkara: &mut BTreeMap<String, (HashSet<String>, usize, usize, usize, usize)>,
    yoga: &mut BTreeMap<String, (HashSet<String>, usize, usize)>,
) {
    if !txt.contains("पद-पाठः (यान्त्रिकः") && !txt.contains("(यन्त्र-स्वरः)") {
        return;
    }
    let clean = strip_js_includes(txt);
    if !clean.contains("पद-पाठः (यान्त्रिकः") && !clean.contains("(यन्त्र-स्वरः)") {
        return;
    }
    for cl in split_clusters(&clean) {
        let is_yantra_vp = re_vp_sum()
            .captures(cl)
            .map(|c| c.get(1).unwrap().as_str().contains("(यन्त्र-स्वरः)"))
            .unwrap_or(false);
        let pps: Vec<_> = re_pp_block().captures_iter(cl).collect();
        if is_yantra_vp && pps.is_empty() {
            let grp = classify_by_path(repo_rel);
            let e = yoga.entry(grp).or_insert_with(|| (HashSet::new(), 0, 0));
            e.0.insert(repo_rel.to_string());
            e.1 += 1;
            continue;
        }
        let mula_cap = re_mula_block().captures(cl);
        let has_mula = mula_cap.is_some();
        let mula_has_acc = mula_cap
            .map(|c| has_accent_mark(c.get(1).unwrap().as_str()))
            .unwrap_or(false);
        for pm in pps {
            let pp_sum = pm.get(1).unwrap().as_str();
            let pp_body = pm.get(2).unwrap().as_str();
            let mut n_tot = 0usize;
            let mut n_vyat = 0usize;
            for ln in pp_body.lines() {
                if ln.trim_start().starts_with("- ") {
                    n_tot += 1;
                    if ln.contains(" → **") {
                        n_vyat += 1;
                    }
                }
            }
            if n_tot == 0 {
                continue;
            }
            let grp = classify_block(pp_sum, repo_rel);
            let always_denovo = matches!(
                grp.as_str(),
                "पैप्पलाद-संहिता (AV-P)"
                    | "अथर्व-कल्पजाः (पवित्रं शतधारम्)"
                    | "बौधायन-गृह्य-मन्त्रादि (आयुष्य-घृत-सूक्तम्)"
            );
            let is_denovo = is_yantra_vp
                || (always_denovo && n_vyat == 0)
                || (has_mula && !mula_has_acc && n_vyat == 0 && !pp_sum.contains("व्यत्यस्त"));
            if is_denovo {
                let e = yoga.entry(grp).or_insert_with(|| (HashSet::new(), 0, 0));
                e.0.insert(repo_rel.to_string());
                e.1 += 1;
                e.2 += n_tot;
            } else {
                let e = parishkara.entry(grp).or_insert_with(|| (HashSet::new(), 0, 0, 0, 0));
                e.0.insert(repo_rel.to_string());
                e.1 += 1;
                if n_vyat > 0 {
                    e.2 += 1;
                }
                e.3 += n_vyat;
                e.4 += n_tot;
            }
        }
    }
}

/// Walk all `vishvAsa/vedAH*` `{content,static}` trees and compute corpus accent statistics.
pub fn collect_svara_parishkara_stats(vishvasa_dir: &Path) -> CorpusAccentStats {
    const REPOS: &[&str] = &[
        "vedAH/content", "vedAH/static",
        "vedAH_yajuH/content", "vedAH_yajuH/static",
        "vedAH_Rk/content", "vedAH_Rk/static",
        "vedAH_sAma/content", "vedAH_sAma/static",
    ];
    let mut parishkara: BTreeMap<String, (HashSet<String>, usize, usize, usize, usize)> = BTreeMap::new();
    let mut yoga: BTreeMap<String, (HashSet<String>, usize, usize)> = BTreeMap::new();

    for r in REPOS {
        let root: PathBuf = vishvasa_dir.join(r);
        if !root.exists() {
            continue;
        }
        for ent in WalkDir::new(&root).into_iter().filter_map(|e| e.ok()) {
            if !ent.file_type().is_file() {
                continue;
            }
            let p = ent.path();
            if p.extension().and_then(|e| e.to_str()) != Some("md") {
                continue;
            }
            let Ok(txt) = std::fs::read_to_string(p) else { continue };
            let rel = p.strip_prefix(&root).unwrap_or(p);
            let repo_rel = format!("{}/{}", r, rel.to_string_lossy());
            accumulate_markdown_file(&repo_rel, &txt, &mut parishkara, &mut yoga);
        }
    }

    let mut p_rows: Vec<ParishkaraRow> = parishkara
        .into_iter()
        .filter(|(_, (_, _, vblks, _, total))| *total >= 15 && *vblks > 0)
        .map(|(label, (fs, blocks, vyat_blocks, vyat_padas, total_padas))| {
            let (path_hint, dict_note) = corpus_meta(&label);
            ParishkaraRow {
                label,
                path_hint: path_hint.to_string(),
                dict_note: dict_note.to_string(),
                files: fs.len(),
                blocks,
                vyat_blocks,
                vyat_padas,
                total_padas,
            }
        })
        .collect();
    p_rows.sort_by(|a, b| b.pct().partial_cmp(&a.pct()).unwrap_or(std::cmp::Ordering::Equal));

    let mut y_rows: Vec<YogaRow> = yoga
        .into_iter()
        .map(|(label, (fs, blocks, total_padas))| {
            let (path_hint, _) = corpus_meta(&label);
            YogaRow {
                label,
                path_hint: path_hint.to_string(),
                files: fs.len(),
                blocks,
                total_padas,
            }
        })
        .collect();
    y_rows.sort_by(|a, b| b.total_padas.cmp(&a.total_padas));

    CorpusAccentStats { parishkara: p_rows, yoga: y_rows }
}

fn fmt_commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

/// Render `vedAH/content/meta/svara-pariShkAraH.md` in full Markdown format.
pub fn render_svara_parishkara_markdown(stats: &CorpusAccentStats) -> String {
    let mut out = String::new();
    out.push_str("+++\ntitle = \"स्वर-परिष्कारः\"\nunicode_script = \"devanagari\"\n+++\n\n");
    out.push_str("अत्र विश्वास-जालस्थाने यान्त्रिक-पदपाठ-द्वारा स्वर-परिष्कृतानां तथा नवीन-यन्त्र-स्वर-युक्तानां वैदिक-ग्रन्थानां तालिका दीयते । स्वर-नियम-सुधारणे (`accenting` कौशल-संशोधने) एते सर्वे ग्रन्थाः तदाश्रिताः स्वर-कोशाश्च (`.babylon`) यथायोग्यं परीक्षणीयाः संशोधनीयाश्च (`doc-curation accent stats`) ।\n\n");

    out.push_str("## स्वर-परिष्कार-भाजः\n\n");
    out.push_str("मूलतः सस्वरेषु किन्तु मुद्रण-दोष-सन्दिग्ध-स्वर-युक्तेषु ग्रन्थेषु `पद-पाठः (यान्त्रिकः - N/P व्यत्यस्त-स्वराः)` द्वारा कृतस्य स्वर-परिष्कारस्य साङ्ख्यिकम् (आश्रित-`js_include`-पुनरावृत्तिं वर्जयित्वा; औसत-पद-संशोधनांशः = `ΣN / ΣP`):\n\n");
    out.push_str("| ग्रन्थः | स्थलम् (Repo / Path) | परीक्षित-मन्त्राः (व्यत्यस्ताः) | व्यत्यस्त-पदानि / कुल-पदानि | औसत-संशोधनांशः | स्वर-कोशः (`.babylon`) |\n");
    out.push_str("|---|---|---:|---:|---:|---|\n");
    for r in &stats.parishkara {
        out.push_str(&format!(
            "| **{}** | {} | {} ({}) | {} / {} | **{:.2}%** | {} |\n",
            r.label,
            r.path_hint,
            fmt_commas(r.blocks),
            fmt_commas(r.vyat_blocks),
            fmt_commas(r.vyat_padas),
            fmt_commas(r.total_padas),
            r.pct(),
            r.dict_note,
        ));
    }
    out.push_str("\n- *टिप्पनी*: एतेषां शाखा-विशिष्टाः (`पद-पाठः (यान्त्रिकः - <शाखा>)`) पाठाः `vedAH_Rk`, `vedAH`, `vedAH_yajuH` इत्येतेषां साझेषु `static/.../sarvASh_TIkAH/` सञ्चिकासु अपि आश्रिताः सन्ति; तेऽपि उपरि स्व-स्व-शाखायां गणिताः ।\n\n");

    out.push_str("## स्वर-योग-भाजः\n\n");
    out.push_str("मूलतः अस्वरेषु ग्रन्थेषु वा अंशेषु पाणिनीय-व्याकरणेन वैदिक-कोश-प्रयोगैश्च नवीन-यन्त्र-स्वरेण (`विश्वास-प्रस्तुतिः ... (यन्त्र-स्वरः)` + `पद-पाठः (यान्त्रिकः)`) योजिताः पाठाः (एतेषां प्रामाणिक-स्वर-कोशाः न निर्मीयन्ते):\n\n");
    out.push_str("| ग्रन्थः | स्थलम् (Repo / Path) | यन्त्र-स्वर-मन्त्राः | कुल-पदानि |\n");
    out.push_str("|---|---|---:|---:|\n");
    for r in &stats.yoga {
        out.push_str(&format!(
            "| **{}** | {} | {} | {} |\n",
            r.label,
            r.path_hint,
            fmt_commas(r.blocks),
            fmt_commas(r.total_padas),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_accumulate_skips_js_include_and_attributes_cross_shakha() {
        let md = concat!(
            "<div class=\"js_include\" url=\"/vedAH/foo.html\">",
            "<details><summary>पद-पाठः (यान्त्रिकः - 1/2 व्यत्यस्त-स्वराः)</summary>\n- अ → **अ᳓**\n- ब᳓\n</details></div>\n",
            "<details open><summary>विश्वास-प्रस्तुतिः - ०१ (यन्त्र-स्वरः)</summary>\nअ᳓ ब᳓\n</details>\n",
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n- अ᳓\n- ब᳓\n</details>\n",
            "<details open><summary>विश्वास-प्रस्तुतिः - ०२ (1/2 व्यत्यस्त-स्वराः)</summary>\nक᳓ ख᳓\n</details>\n",
            "<details><summary>मूलम्</summary>\nक॒ ख॑\n</details>\n",
            "<details><summary>पद-पाठः (यान्त्रिकः - तैत्तिरीयारण्यकम् - 1/2 व्यत्यस्त-स्वराः)</summary>\n- क → **क᳓**\n- ख᳓\n</details>\n",
        );
        let mut p = BTreeMap::new();
        let mut y = BTreeMap::new();
        accumulate_markdown_file("vedAH/content/atharva/paippalAdam/saMhitA/sarva-prastutiH/01/001.md", md, &mut p, &mut y);
        assert_eq!(y.get("पैप्पलाद-संहिता (AV-P)").map(|v| (v.1, v.2)), Some((1, 2)));
        assert_eq!(p.get("तैत्तिरीयारण्यकम् (TA)").map(|v| (v.1, v.2, v.3, v.4)), Some((1, 1, 1, 2)));
    }

    #[test]
    fn test_shatapatha_bhashika_mula_counts_as_parishkara_not_yoga() {
        let md = concat!(
            "<details open><summary>विश्वास-प्रस्तुतिः</summary>\nअ᳓थ\n</details>\n",
            "<details><summary>मूलम्</summary>\nअ᳘थ\n</details>\n",
            "<details><summary>पद-पाठः (यान्त्रिकः)</summary>\n- अ᳓थ (*TS*-100)\n</details>\n",
        );
        let mut p = BTreeMap::new();
        let mut y = BTreeMap::new();
        accumulate_markdown_file(
            "vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/sarva-prastutiH/01/01/1.md",
            md,
            &mut p,
            &mut y,
        );
        assert!(y.is_empty(), "Śatapatha ᳘-accented block must not be classified as yoga: {:?}", y);
        assert_eq!(
            p.get("माध्यन्दिन-शतपथ-ब्राह्मणम् (ŚB-M)").map(|v| (v.1, v.2, v.3, v.4)),
            Some((1, 0, 0, 1))
        );
    }
}

use crate::sanskrit::fixer::{fix_bad_anunaasikas, fix_lazy_anusvaara, fix_repha_duplication};
use crate::scraping::html_scraper::souper;
use curation_utils::file_helper::{clean_file_path, remove_empty_dirs};
use md_curation::file::{FrontmatterType, MdFile, Metadata};
use md_curation::library::arrangement;
use regex::Regex;
use scraper::{Html, Selector};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;
use walkdir::WalkDir;
use zip::ZipArchive;

pub fn has_devanagari(text: &str) -> bool {
    text.chars().any(|c| ('\u{0900}'..='\u{097F}').contains(&c))
}

pub fn fix_devanaagarii(content: &str) -> String {
    let mut s = content.replace("||", "॥").replace('|', "।");
    s = Regex::new(r"॥[॥।]+").unwrap().replace_all(&s, "…").into_owned();
    s = fix_lazy_anusvaara(&s, "devanagari", true);
    s = fix_bad_anunaasikas(&s);
    fix_repha_duplication(&s)
}

pub fn from_iast(content: &str) -> String {
    let mut s = sanscript::transliterate_named(content, "iast", "devanagari")
        .unwrap_or_else(|| content.to_string());
    s = s.replace("\"न्", "ङ्");
    s = fix_devanaagarii(&s);
    Regex::new(r"ए-तेxत्स् मय् बे विएwएद् ओन्ल्य् ओन्लिने ओर् दोwन्लोअदेद् फ़ोर् प्रिवते स्तुद्य्। *")
        .unwrap()
        .replace_all(&s, "")
        .into_owned()
}

pub fn get_text_from_pre_content(content: &str) -> String {
    let mut s = Regex::new(r"(?s)\nMUKTABODHA INDOLOGICAL.+")
        .unwrap()
        .replace_all(content, "")
        .into_owned();
    let iast = !has_devanagari(&s);
    s = fix_devanaagarii(&s);
    s = s.replace('\n', "  \n").replace('*', "\\*");
    s = Regex::new(r"\n- *\n").unwrap().replace_all(&s, "-  \n").into_owned();
    if iast {
        s = from_iast(&s);
    }
    s
}

pub fn get_text_from_html(html: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("pre").unwrap();
    let pre = doc.select(&sel).next()?;
    let txt: String = pre.text().collect();
    Some(get_text_from_pre_content(&txt))
}

pub fn get_text_from_pre(url: &str) -> Result<Option<String>, String> {
    let html = souper::get_html(url)?;
    Ok(get_text_from_html(&html))
}

pub fn get_front_matter(html: &str) -> HashMap<String, Value> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("span.listItemName").unwrap();
    let mut fm: HashMap<String, Vec<String>> = HashMap::new();
    for el in doc.select(&sel) {
        let tag = el.text().collect::<Vec<_>>().join("").replace(':', "").trim().to_string();
        let mut cur = el.next_sibling();
        while let Some(n) = cur {
            if let Some(er) = scraper::ElementRef::wrap(n) {
                if er.value().name() == "br" {
                    cur = n.next_sibling();
                    continue;
                }
                if er.value().attr("class").is_some_and(|c| c.starts_with("listItem")) {
                    let v = er.text().collect::<Vec<_>>().join("").trim().to_string();
                    fm.entry(tag.clone()).or_default().push(v);
                    cur = n.next_sibling();
                    continue;
                }
            }
            break;
        }
    }
    fm.remove("E-text");
    let scalar_keys = [
        "Catalog number",
        "Uniform title",
        "Main title",
        "Description",
        "Notes",
        "Publication country",
    ];
    let mut out = HashMap::new();
    for (k, v) in fm {
        if v.is_empty() {
            continue;
        }
        if scalar_keys.contains(&k.as_str()) {
            out.insert(k, Value::String(v[0].clone()));
        } else {
            out.insert(k, Value::Array(v.into_iter().map(Value::String).collect()));
        }
    }
    out
}

pub fn get_revision(notes: Option<&str>) -> Option<(i32, i32, i32, i32)> {
    let notes = notes?;
    let re = Regex::new(r"Revision (\d+): *([A-Za-z]+)\.? *(\d+), *(\d{4})").unwrap();
    let cap = re.captures_iter(notes).last()?;
    let mon = match cap[2].to_lowercase().get(..3).unwrap_or("") {
        "jan" => 1, "feb" => 2, "mar" => 3, "apr" => 4, "may" => 5, "jun" => 6,
        "jul" => 7, "aug" => 8, "sep" => 9, "oct" => 10, "nov" => 11, "dec" => 12,
        _ => 0,
    };
    Some((
        cap[1].parse().ok()?,
        cap[4].parse().ok()?,
        mon,
        cap[3].parse().ok()?,
    ))
}

pub fn get_file_path(out_dir: &Path, metadata: &HashMap<String, Value>) -> PathBuf {
    let title_iast = metadata
        .get("Uniform title")
        .or_else(|| metadata.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or("UNKNOWN");
    let author_iast = metadata.get("Author").and_then(|v| v.as_str());
    let cat_no = metadata.get("Catalog number").and_then(|v| v.as_str());
    let category = metadata
        .get("Traditions")
        .and_then(|v| v.as_array())
        .and_then(|a| a.last())
        .and_then(|v| v.as_str())
        .or_else(|| metadata.get("Traditions").and_then(|v| v.as_str()))
        .unwrap_or("mixed");
    let cat_opt = clean_file_path(
        &sanscript::transliterate_named(category, "iast", "optitrans").unwrap_or_else(|| category.to_string()),
    );
    let title_opt =
        sanscript::transliterate_named(title_iast, "iast", "optitrans").unwrap_or_else(|| title_iast.to_string());
    let author_dir = author_iast
        .map(|a| sanscript::transliterate_named(a, "iast", "optitrans").unwrap_or_else(|| a.to_string()))
        .unwrap_or_else(|| "unknown".to_string());
    let stem = if let Some(cn) = cat_no {
        format!("{title_opt}__{}", cn.trim())
    } else {
        title_opt
    };
    let clean_f = clean_file_path(&format!("{stem}.md"));
    out_dir.join(cat_opt).join(clean_file_path(&author_dir)).join(clean_f)
}

fn comparable_content(content: &str) -> String {
    content
        .nfc()
        .collect::<String>()
        .lines()
        .map(|l| l.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

pub fn get_code_to_md(out_dir: &Path) -> HashMap<String, PathBuf> {
    let mut map = HashMap::new();
    for entry in WalkDir::new(out_dir).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() || entry.path().extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        let mut mf = MdFile::new(entry.path().to_string_lossy().into_owned(), None);
        if let Ok((meta, _)) = mf.read() {
            if let Some(code) = meta.get("Catalog number").and_then(|v| v.as_str()) {
                map.insert(code.to_string(), entry.path().to_path_buf());
            }
        }
    }
    map
}

pub fn update_from_download(
    zip_path: &Path,
    out_dir: &Path,
    update_existing: bool,
    dry_run: bool,
) -> Result<Value, String> {
    let code_to_md = get_code_to_md(out_dir);
    let json_path = out_dir.join("muktabodha_metadata.json");
    let mut lib_metadata: BTreeMap<String, Value> = if json_path.is_file() {
        serde_json::from_str(&fs::read_to_string(&json_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?
    } else {
        BTreeMap::new()
    };

    let f = fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = ZipArchive::new(f).map_err(|e| e.to_string())?;
    let mut names = Vec::new();
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let n = entry.name().to_string();
        if n.to_lowercase().ends_with(".htm") || n.to_lowercase().ends_with(".html") {
            names.push(n);
        }
    }
    names.sort();

    let (mut added, mut updated, mut outdated, mut unchanged, mut skipped) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut new_meta_entries = BTreeMap::new();

    for ename in names {
        let code = Path::new(&ename)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .split(' ')
            .next()
            .unwrap_or("")
            .to_string();
        let mut html = String::new();
        archive
            .by_name(&ename)
            .map_err(|e| e.to_string())?
            .read_to_string(&mut html)
            .map_err(|e| e.to_string())?;
        let Some(content) = get_text_from_html(&html) else {
            skipped += 1;
            continue;
        };
        let mut dl_meta = get_front_matter(&html);
        dl_meta.insert("Catalog number".to_string(), Value::String(code.clone()));
        let ut = dl_meta
            .get("Uniform title")
            .and_then(|v| v.as_str())
            .unwrap_or("UNKNOWN")
            .to_string();
        dl_meta.insert("title".to_string(), Value::String(ut));
        dl_meta.insert(
            "upstream_url".to_string(),
            Value::String(format!("https://muktabodha-digital-library.org/texts/DEV/{code}")),
        );

        if let Some(existing_path) = code_to_md.get(&code) {
            let mut mf = MdFile::new(existing_path.to_string_lossy().into_owned(), None);
            if let Ok((mut meta, old_c)) = mf.read() {
                if comparable_content(&old_c) == comparable_content(&content) {
                    unchanged += 1;
                    continue;
                }
                if !update_existing {
                    outdated += 1;
                    continue;
                }
                let dl_rev = get_revision(dl_meta.get("Notes").and_then(|v| v.as_str()));
                let loc_rev = get_revision(meta.get("Notes").and_then(|v| v.as_str()));
                if dl_rev.is_some() && (loc_rev.is_none() || dl_rev > loc_rev) {
                    if let Some(n) = dl_meta.get("Notes") {
                        meta.insert("Notes".to_string(), n.clone());
                    }
                }
                mf.dump_to_file(&meta, &content, dry_run, false)
                    .map_err(|e| e.to_string())?;
                updated += 1;
                continue;
            }
        }
        let mut merged = dl_meta;
        if let Some(Value::Object(existing_m)) = lib_metadata.get(&code) {
            for (k, v) in existing_m {
                merged.insert(k.clone(), v.clone());
            }
        }
        merged
            .entry("Traditions".to_string())
            .or_insert_with(|| json!(["mixed"]));
        let dest_p = get_file_path(out_dir, &merged);
        let mut md_meta = Metadata::new();
        for (k, v) in &merged {
            md_meta.insert(k.clone(), v.clone());
        }
        let mut mf = MdFile::new(dest_p.to_string_lossy().into_owned(), None);
        mf.dump_to_file(&md_meta, &content, dry_run, false)
            .map_err(|e| e.to_string())?;
        new_meta_entries.insert(code, Value::Object(merged.into_iter().collect()));
        added += 1;
    }

    if !new_meta_entries.is_empty() && !dry_run {
        lib_metadata.extend(new_meta_entries);
        fs::write(&json_path, serde_json::to_string_pretty(&lib_metadata).unwrap())
            .map_err(|e| e.to_string())?;
    }
    let _ = (arrangement::fix_index_files, remove_empty_dirs);
    Ok(json!({
        "new": added,
        "updated": updated,
        "outdated": outdated,
        "unchanged": unchanged,
        "skipped": skipped,
    }))
}

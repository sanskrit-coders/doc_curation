//! Śākala Ṛgveda Saṁhitā helpers & content generator
//! ported from `doc_curation_projects/veda/Rk/`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use md_curation::file::{FrontmatterType, MdFile, Metadata};
use serde_json::Value;
use walkdir::WalkDir;

use crate::sanskrit::veda::block_parser::render_js_include_stub;

pub const SAMHITA_DIR_STATIC: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA";
pub const SAMHITA_DIR_CONTENT: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content/shAkalam/saMhitA";
pub const COMMENTARY_BASE: &str =
    "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/shAkalam/saMhitA/sarvASh_TIkAH";

pub fn rk_id_from_path(rk_path: &Path) -> String {
    let comps: Vec<String> = rk_path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    let n = comps.len();
    let base = rk_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let rk_num = base.split('_').next().unwrap_or(base);
    if n >= 3 {
        format!("{}/{}/{}", comps[n - 3], comps[n - 2], rk_num)
    } else {
        rk_num.to_string()
    }
}

pub fn get_rk_id_to_name_map_from_muulam(static_dir: &Path) -> BTreeMap<String, String> {
    let mut paths: Vec<PathBuf> = Vec::new();
    for sub in ["vishvAsa-prastutiH", "mUlam"] {
        let root = static_dir.join(sub);
        if root.is_dir() {
            for ent in WalkDir::new(&root)
                .min_depth(3)
                .max_depth(3)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if ent.file_type().is_file()
                    && ent.path().extension().and_then(|s| s.to_str()) == Some("md")
                {
                    paths.push(ent.into_path());
                }
            }
            if !paths.is_empty() {
                break;
            }
        }
    }
    paths.sort();
    let mut map = BTreeMap::new();
    for p in paths {
        let id = rk_id_from_path(&p);
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        map.insert(id, stem);
    }
    map
}

pub fn get_rk_include(
    static_dir: &Path,
    url_base: &str,
    include_type: &str,
    suukta_id: &str,
    file_name_optitrans: &str,
    h1_level: usize,
    collapsed: bool,
    title: &str,
) -> String {
    let fp = static_dir
        .join(include_type)
        .join(suukta_id)
        .join(file_name_optitrans);
    if !fp.is_file() {
        return String::new();
    }
    let url = format!(
        "{}/{}/{}/{}",
        url_base.trim_end_matches('/'),
        include_type,
        suukta_id,
        file_name_optitrans
    );
    render_js_include_stub(&url, Some(title), collapsed, None, h1_level)
}

/// Regenerate `sarva-prastutiH/<mandala>/<suukta>.md` host files with collapsed leaf `sarvASh_TIkAH` includes.
pub fn dump_rk_sarva_prastuti_from_static(
    static_dir: &Path,
    content_dir: &Path,
    url_base: &str,
    start_suukta: Option<&str>,
    dry_run: bool,
) -> Result<usize, String> {
    let vp_root = static_dir.join("vishvAsa-prastutiH");
    let mut by_suukta: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for ent in WalkDir::new(&vp_root)
        .min_depth(3)
        .max_depth(3)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !ent.file_type().is_file() {
            continue;
        }
        let p = ent.path();
        let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if !fname.ends_with(".md") || fname == "_index.md" {
            continue;
        }
        let rel = p.strip_prefix(&vp_root).map_err(|e| e.to_string())?;
        let suukta = rel
            .parent()
            .map(|x| x.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        if let Some(st) = start_suukta {
            if suukta.as_str() < st {
                continue;
            }
        }
        by_suukta.entry(suukta).or_default().push(fname.to_string());
    }

    let mut written = 0usize;
    for (suukta_id, mut rk_files) in by_suukta {
        rk_files.sort();
        let mut suukta_md = format!(
            "\n{}\n",
            get_rk_include(
                static_dir,
                url_base,
                "sarvASh_TIkAH",
                &suukta_id,
                "_index.md",
                2,
                false,
                "सर्वाष् टीकाः",
            )
        );
        for fname in rk_files {
            let vp_fp = vp_root.join(&suukta_id).join(&fname);
            let mut mf = MdFile::new(vp_fp.to_string_lossy().into_owned(), Some(FrontmatterType::Toml));
            let (meta, _) = mf.read().map_err(|e| e.to_string())?;
            let rk_title = meta
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or(&fname);
            suukta_md.push_str(&format!("\n\n## {rk_title}"));
            suukta_md.push('\n');
            suukta_md.push_str(&get_rk_include(
                static_dir,
                url_base,
                "vishvAsa-prastutiH",
                &suukta_id,
                &fname,
                3,
                false,
                "विश्वास-प्रस्तुतिः",
            ));
            suukta_md.push('\n');
            suukta_md.push_str(&get_rk_include(
                static_dir,
                url_base,
                "sarvASh_TIkAH",
                &suukta_id,
                &fname,
                3,
                true,
                "सर्वाष् टीकाः",
            ));
        }
        let dest = content_dir
            .join("sarva-prastutiH")
            .join(format!("{suukta_id}.md"));
        let suukta_num = suukta_id.split('/').next_back().unwrap_or(&suukta_id);
        let suukta_title =
            sanscript::transliterate_named(suukta_num, "iast", "devanagari").unwrap_or_else(|| suukta_num.to_string());
        let mut out_meta = Metadata::new();
        out_meta.insert("title".to_string(), Value::String(suukta_title));
        let mut out_mf = MdFile::new(dest.to_string_lossy().into_owned(), Some(FrontmatterType::Toml));
        out_mf
            .dump_to_file(&out_meta, &suukta_md, dry_run, false)
            .map_err(|e| e.to_string())?;
        written += 1;
    }
    Ok(written)
}

pub fn sanaatana_adhimantra_dir(tika_base: &Path, dry_run: bool) -> Result<usize, String> {
    let mut updated = 0usize;
    for ent in WalkDir::new(tika_base).into_iter().filter_map(|e| e.ok()) {
        if !ent.file_type().is_file() {
            continue;
        }
        let p = ent.path();
        let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
        if !fname.ends_with(".md") || fname == "_index.md" {
            continue;
        }
        let mut mf = MdFile::new(p.to_string_lossy().into_owned(), None);
        let (meta, body) = mf.read().map_err(|e| e.to_string())?;
        if body.contains("<summary>अधिमन्त्रम् - sa</summary>") {
            continue;
        }
        let dev = meta.get("devataa").and_then(|v| v.as_str()).unwrap_or("");
        let rshi = meta.get("RShiH").and_then(|v| v.as_str()).unwrap_or("");
        let chandas = meta.get("ChandaH").and_then(|v| v.as_str()).unwrap_or("");
        if dev.is_empty() && rshi.is_empty() && chandas.is_empty() {
            continue;
        }
        let detail = format!(
            "<details><summary>अधिमन्त्रम् - sa</summary>\n\n- देवता - {dev}\n- ऋषिः - {rshi}\n- छन्दः - {chandas}\n</details>\n\n{body}"
        );
        if !dry_run {
            mf.dump_to_file(&meta, &detail, false, false)
                .map_err(|e| e.to_string())?;
        }
        updated += 1;
    }
    Ok(updated)
}

pub fn fix_rk_file_names(static_dir: &Path, dest_path: &Path, ignore_missing: bool, dry_run: bool) -> Result<usize, String> {
    let map = get_rk_id_to_name_map_from_muulam(static_dir);
    let mut moved = 0usize;
    for (id, stem) in map {
        let parts: Vec<&str> = id.split('/').collect();
        if parts.len() != 3 {
            continue;
        }
        let old = dest_path
            .join(parts[0])
            .join(parts[1])
            .join(format!("{}.md", parts[2]));
        let new = dest_path
            .join(parts[0])
            .join(parts[1])
            .join(format!("{stem}.md"));
        if new.exists() {
            if old.exists() && !dry_run {
                let _ = fs::remove_file(&old);
            }
            continue;
        }
        if !old.exists() {
            if ignore_missing {
                continue;
            }
            return Err(format!("Missing {}", old.display()));
        }
        if !dry_run {
            fs::rename(&old, &new).map_err(|e| e.to_string())?;
        }
        moved += 1;
    }
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn rk_include_collapses_leaf_sarva_tikah() {
        let dir = tempdir().unwrap();
        let vp = dir.path().join("vishvAsa-prastutiH/01/001");
        let st = dir.path().join("sarvASh_TIkAH/01/001");
        fs::create_dir_all(&vp).unwrap();
        fs::create_dir_all(&st).unwrap();
        fs::write(vp.join("01_agnimILe.md"), "+++\ntitle = \"01\"\n+++\nअग्निम्\n").unwrap();
        fs::write(st.join("_index.md"), "+++\ntitle = \"idx\"\n+++\nintro\n").unwrap();
        fs::write(st.join("01_agnimILe.md"), "+++\ntitle = \"01\"\n+++\ntika\n").unwrap();

        let content_dir = dir.path().join("content");
        let n = dump_rk_sarva_prastuti_from_static(
            dir.path(),
            &content_dir,
            "/vedAH_Rk/shAkalam/saMhitA",
            None,
            false,
        )
        .unwrap();
        assert_eq!(n, 1);
        let generated = fs::read_to_string(content_dir.join("sarva-prastutiH/01/001.md")).unwrap();
        assert!(generated.contains("<div class=\"js_include\" newlevelforh1=\"2\" title=\"सर्वाष् टीकाः\" unfilled url=\"/vedAH_Rk/shAkalam/saMhitA/sarvASh_TIkAH/01/001/_index.md\">"));
        assert!(generated.contains("<div class=\"js_include collapsed\" newlevelforh1=\"3\" title=\"सर्वाष् टीकाः\" unfilled url=\"/vedAH_Rk/shAkalam/saMhitA/sarvASh_TIkAH/01/001/01_agnimILe.md\">"));
    }
}

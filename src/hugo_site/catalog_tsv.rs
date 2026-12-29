//! Port of `doc_curation.hugo_site.catalog` source-path normalization and TSV row operations.

use std::collections::{BTreeSet, HashMap, HashSet};

pub const VV_PDFS_PREFIX: &str = "vv-pdfs:";
pub const UT_DHARMA_PREFIX: &str = "ut-dharma:";
pub const MUKTABODHA_PREFIX: &str = "muktabodha:";
pub const INDIKE_PREFIX: &str = "indike:";
pub const ADVAITA_SHARADA_PREFIX: &str = "advaitasharada:";
pub const NYASABHAKTI_PREFIX: &str = "nyasabhakti:";

const GRANTHA_MARKER: &str = "granthasangraha";
const UT_SANSKRIT_MARKER: &str = "sites.utexas.edu/sanskrit";
const INDIKE_PRAMANA_MARKER: &str = "indike.org/pramana";
const ADVAITA_SHARADA_MARKER: &str = "advaitasharada.sringeri.net";
const NYASABHAKTI_MARKER: &str = "nyasabhakti.com";

pub const HEADER: [&str; 5] = [
  "source_path",
  "archive_urls",
  "site_path",
  "map_source",
  "Pending",
];

fn percent_decode(s: &str) -> String {
  let bytes = s.as_bytes();
  let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
  let mut i = 0;
  while i < bytes.len() {
    if bytes[i] == b'%' && i + 2 < bytes.len() {
      if let (Some(h), Some(l)) = (
        (bytes[i + 1] as char).to_digit(16),
        (bytes[i + 2] as char).to_digit(16),
      ) {
        out.push(((h << 4) | l) as u8);
        i += 3;
        continue;
      }
    }
    out.push(bytes[i]);
    i += 1;
  }
  String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

fn strip_query_frag(url: &str) -> &str {
  let a = url.split('?').next().unwrap_or(url);
  let b = a.split('#').next().unwrap_or(a);
  b.trim_end_matches('/')
}

fn last_url_segment(url: &str) -> String {
  let base = strip_query_frag(url);
  let seg = base.rsplit('/').next().unwrap_or("").trim();
  percent_decode(seg).trim().to_string()
}

fn indike_node_path(url: &str) -> String {
  let base = strip_query_frag(url);
  let low = base.to_lowercase();
  let Some(idx) = low.find(INDIKE_PRAMANA_MARKER) else {
    return String::new();
  };
  let mut rest = base[idx + INDIKE_PRAMANA_MARKER.len()..].trim_start_matches('/');
  if let Some(after) = rest.strip_prefix("api/v1/nodes/") {
    rest = after.strip_suffix("/content").unwrap_or(after);
  }
  percent_decode(rest).trim_matches('/').to_string()
}

fn advaita_sharada_slug(url: &str) -> String {
  let base = strip_query_frag(url);
  let low = base.to_lowercase();
  let Some(idx) = low.find(ADVAITA_SHARADA_MARKER) else {
    return String::new();
  };
  let rest = base[idx + ADVAITA_SHARADA_MARKER.len()..].trim_matches('/');
  let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
  if parts.is_empty() {
    return String::new();
  }
  if parts[0] == "read" && parts.len() >= 2 {
    return parts[1].to_string();
  }
  if parts[0] == "split" && parts.len() >= 4 {
    return format!("{}/{}", parts[1], parts[3]);
  }
  if parts[0] == "split" && parts.len() >= 2 {
    return parts[1].to_string();
  }
  String::new()
}

fn nyasabhakti_book_id(url: &str) -> String {
  let low = url.to_lowercase();
  let Some(idx) = low.find(NYASABHAKTI_MARKER) else {
    return String::new();
  };
  let rest = &url[idx + NYASABHAKTI_MARKER.len()..];
  if let Some(q_idx) = rest.find('?') {
    let query = rest[q_idx + 1..].split('#').next().unwrap_or("");
    for pair in query.split('&') {
      if let Some((k, v)) = pair.split_once('=') {
        if k.eq_ignore_ascii_case("book") {
          let decoded = percent_decode(v).trim().to_string();
          if !decoded.is_empty() {
            return decoded;
          }
        }
      }
    }
  }
  let base = strip_query_frag(rest).trim_matches('/');
  let parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
  for i in 0..parts.len() {
    if parts[i] == "books" && i + 1 < parts.len() {
      return percent_decode(parts[i + 1]).trim().to_string();
    }
  }
  String::new()
}

pub fn get_catalog_source_path(source_path: &str) -> String {
  let sp = source_path.trim();
  if sp.is_empty() {
    return String::new();
  }
  for prefix in [
    VV_PDFS_PREFIX,
    UT_DHARMA_PREFIX,
    MUKTABODHA_PREFIX,
    INDIKE_PREFIX,
    ADVAITA_SHARADA_PREFIX,
    NYASABHAKTI_PREFIX,
  ] {
    if let Some(rest) = sp.strip_prefix(prefix) {
      let mut body = rest.trim();
      if matches!(
        prefix,
        VV_PDFS_PREFIX | INDIKE_PREFIX | ADVAITA_SHARADA_PREFIX | NYASABHAKTI_PREFIX
      ) {
        body = body.trim_start_matches('/');
      }
      return format!("{}{}", prefix, body);
    }
  }
  let low = sp.to_lowercase();
  if low.contains(NYASABHAKTI_MARKER) {
    let id = nyasabhakti_book_id(sp);
    if !id.is_empty() {
      return format!("{}{}", NYASABHAKTI_PREFIX, id);
    }
    return sp.to_string();
  }
  if low.contains(ADVAITA_SHARADA_MARKER) {
    let slug = advaita_sharada_slug(sp);
    if !slug.is_empty() {
      return format!("{}{}", ADVAITA_SHARADA_PREFIX, slug);
    }
    return sp.to_string();
  }
  if low.contains(INDIKE_PRAMANA_MARKER) {
    let node_path = indike_node_path(sp);
    if !node_path.is_empty() {
      return format!("{}{}", INDIKE_PREFIX, node_path);
    }
    return sp.to_string();
  }
  if low.contains(UT_SANSKRIT_MARKER) {
    let slug = last_url_segment(sp);
    if !slug.is_empty()
      && !matches!(
        slug.to_lowercase().as_str(),
        "dharmasastra" | "sanskrit" | "resources"
      )
    {
      return format!("{}{}", UT_DHARMA_PREFIX, slug);
    }
    return sp.to_string();
  }
  if low.contains("muktabodha") || low.contains("muktalib") {
    let mut name = last_url_segment(sp);
    if let Some((stem, ext)) = name.rsplit_once('.') {
      if matches!(ext.to_lowercase().as_str(), "md" | "html" | "htm" | "txt") && !stem.is_empty() {
        name = stem.to_string();
      }
    }
    if !name.is_empty() {
      return format!("{}{}", MUKTABODHA_PREFIX, name);
    }
    return sp.to_string();
  }
  if let Some(marker_idx) = low.find(GRANTHA_MARKER) {
    let mut rest = &sp[marker_idx + GRANTHA_MARKER.len()..];
    if rest.starts_with('H') || rest.starts_with('h') {
      if rest.len() == 1 || rest.as_bytes()[1] == b'/' {
        rest = &rest[1..];
      }
    }
    let rest_clean = rest.trim_start_matches('/').trim();
    if !rest_clean.is_empty() {
      return format!("{}{}", VV_PDFS_PREFIX, rest_clean);
    }
    return sp.to_string();
  }
  if sp.contains("://")
    || sp.starts_with('/')
    || sp.starts_with('\\')
    || sp.starts_with('~')
    || (sp.len() > 2 && sp.as_bytes()[1] == b':')
  {
    return sp.to_string();
  }
  format!("{}{}", VV_PDFS_PREFIX, sp.trim_start_matches('/'))
}

pub fn clean_cell(val: &str, multi_url: bool) -> String {
  let no_tab = val.replace('\t', " ");
  if multi_url {
    let parts: Vec<&str> = no_tab.split_whitespace().collect();
    parts.join(" ")
  } else {
    no_tab
      .split(['\r', '\n'])
      .collect::<Vec<_>>()
      .join(" ")
      .trim()
      .to_string()
  }
}

pub type TsvRow = HashMap<String, String>;

pub fn normalize_row(row: &TsvRow, default_pending: &str) -> TsvRow {
  let sp = get_catalog_source_path(&clean_cell(
    row.get("source_path").map(String::as_str).unwrap_or(""),
    false,
  ));
  let mut out = HashMap::new();
  out.insert("source_path".to_string(), sp);
  out.insert(
    "archive_urls".to_string(),
    clean_cell(row.get("archive_urls").map(String::as_str).unwrap_or(""), true),
  );
  out.insert(
    "site_path".to_string(),
    clean_cell(row.get("site_path").map(String::as_str).unwrap_or(""), true),
  );
  out.insert(
    "map_source".to_string(),
    clean_cell(row.get("map_source").map(String::as_str).unwrap_or(""), false),
  );
  out.insert(
    "Pending".to_string(),
    clean_cell(
      row.get("Pending").map(String::as_str).unwrap_or(default_pending),
      false,
    ),
  );
  out
}

pub fn parse_tsv_text(text: &str) -> (Vec<String>, Vec<(usize, TsvRow)>) {
  let lines: Vec<&str> = text.lines().collect();
  if lines.is_empty() {
    return (HEADER.iter().map(|s| s.to_string()).collect(), Vec::new());
  }
  let hdr: Vec<String> = lines[0].split('\t').map(|s| s.to_string()).collect();
  let mut rows = Vec::new();
  for (idx, line) in lines[1..].iter().enumerate() {
    if line.trim().is_empty() {
      continue;
    }
    let cols: Vec<&str> = line.split('\t').collect();
    let mut rec = HashMap::new();
    for (i, col) in hdr.iter().enumerate() {
      rec.insert(col.clone(), cols.get(i).copied().unwrap_or("").to_string());
    }
    rows.push((idx + 2, rec));
  }
  (hdr, rows)
}

pub fn format_sorted_tsv(rows: &[TsvRow]) -> String {
  let mut sorted: Vec<&TsvRow> = rows.iter().collect();
  sorted.sort_by(|a, b| {
    let ka = (
      a.get("source_path").map(String::as_str).unwrap_or(""),
      a.get("Pending").map(String::as_str).unwrap_or(""),
      a.get("site_path").map(String::as_str).unwrap_or(""),
    );
    let kb = (
      b.get("source_path").map(String::as_str).unwrap_or(""),
      b.get("Pending").map(String::as_str).unwrap_or(""),
      b.get("site_path").map(String::as_str).unwrap_or(""),
    );
    ka.cmp(&kb)
  });
  let mut out_lines = Vec::with_capacity(sorted.len() + 1);
  out_lines.push(HEADER.join("\t"));
  for r in sorted {
    let line = [
      clean_cell(r.get("source_path").map(String::as_str).unwrap_or(""), false),
      clean_cell(r.get("archive_urls").map(String::as_str).unwrap_or(""), true),
      clean_cell(r.get("site_path").map(String::as_str).unwrap_or(""), true),
      clean_cell(r.get("map_source").map(String::as_str).unwrap_or(""), false),
      clean_cell(r.get("Pending").map(String::as_str).unwrap_or(""), false),
    ]
    .join("\t");
    out_lines.push(line);
  }
  out_lines.join("\n") + "\n"
}

pub fn prepare_write_tsv(rows: &[TsvRow], normalize_source_paths: bool) -> (String, usize) {
  let mut normed: Vec<TsvRow> = Vec::new();
  for r in rows {
    let sp = clean_cell(r.get("source_path").map(String::as_str).unwrap_or(""), false);
    let au = clean_cell(r.get("archive_urls").map(String::as_str).unwrap_or(""), false);
    let st = clean_cell(r.get("site_path").map(String::as_str).unwrap_or(""), false);
    if sp.is_empty() && au.is_empty() && st.is_empty() {
      continue;
    }
    if normalize_source_paths {
      normed.push(normalize_row(r, ""));
    } else {
      let mut m = HashMap::new();
      for col in HEADER {
        m.insert(
          col.to_string(),
          clean_cell(
            r.get(col).map(String::as_str).unwrap_or(""),
            col == "archive_urls" || col == "site_path",
          ),
        );
      }
      normed.push(m);
    }
  }
  let count = normed.len();
  (format_sorted_tsv(&normed), count)
}

pub fn append_rows_pure(
  tsv_text: &str,
  incoming_rows: &[TsvRow],
  pending: &str,
) -> (Option<String>, usize, usize, usize) {
  let (_, parsed) = parse_tsv_text(tsv_text);
  let mut cur_rows: Vec<TsvRow> = parsed.into_iter().map(|(_, r)| r).collect();
  let mut existing: HashSet<String> = cur_rows
    .iter()
    .map(|r| r.get("source_path").cloned().unwrap_or_default())
    .collect();
  let mut to_add = Vec::new();
  let mut skipped = 0usize;
  for r in incoming_rows {
    let nr = normalize_row(r, pending);
    let sp = nr.get("source_path").cloned().unwrap_or_default();
    if sp.is_empty() || existing.contains(&sp) {
      skipped += 1;
      continue;
    }
    existing.insert(sp);
    to_add.push(nr);
  }
  let added = to_add.len();
  let total_rows = cur_rows.len() + added;
  let payload = if added > 0 {
    cur_rows.extend(to_add);
    Some(format_sorted_tsv(&cur_rows))
  } else {
    None
  };
  (payload, added, skipped, total_rows)
}

pub fn update_site_paths_pure(
  tsv_text: &str,
  updates: &HashMap<String, String>,
) -> (Option<String>, usize, Vec<String>) {
  let norm_updates: HashMap<String, String> = updates
    .iter()
    .map(|(k, v)| (get_catalog_source_path(k), clean_cell(v, true)))
    .collect();
  if norm_updates.is_empty() {
    return (None, 0, Vec::new());
  }
  let (_, parsed) = parse_tsv_text(tsv_text);
  let mut cur_rows: Vec<TsvRow> = parsed.into_iter().map(|(_, r)| r).collect();
  let mut seen = HashSet::new();
  let mut updated = 0usize;
  for r in &mut cur_rows {
    let sp = r.get("source_path").cloned().unwrap_or_default();
    if let Some(new_url) = norm_updates.get(&sp) {
      seen.insert(sp);
      if r.get("site_path").map(String::as_str).unwrap_or("") != new_url {
        r.insert("site_path".to_string(), new_url.clone());
        updated += 1;
      }
    }
  }
  let mut missing: Vec<String> = norm_updates
    .keys()
    .filter(|sp| !seen.contains(*sp))
    .cloned()
    .collect();
  missing.sort();
  let payload = if updated > 0 {
    Some(format_sorted_tsv(&cur_rows))
  } else {
    None
  };
  (payload, updated, missing)
}

pub fn update_map_sources_pure(
  tsv_text: &str,
  replacements: &HashMap<String, String>,
) -> (Option<String>, usize) {
  if replacements.is_empty() {
    return (None, 0);
  }
  let (_, parsed) = parse_tsv_text(tsv_text);
  let mut cur_rows: Vec<TsvRow> = parsed.into_iter().map(|(_, r)| r).collect();
  let mut updated = 0usize;
  for r in &mut cur_rows {
    let ms = r.get("map_source").cloned().unwrap_or_default();
    if let Some(rep) = replacements.get(&ms) {
      if rep != &ms {
        r.insert("map_source".to_string(), clean_cell(rep, false));
        updated += 1;
      }
    }
  }
  let payload = if updated > 0 {
    Some(format_sorted_tsv(&cur_rows))
  } else {
    None
  };
  (payload, updated)
}

pub fn delete_rows_pure(tsv_text: &str, source_paths: &[String]) -> (Option<String>, usize) {
  let targets: BTreeSet<String> = source_paths
    .iter()
    .map(|sp| get_catalog_source_path(sp))
    .collect();
  if targets.is_empty() {
    return (None, 0);
  }
  let (_, parsed) = parse_tsv_text(tsv_text);
  let cur_len = parsed.len();
  let kept: Vec<TsvRow> = parsed
    .into_iter()
    .map(|(_, r)| r)
    .filter(|r| !targets.contains(r.get("source_path").map(String::as_str).unwrap_or("")))
    .collect();
  let deleted = cur_len - kept.len();
  let payload = if deleted > 0 {
    Some(format_sorted_tsv(&kept))
  } else {
    None
  };
  (payload, deleted)
}

pub fn clear_pending_pure(tsv_text: &str) -> (Option<String>, usize) {
  let (_, parsed) = parse_tsv_text(tsv_text);
  let mut cur_rows: Vec<TsvRow> = parsed.into_iter().map(|(_, r)| r).collect();
  let mut cleared = 0usize;
  for r in &mut cur_rows {
    if !r.get("Pending").map(String::as_str).unwrap_or("").trim().is_empty() {
      r.insert("Pending".to_string(), String::new());
      cleared += 1;
    }
  }
  let payload = if cleared > 0 {
    Some(format_sorted_tsv(&cur_rows))
  } else {
    None
  };
  (payload, cleared)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_catalog_source_paths() {
    assert_eq!(
      get_catalog_source_path("/media/vvasuki/vData/text/granthasangrahaH/AgamaH/book.pdf"),
      "vv-pdfs:AgamaH/book.pdf"
    );
    assert_eq!(
      get_catalog_source_path("https://sites.utexas.edu/sanskrit/resources/dharmasastra/mitak%E1%B9%A3ara/?x=1"),
      "ut-dharma:mitakṣara"
    );
    assert_eq!(
      get_catalog_source_path("https://indike.org/pramana/api/v1/nodes/in.darsana.all.gita/content?format=json"),
      "indike:in.darsana.all.gita"
    );
    assert_eq!(
      get_catalog_source_path("https://advaitasharada.sringeri.net/split/brahmasutra-bhashya/1/BM/"),
      "advaitasharada:brahmasutra-bhashya/BM"
    );
    assert_eq!(
      get_catalog_source_path("https://nyasabhakti.com/book-reader/?book=Sribhashya_RGM&wc=Sribhashya_RGM-text-style-v0001-20261110&page=page-0001"),
      "nyasabhakti:Sribhashya_RGM"
    );
    assert_eq!(
      get_catalog_source_path("https://nyasabhakti.com/book-reader/books/gitabhashya-nsa-kannada/book.json"),
      "nyasabhakti:gitabhashya-nsa-kannada"
    );
  }
}

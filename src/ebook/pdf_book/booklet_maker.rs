//! Port of pure math from `doc_curation.ebook.pdf_book.booklet_maker`.
//! PyPDF/reportlab page manipulation stays in the Python shell.

/// Compute transform matrix `[scale, 0, 0, scale, tx, ty]` to place a source box
/// into a target slot with optional gutter, preserving aspect ratio.
pub fn get_page_transform_values(
  ll_x: f64,
  ll_y: f64,
  ur_x: f64,
  ur_y: f64,
  target_w: f64,
  target_h: f64,
  offset_x: f64,
  is_right_page: bool,
  gutter: f64,
) -> [f64; 6] {
  let w = ur_x - ll_x;
  let h = ur_y - ll_y;
  let slot_w = target_w - gutter;
  let slot_h = target_h;
  let slot_x = if is_right_page { offset_x + gutter } else { offset_x };
  // Guard against degenerate pages.
  let scale = if w == 0.0 || h == 0.0 { 1.0 } else { (slot_w / w).min(slot_h / h) };
  let scaled_w = w * scale;
  let scaled_h = h * scale;
  let tx = slot_x + (slot_w - scaled_w) / 2.0 - (ll_x * scale);
  let ty = (slot_h - scaled_h) / 2.0 - (ll_y * scale);
  [scale, 0.0, 0.0, scale, tx, ty]
}

fn format_float(v: f64) -> String {
  format!("{v:.6}")
}

fn page_to_xobject(
  src: &lopdf::Document,
  page_id: lopdf::ObjectId,
  dst: &mut lopdf::Document,
  obj_map: &mut std::collections::HashMap<lopdf::ObjectId, lopdf::ObjectId>,
) -> Result<(lopdf::ObjectId, [f64; 4]), String> {
  fn copy_obj(
    src: &lopdf::Document,
    dst: &mut lopdf::Document,
    obj: &lopdf::Object,
    map: &mut std::collections::HashMap<lopdf::ObjectId, lopdf::ObjectId>,
  ) -> Result<lopdf::Object, String> {
    match obj {
      lopdf::Object::Reference(id) => {
        if let Some(&nid) = map.get(id) {
          return Ok(lopdf::Object::Reference(nid));
        }
        let orig = src.get_object(*id).map_err(|e| e.to_string())?.clone();
        let pid = dst.new_object_id();
        map.insert(*id, pid);
        let cloned = copy_obj(src, dst, &orig, map)?;
        dst.objects.insert(pid, cloned);
        Ok(lopdf::Object::Reference(pid))
      }
      lopdf::Object::Array(a) => Ok(lopdf::Object::Array(
        a.iter().map(|x| copy_obj(src, dst, x, map)).collect::<Result<Vec<_>, _>>()?,
      )),
      lopdf::Object::Dictionary(d) => {
        let mut nd = lopdf::Dictionary::new();
        for (k, v) in d.iter() {
          if k == b"Parent" {
            continue;
          }
          nd.set(k.clone(), copy_obj(src, dst, v, map)?);
        }
        Ok(lopdf::Object::Dictionary(nd))
      }
      lopdf::Object::Stream(st) => {
        let mut nd = lopdf::Dictionary::new();
        for (k, v) in st.dict.iter() {
          nd.set(k.clone(), copy_obj(src, dst, v, map)?);
        }
        Ok(lopdf::Object::Stream(lopdf::Stream::new(nd, st.content.clone())))
      }
      other => Ok(other.clone()),
    }
  }

  let bbox = crate::pdf::get_page_box(src, page_id, b"CropBox")
    .or_else(|| crate::pdf::get_page_box(src, page_id, b"MediaBox"))
    .unwrap_or([0.0, 0.0, 595.0, 842.0]);
  let content_bytes = src.get_page_content(page_id);
  let res_obj = match src.get_object(page_id) {
    Ok(lopdf::Object::Dictionary(ref d)) => match d.get(b"Resources") {
      Ok(r) => copy_obj(src, dst, r, obj_map)?,
      Err(_) => lopdf::Object::Dictionary(lopdf::Dictionary::new()),
    },
    _ => lopdf::Object::Dictionary(lopdf::Dictionary::new()),
  };
  let mut xdict = lopdf::Dictionary::new();
  xdict.set("Type", "XObject");
  xdict.set("Subtype", "Form");
  xdict.set(
    "BBox",
    lopdf::Object::Array(bbox.iter().map(|&v| lopdf::Object::Real(v)).collect()),
  );
  xdict.set("Resources", res_obj);
  let stream = lopdf::Stream::new(xdict, content_bytes);
  Ok((dst.add_object(lopdf::Object::Stream(stream)), bbox))
}

fn build_separator_ops(w: f64, h: f64, mid_width: bool, stitch_points: bool) -> String {
  let mut ops = String::from("q 0 0 0 RG 0.5 w\n");
  if mid_width {
    ops.push_str(&format!("{} 0 m {} {} l S\n", format_float(w / 2.0), format_float(w / 2.0), format_float(h)));
  }
  if stitch_points {
    let x = w / 2.0;
    let r = 2.0;
    let offset = 1.5 * 28.3464567;
    for y in [h * 0.25 - offset, h * 0.25 + offset, h * 0.75 - offset, h * 0.75 + offset] {
      ops.push_str(&format!(
        "{} {} m {} {} l S\n{} {} m {} {} l S\n",
        format_float(x - r), format_float(y), format_float(x + r), format_float(y),
        format_float(x), format_float(y - r), format_float(x), format_float(y + r)
      ));
    }
  }
  ops.push_str("Q\n");
  ops
}

fn append_imposed_sheet(
  dst: &mut lopdf::Document,
  pages_id: lopdf::ObjectId,
  page_ids: &mut Vec<lopdf::Object>,
  sheet_w: f64,
  sheet_h: f64,
  placements: &[(Option<(lopdf::ObjectId, [f64; 4])>, [f64; 6])],
  overlay_ops: &str,
) -> Result<(), String> {
  let mut xobj_dict = lopdf::Dictionary::new();
  let mut content = String::new();
  for (idx, (xobj_opt, m)) in placements.iter().enumerate() {
    if let Some((xid, _)) = xobj_opt {
      let name = format!("P{idx}");
      xobj_dict.set(name.as_bytes(), lopdf::Object::Reference(*xid));
      content.push_str(&format!(
        "q {} {} {} {} {} {} cm /{name} Do Q\n",
        format_float(m[0]), format_float(m[1]), format_float(m[2]),
        format_float(m[3]), format_float(m[4]), format_float(m[5])
      ));
    }
  }
  content.push_str(overlay_ops);
  let mut res_dict = lopdf::Dictionary::new();
  res_dict.set("XObject", lopdf::Object::Dictionary(xobj_dict));
  let content_id = dst.add_object(lopdf::Stream::new(lopdf::Dictionary::new(), content.into_bytes()));
  let mut page_dict = lopdf::Dictionary::new();
  page_dict.set("Type", "Page");
  page_dict.set("Parent", pages_id);
  page_dict.set(
    "MediaBox",
    lopdf::Object::Array(vec![
      lopdf::Object::Real(0.0),
      lopdf::Object::Real(0.0),
      lopdf::Object::Real(sheet_w),
      lopdf::Object::Real(sheet_h),
    ]),
  );
  page_dict.set("Resources", lopdf::Object::Dictionary(res_dict));
  page_dict.set("Contents", lopdf::Object::Reference(content_id));
  let pid = dst.add_object(lopdf::Object::Dictionary(page_dict));
  page_ids.push(lopdf::Object::Reference(pid));
  Ok(())
}

fn finalize_booklet_doc(
  dst: &mut lopdf::Document,
  pages_id: lopdf::ObjectId,
  page_ids: Vec<lopdf::Object>,
  out_path: &std::path::Path,
  metadata: Option<&std::collections::HashMap<String, String>>,
  duplex: Option<&str>,
) -> Result<(), String> {
  let mut pdict = lopdf::Dictionary::new();
  pdict.set("Type", "Pages");
  pdict.set("Count", page_ids.len() as i64);
  pdict.set("Kids", lopdf::Object::Array(page_ids));
  dst.objects.insert(pages_id, lopdf::Object::Dictionary(pdict));

  let mut cat = lopdf::Dictionary::new();
  cat.set("Type", "Catalog");
  cat.set("Pages", pages_id);
  if let Some(dpx) = duplex {
    let mut vp = lopdf::Dictionary::new();
    vp.set("Duplex", lopdf::Object::Name(dpx.trim_start_matches('/').as_bytes().to_vec()));
    vp.set("PickTrayByPDFSize", lopdf::Object::Boolean(true));
    cat.set("ViewerPreferences", lopdf::Object::Dictionary(vp));
  }
  let cat_id = dst.add_object(lopdf::Object::Dictionary(cat));
  dst.trailer.set("Root", cat_id);

  if let Some(meta) = metadata {
    let mut info = lopdf::Dictionary::new();
    if let Some(t) = meta.get("title") {
      info.set("Title", lopdf::Object::string_literal(t.as_str()));
    }
    if let Some(a) = meta.get("author") {
      info.set("Author", lopdf::Object::string_literal(a.as_str()));
    }
    if !info.is_empty() {
      let iid = dst.add_object(lopdf::Object::Dictionary(info));
      dst.trailer.set("Info", iid);
    }
  }
  if let Some(p) = out_path.parent() {
    std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
  }
  dst.compress();
  dst.save(out_path).map_err(|e| e.to_string())?;
  Ok(())
}

pub fn to_booklet(
  input_pdf_path: &std::path::Path,
  output_pdf_path: Option<&std::path::Path>,
  sig_pages: Option<&[usize]>,
  signature_title: Option<&str>,
  metadata: Option<&std::collections::HashMap<String, String>>,
  gutter: f64,
  split_locus: Option<&[String]>,
) -> Result<std::path::PathBuf, String> {
  let src = lopdf::Document::load(input_pdf_path).map_err(|e| e.to_string())?;
  let src_pages = src.get_pages();
  let total_padded = src_pages.len();
  if total_padded == 0 {
    return Err("Empty input PDF".to_string());
  }
  let first_pid = *src_pages.values().next().unwrap();
  let mb0 = crate::pdf::get_page_box(&src, first_pid, b"MediaBox").unwrap_or([0.0, 0.0, 420.0, 595.0]);
  let orig_w = (mb0[2] - mb0[0]).abs();
  let orig_h = (mb0[3] - mb0[1]).abs();
  let sheet_w = orig_w * 2.0;

  let mut resolved_sig_pages: Vec<usize> = sig_pages.map(|s| s.to_vec()).unwrap_or_default();
  if let Some(texts) = split_locus {
    if !texts.is_empty() {
      let mut idxs = Vec::new();
      for t in texts {
        let pat = regex::escape(t);
        if let Ok(idx) = super::get_page_index_with_pattern(&pat, input_pdf_path, 0, None) {
          if idx > 0 {
            idxs.push(idx as usize);
          }
        }
      }
      idxs.sort_unstable();
      idxs.dedup();
      if !idxs.is_empty() {
        let mut bounds = vec![0usize];
        bounds.extend(idxs);
        bounds.push(total_padded);
        let counts: Vec<usize> = bounds.windows(2).map(|w| w[1] - w[0]).filter(|&c| c > 0).collect();
        if !counts.is_empty() {
          resolved_sig_pages = counts;
        }
      }
    }
  }
  if resolved_sig_pages.is_empty() {
    resolved_sig_pages.push(total_padded);
  }
  while resolved_sig_pages.iter().sum::<usize>() < total_padded {
    resolved_sig_pages.push(*resolved_sig_pages.last().unwrap());
  }

  let mut sig_bounds = Vec::new();
  let mut sig_start = 0usize;
  for num_p in resolved_sig_pages {
    let sig_end = (sig_start + num_p).min(total_padded);
    if sig_start < sig_end {
      sig_bounds.push((sig_start, sig_end));
    }
    sig_start = sig_end;
  }

  let mut dst = lopdf::Document::with_version("1.5");
  let pages_id = dst.new_object_id();
  let mut out_page_ids = Vec::new();
  let mut obj_map = std::collections::HashMap::new();
  let mut xobjs = Vec::with_capacity(total_padded);
  for pno in 1..=total_padded {
    let pid = *src_pages.get(&(pno as u32)).unwrap();
    xobjs.push(page_to_xobject(&src, pid, &mut dst, &mut obj_map)?);
  }

  let overlay_outer = build_separator_ops(sheet_w, orig_h, true, true);
  let overlay_inner = build_separator_ops(sheet_w, orig_h, false, true);
  let mut sig_count = 1usize;

  for (s0, s1) in sig_bounds {
    let mut slice: Vec<Option<(lopdf::ObjectId, [f64; 4])>> = xobjs[s0..s1].iter().copied().map(Some).collect();
    if s0 != 0 {
      if let Some(stitle) = signature_title {
        let title_txt = format!(
          "{}\n{}\n{stitle} {sig_count}",
          metadata.and_then(|m| m.get("title")).map(String::as_str).unwrap_or(""),
          metadata.and_then(|m| m.get("author")).map(String::as_str).unwrap_or(""),
        );
        let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let tp = tmp.path().join("sig.pdf");
        if super::create_page_pdf(&title_txt, orig_w, orig_h, super::SKT_FONT, 30.0, &tp).is_ok() {
          if let Ok(tdoc) = lopdf::Document::load(&tp) {
            if let Some(&tpid) = tdoc.get_pages().values().next() {
              let mut tmap = std::collections::HashMap::new();
              if let Ok(tx) = page_to_xobject(&tdoc, tpid, &mut dst, &mut tmap) {
                slice.insert(0, Some(tx));
              }
            }
          }
        }
      }
    }
    while slice.len() % 4 != 0 {
      slice.push(None);
    }
    let sig_len = slice.len();
    let num_sheets = sig_len / 2;
    for i in 0..num_sheets {
      let (l_idx, r_idx) = if i % 2 == 0 {
        (sig_len - 1 - i, i)
      } else {
        (i, sig_len - 1 - i)
      };
      let left = slice[l_idx];
      let right = slice[r_idx];
      let ml = if let Some((_, b)) = left {
        get_page_transform_values(b[0], b[1], b[2], b[3], orig_w, orig_h, 0.0, false, gutter)
      } else {
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
      };
      let mr = if let Some((_, b)) = right {
        get_page_transform_values(b[0], b[1], b[2], b[3], orig_w, orig_h, orig_w, true, gutter)
      } else {
        [1.0, 0.0, 0.0, 1.0, orig_w, 0.0]
      };
      let ov = if i == 0 || i + 1 == num_sheets {
        &overlay_outer
      } else {
        &overlay_inner
      };
      append_imposed_sheet(&mut dst, pages_id, &mut out_page_ids, sheet_w, orig_h, &[(left, ml), (right, mr)], ov)?;
    }
    sig_count += 1;
  }

  let out_path = match output_pdf_path {
    Some(p) => p.to_path_buf(),
    None => std::path::PathBuf::from(
      input_pdf_path
        .to_string_lossy()
        .replace(".pdf", &format!("_LandShortEdge_{}P_booklet.pdf", sig_count - 1)),
    ),
  };
  finalize_booklet_doc(&mut dst, pages_id, out_page_ids, &out_path, metadata, Some("DuplexFlipShortEdge"))?;
  Ok(out_path)
}

pub fn duplicated_booklet(
  input_pdf_path: &std::path::Path,
  output_pdf_path: Option<&std::path::Path>,
) -> Result<std::path::PathBuf, String> {
  let src = lopdf::Document::load(input_pdf_path).map_err(|e| e.to_string())?;
  let src_pages = src.get_pages();
  if src_pages.is_empty() {
    return Err("Empty input PDF".to_string());
  }
  let first_pid = *src_pages.values().next().unwrap();
  let mb0 = crate::pdf::get_page_box(&src, first_pid, b"MediaBox").unwrap_or([0.0, 0.0, 420.0, 595.0]);
  let orig_w = (mb0[2] - mb0[0]).abs();
  let orig_h = (mb0[3] - mb0[1]).abs();

  let mut dst = lopdf::Document::with_version("1.5");
  let pages_id = dst.new_object_id();
  let mut out_page_ids = Vec::new();
  let mut obj_map = std::collections::HashMap::new();
  let mut xobjs: Vec<Option<(lopdf::ObjectId, [f64; 4])>> = Vec::with_capacity(src_pages.len());
  for pno in 1..=src_pages.len() {
    let pid = *src_pages.get(&(pno as u32)).unwrap();
    xobjs.push(Some(page_to_xobject(&src, pid, &mut dst, &mut obj_map)?));
  }
  while xobjs.len() % 4 != 0 {
    xobjs.push(None);
  }
  let total = xobjs.len();
  for i in 0..(total / 2) {
    let (l_idx, r_idx) = if i % 2 == 0 {
      (total - 1 - i, i)
    } else {
      (i, total - 1 - i)
    };
    let left = xobjs[l_idx];
    let right = xobjs[r_idx];
    append_imposed_sheet(
      &mut dst,
      pages_id,
      &mut out_page_ids,
      orig_w * 2.0,
      orig_h * 2.0,
      &[
        (left, [1.0, 0.0, 0.0, 1.0, 0.0, orig_h]),
        (right, [1.0, 0.0, 0.0, 1.0, orig_w, orig_h]),
        (left, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]),
        (right, [1.0, 0.0, 0.0, 1.0, orig_w, 0.0]),
      ],
      "",
    )?;
  }
  let out_path = match output_pdf_path {
    Some(p) => p.to_path_buf(),
    None => std::path::PathBuf::from(input_pdf_path.to_string_lossy().replace(".pdf", "_dup_booklet.pdf")),
  };
  finalize_booklet_doc(&mut dst, pages_id, out_page_ids, &out_path, None, None)?;
  Ok(out_path)
}

pub fn cbr_to_booklet(
  cbr_path: &std::path::Path,
  output_pdf_path: Option<&std::path::Path>,
  sig_pages: Option<&[usize]>,
  gutter: f64,
) -> Result<std::path::PathBuf, String> {
  let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
  let temp_pdf = tmp.path().join("cbr_temp.pdf");
  super::cbr_to_temp_pdf(cbr_path, &temp_pdf)?;
  let out = output_pdf_path
    .map(|p| p.to_path_buf())
    .unwrap_or_else(|| cbr_path.with_extension("booklet.pdf"));
  to_booklet(&temp_pdf, Some(&out), sig_pages, None, None, gutter, None)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn test_identity_like() {
    let m = get_page_transform_values(0.0, 0.0, 100.0, 200.0, 100.0, 200.0, 0.0, false, 0.0);
    assert!((m[0] - 1.0).abs() < 1e-9);
    assert!((m[4]).abs() < 1e-9);
    assert!((m[5]).abs() < 1e-9);
  }

  #[test]
  fn test_gutter_right_page() {
    let m = get_page_transform_values(0.0, 0.0, 100.0, 100.0, 100.0, 100.0, 100.0, true, 10.0);
    // slot_w = 90, scale = 0.9, scaled_w=90, slot_x=110, tx = 110 + (0)/2 - 0 = 110
    assert!((m[0] - 0.9).abs() < 1e-9);
    assert!((m[4] - 110.0).abs() < 1e-9);
  }
}

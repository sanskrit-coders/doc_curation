"""Local helper for Kane-style 400/800 dpi footnote cropping, Kaggle VLM staging,
and deterministic application of scan-verified footnote diffs.
"""
from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Sequence

KAGGLE_BIN = os.environ.get("KAGGLE_BIN") or shutil.which("kaggle") or os.path.expanduser("~/.local/bin/kaggle")
DEFAULT_VLM_DATASET_ID = "vishvasvasuki/kane-vlm-footnote-audit-batch"
DEFAULT_VLM_KERNEL_ID = "vishvasvasuki/kane-vlm-footnote-audit"

DEFAULT_GGUF_REPO = "unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF"
DEFAULT_GGUF_FILE = "Qwen3-VL-30B-A3B-Instruct-Q4_K_M.gguf"
DEFAULT_MMPROJ_REPO = "unsloth/Qwen3-VL-30B-A3B-Instruct-GGUF"
DEFAULT_MMPROJ_FILE = "mmproj-F16.gguf"

_PAGE_MARKER_RE = re.compile(r"\[\[P(\d+)\]\]")
_FN_REF_RE = re.compile(r"\[\^([^\]\n]+)\](?!:)")
_FN_DEF_RE = re.compile(r"^\[\^([^\]\n]+)\]:(.*)$")
_WRAPPER_RE = re.compile(r"\[\[(?!P\d+\]\])([^|\[\]\n]+)\|([^\[\]\n]+)\]\]")


@dataclass(frozen=True)
class AuditTarget:
  """One Markdown file (and optional inclusive page window) to audit."""

  vol: str
  rel_path: str
  min_page: int
  max_page: int
  extra_pages: tuple[int, ...] = ()


DEFAULT_KANE_REMAINING_TARGETS: tuple[AuditTarget, ...] = (
  AuditTarget("v4", "2_antyeShTi_Ashaucha_shuddhi/08_shuddhi.md", 267, 333),
  AuditTarget("v4", "3_shrAddha/09_Introduction.md", 449, 515, extra_pages=(433, 440)),
  AuditTarget("v3", "1_rAjadharma/05_rAShTra.md", 132, 177),
  AuditTarget("v3", "1_rAjadharma/06_Durga.md", 178, 183),
  AuditTarget("v3", "1_rAjadharma/07_kosha.md", 184, 199),
  AuditTarget("v3", "1_rAjadharma/08_Bala.md", 200, 215),
  AuditTarget("v3", "1_rAjadharma/09_Mitra.md", 216, 234),
  AuditTarget("v3", "1_rAjadharma/10_Purpose_of_the_Study_of_rAjadharma.md", 235, 241),
  AuditTarget("v3", "2_vyavahAra/11_Introduction.md", 242, 316),
  AuditTarget("v3", "2_vyavahAra/12_Bhukti.md", 317, 329),
  AuditTarget("v3", "2_vyavahAra/13_Witnesses.md", 330, 360),
  AuditTarget("v3", "2_vyavahAra/14_Ordeals.md", 361, 378),
  AuditTarget("v3", "2_vyavahAra/15_Decision.md", 379, 410),
  AuditTarget("v3", "2_vyavahAra/16_Contracts.md", 452, 461),
  AuditTarget("v3", "2_vyavahAra/18_sambhUya-samutthAna.md", 466, 470),
  AuditTarget("v3", "2_vyavahAra/27_dAyabhAga.md", 660, 661),
  AuditTarget("v3", "2_vyavahAra/29_Order_of_Succession_After_the_Son.md", 700, 769),
  AuditTarget("v3", "3_sadAchAra/34_Kalivarjya.md", 909, 968),
)


def detect_footnote_rule_y(img_gray) -> tuple[int | None, float]:
  """Locate the horizontal footnote separator rule in a bottom page crop.

  Uses a skew-tolerant 21-px vertical minimum filter and adaptive median
  background contrast so faint rules on aged paper and slightly tilted scans
  are both detected cleanly.
  """
  import numpy as np
  from scipy.ndimage import minimum_filter1d

  h, w = img_gray.shape
  if h < 80 or w < 80:
    return None, 0.0
  bg = float(np.median(img_gray))
  band = img_gray[:, int(w * 0.18):int(w * 0.78)].astype(np.float32)
  vmin = minimum_filter1d(band, size=21, axis=0)
  row_dark_frac = (band < (bg - 25.0)).mean(axis=1)
  p60 = np.percentile(vmin, 60, axis=1)
  best_y: int | None = None
  best_score = 0.0
  for y in range(40, int(h * 0.92)):
    drop = bg - p60[y]
    if drop > 12.0:
      above = float(row_dark_frac[max(0, y - 40):max(0, y - 14)].mean())
      below = float(row_dark_frac[min(h, y + 14):min(h, y + 40)].mean())
      if above < 0.08 and below < 0.08:
        score = float(drop - 100.0 * (above + below))
        if score > best_score:
          best_score = score
          best_y = y
  return best_y, round(best_score, 2)


def parse_markdown_footnotes(text: str) -> tuple[dict[str, dict[str, Any]], list[dict[str, Any]]]:
  """Parse ``[^id]:`` definitions (inline & 4-space indented) and body ref page windows."""
  lines = text.splitlines(keepends=True)
  defs: dict[str, dict[str, Any]] = {}
  def_line_mask = [False] * len(lines)

  i = 0
  while i < len(lines):
    raw_line = lines[i].rstrip("\r\n")
    m = _FN_DEF_RE.match(raw_line)
    if not m:
      i += 1
      continue
    fn_id = m.group(1)
    first_tail = m.group(2)
    def_line_mask[i] = True
    if first_tail.strip():
      # Single-line definition, also consume any accidental indented continuation lines
      body_parts = [first_tail.lstrip()]
      j = i + 1
      while j < len(lines) and lines[j].startswith("    "):
        def_line_mask[j] = True
        body_parts.append(lines[j].rstrip("\r\n")[4:])
        j += 1
      defs[fn_id] = {
        "fn_id": fn_id,
        "style": "inline",
        "body": "\n".join(body_parts),
        "start_line": i,
        "end_line": j,
      }
      i = j
    else:
      # Indented block definition (`[^id]:\n    ...`), possibly multi-paragraph
      j = i + 1
      indented_lines: list[str] = []
      while j < len(lines):
        cur = lines[j].rstrip("\r\n")
        if cur.startswith("    "):
          def_line_mask[j] = True
          indented_lines.append(cur[4:])
          j += 1
        elif cur.strip() == "":
          k = j + 1
          while k < len(lines) and lines[k].strip() == "":
            k += 1
          if k < len(lines) and lines[k].startswith("    "):
            for b in range(j, k):
              def_line_mask[b] = True
              indented_lines.append("")
            j = k
            continue
          break
        else:
          break
      defs[fn_id] = {
        "fn_id": fn_id,
        "style": "indented",
        "body": "\n".join(indented_lines),
        "start_line": i,
        "end_line": j,
      }
      i = j

  # Group non-definition text into paragraphs to compute [p_para_start .. p_at_ref] per ref
  refs: list[dict[str, Any]] = []
  cur_page: int | None = None
  para_buf: list[str] = []

  def _flush_para() -> None:
    nonlocal cur_page
    if not para_buf:
      return
    para_txt = "".join(para_buf)
    para_buf.clear()
    p_start = cur_page
    para_ref_list: list[tuple[str, int | None]] = []
    scan_p = cur_page
    for tok in re.finditer(r"\[\[P(\d+)\]\]|\[\^([^\]\n]+)\](?!:)", para_txt):
      if tok.group(1):
        scan_p = int(tok.group(1))
      else:
        para_ref_list.append((tok.group(2), scan_p))
    cur_page = scan_p
    is_clustered = (
      len(para_ref_list) > 1
      and p_start is not None
      and cur_page is not None
      and cur_page > p_start
      and bool(re.search(r"(\[\^[^\]]+\]){2,}", para_txt))
    )
    for fid, p_ref in para_ref_list:
      refs.append(
        {
          "fn_id": fid,
          "p_at_ref": p_ref,
          "p_para_start": p_start,
          "is_clustered": is_clustered,
        }
      )

  for idx, ln in enumerate(lines):
    if def_line_mask[idx] or ln.strip() == "":
      _flush_para()
    else:
      para_buf.append(ln)
  _flush_para()
  return defs, refs


def _page_candidates_for_ref(ref: dict[str, Any], min_page: int, max_page: int, extra_pages: set[int]) -> tuple[list[int], bool]:
  fid = ref["fn_id"]
  pm = re.match(r"^(\d+)_", fid)
  if pm:
    p = int(pm.group(1))
    if (min_page <= p <= max_page) or (p in extra_pages):
      return [p], False
    return [], False
  p_ref = ref["p_at_ref"]
  p_start = ref["p_para_start"]
  if p_ref is None:
    return [], False
  if ref["is_clustered"] and p_start is not None and p_start < p_ref:
    cands = [p for p in range(p_start, p_ref + 1) if (min_page <= p <= max_page) or (p in extra_pages)]
    return cands, len(cands) > 1
  if (min_page <= p_ref <= max_page) or (p_ref in extra_pages):
    return [p_ref], False
  return [], False


def render_crops_for_pages(
  pdf_path: str | Path,
  pages: Sequence[int],
  *,
  pdf_offset: int,
  existing_400_dir: str | Path | None,
  out_400_dir: str | Path,
  out_800_dir: str | Path,
  bottom_crop_frac: float = 0.55,
  rule_score_threshold: float = 10.0,
  jpeg_quality: int = 88,
) -> dict[int, dict[str, str]]:
  """Ensure 400 dpi bottom crops and tight 800 dpi footnote-band crops exist for ``pages``."""
  import cv2
  import pymupdf

  out4 = Path(out_400_dir)
  out8 = Path(out_800_dir)
  out4.mkdir(parents=True, exist_ok=True)
  out8.mkdir(parents=True, exist_ok=True)
  ex4 = Path(existing_400_dir) if existing_400_dir else None

  doc = pymupdf.open(str(pdf_path))
  rendered: dict[int, dict[str, str]] = {}

  for p in sorted(set(pages)):
    idx1 = p + pdf_offset
    if idx1 < 1 or idx1 > len(doc):
      continue
    fname = f"P{p:03d}_pdf{idx1:04d}.jpg"
    p4 = out4 / fname
    p8 = out8 / fname

    if not p4.is_file():
      src_match = None
      if ex4 and ex4.is_dir():
        cands = sorted(ex4.glob(f"P{p:03d}_pdf*.jpg")) or sorted(ex4.glob(f"P{p}_pdf*.jpg"))
        if cands:
          src_match = cands[0]
      if src_match:
        shutil.copy2(src_match, p4)
      else:
        page = doc[idx1 - 1]
        r = page.rect
        clip4 = pymupdf.Rect(r.x0, r.y0 + r.height * (1.0 - bottom_crop_frac), r.x1, r.y1)
        page.get_pixmap(dpi=400, clip=clip4, alpha=False).save(str(p4), jpg_quality=jpeg_quality)

    if not p8.is_file():
      img_gray = cv2.imread(str(p4), cv2.IMREAD_GRAYSCALE)
      page = doc[idx1 - 1]
      r = page.rect
      crop4_top_pt = (
        max(r.y0, r.y1 - img_gray.shape[0] * 72.0 / 400.0)
        if img_gray is not None
        else (r.y0 + r.height * (1.0 - bottom_crop_frac))
      )
      ry, score = detect_footnote_rule_y(img_gray) if img_gray is not None else (None, 0.0)
      if ry is not None and score >= rule_score_threshold:
        y_top_pt = max(r.y0, crop4_top_pt + max(0.0, (ry - 110) * 72.0 / 400.0))
      else:
        y_top_pt = r.y0 + r.height * 0.45
      clip8 = pymupdf.Rect(r.x0, y_top_pt, r.x1, r.y1)
      page.get_pixmap(dpi=800, clip=clip8, alpha=False).save(str(p8), jpg_quality=jpeg_quality)

    rendered[p] = {"c400": str(p4), "c800": str(p8)}
  doc.close()
  return rendered


def build_audit_manifest(
  history_dir: str | Path,
  targets: Sequence[AuditTarget],
  crop_map_by_vol: dict[str, dict[int, dict[str, str]]],
  staging_dir: str | Path,
) -> list[dict[str, Any]]:
  """Build page-grouped ``audit_manifest.json`` entries pointing to staged crops."""
  hist = Path(history_dir)
  st = Path(staging_dir)
  tasks: list[dict[str, Any]] = []

  for tgt in targets:
    md_path = hist / tgt.vol / tgt.rel_path
    text = md_path.read_text(encoding="utf-8")
    defs, refs = parse_markdown_footnotes(text)
    extra_set = set(tgt.extra_pages)

    seen_fids: set[str] = set()
    page_bucket: dict[int, list[dict[str, Any]]] = {}
    for ref in refs:
      fid = ref["fn_id"]
      if fid in seen_fids or fid not in defs:
        continue
      cands, ambig = _page_candidates_for_ref(ref, tgt.min_page, tgt.max_page, extra_set)
      if not cands:
        continue
      seen_fids.add(fid)
      d = defs[fid]
      for cp in cands:
        page_bucket.setdefault(cp, []).append(
          {
            "fn_id": fid,
            "raw_def": d["body"],
            "ambiguous_window": ambig,
            "has_wrapper": bool(_WRAPPER_RE.search(d["body"])),
          }
        )

    vol_crops = crop_map_by_vol.get(tgt.vol, {})
    for page in sorted(page_bucket):
      if page not in vol_crops:
        continue
      cinfo = vol_crops[page]
      nxt = vol_crops.get(page + 1)
      attach_next = nxt is not None
      tasks.append(
        {
          "task_id": f"{tgt.vol}/{tgt.rel_path}#P{page}",
          "vol": tgt.vol,
          "md_rel": f"{tgt.vol}/{tgt.rel_path}",
          "page": page,
          "image_800": str(Path(cinfo["c800"]).relative_to(st)),
          "image_400": str(Path(cinfo["c400"]).relative_to(st)),
          "next_image_800": str(Path(nxt["c800"]).relative_to(st)) if (attach_next and nxt) else None,
          "next_image_400": str(Path(nxt["c400"]).relative_to(st)) if (attach_next and nxt) else None,
          "footnotes": page_bucket[page],
        }
      )
  return tasks


def stage_vlm_footnote_dataset(
  history_dir: str | Path,
  staging_dir: str | Path,
  dataset_id: str = DEFAULT_VLM_DATASET_ID,
  *,
  targets: Sequence[AuditTarget] = DEFAULT_KANE_REMAINING_TARGETS,
  pdf_paths: dict[str, str] | None = None,
  pdf_offsets: dict[str, int] | None = None,
  existing_400_dirs: dict[str, str] | None = None,
  gguf_repo: str = DEFAULT_GGUF_REPO,
  gguf_file: str = DEFAULT_GGUF_FILE,
  mmproj_repo: str = DEFAULT_MMPROJ_REPO,
  mmproj_file: str = DEFAULT_MMPROJ_FILE,
  filter_done_jsonl: str | Path | None = None,
  push: bool = False,
  version_msg: str = "Stage Kane v3/v4 remaining footnotes + 400/800 dpi crops",
) -> Path:
  """Stage only remaining ``.md`` files + matching 400/800 dpi crops as a Kaggle dataset."""
  hist = Path(history_dir)
  st = Path(staging_dir)
  if st.exists():
    shutil.rmtree(st)
  st.mkdir(parents=True)

  done_task_ids: set[str] = set()
  if filter_done_jsonl and Path(filter_done_jsonl).is_file():
    for ln in Path(filter_done_jsonl).read_text(encoding="utf-8").splitlines():
      if ln.strip():
        try:
          done_task_ids.add(json.loads(ln)["task_id"])
        except Exception:
          pass

  pdfs = pdf_paths or {
    "v4": "/media/vvasuki/vData/text/granthasangrahaH/kalpaH/kANe/v4.pdf",
    "v3": "/media/vvasuki/vData/text/granthasangrahaH/kalpaH/kANe/v3.pdf",
  }
  offsets = pdf_offsets or {"v4": 42, "v3": 49}
  ex4 = existing_400_dirs or {}
  crop_fracs = {"v4": 0.62, "v3": 0.55}

  # Build task list before rendering if filtering already-finished task_ids so we only copy/render needed pages
  pages_by_vol: dict[str, set[int]] = {}
  for tgt in targets:
    src_md = hist / tgt.vol / tgt.rel_path
    dst_md = st / "md" / tgt.vol / tgt.rel_path
    dst_md.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src_md, dst_md)
    ps = pages_by_vol.setdefault(tgt.vol, set())
    for p in range(tgt.min_page, tgt.max_page + 1):
      if done_task_ids and f"{tgt.vol}/{tgt.rel_path}#P{p}" in done_task_ids:
        continue
      ps.add(p)
      ps.add(p + 1)
    for ep in tgt.extra_pages:
      if done_task_ids and f"{tgt.vol}/{tgt.rel_path}#P{ep}" in done_task_ids:
        continue
      ps.add(ep)
      ps.add(ep + 1)

  crop_map_by_vol: dict[str, dict[int, dict[str, str]]] = {}
  for vol, pages in sorted(pages_by_vol.items()):
    if not pages:
      crop_map_by_vol[vol] = {}
      continue
    crop_map_by_vol[vol] = render_crops_for_pages(
      pdfs[vol],
      sorted(pages),
      pdf_offset=offsets[vol],
      existing_400_dir=ex4.get(vol),
      out_400_dir=st / "crops_400dpi" / vol,
      out_800_dir=st / "crops_800dpi" / vol,
      bottom_crop_frac=crop_fracs.get(vol, 0.55),
    )

  tasks = [t for t in build_audit_manifest(hist, targets, crop_map_by_vol, st) if t["task_id"] not in done_task_ids]
  (st / "audit_manifest.json").write_text(json.dumps(tasks, ensure_ascii=False, indent=2), encoding="utf-8")
  (st / "job_config.json").write_text(
    json.dumps(
      {
        "engine": "llama_server",
        "gguf_repo": gguf_repo,
        "gguf_file": gguf_file,
        "mmproj_repo": mmproj_repo,
        "mmproj_file": mmproj_file,
        "n_parallel": 2,
        "ctx_per_slot": 12288,
        "max_tokens": 3072,
        "max_image_dim": 2200,
        "next_max_image_dim": 1400,
        "tensor_split": "42,58",
      },
      indent=2,
      ensure_ascii=False,
    ),
    encoding="utf-8",
  )
  (st / "dataset-metadata.json").write_text(
    json.dumps(
      {
        "title": dataset_id.split("/")[-1],
        "id": dataset_id,
        "licenses": [{"name": "CC0-1.0"}],
      },
      indent=2,
    ),
    encoding="utf-8",
  )
  if push:
    chk = subprocess.run([KAGGLE_BIN, "datasets", "status", dataset_id], capture_output=True, text=True)
    if chk.returncode == 0 and "ready" in chk.stdout.lower():
      subprocess.check_call([KAGGLE_BIN, "datasets", "version", "-p", str(st), "-m", version_msg, "--dir-mode", "zip"])
    else:
      subprocess.check_call([KAGGLE_BIN, "datasets", "create", "-p", str(st), "--dir-mode", "zip"])
  return st


def _format_fn_block(fn_id: str, style: str, body: str) -> list[str]:
  clean_body = body.strip("\n")
  if style == "inline" and "\n" not in clean_body:
    return [f"[^{fn_id}]: {clean_body}\n"]
  lines = [f"[^{fn_id}]:\n"]
  for ln in clean_body.splitlines():
    lines.append(f"    {ln}\n" if ln.strip() else "\n")
  return lines


def _safe_replace_allowed(old_body: str, new_body: str) -> tuple[bool, str]:
  if not new_body.strip():
    return False, "empty_replacement"
  if "[[P" in new_body or "<details" in new_body or "\n[^" in new_body:
    return False, "forbidden_structural_marker"
  # Reject accidental severe truncation unless original itself was abridged (trailing ellipsis) or heavily wrapped
  if not old_body.rstrip().endswith(("...", "…")) and "[[" not in old_body and len(new_body) < max(20, int(len(old_body) * 0.70)):
    return False, "suspicious_truncation"
  return True, ""


def apply_vlm_footnote_diffs(
  history_dir: str | Path,
  diffs_jsonl_path: str | Path,
  *,
  dry_run: bool = False,
  unwrap_clean_wrappers: bool = True,
) -> dict[str, Any]:
  """Deterministically apply Kaggle VLM ``footnote_diffs.jsonl`` to ``[^id]:`` lines only."""
  hist = Path(history_dir)
  records = [
    json.loads(ln)
    for ln in Path(diffs_jsonl_path).read_text(encoding="utf-8").splitlines()
    if ln.strip()
  ]

  # Aggregate verdicts by (md_rel, fn_id)
  by_fn: dict[tuple[str, str], list[dict[str, Any]]] = {}
  for rec in records:
    md_rel = rec["md_rel"]
    page = rec["page"]
    for item in rec.get("results", []):
      if not isinstance(item, dict):
        continue
      fid = str(item.get("fn_id", "")).strip()
      if not fid:
        continue
      status = str(item.get("status", "")).strip().lower()
      if status == "not_on_page":
        continue
      by_fn.setdefault((md_rel, fid), []).append({"page": page, **item})

  by_file: dict[str, dict[str, list[dict[str, Any]]]] = {}
  for (md_rel, fid), items in by_fn.items():
    by_file.setdefault(md_rel, {})[fid] = items

  report: dict[str, Any] = {
    "files_updated": [],
    "applied_count": 0,
    "failed_patches": [],
    "conflicts": [],
    "unclear_or_notes": [],
    "changes": [],
  }

  for md_rel, fn_verdicts in sorted(by_file.items()):
    md_path = hist / md_rel
    orig_text = md_path.read_text(encoding="utf-8")
    defs, _ = parse_markdown_footnotes(orig_text)
    lines = orig_text.splitlines(keepends=True)

    replacements: list[tuple[int, int, list[str]]] = []
    for fid, items in sorted(fn_verdicts.items(), key=lambda kv: defs.get(kv[0], {}).get("start_line", 0)):
      if fid not in defs:
        continue
      d = defs[fid]
      old_body = d["body"]

      # Pick canonical edit if multiple window pages emitted verdicts
      actionable = [it for it in items if it.get("status") in ("patch", "replace", "print_typo", "unclear")]
      chosen = actionable[0] if actionable else items[0]
      if len(actionable) > 1:
        sigs = {json.dumps((a.get("patches"), a.get("full_text")), ensure_ascii=False, sort_keys=True) for a in actionable}
        if len(sigs) > 1:
          report["conflicts"].append({"md_rel": md_rel, "fn_id": fid, "candidates": actionable})

      status = chosen.get("status", "ok")
      note = str(chosen.get("note", "") or "").strip()
      if note or status in ("unclear", "print_typo"):
        report["unclear_or_notes"].append({"md_rel": md_rel, "fn_id": fid, "page": chosen.get("page"), "status": status, "note": note})

      new_body = old_body
      if status == "replace" and chosen.get("full_text"):
        cand = str(chosen["full_text"]).strip()
        ok_rep, reason = _safe_replace_allowed(old_body, cand)
        if ok_rep:
          new_body = cand
        else:
          report["failed_patches"].append({"md_rel": md_rel, "fn_id": fid, "reason": reason, "cand_head": cand[:80]})
      elif status in ("patch", "print_typo"):
        patches_list = chosen.get("patches")
        if isinstance(patches_list, list):
          for p in patches_list:
            if not isinstance(p, dict):
              report["failed_patches"].append({"md_rel": md_rel, "fn_id": fid, "reason": "non_dict_patch", "patch": repr(p)[:120]})
              continue
            o_sub = str(p.get("old", ""))
            n_sub = str(p.get("new", ""))
            if not o_sub or o_sub == n_sub:
              continue
            cnt = new_body.count(o_sub)
            if cnt == 1:
              new_body = new_body.replace(o_sub, n_sub, 1)
            elif cnt == 0:
              report["failed_patches"].append({"md_rel": md_rel, "fn_id": fid, "reason": "old_not_found", "old": o_sub, "new": n_sub})
            else:
              report["failed_patches"].append({"md_rel": md_rel, "fn_id": fid, "reason": f"ambiguous_{cnt}x", "old": o_sub, "new": n_sub})
        elif patches_list is not None:
          report["failed_patches"].append({"md_rel": md_rel, "fn_id": fid, "reason": "patches_not_list", "patch": repr(patches_list)[:120]})

      if unwrap_clean_wrappers and status not in ("unclear", "print_typo") and "print typo" not in note.lower():
        # Unwrap clean OCR wrappers ONLY when no print-typo warning was raised on this footnote
        new_body = _WRAPPER_RE.sub(r"\2", new_body)

      if new_body != old_body:
        replacements.append((d["start_line"], d["end_line"], _format_fn_block(fid, d["style"], new_body)))
        report["applied_count"] += 1
        report["changes"].append({"md_rel": md_rel, "fn_id": fid, "page": chosen.get("page"), "old": old_body, "new": new_body})

    if replacements:
      rebuilt: list[str] = []
      cursor = 0
      for s_ln, e_ln, new_lines in sorted(replacements):
        rebuilt.extend(lines[cursor:s_ln])
        rebuilt.extend(new_lines)
        cursor = e_ln
      rebuilt.extend(lines[cursor:])
      final_text = "".join(rebuilt)
      if not dry_run:
        md_path.write_text(final_text, encoding="utf-8")
      report["files_updated"].append(str(md_path))
  return report


def stage_and_push_vlm_kernel(kernel_stage_dir: str | Path, *, push: bool = True) -> Path:
  """Stage ``kernel-metadata.json`` + ``infer_vlm_footnotes.py`` and optionally push to Kaggle."""
  pkg_dir = Path(__file__).resolve().parent
  kd = Path(kernel_stage_dir)
  kd.mkdir(parents=True, exist_ok=True)
  shutil.copy2(pkg_dir / "vlm-footnote-kernel-metadata.json", kd / "kernel-metadata.json")
  shutil.copy2(pkg_dir / "infer_vlm_footnotes.py", kd / "infer_vlm_footnotes.py")
  if push:
    subprocess.check_call([KAGGLE_BIN, "kernels", "push", "-p", str(kd)])
  return kd


def main() -> None:
  import argparse

  ap = argparse.ArgumentParser(description="Stage or apply Kaggle VLM footnote-audit jobs.")
  sub = ap.add_subparsers(dest="cmd", required=True)

  sp_stage = sub.add_parser("stage")
  sp_stage.add_argument("--history-dir", required=True)
  sp_stage.add_argument("--staging-dir", required=True)
  sp_stage.add_argument("--dataset-id", default=DEFAULT_VLM_DATASET_ID)
  sp_stage.add_argument("--v4-crops-dir", default=None)
  sp_stage.add_argument("--v3-crops-dir", default=None)
  sp_stage.add_argument("--filter-done-jsonl", default=None)
  sp_stage.add_argument("--push", action="store_true")

  sp_push = sub.add_parser("push-kernel")
  sp_push.add_argument("--kernel-dir", required=True)
  sp_push.add_argument("--dry-run", action="store_true")

  sp_apply = sub.add_parser("apply")
  sp_apply.add_argument("--history-dir", required=True)
  sp_apply.add_argument("--diffs-jsonl", required=True)
  sp_apply.add_argument("--report-json", default=None)
  sp_apply.add_argument("--dry-run", action="store_true")

  args = ap.parse_args()
  if args.cmd == "stage":
    ex = {}
    if args.v4_crops_dir:
      ex["v4"] = args.v4_crops_dir
    if args.v3_crops_dir:
      ex["v3"] = args.v3_crops_dir
    out = stage_vlm_footnote_dataset(
      args.history_dir,
      args.staging_dir,
      args.dataset_id,
      existing_400_dirs=ex,
      filter_done_jsonl=args.filter_done_jsonl,
      push=args.push,
    )
    print(f"Staged VLM footnote dataset at {out}")
  elif args.cmd == "push-kernel":
    kd = stage_and_push_vlm_kernel(args.kernel_dir, push=not args.dry_run)
    print(f"{'Staged' if args.dry_run else 'Pushed'} VLM kernel from {kd}")
  elif args.cmd == "apply":
    rep = apply_vlm_footnote_diffs(args.history_dir, args.diffs_jsonl, dry_run=args.dry_run)
    if args.report_json:
      Path(args.report_json).write_text(json.dumps(rep, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps({k: (len(v) if isinstance(v, list) else v) for k, v in rep.items()}, indent=2))


if __name__ == "__main__":
  main()

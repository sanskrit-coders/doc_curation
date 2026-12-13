"""Targeted scan-vs-existing-text JSON OCR repair using Gemini Vision + key rotation.

Designed for books where bulk OCR (e.g. Google Drive OCR) already captured most
prose cleanly, while specific mixed-script paragraphs (such as Devanāgarī Sanskrit
quotes embedded inside Tamil / Maṇipravāḷa commentary) were mangled into ASCII or
wrong-script garbage. Only the garbled paragraphs on affected pages are sent for
indexed JSON repair against the rendered PDF scan page, leaving clean paragraphs
and ``[[Pnnn]]`` markers untouched.

All heavy/optional dependencies (``pymupdf``, ``PIL``, ``google.genai``,
``indic_transliteration.aksharamukha_helper``) stay lazily imported inside functions
so bare ``doc_curation`` imports remain lightweight in CI.
"""
from __future__ import annotations

from dataclasses import dataclass
import json
from pathlib import Path
import threading
from typing import Callable, Collection, Mapping, Sequence

import regex


DEFAULT_REPAIR_MODEL = "gemini-4-neon"
DEFAULT_AGY_MODEL = "gemini-4-neon-low"
AGY_BIN = "/opt/ai/antigravity/bin/agy"
_PAGE_MARKER_RE = regex.compile(r"(\[\[P[^\]]+\]\])")
_ROMAN_VALS = {"i": 1, "v": 5, "x": 10, "l": 50, "c": 100, "d": 500, "m": 1000}


@dataclass(frozen=True)
class RepairPageTarget:
  """One page slice and the 0-based indices of paragraphs needing OCR repair."""

  page_id: str
  pdf_page: int
  paragraphs: tuple[str, ...]
  garbled_indices: tuple[int, ...]


def _roman_to_int(roman: str) -> int | None:
  s = (roman or "").strip().lower()
  if not s or any(ch not in _ROMAN_VALS for ch in s):
    return None
  total = 0
  prev = 0
  for ch in reversed(s):
    val = _ROMAN_VALS[ch]
    total += -val if val < prev else val
    prev = val
  return total


def resolve_pdf_page(
  page_id: str,
  *,
  arabic_offset: int = 0,
  roman_offset: int = 0,
  page_map: Mapping[str, int] | None = None,
) -> int | None:
  """Map a ``P...`` marker ID (e.g. ``'P142'`` or ``'Pxxiv'``) to a 1-based PDF page."""
  try:
    from doc_curation._core import pdf_ocr_gemini_resolve_pdf_page
    return pdf_ocr_gemini_resolve_pdf_page(page_id, int(arabic_offset), int(roman_offset), dict(page_map) if page_map else None)
  except Exception:
    if page_map and page_id in page_map:
      return int(page_map[page_id])
    core = page_id[1:] if page_id.startswith("P") else page_id
    if core.isdigit():
      return int(core) + arabic_offset
    rnum = _roman_to_int(core)
    if rnum is not None:
      return rnum + roman_offset
    return None


def is_garbled_devanagari_paragraph(para: str) -> bool:
  """Heuristic detector for OCR-corrupted paragraphs in Devanāgarī / Maṇipravāḷa Markdown."""
  try:
    from doc_curation._core import pdf_ocr_gemini_is_garbled_devanagari_paragraph
    return bool(pdf_ocr_gemini_is_garbled_devanagari_paragraph(para))
  except Exception:
    if regex.match(r"^\[\^[^\]\n]+\]:", para.strip()):
      return False
    lines = [regex.sub(r"^\s*(?:\d+[.)]\s*)?>\s*", "", ln.lstrip("#")) for ln in para.splitlines()]
    s = "\n".join(lines)
    s = regex.sub(r"\[\[[^\]]+\]\]|\[\^[^\]]+\]|\+\+\+\([^)]*\)\+\+\+", "", s)
    if not regex.search(r"\p{Devanagari}", s):
      return False
    s2 = regex.sub(r"\b\d+(?:[-.]\d+)*(?:म्|ल्|क्कुम्|क्कु|वदु)?\b", "", s)
    s2 = regex.sub(r"(?:^|[\s(])(?:i{1,3}|iv|v|vi{0,3})[.)]", " ", s2)
    s2 = regex.sub(r"\bACE\b", "", s2)
    s2 = s2.replace("\\-", "-").replace("\\[", "[").replace("\\]", "]")
    return bool(
      regex.search(r"[A-Za-z$@#~`_]", s2)
      or regex.search(r"\p{Devanagari}\d|\d\p{Devanagari}", s2)
      or regex.search(
        r"[^\s\p{Devanagari}\p{Kannada}\p{Latin}\d।॥,.;:!?\"'’‘“”\-–—()\[\]{}/*+&%=]",
        s2,
      )
      or regex.search(r"(?:^|[\s,])[:](?!-)|\[:", s2)
    )


def extract_page_slices(
  md_text: str,
  *,
  page_marker_position: str = "end",
) -> list[tuple[str, str]]:
  """Split ``md_text`` by ``[[P...]]`` markers into ``[(page_id, slice_text), ...]``.

  - ``"end"``: ``[[P142]]`` sits at the bottom of printed page 142, so page 142's
    text precedes ``[[P142]]``.
  - ``"start"``: ``[[P142]]`` sits at the top of printed page 142, so page 142's
    text follows ``[[P142]]``.
  """
  try:
    from doc_curation._core import pdf_ocr_gemini_extract_page_slices
    return [tuple(x) for x in pdf_ocr_gemini_extract_page_slices(md_text, page_marker_position)]
  except Exception:
    if page_marker_position not in ("end", "start"):
      raise ValueError(f"page_marker_position must be 'end' or 'start', got {page_marker_position!r}")
    parts = _PAGE_MARKER_RE.split(md_text)
    slices: list[tuple[str, str]] = []
    for i in range(1, len(parts), 2):
      pid = parts[i][2:-2]
      slice_txt = parts[i - 1] if page_marker_position == "end" else parts[i + 1]
      slices.append((pid, slice_txt))
    return slices


def find_garbled_page_targets(
  md_text: str,
  *,
  arabic_offset: int = 0,
  roman_offset: int = 0,
  page_map: Mapping[str, int] | None = None,
  skip_page_ids: Collection[str] = (),
  page_marker_position: str = "end",
  predicate: Callable[[str], bool] = is_garbled_devanagari_paragraph,
) -> list[RepairPageTarget]:
  """Collect page targets whose slices contain paragraphs matching ``predicate``."""
  # Use Rust fast path only for the default predicate.
  if predicate is is_garbled_devanagari_paragraph:
    try:
      from doc_curation._core import pdf_ocr_gemini_find_garbled_page_targets
      rows = pdf_ocr_gemini_find_garbled_page_targets(
        md_text,
        int(arabic_offset),
        int(roman_offset),
        dict(page_map) if page_map else None,
        list(skip_page_ids),
        page_marker_position,
      )
      return [
        RepairPageTarget(page_id=pid, pdf_page=pdf_no, paragraphs=tuple(paras), garbled_indices=tuple(bad_idxs))
        for (pid, pdf_no, paras, bad_idxs) in rows
      ]
    except Exception:
      pass
  skip = set(skip_page_ids)
  targets: list[RepairPageTarget] = []
  for pid, slice_txt in extract_page_slices(md_text, page_marker_position=page_marker_position):
    if pid in skip:
      continue
    paras = tuple(slice_txt.split("\n\n"))
    bad_idxs = tuple(idx for idx, para in enumerate(paras) if predicate(para))
    if not bad_idxs:
      continue
    pdf_no = resolve_pdf_page(
      pid,
      arabic_offset=arabic_offset,
      roman_offset=roman_offset,
      page_map=page_map,
    )
    if pdf_no is None or pdf_no < 1:
      continue
    targets.append(
      RepairPageTarget(
        page_id=pid,
        pdf_page=pdf_no,
        paragraphs=paras,
        garbled_indices=bad_idxs,
      )
    )
  return targets


def build_repair_prompt(target: RepairPageTarget, *, extra_rules: str = "") -> str:
  """Build an indexed JSON repair prompt for one ``RepairPageTarget``."""
  numbered = "\n\n".join(f"[{idx}] {target.paragraphs[idx]}" for idx in target.garbled_indices)
  extra = f"\n{extra_rules.strip()}" if extra_rules.strip() else ""
  return (
    f"You are repairing OCR-corrupted paragraphs from printed page {target.page_id.lstrip('P')} "
    f"by comparing them against the attached scan image.\n"
    f"For EACH listed index, compare against the scan image and produce the corrected text:\n"
    f"- Restore every mangled/missing word, quote, or phrase in clean script.\n"
    f"- Fix garbled ASCII/digits/symbols, misread glyphs, and duplicated or dropped words against the image.\n"
    f"- Preserve existing editorial/footnote markers (`[[...]]`, `[^...]`, `+++(...)+++`) if valid; "
    f"remove stray OCR noise.\n"
    f"- Return a JSON object mapping each string index key (e.g. \"{target.garbled_indices[0]}\") "
    f"to its corrected paragraph string.{extra}\n\n"
    f"Paragraphs to repair:\n{numbered}"
  )


def _render_pdf_page_image(pdf_path: str | Path, pdf_page: int, dpi: int = 180):
  import pymupdf
  from PIL import Image

  with pymupdf.open(str(pdf_path)) as doc:
    pix = doc[pdf_page - 1].get_pixmap(dpi=dpi, colorspace=pymupdf.csRGB)
    return Image.frombytes("RGB", (pix.width, pix.height), pix.samples)


def load_repair_jsonl(jsonl_path: str | Path) -> dict[str, dict]:
  """Load ``status == 'ok'`` page repair records from a checkpoint JSONL."""
  p = Path(jsonl_path)
  done: dict[str, dict] = {}
  if not p.is_file():
    return done
  for raw in p.read_text(encoding="utf-8").splitlines():
    if not raw.strip():
      continue
    try:
      rec = json.loads(raw)
    except json.JSONDecodeError:
      continue
    if rec.get("status") == "ok" and rec.get("pid"):
      done[str(rec["pid"])] = rec
  return done


def _coerce_repair_str(val, idx: int) -> str:
  """Unwrap accidental nested dict/single-item list returned by JSON mode."""
  while isinstance(val, (dict, list)):
    if isinstance(val, dict):
      if str(idx) in val:
        val = val[str(idx)]
      elif len(val) == 1:
        val = next(iter(val.values()))
      else:
        raise ValueError(f"Unexpected nested dict for index {idx}: {list(val.keys())}")
    elif isinstance(val, list):
      if len(val) == 1:
        val = val[0]
      else:
        raise ValueError(f"Unexpected nested list for index {idx}: len={len(val)}")
  return str(val)


def agy_generate_fn(
  _key_path: str,
  _cred_path: str | None,
  im,
  prompt: str,
  model_id: str = DEFAULT_AGY_MODEL,
) -> str:
  """Run Gemini Vision repair via Antigravity CLI (`agy`) on ``im`` (preferred ``gemini-4-neon-low``)."""
  import os
  import shutil
  import subprocess
  import tempfile

  tmp_root = Path("/tmp/opencode/agy_repair")
  tmp_root.mkdir(parents=True, exist_ok=True)
  with tempfile.NamedTemporaryFile(dir=tmp_root, suffix=".png", delete=False) as tf:
    tmp_png = Path(tf.name)
  try:
    im.save(tmp_png, format="PNG")
    full_prompt = (
      f"Read the image at {tmp_png} and follow these instructions carefully.\n"
      f"Output ONLY the raw JSON object (no markdown fences or commentary).\n\n{prompt}"
    )
    agy_cmd = [
      AGY_BIN,
      "-p", full_prompt,
      "--dangerously-skip-permissions",
      "--mode", "auto",
      "--model", model_id,
      "--output-format", "json",
    ]
    if shutil.which("systemd-run"):
      cmd = ["systemd-run", "--user", "--scope", "-p", "MemoryMax=4G", "env", "GOMEMLIMIT=3500MiB", *agy_cmd]
      env = os.environ.copy()
    else:
      cmd = agy_cmd
      env = os.environ.copy()
      env["GOMEMLIMIT"] = "3500MiB"
    res = subprocess.run(cmd, capture_output=True, text=True, env=env, timeout=240, check=True)
    outer = json.loads(res.stdout)
    txt = str(outer.get("response") or outer.get("result") or outer.get("text") or "").strip()
    m = regex.search(r"```(?:json)?\s*\n(.*?)\n```", txt, flags=regex.S)
    if m:
      txt = m.group(1).strip()
    return txt or "{}"
  finally:
    tmp_png.unlink(missing_ok=True)


def repair_pages_with_gemini(
  pdf_path: str | Path,
  targets: Sequence[RepairPageTarget],
  out_jsonl: str | Path,
  *,
  model_id: str = DEFAULT_REPAIR_MODEL,
  api_key_path: str = "gemini",
  cred_path: str | None = None,
  dpi: int = 180,
  max_workers: int = 2,
  max_transient_retries: int = 4,
  extra_rules: str = "",
  limit: int = 0,
  backend: str = "api",
  render_fn: Callable[[str | Path, int, int], object] | None = None,
  generate_fn: Callable[[str, str | None, object, str, str], str] | None = None,
) -> dict[str, dict]:
  """Run resumable Gemini Vision JSON repair over ``targets``, flushing to ``out_jsonl``."""
  from concurrent.futures import ThreadPoolExecutor, as_completed
  from doc_curation.llm.gemini import rotator

  out_fp = Path(out_jsonl)
  out_fp.parent.mkdir(parents=True, exist_ok=True)
  done = load_repair_jsonl(out_fp)
  pending = [t for t in targets if t.page_id not in done]
  if limit > 0:
    pending = pending[:limit]
  if not pending:
    return done

  render = render_fn or _render_pdf_page_image

  def _default_generate(key_path: str, c_path: str | None, im, prompt: str, m_id: str) -> str:
    from doc_curation.llm.gemini.keys import get_client
    from google.genai import types

    client = get_client(key_path, cred_path=c_path)
    resp = client.models.generate_content(
      model=m_id,
      contents=[im, prompt],
      config=types.GenerateContentConfig(
        response_mime_type="application/json",
        temperature=0.0,
      ),
    )
    return resp.text or "{}"

  if generate_fn is not None:
    gen = generate_fn
  elif backend == "agy":
    gen = agy_generate_fn
    if model_id == DEFAULT_REPAIR_MODEL:
      model_id = DEFAULT_AGY_MODEL
  else:
    gen = _default_generate

  def _run_one(target: RepairPageTarget) -> dict:
    im = render(pdf_path, target.pdf_page, dpi)
    prompt = build_repair_prompt(target, extra_rules=extra_rules)

    def _call(api_key_path=api_key_path, cred_path=cred_path):
      raw = gen(api_key_path, cred_path, im, prompt, model_id)
      data = json.loads(raw)
      if isinstance(data, list) and len(data) == 1 and isinstance(data[0], dict):
        data = data[0]
      if isinstance(data, list) and len(data) == len(target.garbled_indices):
        repairs = {
          str(idx): _coerce_repair_str(val, idx)
          for idx, val in zip(target.garbled_indices, data)
        }
      elif isinstance(data, dict):
        repairs = {
          str(idx): _coerce_repair_str(data[str(idx)], idx)
          for idx in target.garbled_indices
        }
      else:
        raise ValueError(f"Unexpected JSON repair shape: {type(data).__name__}")
      return repairs, api_key_path

    try:
      if generate_fn is None and backend == "agy":
        repairs, used_key = _call(api_key_path="agy", cred_path=None)
      else:
        repairs, used_key = rotator._call_with_keys(
          _call,
          api_key_path=api_key_path,
          cred_path=cred_path,
          max_transient_retries=max_transient_retries,
        )
      return {
        "pid": target.page_id,
        "pdf_no": target.pdf_page,
        "status": "ok",
        "model": model_id,
        "key": used_key,
        "repairs": repairs,
      }
    except Exception as exc:
      return {
        "pid": target.page_id,
        "pdf_no": target.pdf_page,
        "status": "error",
        "error": f"{type(exc).__name__}: {str(exc)[:200]}",
      }

  lock = threading.Lock()
  with out_fp.open("a", encoding="utf-8") as fh, ThreadPoolExecutor(max_workers=max(1, max_workers)) as pool:
    futs = [pool.submit(_run_one, t) for t in pending]
    for fut in as_completed(futs):
      rec = fut.result()
      with lock:
        fh.write(json.dumps(rec, ensure_ascii=False) + "\n")
        fh.flush()
      if rec.get("status") == "ok":
        done[rec["pid"]] = rec
  return done


def apply_gemini_repairs_to_markdown(
  md_text: str,
  repairs_by_pid: Mapping[str, Mapping[str, object]],
  *,
  page_marker_position: str = "end",
  transliterate_remaining_tamil: bool = False,
  normalize_devanagari_colon_visarga: bool = True,
) -> tuple[str, int]:
  """Merge indexed paragraph repairs back into ``md_text``, returning ``(new_text, merged_pages)``."""
  if not transliterate_remaining_tamil:
    try:
      from doc_curation._core import pdf_ocr_gemini_apply_repairs_to_markdown
      norm: dict[str, dict[str, str]] = {}
      for pid, rec in repairs_by_pid.items():
        repairs = rec.get("repairs", rec) if isinstance(rec, Mapping) else {}
        if isinstance(repairs, Mapping) and repairs:
          norm[str(pid)] = {str(k): str(v) for k, v in repairs.items()}
      return pdf_ocr_gemini_apply_repairs_to_markdown(md_text, norm, page_marker_position, bool(normalize_devanagari_colon_visarga))
    except Exception:
      pass
  if page_marker_position not in ("end", "start"):
    raise ValueError(f"page_marker_position must be 'end' or 'start', got {page_marker_position!r}")
  parts = _PAGE_MARKER_RE.split(md_text)
  merged_pages = 0
  for i in range(1, len(parts), 2):
    pid = parts[i][2:-2]
    rec = repairs_by_pid.get(pid)
    if not rec:
      continue
    repairs = rec.get("repairs", rec) if isinstance(rec, Mapping) else {}
    if not isinstance(repairs, Mapping) or not repairs:
      continue
    slice_idx = i - 1 if page_marker_position == "end" else i + 1
    paras = parts[slice_idx].split("\n\n")
    changed = False
    for k_str, new_para in repairs.items():
      p_idx = int(k_str)
      if not (0 <= p_idx < len(paras)):
        continue
      cleaned = str(new_para).strip()
      if transliterate_remaining_tamil and regex.search(r"\p{Tamil}", cleaned):
        from indic_transliteration import aksharamukha_helper

        cleaned = regex.sub(
          r"[\p{Tamil}]+",
          lambda m: aksharamukha_helper.transliterate_tamil(m.group(0), dest_script="DEVANAGARI"),
          cleaned,
        )
        cleaned = aksharamukha_helper.manipravaalify(cleaned)
      if normalize_devanagari_colon_visarga:
        cleaned = regex.sub(r"(?<=[क-हअ-औा-ौ]):(?![-\s]*[—=]|-)", "ः", cleaned)
      cleaned = cleaned.replace("|", "।")
      paras[p_idx] = cleaned
      changed = True
    if changed:
      # Preserve leading/trailing separation around [[P...]] markers
      joined = "\n\n".join(paras)
      if page_marker_position == "end" and parts[slice_idx].endswith(" "):
        joined = joined.rstrip() + " "
      elif page_marker_position == "end" and parts[slice_idx].endswith("\n\n"):
        joined = joined.rstrip() + "\n\n"
      if page_marker_position == "start" and parts[slice_idx].startswith("\n\n"):
        joined = "\n\n" + joined.lstrip("\n")
      parts[slice_idx] = joined
      merged_pages += 1

  out = "".join(parts)
  out = regex.sub(r"(\S)(\[\[P[0-9ivxlcdm]+\]\])", r"\1 \2", out)
  out = regex.sub(r"\n{3,}", "\n\n", out).strip() + "\n"
  return out, merged_pages


def repair_markdown_file(
  md_path: str | Path,
  pdf_path: str | Path,
  out_jsonl: str | Path,
  *,
  arabic_offset: int = 0,
  roman_offset: int = 0,
  page_map: Mapping[str, int] | None = None,
  skip_page_ids: Collection[str] = (),
  page_marker_position: str = "end",
  model_id: str = DEFAULT_REPAIR_MODEL,
  api_key_path: str = "gemini",
  cred_path: str | None = None,
  dpi: int = 180,
  max_workers: int = 2,
  extra_rules: str = "",
  limit: int = 0,
  backend: str = "agy",
  transliterate_remaining_tamil: bool = False,
  dry_run: bool = False,
) -> dict[str, object]:
  """Find garbled pages in ``md_path``, repair via Gemini Vision, and optionally merge back."""
  from md_curation.content_processor import ocr_helper
  from md_curation.content_processor.details.model import Detail
  from md_curation.file import MdFile

  md = MdFile(str(md_path))
  metadata, full_content = md.read()
  body, state_text = ocr_helper.strip_llm_proofreading_state(full_content)
  targets = find_garbled_page_targets(
    body,
    arabic_offset=arabic_offset,
    roman_offset=roman_offset,
    page_map=page_map,
    skip_page_ids=skip_page_ids,
    page_marker_position=page_marker_position,
  )
  done = repair_pages_with_gemini(
    pdf_path,
    targets,
    out_jsonl,
    model_id=model_id,
    api_key_path=api_key_path,
    cred_path=cred_path,
    dpi=dpi,
    max_workers=max_workers,
    extra_rules=extra_rules,
    limit=limit,
    backend=backend,
  )
  new_body, merged_pages = apply_gemini_repairs_to_markdown(
    body,
    done,
    page_marker_position=page_marker_position,
    transliterate_remaining_tamil=transliterate_remaining_tamil,
  )
  if state_text is not None:
    state_html = Detail(title=ocr_helper.LLM_PROOFREADING_STATE_SUMMARY, content=state_text.strip()).to_md_html().strip()
    new_content = f"{state_html}\n\n{new_body}"
  else:
    new_content = new_body
  if not dry_run and merged_pages:
    md.dump_to_file(metadata=metadata, content=new_content, dry_run=False)
  return {
    "targets": len(targets),
    "repaired_ok": len(done),
    "merged_pages": merged_pages,
  }


def main() -> None:
  import argparse

  ap = argparse.ArgumentParser(description="Repair garbled OCR paragraphs against PDF scans using Gemini Vision.")
  ap.add_argument("--md", required=True, help="Markdown file path")
  ap.add_argument("--pdf", required=True, help="Source PDF path")
  ap.add_argument("--out-jsonl", required=True, help="Checkpoint JSONL path")
  ap.add_argument("--arabic-offset", type=int, default=0)
  ap.add_argument("--roman-offset", type=int, default=0)
  ap.add_argument("--page-marker-position", choices=("end", "start"), default="end")
  ap.add_argument("--model", default=DEFAULT_AGY_MODEL)
  ap.add_argument("--backend", choices=("agy", "api"), default="agy")
  ap.add_argument("--api-key-path", default="gemini")
  ap.add_argument("--workers", type=int, default=2)
  ap.add_argument("--limit", type=int, default=0)
  ap.add_argument("--transliterate-tamil", action="store_true")
  ap.add_argument("--apply", action="store_true", help="Write merged repairs back to --md")
  args = ap.parse_args()

  stats = repair_markdown_file(
    args.md,
    args.pdf,
    args.out_jsonl,
    arabic_offset=args.arabic_offset,
    roman_offset=args.roman_offset,
    page_marker_position=args.page_marker_position,
    model_id=args.model,
    api_key_path=args.api_key_path,
    max_workers=args.workers,
    limit=args.limit,
    backend=args.backend,
    transliterate_remaining_tamil=args.transliterate_tamil,
    dry_run=not args.apply,
  )
  print(json.dumps(stats, indent=2))


if __name__ == "__main__":
  main()

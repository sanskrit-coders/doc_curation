"""Zero-OCR extractor for WEBOLIM Dr. Ranganji's Ṛgveda Śākala commentary PDFs
(``/media/vvasuki/vData/text/granthasangrahaH/vedAH/shAkalam/rangan/``).

Uses CID-first ``PdfContentStreamExtractor`` so ``Sanskrit2003`` accented mantras
extract cleanly without PyMuPDF conjunct corruption, while decoding ``Sanskrit99`` /
``Sanskrit98`` commentary spans via ``PdfFontExtractor.decode_span_text``.
"""

from __future__ import annotations

import argparse
import glob
import os
import re
import unicodedata
from concurrent.futures import ProcessPoolExecutor
from typing import List, Tuple

from doc_curation.pdf.font_decoder import PdfContentStreamExtractor, PdfFontExtractor, decode_devanagari_visual

PDF_ROOT = "/media/vvasuki/vData/text/granthasangrahaH/vedAH/shAkalam/rangan"
OUT_ROOT = "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content/shAkalam/saMhitA/ranganji"


def _is_s99(font_name: str) -> bool:
  fl = font_name.lower().replace(" ", "")
  return "sanskrit99" in fl or "sanskrit98" in fl


def extract_rangan_pdf(pdf_path: str) -> Tuple[str, int]:
  """Extract a single Ranganji PDF combining CID-first Sanskrit2003 + Sanskrit99 decoding."""
  c_ext = PdfContentStreamExtractor(pdf_path)
  f_ext = PdfFontExtractor(pdf_path)
  pages = c_ext.extract_pages()
  out_pages: List[str] = []
  for pnum, lines in pages:
    page_lines: List[str] = []
    for ln in lines:
      # Group contiguous Sanskrit99 vs non-Sanskrit99 spans so decode_devanagari_visual works across span boundaries!
      parts: List[str] = []
      buf: List[str] = []
      buf_s99: bool = False
      buf_fn: str = ""

      def _flush():
        if not buf:
          return
        raw = "".join(buf)
        if buf_s99:
          parts.append(f_ext.decode_span_text(pnum, buf_fn, raw))
        else:
          raw = raw.replace("\ue000", "\u0930\u094d")
          parts.append(decode_devanagari_visual(raw))
        buf.clear()

      for sp in ln.spans:
        txt = sp.text
        if not txt:
          continue
        is_99 = _is_s99(sp.font_name)
        if buf and is_99 != buf_s99:
          _flush()
        buf_s99 = is_99
        buf_fn = sp.font_name
        buf.append(txt)
      _flush()
      s = unicodedata.normalize("NFC", "".join(parts)).replace("\xa0", " ").strip()
      s = re.sub(r"([\u0915-\u0939](?:\u094d[\u0915-\u0939])*[\u093e-\u094c\u0951-\u0954]*)\u0930\u094d(?![\u0915-\u0939])", "\u0930\u094d\\1", s)
      s = s.replace("कœ", "क्").replace("œ", "्")
      # Strip running header lines
      if s in ("WEBOLIM", "Dr. Ranganji", "WEBOLIM Dr. Ranganji"):
        continue
      if re.fullmatch(r"\d{1,3}", s):
        continue
      if s:
        page_lines.append(s)
    out_pages.append(f"[[P{pnum}]]\n" + "\n".join(page_lines))
  return "\n\n".join(out_pages), len(pages)


def _worker(task: Tuple[str, str, str]) -> Tuple[str, int, int, str]:
  pdf_path, md_path, title = task
  try:
    body, npg = extract_rangan_pdf(pdf_path)
    os.makedirs(os.path.dirname(md_path), exist_ok=True)
    open(md_path, "w", encoding="utf-8").write(f'+++\ntitle = "{title}"\n+++\n\n{body}\n')
    return (md_path, npg, len(body), "")
  except Exception as e:
    return (md_path, 0, 0, str(e))


def run(workers: int = 4, limit: int = 0):
  os.makedirs(OUT_ROOT, exist_ok=True)
  open(os.path.join(OUT_ROOT, "_index.md"), "w", encoding="utf-8").write(
    '+++\ntitle = "+रङ्गञ्जी-भाष्यम् (WEBOLIM)"\n+++\n\n'
    "Dr. Ranganji (WEBOLIM), Ṛgveda Śākala Saṃhitā Sanskrit Commentary.\n"
  )
  tasks: List[Tuple[str, str, str]] = []
  for m in range(1, 11):
    mdir = os.path.join(PDF_ROOT, f"m{m:02d}")
    if not os.path.isdir(mdir):
      continue
    out_m = os.path.join(OUT_ROOT, f"{m:02d}")
    os.makedirs(out_m, exist_ok=True)
    open(os.path.join(out_m, "_index.md"), "w", encoding="utf-8").write(
      f'+++\ntitle = "+मण्डलम् {m:02d}"\n+++\n'
    )
    pdfs = sorted(
      glob.glob(os.path.join(mdir, "*.pdf")),
      key=lambda p: (int(re.sub(r"\D", "", os.path.basename(p)) or "0"), os.path.basename(p)),
    )
    for fp in pdfs:
      stem = os.path.splitext(os.path.basename(fp))[0]
      if stem.isdigit():
        num = int(stem)
        md_name = f"{num:03d}.md"
        ttl = f"{m:02d}.{num:03d}"
      else:
        md_name = f"{stem}.md"
        ttl = f"{m:02d} {stem}"
      tasks.append((fp, os.path.join(out_m, md_name), ttl))

  if limit > 0:
    tasks = tasks[:limit]

  ok = 0
  errs = []
  with ProcessPoolExecutor(max_workers=workers) as ex:
    for md_path, npg, nch, err in ex.map(_worker, tasks, chunksize=5):
      if err:
        errs.append((md_path, err))
      else:
        ok += 1
  print(f"Extracted {ok}/{len(tasks)} Ranganji sūkta PDFs (errors={len(errs)})")
  for p, e in errs[:10]:
    print("  ERR:", p, e)


if __name__ == "__main__":
  ap = argparse.ArgumentParser()
  ap.add_argument("--workers", type=int, default=4)
  ap.add_argument("--limit", type=int, default=0)
  args = ap.parse_args()
  run(workers=args.workers, limit=args.limit)

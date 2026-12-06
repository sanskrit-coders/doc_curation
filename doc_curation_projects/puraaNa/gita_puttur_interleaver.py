"""Idempotent interleaver for Puttūr Śrī U. Ve. Krishnaswami Iyengar's *Śrī Bhagavad-gītā — Simple Explanation*
(English translation by Sarathy Thothathri, ``puttUr-kRShNasvAmI_en/``) into
``mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam/rAmAnujaH/sarvASh_TIkAH/``.

Supports ``--dry-run`` and ``--skip-dirty`` (never touches files with uncommitted edits from another session)
and refreshes prefilled host pages via ``surgical_prefill_transitive`` when applying writes.
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
from typing import Dict, List, Set, Tuple

SRC_DIR = "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/content/vyAsaH/shlokashaH/bhagavad-gItA-parva/TIkA/puttUr-kRShNasvAmI_en"
STATIC_ROOT = "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam/rAmAnujaH/sarvASh_TIkAH"
HOST_DIR = "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/content/vyAsaH/shlokashaH/bhagavad-gItA-parva/sarva-prastutiH"
STATIC_REPO = "/home/vvasuki/gitland/vishvAsa/mahAbhAratam/static"
TITLE_PUTTUR = "पुत्तूर् कृष्णस्वामी (En)"

_SHLOKA_HDR_RE = re.compile(r"(?m)^###\s+Śloka\s+(\d+)\.(\d+)(?:[–-](\d+)\.(\d+))?[^\n]*$")
_BLOCK_RE = re.compile(
  rf"\n*<details><summary>{re.escape(TITLE_PUTTUR)}</summary>.*?</details>\s*",
  re.S,
)


def parse_puttur_chapters(src_dir: str = SRC_DIR) -> Dict[Tuple[int, int], str]:
  """Parse ``01_chapter_01.md``..``18_chapter_18.md`` into ``{(chapter, shloka): body_md}``."""
  out: Dict[Tuple[int, int], List[str]] = {}
  for ch in range(1, 19):
    fp = os.path.join(src_dir, f"{ch:02d}_chapter_{ch:02d}.md")
    if not os.path.exists(fp):
      continue
    txt = open(fp, encoding="utf-8").read()
    body = txt.split("+++", 2)[2] if txt.startswith("+++") else txt
    ms = list(_SHLOKA_HDR_RE.finditer(body))
    for i, m in enumerate(ms):
      c1, v1 = int(m.group(1)), int(m.group(2))
      v2 = int(m.group(4)) if m.group(4) else v1
      end = ms[i + 1].start() if i + 1 < len(ms) else len(body)
      seg = body[m.end():end].strip()
      # Strip trailing ### Maṅgaḷam or [[P<N>]]-only tail lines
      seg = re.sub(r"(?s)\n###\s+Maṅgaḷam.*$", "", seg).strip()
      seg = re.sub(r"(?m)^\[\[P\d+\]\]\s*$", "", seg).strip()
      if not seg:
        continue
      for v in range(v1, v2 + 1):
        out.setdefault((c1, v), []).append(seg)
  return {k: "\n\n".join(vs) for k, vs in out.items()}


def _git_dirty_abs_paths(repo_dir: str) -> Set[str]:
  res = subprocess.run(
    ["git", "-C", repo_dir, "status", "--porcelain"],
    capture_output=True,
    text=True,
    check=True,
  )
  dirty: Set[str] = set()
  for line in res.stdout.splitlines():
    if len(line) > 3:
      rel = line[3:].strip().split(" -> ")[-1].strip('"')
      dirty.add(os.path.abspath(os.path.join(repo_dir, rel)))
  return dirty


def interleave_puttur_gita(
  *,
  dry_run: bool = True,
  skip_dirty: bool = True,
  refresh_prefills: bool = True,
) -> Dict[str, int]:
  """Interleave ``पुत्तूर् कृष्णस्वामी (En)`` into static ``rAmAnujaH/sarvASh_TIkAH/`` files."""
  verses = parse_puttur_chapters(SRC_DIR)
  dirty = _git_dirty_abs_paths(STATIC_REPO) if skip_dirty else set()
  ch_dirs = {
    int(d[:2]): os.path.join(STATIC_ROOT, d)
    for d in sorted(os.listdir(STATIC_ROOT))
    if re.match(r"^\d{2}_", d) and os.path.isdir(os.path.join(STATIC_ROOT, d))
  }

  matched = 0
  updated = 0
  skipped_dirty = 0
  missing_host = 0
  changed_paths: List[str] = []

  for (ch, vn), body in sorted(verses.items()):
    cdir = ch_dirs.get(ch)
    if not cdir:
      missing_host += 1
      continue
    # Ch. 13 has extra opening verse 01_prakRtim_puruSham.md, so standard 13.1..13.34 map to 02..35
    target_vn = vn + 1 if ch == 13 else vn
    hits = [f for f in sorted(os.listdir(cdir)) if re.match(rf"^{target_vn:02d}_.*\.md$", f)]
    if not hits:
      missing_host += 1
      continue
    fp = os.path.abspath(os.path.join(cdir, hits[0]))
    matched += 1
    if fp in dirty:
      skipped_dirty += 1
      continue

    orig = open(fp, encoding="utf-8").read()
    cleaned = _BLOCK_RE.sub("\n", orig).rstrip()
    block = f"\n\n<details><summary>{TITLE_PUTTUR}</summary>\n\n{body}\n</details>\n"
    new_txt = cleaned + block
    assert new_txt.count("<details") == new_txt.count("</details>"), f"Unbalanced details in {fp}"
    if new_txt != orig:
      updated += 1
      changed_paths.append(fp)
      if not dry_run:
        open(fp, "w", encoding="utf-8").write(new_txt)

  if not dry_run and refresh_prefills and changed_paths:
    from doc_curation.md.content_processor import include

    include.surgical_prefill_transitive(
      [STATIC_ROOT, HOST_DIR],
      changed_paths,
      hugo_base_dir="/home/vvasuki/gitland/vishvAsa",
    )

  stats = {
    "parsed": len(verses),
    "matched": matched,
    "updated": updated,
    "skipped_dirty": skipped_dirty,
    "missing_host": missing_host,
  }
  print(f"Puttur Gita interleave (dry_run={dry_run}): {stats}")
  return stats


def main():
  ap = argparse.ArgumentParser()
  ap.add_argument("--apply", action="store_true", help="Write changes (default is dry-run).")
  ap.add_argument("--include-dirty", action="store_true", help="Do not skip git-dirty static files.")
  ap.add_argument("--no-prefill", action="store_true", help="Skip surgical_prefill_transitive.")
  args = ap.parse_args()
  interleave_puttur_gita(
    dry_run=not args.apply,
    skip_dirty=not args.include_dirty,
    refresh_prefills=not args.no_prefill,
  )


if __name__ == "__main__":
  main()

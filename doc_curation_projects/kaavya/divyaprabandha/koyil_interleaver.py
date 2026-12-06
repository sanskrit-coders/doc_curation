"""Multi-level ``divyaprabandham.koyil.org`` interleaver under ``तोताद्रि-सारथिः``.

Supports both per-pāśuram host trees (``23_tiru-vAy-moLHi.../sarva-prastutiH/CC/DD/VV_*.md``)
and per-decad multi-cluster host files (``01_.../tirumoLHi/CC/D.md`` and ``10_pEriya.../CC/DD.md``).
"""

from __future__ import annotations

import argparse
import pathlib
import re
from concurrent.futures import ThreadPoolExecutor
from typing import Callable, Dict, List, Optional, Tuple

from doc_curation.md.content_processor.details.common import parse_details
from doc_curation.scraping.misc_sites import koil

TITLE_TOTADRI_SARATHI = "तोताद्रि-सारथिः"
_DEV_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")

_SIMPLE_LANG_LABELS = [
  ("en", "en"),
  ("hi", "हि"),
  ("ta", "ता"),
  ("kn", "क"),
  ("te", "ते"),
]


def _strip_fm(text: str) -> Tuple[str, str]:
  if text.startswith("+++"):
    parts = text.split("+++", 2)
    if len(parts) == 3:
      return "+++" + parts[1] + "+++\n", parts[2].lstrip("\n")
  return "", text


def _build_details(title: str, body: str) -> str:
  return f"<details><summary>{title}</summary>\n\n{body.strip()}\n</details>"


def format_pasuram_sarathi_block(
  sections: Dict[str, str],
  simple_by_lang: Optional[Dict[str, str]] = None,
  prefix: str = TITLE_TOTADRI_SARATHI,
) -> str:
  """Build a nested ``तोताद्रि-सारथिः`` wrapper block for one pāśuram."""
  subs: List[str] = []
  if sections.get("intro"):
    subs.append(_build_details(f"{prefix} - अवतारिका (en)", sections["intro"]))
  if sections.get("wbw"):
    subs.append(_build_details(f"{prefix} - शब्दार्थः (en)", sections["wbw"]))
  if sections.get("trans"):
    subs.append(_build_details(f"{prefix} - सरलानुवादः (en)", sections["trans"]))
  if sections.get("comm"):
    subs.append(_build_details(f"{prefix} - व्याख्यानम् (en)", sections["comm"]))
  if simple_by_lang:
    for lang, label in _SIMPLE_LANG_LABELS:
      txt = (simple_by_lang.get(lang) or "").strip()
      if txt:
        subs.append(_build_details(f"{prefix} - सरलम् ({label})", txt))
  if not subs:
    return ""
  return _build_details(prefix, "\n\n".join(subs))


def upsert_sarathi_in_sarvash_tikah(
  md_text: str,
  sarathi_block: str,
  *,
  wrap_if_missing: bool = False,
  cluster_verse_num: Optional[int] = None,
  prefix: str = TITLE_TOTADRI_SARATHI,
) -> str:
  """Insert or idempotently replace ``तोताद्रि-सारथिः`` inside ``सर्वाष् टीकाः``.

  When ``cluster_verse_num`` is provided (for multi-verse decad files), updates only
  the ``सर्वाष् टीकाः`` block immediately following the matching ``विश्वास-प्रस्तुतिः``
  verse header (e.g. ``- ०१`` / ``- 01``).
  """
  fm, body = _strip_fm(md_text)
  blocks = parse_details(body, recursive=False, require_summary=True)

  target_st = None
  if cluster_verse_num is None:
    target_st = next((b for b in blocks if b.title.strip() == "सर्वाष् टीकाः"), None)
  else:
    for idx, blk in enumerate(blocks):
      if blk.title.strip() == "सर्वाष् टीकाः" and idx > 0:
        prev_title = blocks[idx - 1].title.strip()
        m_v = re.search(r"-\s*([०-९0-9]+)\s*$", prev_title)
        if m_v and int(m_v.group(1).translate(_DEV_TO_ASCII)) == cluster_verse_num:
          target_st = blk
          break

  if target_st is None:
    if not wrap_if_missing:
      raise ValueError(f"Missing सर्वाष् टीकाः (verse={cluster_verse_num})")
    kept = [b.raw.strip() for b in blocks if not b.title.strip().startswith(prefix)]
    kept.append(sarathi_block.strip())
    return f"{fm}<details><summary>सर्वाष् टीकाः</summary>\n\n" + "\n\n".join(kept) + "\n</details>\n"

  inners = parse_details(target_st.body_raw, recursive=False, require_summary=True)
  kept = [ib.raw.strip() for ib in inners if not ib.title.strip().startswith(prefix)]
  kept.append(sarathi_block.strip())
  open_tag = target_st.raw[:target_st.raw.find("</summary>") + len("</summary>")]
  new_st = f"{open_tag}\n\n" + "\n\n".join(kept) + "\n</details>"
  idx = body.find(target_st.raw)
  return fm + body[:idx] + new_st + body[idx + len(target_st.raw):]


def _upsert_sarathi_by_dp_id(
  md_text: str,
  dp_id: int,
  sarathi_block: str,
  prefix: str = TITLE_TOTADRI_SARATHI,
) -> Tuple[str, bool]:
  """Insert/replace ``तोताद्रि-सारथिः`` inside ``सर्वाष् टीकाः`` matching ``विश्वास-प्रस्तुतिः - DP_<dp_id>``."""
  fm, body = _strip_fm(md_text)
  blocks = parse_details(body, recursive=False, require_summary=True)
  for idx, blk in enumerate(blocks):
    if blk.title.strip() == "सर्वाष् टीकाः" and idx > 0:
      m_dp = re.search(r"DP_([०-९0-9]+)", blocks[idx - 1].title)
      if m_dp and int(m_dp.group(1).translate(_DEV_TO_ASCII)) == dp_id:
        inners = parse_details(blk.body_raw, recursive=False, require_summary=True)
        kept = [ib.raw.strip() for ib in inners if not ib.title.strip().startswith(prefix)]
        kept.append(sarathi_block.strip())
        open_tag = blk.raw[:blk.raw.find("</summary>") + len("</summary>")]
        new_st = f"{open_tag}\n\n" + "\n\n".join(kept) + "\n</details>"
        pos = body.find(blk.raw)
        return fm + body[:pos] + new_st + body[pos + len(blk.raw):], True
  return md_text, False


def interleave_koyil_prabandham(
  index_url: str,
  sarva_dir: pathlib.Path,
  *,
  cache_dir: Optional[pathlib.Path] = None,
  decad_file_resolver: Optional[Callable[[pathlib.Path, int, int], Optional[pathlib.Path]]] = None,
  pasuram_file_resolver: Optional[Callable[[pathlib.Path, int, int, int], Optional[pathlib.Path]]] = None,
  sequential_dp_within_centum: bool = False,
  dry_run: bool = False,
  max_workers: int = 4,
) -> Dict[str, int]:
  """Crawl ``index_url`` multi-level and interleave ``तोताद्रि-सारथिः`` into ``sarva_dir``.

  If ``pasuram_file_resolver`` is given (or ``CC/DD/VV_*.md`` exists), updates per-pāśuram
  files; if ``sequential_dp_within_centum`` is True (for centums whose files pack multiple
  decades or use continuous centum numbering, such as ``01/.../tirumoLHi``), aligns
  pāśurams sequentially per centum by ``DP_<id>``; otherwise falls back to per-decad
  files (e.g. ``CC/DD.md`` or ``CC/D.md``).
  """
  tree = koil.discover_koyil_prabandham_tree(index_url, cache_dir=cache_dir, max_workers=max_workers)

  def _parse_p(item: Tuple[str, List[str]]) -> Tuple[str, Dict[str, str]]:
    pid, urls = item
    parts = [koil.split_pasuram_sections(koil.fetch_cached(u, cache_dir=cache_dir)) for u in urls]
    if len(parts) == 1:
      return pid, parts[0]
    merged = {
      key: "\n\n".join(p[key] for p in parts if p[key]).strip()
      for key in ("intro", "wbw", "trans", "comm")
    }
    return pid, merged

  pas_parsed: Dict[str, Dict[str, str]] = {}
  with ThreadPoolExecutor(max_workers=max_workers) as ex:
    for pid, sec in ex.map(_parse_p, sorted(tree["pasurams"].items())):
      pas_parsed[pid] = sec

  stats = {"centums": 0, "decades": 0, "pasurams": 0}

  for c, curl in tree["centums"]:
    cp = sarva_dir / f"{c:02d}/_index.md"
    if not cp.exists():
      continue
    c_md = koil.strip_nav_bullets_from_centum_or_decad(
      koil.html_to_clean_koyil_md(koil.fetch_cached(curl, cache_dir=cache_dir))
    )
    if c_md:
      blk = _build_details(f"{TITLE_TOTADRI_SARATHI} (en)", c_md)
      new_txt = upsert_sarathi_in_sarvash_tikah(cp.read_text(encoding="utf-8"), blk, wrap_if_missing=True)
      if not dry_run:
        cp.write_text(new_txt, encoding="utf-8")
      stats["centums"] += 1

  decade_intros: Dict[str, str] = {}
  for dk, durl in sorted(tree["decades"].items()):
    c, d = (int(x) for x in dk.split("."))
    d_md = koil.strip_nav_bullets_from_centum_or_decad(
      koil.html_to_clean_koyil_md(koil.fetch_cached(durl, cache_dir=cache_dir))
    )
    if d_md:
      decade_intros[dk] = d_md
    dp = sarva_dir / f"{c:02d}/{d:02d}/_index.md"
    if dp.exists() and d_md:
      blk = _build_details(f"{TITLE_TOTADRI_SARATHI} (en)", d_md)
      new_txt = upsert_sarathi_in_sarvash_tikah(dp.read_text(encoding="utf-8"), blk)
      if not dry_run:
        dp.write_text(new_txt, encoding="utf-8")
      stats["decades"] += 1

  if sequential_dp_within_centum:
    for c, _ in tree["centums"]:
      cdir = sarva_dir / f"{c:02d}"
      if not cdir.is_dir():
        continue
      # Gather ordered (file_path, dp_id) across all non-_index .md files in centum c
      c_files = sorted(f for f in cdir.glob("*.md") if f.name != "_index.md")
      file_dps: List[Tuple[pathlib.Path, int]] = []
      for f in c_files:
        for m_dp in re.finditer(r"विश्वास-प्रस्तुतिः - DP_([०-९0-9]+)", f.read_text(encoding="utf-8")):
          file_dps.append((f, int(m_dp.group(1).translate(_DEV_TO_ASCII))))
      c_pids = sorted(
        (pid for pid in pas_parsed if pid.startswith(f"{c}.")),
        key=lambda p: tuple(int(x) for x in p.split(".")),
      )
      assert len(c_pids) <= len(file_dps), f"Centum {c}: {len(c_pids)} > {len(file_dps)}"
      by_file: Dict[pathlib.Path, List[Tuple[int, str]]] = {}
      seen_dec: set = set()
      for pid, (fpath, dp_id) in zip(c_pids, file_dps):
        cc, dd, vv = (int(x) for x in pid.split("."))
        dk = f"{cc}.{dd}"
        sec = dict(pas_parsed[pid])
        if dk not in seen_dec and dk in decade_intros:
          seen_dec.add(dk)
          sec["intro"] = (decade_intros[dk] + ("\n\n" + sec["intro"] if sec.get("intro") else "")).strip()
        blk = format_pasuram_sarathi_block(sec)
        if blk:
          by_file.setdefault(fpath, []).append((dp_id, blk))
      for fpath, items in by_file.items():
        txt = fpath.read_text(encoding="utf-8")
        for dp_id, blk in items:
          txt, ok = _upsert_sarathi_by_dp_id(txt, dp_id, blk)
          assert ok, f"Missing DP_{dp_id} in {fpath}"
          stats["pasurams"] += 1
        if not dry_run:
          fpath.write_text(txt, encoding="utf-8")
    return stats

  seen_dec_file: set = set()
  for pid, sec in sorted(pas_parsed.items(), key=lambda kv: tuple(int(x) for x in kv[0].split("."))):
    c, d, v = (int(x) for x in pid.split("."))
    dk = f"{c}.{d}"
    sec_use = dict(sec)
    if pasuram_file_resolver is not None:
      pf = pasuram_file_resolver(sarva_dir, c, d, v)
      cluster_v = None
    else:
      matches = sorted((sarva_dir / f"{c:02d}/{d:02d}").glob(f"{v:02d}_*.md")) if (sarva_dir / f"{c:02d}/{d:02d}").is_dir() else []
      if matches:
        pf = matches[0]
        cluster_v = None
      else:
        if decad_file_resolver is not None:
          pf = decad_file_resolver(sarva_dir, c, d)
        else:
          cand_a = sarva_dir / f"{c:02d}/{d:02d}.md"
          cand_b = sarva_dir / f"{c:02d}/{d}.md"
          pf = cand_a if cand_a.exists() else (cand_b if cand_b.exists() else None)
        cluster_v = v
        # For per-decad files without CC/DD/_index.md, attach decade intro to first pasuram
        if pf is not None and not (sarva_dir / f"{c:02d}/{d:02d}/_index.md").exists() and dk not in seen_dec_file and dk in decade_intros:
          seen_dec_file.add(dk)
          sec_use["intro"] = (decade_intros[dk] + ("\n\n" + sec_use["intro"] if sec_use.get("intro") else "")).strip()
    blk = format_pasuram_sarathi_block(sec_use)
    if not blk or pf is None or not pf.exists():
      continue
    new_txt = upsert_sarathi_in_sarvash_tikah(pf.read_text(encoding="utf-8"), blk, cluster_verse_num=cluster_v)
    if not dry_run:
      pf.write_text(new_txt, encoding="utf-8")
    stats["pasurams"] += 1

  return stats


def main():
  ap = argparse.ArgumentParser(description="Multi-level divyaprabandham.koyil.org interleaver")
  ap.add_argument("--index-url", required=True)
  ap.add_argument("--sarva-dir", required=True, type=pathlib.Path)
  ap.add_argument("--cache-dir", type=pathlib.Path, default=None)
  ap.add_argument("--sequential-dp-within-centum", action="store_true")
  ap.add_argument("--dry-run", action="store_true")
  args = ap.parse_args()
  stats = interleave_koyil_prabandham(
    args.index_url,
    args.sarva_dir,
    cache_dir=args.cache_dir,
    sequential_dp_within_centum=args.sequential_dp_within_centum,
    dry_run=args.dry_run,
  )
  print("Koyil interleave stats:", stats)


if __name__ == "__main__":
  main()

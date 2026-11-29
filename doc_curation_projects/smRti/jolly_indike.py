"""Integrate Julius Jolly's SBE English translations from indike.org into Kalpāntaram Smṛti files.

Supports three corpus integrations:
- ``visnu``: ``in.niti.dharma.visnu~en-jolly`` -> ``viShNuH/001.md``..``100.md``
- ``narada``: ``in.niti.dharma.narada~en-jolly`` -> ``nAradaH/{1..3, vyavahArapadAni/*}``
- ``brhaspati``: ``in.niti.dharma.uddhrta.brhaspati~en-jolly`` -> ``bRhaspatiH/vyavahAra-kANDam/*.md``

Usage::
  ~/gitland/python_venv/bin/python doc_curation_projects/smRti/jolly_indike.py --work visnu --dry-run
  ~/gitland/python_venv/bin/python doc_curation_projects/smRti/jolly_indike.py --work all
"""

from __future__ import annotations

import argparse
from collections import defaultdict
from pathlib import Path

import regex

from doc_curation.md.content_processor.commentary import sutra_aligner
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.content_processor.footnote import helper as footnote_helper
from doc_curation.scraping.misc_sites import indike

KALPANTARAM_SMRTI_DIR = Path(
  "/home/vvasuki/gitland/vishvAsa/kalpAntaram/content/dharmaH/smRtiH"
)

BRHASPATI_BUCKETS: list[tuple[list[str], list[str]]] = [
  (["01.md"], ["1", "2"]),
  (["02_chatuShpAdvyavahAropakramaH.md"], ["3"]),
  (["03_uttaram.md"], ["4"]),
  (["04_kriyApAdaH.md"], ["5"]),
  (["05_sAxiNaH.md"], ["7"]),
  (["06_likhitam.md"], ["8"]),
  (["07_bhuktiH.md"], ["9"]),
  (["08_divyAni.md"], ["10"]),
  (["09_nirNayaprakAraH.md"], ["6"]),
  (["10_RNAdAnam.md"], ["11"]),
  (["11_nixepaH.md"], ["12"]),
  (["12_asvAmi-vikrayaH.md"], ["13"]),
  (["13_sambhUya-samutthAnam.md"], ["14"]),
  (["14_adeya-deya-dattAni.md"], ["15"]),
  (["15_abhyupetyAshushrUShA.md", "16_vetanasyAnapAkarma.md"], ["16"]),
  (["17_saMvid-vyatikramaH.md"], ["17"]),
  (["18_kraya-vikrayAnushayaH.md"], ["18"]),
  (["19_sImA-vAdaH.md"], ["19"]),
  (["20_vAk-pAruShyam.md"], ["20"]),
  (["21_daNDa-pAruShyam.md"], ["21"]),
  (["22_steyam.md", "23_sAhasam.md"], ["22"]),
  (["24_strI-sangrahaNam.md"], ["23"]),
  (["25_strI-puMsa-vartanopAyaH.md"], ["24"]),
  (["26_dAya-bhAgaH.md"], ["25"]),
  (["27_dyUtam.md", "28_samAhvayaH.md"], ["26"]),
  (["29_prakIrNakam.md"], ["27"]),
]

NARADA_FILE_SECTIONS: list[tuple[str, int, bool]] = [
  ("1_vyavahAraH.md", 1, True),
  ("2_bhAShA.md", 2, True),
  ("3_sabhA.md", 3, True),
  ("vyavahArapadAni/01_RNAdAnam.md", 1, True),
  ("vyavahArapadAni/02_nixipaH.md", 2, True),
  ("vyavahArapadAni/03_sambhUyasamutthAnam.md", 3, True),
  ("vyavahArapadAni/04_dattApradAnikam.md", 4, True),
  ("vyavahArapadAni/05_abhyupetyAshushrUShA.md", 5, True),
  ("vyavahArapadAni/06_vetanasyAnapAkarma.md", 6, True),
  ("vyavahArapadAni/07_asvAmivikrayaH.md", 7, True),
  ("vyavahArapadAni/08_krItAnushayaH.md", 8, True),
  ("vyavahArapadAni/09_vikrIyAsampradAnam.md", 9, True),
  ("vyavahArapadAni/010_samayasyAnapAkarma.md", 10, True),
  ("vyavahArapadAni/11_xetrajavivAdaH.md", 11, True),
  ("vyavahArapadAni/12_strIpuMsayogaH.md", 12, True),
  ("vyavahArapadAni/13_dAyabhAgaH.md", 13, True),
  ("vyavahArapadAni/14_sAhasam.md", 14, True),
  ("vyavahArapadAni/15-16_vAgdaNDapAruShye.md", 15, True),
  ("vyavahArapadAni/17_dyUtasamAhvayam.md", 17, True),
  ("vyavahArapadAni/18_prakIrNakam.md", 18, True),
  ("vyavahArapadAni/19_steyam.md", 19, True),
  ("vyavahArapadAni/20_divyAni.md", 20, False),
]


def _upsert_attribution_in_index(index_path: Path, attr_block: str, *, dry_run: bool) -> None:
  """Insert or replace `<details><summary>Jolly - विस्तारः (द्रष्टुं नोद्यम्)</summary>` in `_index.md`."""
  orig = index_path.read_text() if index_path.exists() else ""
  matched = details_common.parse_details(
    orig,
    title_pattern=r"Jolly\s*-\s*विस्तारः[^<]*",
    skip_js_includes=False,
    recursive=False,
    require_summary=True,
  )
  block = attr_block.strip()
  if matched:
    first = matched[0]
    updated = f"{orig[:first.start]}{block}{orig[first.end:]}"
  else:
    updated = orig.rstrip() + "\n\n" + block + "\n"
  if not dry_run and updated != orig:
    index_path.write_text(updated)


def _summarize_steps(label: str, steps: list[sutra_aligner.AlignedStep], buhlers_n: int, clusters_n: int) -> str:
  c_only = sum(1 for st in steps if st.cluster_indices and not st.buhler_bodies)
  b_only = sum(len(st.buhler_labels) for st in steps if not st.cluster_indices)
  merged = sum(1 for st in steps if len(st.buhler_labels) > 1 and st.cluster_indices)
  return (
    f"  {label}: clusters={clusters_n}, jolly={buhlers_n} | "
    f"S-only={c_only}, J-only={b_only}, 1:k_merged={merged}"
  )


def _short_en_snippet(text: str, *, max_words: int = 4, max_chars: int = 24) -> str:
  """Return a concise clean English opening snippet for `<summary>` titles."""
  clean = regex.sub(r"\[\^[A-Za-z0-9_]+\]", "", text).strip()
  clean = regex.sub(r"^\[+", "", clean).strip()
  # Strip stray leading enumeration like "1, 2. " in Nārada q1.1
  clean = regex.sub(r"^\d+(?:,\s*\d+)*\.\s+", "", clean).strip()
  words = clean.split()[:max_words]
  out = " ".join(words)
  if len(out) > max_chars:
    out = out[:max_chars].rsplit(" ", 1)[0] or out[:max_chars]
  return out.rstrip(" ,;:-.")


def _write_jolly_annex(
  path: Path,
  *,
  page_title: str,
  intro: str,
  sections: list[tuple[str, list[sutra_aligner.BuhlerUnit]]],
  dry_run: bool,
) -> int:
  """Write an annex Markdown file of standalone Jolly SBE passages grouped by section heading."""
  parts: list[str] = [f'+++\ntitle = "{page_title}"\n\n+++']
  if intro.strip():
    parts.append(intro.strip())
  count = 0
  for heading, units in sections:
    if not units:
      continue
    parts.append(f"## {heading}")
    for u in units:
      snip = _short_en_snippet(u.plain_text)
      title = f"Jolly - {u.label} {snip}".strip()
      parts.append(f"<details open><summary>{title}</summary>\n\n{u.scoped_body}\n</details>")
      count += 1
  content = "\n\n".join(parts) + "\n"
  if not dry_run:
    path.write_text(content)
  return count


def run_visnu(*, dry_run: bool = False, refresh: bool = False) -> None:
  """Integrate Jolly's Viṣṇu translation into ``viShNuH/001.md``..``100.md``."""
  payload = indike.fetch_doc_json("in.niti.dharma.visnu~en-jolly", force=refresh)
  sec_map = indike.extract_jolly_passages(payload, work_tag="jv", clean_sacred_texts_artifacts=True)
  base_dir = KALPANTARAM_SMRTI_DIR / "viShNuH"
  attr_block = indike.format_jolly_attribution(
    payload, fallback_edition="Julius Jolly (tr.), The Institutes of Vishnu, SBE Vol. 7 (1880)."
  )

  total_clusters = 0
  total_jolly = 0
  total_s_only = 0
  total_j_only = 0
  skipped_already = 0
  non_1_to_1: list[str] = []

  for ch in range(1, 101):
    path = base_dir / f"{ch:03d}.md"
    raw_txt = path.read_text()
    if "<summary>सर्वाष् टीकाः</summary>" in raw_txt:
      skipped_already += 1
      continue
    parsed = sutra_aligner.parse_visnu_chapter(raw_txt, chapter_num=ch)
    units = parsed["units"]
    clusters = [
      sutra_aligner.SanskritCluster(idx=i, sutra_num=num, sanskrit_text=txt)
      for i, (num, txt) in enumerate(units)
    ]
    vids = [f"{sutra_aligner.to_dev_digits(ch)}.{sutra_aligner.to_dev_digits(num)}" for num, _ in units]
    buhlers = sutra_aligner.jolly_passages_to_buhler_units(
      sec_map.get(str(ch), []), split_inline_sacred_texts=True
    )
    rendered, steps = sutra_aligner.render_smrti_chapter(
      frontmatter=parsed["frontmatter"],
      clusters=clusters,
      cluster_vids=vids,
      buhler_units=buhlers,
      translator_title="Jolly",
      trust_sutra_numbers=True,
      trailing=parsed["trailing"],
    )
    total_clusters += len(clusters)
    total_jolly += len(buhlers)
    s_only = sum(1 for st in steps if st.cluster_indices and not st.buhler_bodies)
    j_only = sum(len(st.buhler_labels) for st in steps if not st.cluster_indices)
    total_s_only += s_only
    total_j_only += j_only
    if len(clusters) != len(buhlers) or s_only or j_only:
      non_1_to_1.append(_summarize_steps(f"viShNuH/{ch:03d}.md", steps, len(buhlers), len(clusters)))
    if not dry_run:
      path.write_text(rendered)

  _upsert_attribution_in_index(base_dir / "_index.md", attr_block, dry_run=dry_run)
  print(
    f"[viShNuH] dry_run={dry_run} | chapters=100, skipped_existing={skipped_already}, "
    f"clusters={total_clusters}, jolly={total_jolly}, S-only={total_s_only}, J-only={total_j_only}"
  )
  for line in non_1_to_1:
    print(line)


def _format_narada_preface(passages: list[indike.IndikePassage]) -> str:
  """Format Nārada Preface 0.1–0.6 with near-use footnotes for ``Jolly - भूमिका``."""
  blocks: list[str] = []
  notes: list[str] = []
  for p in passages:
    num = p.loc.split(".")[-1]
    blocks.append(f"{num}. {p.prose.strip()}")
    for nid, nbody in p.notes:
      fn = nid if nid.startswith("[^") else f"[^{nid}]"
      notes.append(f"{fn}: {nbody}")
  raw = "\n\n".join(blocks)
  if notes:
    raw = footnote_helper.define_footnotes_near_use(
      raw + "\n\n" + "\n\n".join(notes), preserve_ids=True
    ).strip()
  return raw


def run_narada(*, dry_run: bool = False, refresh: bool = False) -> None:
  """Integrate Jolly's Nārada translation into ``nAradaH/``."""
  payload = indike.fetch_doc_json("in.niti.dharma.narada~en-jolly", force=refresh)
  sec_map = indike.extract_jolly_passages(payload, work_tag="jn", clean_sacred_texts_artifacts=False)
  base_dir = KALPANTARAM_SMRTI_DIR / "nAradaH"
  attr_block = indike.format_jolly_attribution(
    payload, fallback_edition="Julius Jolly (tr.), The Minor Law-Books, SBE Vol. 33 (1889)."
  )

  def _loc_num(loc: str) -> int:
    tail = loc.rsplit(".", 1)[-1]
    m = regex.match(r"^(\d+)", tail)
    return int(m.group(1)) if m else 0

  # Split section "1" at 246/247 (debt vs ordeals) and 336/337 (5 ordeals in root vs Rice/Hot Gold appendix)
  sec1_debt = [
    p for p in sec_map.get("1", []) if _loc_num(p.loc) <= 246
  ]
  sec1_ordeals_5 = [
    p for p in sec_map.get("1", []) if 247 <= _loc_num(p.loc) <= 336
  ]
  sec1_ordeals_tail = [
    p for p in sec_map.get("1", []) if _loc_num(p.loc) >= 337
  ]

  section_lookup: dict[str, list[indike.IndikePassage]] = {
    "1_vyavahAraH.md": sec_map.get("m1", []),
    "2_bhAShA.md": sec_map.get("m2", []),
    "3_sabhA.md": sec_map.get("m3", []),
    "vyavahArapadAni/01_RNAdAnam.md": sec1_debt,
    "vyavahArapadAni/15-16_vAgdaNDapAruShye.md": sec_map.get("15", []),
    "vyavahArapadAni/19_steyam.md": sec_map.get("app", []),
    "vyavahArapadAni/20_divyAni.md": sec1_ordeals_5,
  }
  for rel, default_ch, _ in NARADA_FILE_SECTIONS:
    if rel not in section_lookup:
      section_lookup[rel] = sec_map.get(str(default_ch), [])

  total_clusters = 0
  total_jolly = 0
  summary_lines: list[str] = []

  for rel, default_ch, trust_nums in NARADA_FILE_SECTIONS:
    path = base_dir / rel
    raw_txt = path.read_text()
    if "<summary>सर्वाष् टीकाः</summary>" in raw_txt:
      continue
    parsed = sutra_aligner.parse_narada_file(raw_txt, default_chapter_num=default_ch)
    clusters: list[sutra_aligner.SanskritCluster] = []
    vids: list[str] = []
    cluster_headings: dict[int, list[str]] = defaultdict(list)
    pending_headings: list[str] = []

    for item in parsed["items"]:
      if item["kind"] == "heading":
        pending_headings.append(item["text"])
        continue
      ci = len(clusters)
      if pending_headings:
        cluster_headings[ci].extend(pending_headings)
        pending_headings = []
      v_num = item["verse"] if item["verse"] is not None else ci + 1
      ch_n = item["chapter"]
      clusters.append(
        sutra_aligner.SanskritCluster(idx=ci, sutra_num=v_num, sanskrit_text=item["text"])
      )
      vids.append(f"{sutra_aligner.to_dev_digits(ch_n)}.{sutra_aligner.to_dev_digits(v_num)}")

    buhlers = sutra_aligner.jolly_passages_to_buhler_units(
      section_lookup[rel], strip_leading_num_glitch=True
    )
    tail_buhlers = (
      sutra_aligner.jolly_passages_to_buhler_units(sec1_ordeals_tail, strip_leading_num_glitch=True)
      if rel == "vyavahArapadAni/20_divyAni.md"
      else None
    )
    av_blocks = None
    if rel == "1_vyavahAraH.md" and sec_map.get("0"):
      av_blocks = [("Jolly - भूमिका", _format_narada_preface(sec_map["0"]))]

    rendered, steps = sutra_aligner.render_smrti_chapter(
      frontmatter=parsed["frontmatter"],
      clusters=clusters,
      cluster_vids=vids,
      buhler_units=buhlers,
      translator_title="Jolly",
      trust_sutra_numbers=trust_nums,
      preamble=parsed["preamble"],
      trailing=parsed["trailing"],
      avatarika_blocks=av_blocks,
      cluster_headings=cluster_headings,
      extra_tail_buhler_units=tail_buhlers,
    )
    total_clusters += len(clusters)
    total_jolly += len(buhlers)
    summary_lines.append(_summarize_steps(rel, steps, len(buhlers), len(clusters)))
    if not dry_run:
      path.write_text(rendered)

  q_sections: list[tuple[str, list[sutra_aligner.BuhlerUnit]]] = []
  for qk in [f"q{i}" for i in range(1, 8)]:
    ps = sec_map.get(qk, [])
    if ps:
      heading = ps[0].title or f"Quotations ({qk})"
      units = sutra_aligner.jolly_passages_to_buhler_units(ps, strip_leading_num_glitch=False)
      q_sections.append((heading, units))
  q_count = _write_jolly_annex(
    base_dir / "jolly-quotations.md",
    page_title="Quotations - Jolly (Appendix)",
    intro="Quotations from Nārada preserved in Sanskrit law-digests (Jolly, SBE Vol. 33, pp. 233 ff.), not present in the root chapter files.",
    sections=q_sections,
    dry_run=dry_run,
  )

  _upsert_attribution_in_index(base_dir / "_index.md", attr_block, dry_run=dry_run)
  print(
    f"[nAradaH] dry_run={dry_run} | files={len(NARADA_FILE_SECTIONS)}, "
    f"clusters={total_clusters}, jolly={total_jolly}, quotations_annex={q_count}"
  )
  for line in summary_lines:
    print(line)


def run_brhaspati(*, dry_run: bool = False, refresh: bool = False, min_score: float = 2.8) -> None:
  """Integrate Jolly's reconstructed Bṛhaspati translation into ``bRhaspatiH/vyavahAra-kANDam/``."""
  payload = indike.fetch_doc_json("in.niti.dharma.uddhrta.brhaspati~en-jolly", force=refresh)
  sec_map = indike.extract_jolly_passages(payload, work_tag="jb", clean_sacred_texts_artifacts=False)
  base_dir = KALPANTARAM_SMRTI_DIR / "bRhaspatiH/vyavahAra-kANDam"
  attr_block = indike.format_jolly_attribution(
    payload, fallback_edition="Julius Jolly (tr.), The Minor Law-Books, SBE Vol. 33 (1889)."
  )

  total_clusters = 0
  total_jolly = 0
  total_matched = 0
  total_unmatched = 0
  unmatched_by_jch: dict[int, list[sutra_aligner.BuhlerUnit]] = defaultdict(list)

  for file_names, jolly_keys in BRHASPATI_BUCKETS:
    raw_passages = [p for k in jolly_keys for p in sec_map.get(k, [])]
    buhlers = sutra_aligner.jolly_passages_to_buhler_units(
      raw_passages, split_dual_group_numbers=True
    )
    file_inputs = []
    for fname in file_names:
      m_ch = regex.match(r"^(\d+)", fname)
      ch_n = int(m_ch.group(1))
      file_inputs.append((ch_n, (base_dir / fname).read_text()))

    rebuilt_files, steps, unmatched = sutra_aligner.upgrade_brhaspati_bucket(
      file_inputs, buhlers, translator_title="Jolly", min_score=min_score
    )
    for u in unmatched:
      jch = int(u.label.split(".", 1)[0])
      unmatched_by_jch[jch].append(u)
    matched = sum(1 for st in steps if st.buhler_bodies)
    total_clusters += len(steps)
    total_jolly += len(buhlers)
    total_matched += matched
    total_unmatched += len(unmatched)
    print(
      f"  {'+'.join(file_names)} <- J[{','.join(jolly_keys)}]: "
      f"GOS={len(steps)}, jolly={len(buhlers)}, matched={matched}, unmatched_jolly={len(unmatched)}"
    )
    if not dry_run:
      for fname, content in zip(file_names, rebuilt_files):
        (base_dir / fname).write_text(content)

  annex_sections: list[tuple[str, list[sutra_aligner.BuhlerUnit]]] = []
  for jch in sorted(unmatched_by_jch):
    ps = sec_map.get(str(jch), [])
    title = ps[0].title if ps else f"Jolly Chapter {jch}"
    annex_sections.append((title, unmatched_by_jch[jch]))
  annex_count = _write_jolly_annex(
    base_dir / "jolly-uddhrta.md",
    page_title="Jolly - अन्यानि उद्धृतानि",
    intro="Reconstructed Bṛhaspati verses translated by Julius Jolly (SBE Vol. 33, 1889) not matched into the main GOS vyavahāra-kāṇḍa chapters.",
    sections=annex_sections,
    dry_run=dry_run,
  )

  _upsert_attribution_in_index(base_dir / "_index.md", attr_block, dry_run=dry_run)
  print(
    f"[bRhaspatiH] dry_run={dry_run} | buckets={len(BRHASPATI_BUCKETS)}, "
    f"GOS={total_clusters}, jolly={total_jolly}, matched={total_matched}, "
    f"unmatched_jolly={total_unmatched}, annex_written={annex_count}"
  )


def main() -> None:
  parser = argparse.ArgumentParser(description="Integrate Jolly Smṛti translations from indike.")
  parser.add_argument("--work", choices=["visnu", "narada", "brhaspati", "all"], default="all")
  parser.add_argument("--dry-run", action="store_true")
  parser.add_argument("--refresh", action="store_true")
  parser.add_argument("--min-score", type=float, default=2.8)
  args = parser.parse_args()

  if args.work in ("visnu", "all"):
    run_visnu(dry_run=args.dry_run, refresh=args.refresh)
  if args.work in ("narada", "all"):
    run_narada(dry_run=args.dry_run, refresh=args.refresh)
  if args.work in ("brhaspati", "all"):
    run_brhaspati(dry_run=args.dry_run, refresh=args.refresh, min_score=args.min_score)


if __name__ == "__main__":
  main()

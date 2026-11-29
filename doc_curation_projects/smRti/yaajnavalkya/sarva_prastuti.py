"""Migrate Yājñavalkya Smṛti ``sarva-prastutiH`` to inline ``विश्वास-प्रस्तुतिः`` + ``sarvASh_TIkAH`` includes.

Reads the 44 prakaraṇas under ``content/dharmaH/smRtiH/yAJNavalkyaH/sarva-prastutiH/``,
aligns Mitākṣarā (विज्ञानेश्वरः), Aparārka (अपरार्कः), and Bālakrīḍā (विश्वरूपः)
commentaries via ``doc_curation.md.content_processor.commentary.lemma_aligner``,
writes per-verse unwrapped leaf files to ``static/smRtiH/yAjJNavalkyaH/sarvASh_TIkAH/``,
rewrites ``sarva-prastutiH/`` with inline ``विश्वास-प्रस्तुतिः``, ``सर्वा अवतारिकाः``
(where present), and prefilled ``सर्वाष् टीकाः`` includes matching ``manuH/``.
"""

from __future__ import annotations

import argparse
import glob
import os
from dataclasses import dataclass
from pathlib import Path

import regex
from curation_utils import file_helper
from doc_curation.md.content_processor.commentary.helper import (
  add_verse_ids_to_prastuti,
  upsert_detail_before_anchor,
  wrap_commentaries_in_details,
)
from doc_curation.md.content_processor.commentary.lemma_aligner import (
  CommentaryAlignment,
  VerseSpec,
  align_commentary_sections,
  build_sarva_tikah_entry,
  inline_footnotes_for_block,
  parse_footnotes_markdown,
  strip_frontmatter,
)
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.content_processor.footnote import helper as footnote_helper
from doc_curation.md.content_processor.include import seeker as include_seeker
from doc_curation.md.content_processor.include import transformer as include_transformer
from doc_curation.md.file import MdFile
from doc_curation.scraping.misc_sites import indike
from indic_transliteration import sanscript


HUGO_BASE = "/home/vvasuki/gitland/vishvAsa"
SITE_NAME = "kalpAntaram"
CONTENT_BASE = os.path.join(HUGO_BASE, SITE_NAME, "content/dharmaH/smRtiH/yAJNavalkyaH")
STATIC_BASE = os.path.join(HUGO_BASE, SITE_NAME, "static/smRtiH/yAjJNavalkyaH")

SARVA_PRASTUTI_DIR = os.path.join(CONTENT_BASE, "sarva-prastutiH")
MULAM_STATIC_DIR = os.path.join(STATIC_BASE, "mUlam")
VP_STATIC_DIR = os.path.join(STATIC_BASE, "vishvAsa-prastutiH")
TIKAH_STATIC_DIR = os.path.join(STATIC_BASE, "sarvASh_TIkAH")

COMMENTARIES: list[tuple[str, str]] = [
  ("विज्ञानेश्वरः", "mitAxarA"),
  ("अपरार्कः", "aparArkaH"),
  ("विश्वरूपः", "bAlakrIDA"),
]

# Known stray text outside js_include in existing sarva-prastutiH that should move
# into विश्वास-टिप्पनी for the corresponding verse.
EXTRA_VERSE_NOTES: dict[str, list[tuple[str, str]]] = {
  "01_AchAraH/06_snAtaka-dharma-prakaraNam/144_tryaham_preteShv.md": [
    ("विश्वास-टिप्पनी", "[स्वाशाखा-श्रोत्रिये त्xत्]"),
  ],
}


@dataclass(frozen=True)
class PrakaranaUnit:
  rel_path: str
  chapter: str
  section_id: str
  frontmatter: str
  verses: list[tuple[VerseSpec, str]]  # (VerseSpec, vp_body)


def _index_vp_by_basename() -> dict[str, str]:
  by_name: dict[str, str] = {}
  for path in sorted(glob.glob(os.path.join(VP_STATIC_DIR, "**/*.md"), recursive=True)):
    base = os.path.basename(path)
    if base in by_name:
      raise ValueError(f"Duplicate vishvAsa-prastutiH basename: {base}")
    by_name[base] = path
  return by_name


def _extract_inline_block_for_verse(sp_body: str, index: int, tag_title: str) -> str:
  matches = details_common.parse_details(
    sp_body,
    title_pattern=rf"{regex.escape(tag_title)}(?:\s*-\s*[^<]*)?",
    skip_js_includes=False,
    recursive=True,
    require_summary=True,
  )
  return matches[index].body if index < len(matches) else ""


def _resolve_mula_source(rel_v: str, tik_path: str) -> tuple[str, str]:
  """Read ``(title, mula_body)`` from static ``mUlam/`` or an already-migrated ``sarvASh_TIkAH/`` file."""
  m_path = os.path.join(MULAM_STATIC_DIR, rel_v)
  if os.path.isfile(m_path):
    m_meta, m_body = MdFile(file_path=m_path).read()
    return str(m_meta.get("title", "")).strip(), m_body.strip()
  if os.path.isfile(tik_path):
    t_meta, t_body = MdFile(file_path=tik_path).read()
    m_blks = details_common.parse_details(
      t_body,
      title_pattern="मूलम्",
      skip_js_includes=False,
      recursive=True,
      require_summary=True,
    )
    if m_blks:
      return str(t_meta.get("title", "")).strip(), m_blks[0].body
  raise FileNotFoundError(f"Could not resolve root verse {rel_v} in mUlam/ or sarvASh_TIkAH/")


def _resolve_vp_body(rel_verse_path: str, mula_body: str, vp_by_name: dict[str, str], inline_fallback: str = "") -> str:
  direct = os.path.join(VP_STATIC_DIR, rel_verse_path)
  if os.path.isfile(direct):
    _, vp_body = strip_frontmatter(Path(direct).read_text())
    return vp_body.strip()
  by_name = vp_by_name.get(os.path.basename(rel_verse_path))
  if by_name and os.path.isfile(by_name):
    _, vp_body = strip_frontmatter(Path(by_name).read_text())
    return vp_body.strip()
  return inline_fallback.strip() or mula_body.strip()


def _load_prakaranas() -> tuple[list[PrakaranaUnit], dict[str, list[VerseSpec]], list[VerseSpec]]:
  """Load all 44 prakaraṇas and expand any multi-verse ``mUlam`` file cleanly (idempotent)."""
  vp_by_name = _index_vp_by_basename() if os.path.isdir(VP_STATIC_DIR) else {}
  sp_files = sorted(
    p for p in glob.glob(os.path.join(SARVA_PRASTUTI_DIR, "**/*.md"), recursive=True)
    if not p.endswith("_index.md")
  )
  units: list[PrakaranaUnit] = []
  by_chapter: dict[str, list[VerseSpec]] = {}
  global_verses: list[VerseSpec] = []

  for sp_path in sp_files:
    raw_sp = Path(sp_path).read_text()
    fm, sp_body = strip_frontmatter(raw_sp)
    rel_sp = os.path.relpath(sp_path, SARVA_PRASTUTI_DIR)
    chapter = rel_sp.split("/")[0]
    sec_id = os.path.basename(sp_path)[:-3]
    by_chapter.setdefault(chapter, [])

    urls = regex.findall(r'url="([^"]+)"', sp_body)
    unit_verses: list[tuple[VerseSpec, str]] = []
    for u_idx, u in enumerate(urls):
      if "/yAjJNavalkyaH/mUlam/" in u:
        rel_v = u.split("/yAjJNavalkyaH/mUlam/", 1)[1]
      elif "/yAjJNavalkyaH/sarvASh_TIkAH/" in u:
        rel_v = u.split("/yAjJNavalkyaH/sarvASh_TIkAH/", 1)[1]
      else:
        raise ValueError(f"Unexpected include URL in {rel_sp}: {u}")
      tik_path = os.path.join(TIKAH_STATIC_DIR, rel_v)
      m_title, m_body = _resolve_mula_source(rel_v, tik_path)
      inline_vp = _extract_inline_block_for_verse(sp_body, u_idx, "विश्वास-प्रस्तुतिः")

      parts = [p.strip() for p in regex.split(r"\n\s*\n", m_body) if p.strip()]
      if len(parts) > 1 and all("॥" in pt for pt in parts):
        # 03_prAyashchittam/5_prAyashchitta-prakaraNam/283_kriyamANopakAre_tu.md contains two verses (283: and 284).
        for idx_p, pt in enumerate(parts):
          if idx_p == 0:
            sub_rel = os.path.join(os.path.dirname(rel_v), "283-1_kriyamANopakAre_tu.md")
            sub_title = "283-१ क्रियमाणोपकारे तु"
          else:
            slug = file_helper.get_storage_name(text="284 मिथ्याभिशंसिनो दोषो", source_script=sanscript.DEVANAGARI)
            sub_rel = os.path.join(os.path.dirname(rel_v), f"{slug}.md")
            sub_title = "284 मिथ्याभिशंसिनो दोषो"
          vp_body = _resolve_vp_body(sub_rel, pt, vp_by_name)
          spec = VerseSpec.from_text(len(by_chapter[chapter]), sub_rel, sec_id, pt, title=sub_title)
          by_chapter[chapter].append(spec)
          global_verses.append(spec)
          unit_verses.append((spec, vp_body))
      else:
        vp_body = _resolve_vp_body(rel_v, m_body, vp_by_name, inline_fallback=inline_vp)
        spec = VerseSpec.from_text(len(by_chapter[chapter]), rel_v, sec_id, m_body, title=m_title)
        by_chapter[chapter].append(spec)
        global_verses.append(spec)
        unit_verses.append((spec, vp_body))

    units.append(
      PrakaranaUnit(
        rel_path=rel_sp,
        chapter=chapter,
        section_id=sec_id,
        frontmatter=fm,
        verses=unit_verses,
      )
    )

  return units, by_chapter, global_verses


def _align_all_commentaries(
  by_chapter: dict[str, list[VerseSpec]],
  global_verses: list[VerseSpec],
) -> dict[str, tuple[dict[str, CommentaryAlignment], dict[str, str]]]:
  """Align each commentary chapter-by-chapter and parse its footnotes."""
  aligned: dict[str, tuple[dict[str, CommentaryAlignment], dict[str, str]]] = {}
  for author_label, comm_dir in COMMENTARIES:
    fn_path = os.path.join(CONTENT_BASE, comm_dir, "Footnotes.md")
    fn_map = parse_footnotes_markdown(Path(fn_path).read_text()) if os.path.isfile(fn_path) else {}
    per_ch: dict[str, CommentaryAlignment] = {}
    for chapter, verses in by_chapter.items():
      ch_path = os.path.join(CONTENT_BASE, comm_dir, chapter)
      if not os.path.isdir(ch_path):
        continue
      sec_files = [
        (os.path.basename(cp)[:-3], Path(cp).read_text())
        for cp in sorted(glob.glob(os.path.join(ch_path, "*.md")))
        if os.path.basename(cp) != "_index.md"
      ]
      per_ch[chapter] = align_commentary_sections(
        sec_files,
        verses,
        global_unmatched_verses=global_verses,
      )
    aligned[author_label] = (per_ch, fn_map)
  return aligned


def migrate(dry_run: bool = False) -> tuple[int, int]:
  """Run the full migration and prefill; return ``(num_static_written, num_host_written)``."""
  units, by_chapter, global_verses = _load_prakaranas()
  aligned = _align_all_commentaries(by_chapter, global_verses)

  # Build lookup of all aligned verse slices and chapter/section avatārikās per author
  author_verse_body: dict[str, dict[str, str]] = {}
  author_section_av: dict[str, dict[tuple[str, str], str]] = {}
  for author_label, (per_ch, fn_map) in aligned.items():
    v_map: dict[str, str] = {}
    av_map: dict[tuple[str, str], str] = {}
    for ch, res in per_ch.items():
      for vid, chunks in res.per_verse.items():
        merged = "\n\n".join(chunks).strip()
        v_map[vid] = inline_footnotes_for_block(merged, fn_map)
      for sec_id, av in res.per_section_avatarika.items():
        av_map[(ch, sec_id)] = inline_footnotes_for_block(av, fn_map)
    author_verse_body[author_label] = v_map
    author_section_av[author_label] = av_map

  static_count = 0
  host_count = 0

  # Root _index.md for static sarvASh_TIkAH/ matching manuH
  root_idx_path = os.path.join(TIKAH_STATIC_DIR, "_index.md")
  if not dry_run:
    os.makedirs(TIKAH_STATIC_DIR, exist_ok=True)
    MdFile(file_path=root_idx_path).dump_to_file(metadata={"title": "+सर्वाष् टीकाः"}, content="", dry_run=False)

  for unit in units:
    host_blocks: list[str] = []

    # File-top prakaraṇa introductions wrapped via wrap_commentaries_in_details
    for author_label, _ in COMMENTARIES:
      av_text = author_section_av[author_label].get((unit.chapter, unit.section_id), "").strip()
      if av_text:
        host_blocks.append(f"<details><summary>{author_label} - अवतारिका</summary>\n\n{av_text}\n</details>")

    for vspec, vp_body in unit.verses:
      comm_blocks = [
        (author_label, author_verse_body[author_label].get(vspec.verse_id, ""))
        for author_label, _ in COMMENTARIES
      ]
      extra = EXTRA_VERSE_NOTES.get(vspec.verse_id, ())
      static_body = build_sarva_tikah_entry(vspec.text, comm_blocks, extra_blocks=extra)
      static_path = os.path.join(TIKAH_STATIC_DIR, vspec.verse_id)
      if not dry_run:
        MdFile(file_path=static_path).dump_to_file(
          metadata={"title": vspec.title},
          content=static_body.strip() + "\n",
          dry_run=False,
        )
      static_count += 1

      tikah_url = f"/{SITE_NAME}/smRtiH/yAjJNavalkyaH/sarvASh_TIkAH/{vspec.verse_id}"
      host_blocks.append(f"<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n{vp_body}\n</details>")
      host_blocks.append(
        f'<div class="js_include collapsed" newlevelforh1="4" title="सर्वाष् टीकाः" unfilled="" url="{tikah_url}">\n'
        f"<details><summary><h4>सर्वाष् टीकाः …{{Loading}}…</h4></summary>\n"
        f"</details>\n"
        f"</div>"
      )

    raw_host_body = "\n\n".join(host_blocks) + "\n"
    wrapped_host_body = wrap_commentaries_in_details(
      raw_host_body,
      block_name="सर्वाष् टीकाः",
      exclude=("विश्वास-प्रस्तुतिः",),
      avatarika_block_name="सर्वा अवतारिकाः",
    )
    wrapped_host_body = add_verse_ids_to_prastuti(wrapped_host_body)
    host_text = f"{unit.frontmatter.rstrip()}\n\n{wrapped_host_body.lstrip()}"
    host_path = os.path.join(SARVA_PRASTUTI_DIR, unit.rel_path)
    if not dry_run:
      Path(host_path).write_text(host_text)
    host_count += 1

  if not dry_run:
    _prefill_and_audit()

  return static_count, host_count


def _prefill_and_audit() -> None:
  """Refresh prefilled ``js_include`` snapshots in ``sarva-prastutiH`` and audit links/tags."""
  include_transformer.surgical_prefill_includes(
    dir_path=SARVA_PRASTUTI_DIR,
    hugo_base_dir=HUGO_BASE,
    dry_run=False,
  )
  report = include_seeker.audit_includes(
    dir_paths=[SARVA_PRASTUTI_DIR, TIKAH_STATIC_DIR],
    hugo_base_dir=HUGO_BASE,
    url_prefix=f"/{SITE_NAME}/",
    strict=True,
    check_tags=True,
  )
  if report.broken_includes or report.unbalanced_files:
    raise RuntimeError(
      f"Audit failed: broken={len(report.broken_includes)} ({report.broken_includes[:3]}), "
      f"unbalanced={len(report.unbalanced_files)} ({report.unbalanced_files[:3]})"
    )
  print(f"Yājñavalkya audit clean across {report.scanned_files} files.")


INDIKE_DOC_PATH = "in.niti.dharma.yajnavalkya~en-mt"
format_indike_en_block = indike.format_indike_en_block


def parse_indike_yajnavalkya_en_passages(md_text: str) -> dict[str, list[str]]:
  """Parse English ``### [id](...)`` passages from one indike.org Yājñavalkya page."""
  return indike.parse_indike_md_passages(md_text, is_english=True)


def fetch_and_cache_indike_yajnavalkya(
  *,
  cache_dir: str = os.path.join(indike.DEFAULT_CACHE_DIR, "yajnavalkya"),
  delay_s: float = 0.12,
  force: bool = False,
) -> dict[str, list[str]]:
  """Fetch/cache all ``~en-mt`` passages for Yājñavalkya Smṛti and return verse -> lines."""
  sub_dir = os.path.join(cache_dir, "en_sub")
  cached_subs = sorted(glob.glob(os.path.join(sub_dir, "*.md")))
  if not force and len(cached_subs) >= 12:
    passages: dict[str, list[str]] = {}
    for fp in cached_subs:
      passages.update(indike.parse_indike_md_passages(Path(fp).read_text(), is_english=True))
    return passages
  return indike.fetch_doc_passages(
    INDIKE_DOC_PATH,
    cache_dir=cache_dir,
    is_english=True,
    delay_s=delay_s,
    force=force,
  )


def resolve_yajnavalkya_gemini_for_mula(mula_body: str, passages: dict[str, list[str]]) -> str:
  """Map one local Yājñavalkya ``मूलम्`` verse to its formatted Gemini 3.8 Flash translation."""
  nums = regex.findall(r"॥\s*([०-९][०-९\.:]*[०-९:?]*)\s*॥", mula_body)
  if not nums:
    return ""
  vid = sanscript.transliterate(nums[-1].strip(), sanscript.DEVANAGARI, sanscript.IAST)
  if vid == "1.309.1":
    lines = passages.get("1.308a", [])
  elif vid == "3.283:":
    p284 = passages.get("3.284", [])
    assert len(p284) >= 2 and "When a Brahmin dies" in p284[1], f"Unexpected 3.284 structure: {p284}"
    lines = [p284[1]]
  elif vid == "3.284":
    p284 = passages.get("3.284", [])
    assert len(p284) >= 2 and "The fault of a false accuser" in p284[0], f"Unexpected 3.284 structure: {p284}"
    lines = [p284[0]]
  else:
    lines = passages.get(vid, [])
  return format_indike_en_block(lines) if lines else ""


def insert_gemini_into_yajnavalkya_static(
  *,
  summary_title: str = indike.GEMINI_SUMMARY_TITLE,
  force_fetch: bool = False,
  dry_run: bool = False,
) -> dict[str, int]:
  """Insert or idempotently update ``<details><summary>Gemini 3.8 Flash</summary>`` above ``मूलम्`` in ``sarvASh_TIkAH/``."""
  passages = fetch_and_cache_indike_yajnavalkya(force=force_fetch)
  stats = {"updated_files": 0, "already_current": 0, "missing": 0, "total_files": 0}

  for p in sorted(Path(TIKAH_STATIC_DIR).rglob("*.md")):
    if p.name == "_index.md":
      continue
    stats["total_files"] += 1
    orig = p.read_text()
    blocks = details_common.parse_top_level_details(orig)
    mula_body = next((b for _, _, t, b in blocks if t.strip() == "मूलम्"), "")
    en_txt = resolve_yajnavalkya_gemini_for_mula(mula_body, passages)
    if not en_txt:
      stats["missing"] += 1
      continue

    rebuilt = upsert_detail_before_anchor(orig, summary_title, en_txt, anchor_title="मूलम्")
    if rebuilt == orig:
      stats["already_current"] += 1
    else:
      if not dry_run:
        p.write_text(rebuilt)
      stats["updated_files"] += 1

  if not dry_run:
    _prefill_and_audit()
  return stats


def _restore_stripped_footnotes_in_block(block_body: str) -> str:
  """Restore ``[id]`` + ``[id]: ...`` inside a single block to ``[^id]`` + ``define_footnotes_near_use``."""
  def_re = regex.compile(r"(?m)^\[([^\^\n\]]+)\]:")
  def_ids = list(dict.fromkeys(m.group(1).strip() for m in def_re.finditer(block_body)))
  if not def_ids:
    return block_body
  updated = def_re.sub(r"[^\1]:", block_body)
  for fid in def_ids:
    # Avoid touching nested HTML superscripts like <sup>[५]</sup> or markdown links [id](url).
    ref_pat = regex.compile(rf"(?<!<sup[^>]*>)\[{regex.escape(fid)}\](?!\(|:)")
    updated = ref_pat.sub(f"[^{fid}]", updated)
  return footnote_helper.define_footnotes_near_use(updated, preserve_ids=True).strip()


def update_existing_prastuti_and_footnotes(*, dry_run: bool = False) -> dict[str, int]:
  """Post-cleanup updater for ``yAJNavalkyaH/``: restore near-use footnotes and suffix ``विश्वास-प्रस्तुतिः`` headers."""
  stats = {"static_fn_files": 0, "host_fn_files": 0, "host_vp_files": 0}

  # 1. Restore standard [^id] + define_footnotes_near_use inside static/sarvASh_TIkAH leaf blocks
  for p in sorted(Path(TIKAH_STATIC_DIR).rglob("*.md")):
    if p.name == "_index.md":
      continue
    orig = p.read_text()
    if not regex.search(r"(?m)^\[[^\^\n\]]+\]:", orig):
      continue
    fm, _ = strip_frontmatter(orig)
    blocks = details_common.parse_top_level_details(orig)
    out_blocks: list[str] = []
    changed = False
    for _, _, b_title, b_body in blocks:
      new_body = _restore_stripped_footnotes_in_block(b_body)
      if new_body != b_body:
        changed = True
      out_blocks.append(f"<details><summary>{b_title}</summary>\n\n{new_body.strip()}\n</details>")
    if changed:
      new_txt = (fm.rstrip() + "\n\n" if fm else "") + "\n\n".join(out_blocks) + "\n"
      if not dry_run:
        p.write_text(new_txt)
      stats["static_fn_files"] += 1

  # 2. Restore footnotes in host सर्वा अवतारिकाः blocks and suffix all विश्वास-प्रस्तुतिः titles
  for p in sorted(Path(SARVA_PRASTUTI_DIR).rglob("*.md")):
    if p.name == "_index.md":
      continue
    orig = p.read_text()
    updated = orig
    # Update inner leaf details inside सर्वा अवतारिकाः clusters (not inside js_include)
    if regex.search(r"(?m)^\[[^\^\n\]]+\]:", orig):
      spans = details_common.parse_top_level_details(orig, skip_js_includes=True)
      parts: list[str] = []
      pos = 0
      fn_changed = False
      for s, e, title, body in spans:
        parts.append(orig[pos:s])
        blk = orig[s:e]
        if title.strip() == "सर्वा अवतारिकाः" and regex.search(r"(?m)^\[[^\^\n\]]+\]:", body):
          inner_blocks = details_common.parse_top_level_details(body)
          new_inners = []
          for _, _, sub_t, sub_b in inner_blocks:
            nb = _restore_stripped_footnotes_in_block(sub_b)
            new_inners.append(f"<details><summary>{sub_t}</summary>\n\n{nb}\n</details>")
          blk = "<details><summary>सर्वा अवतारिकाः</summary>\n\n" + "\n\n".join(new_inners) + "\n</details>"
          fn_changed = True
        parts.append(blk)
        pos = e
      parts.append(orig[pos:])
      if fn_changed:
        updated = "".join(parts)
        stats["host_fn_files"] += 1

    with_ids = add_verse_ids_to_prastuti(updated)
    if with_ids != updated:
      updated = with_ids
      stats["host_vp_files"] += 1

    if updated != orig and not dry_run:
      p.write_text(updated)

  if not dry_run:
    _prefill_and_audit()
  return stats


if __name__ == "__main__":
  parser = argparse.ArgumentParser(description=__doc__)
  parser.add_argument("--dry-run", action="store_true")
  parser.add_argument(
    "--update-existing",
    action="store_true",
    help="Update already-migrated sarva-prastutiH & sarvASh_TIkAH (near-use footnotes + VERSE_ID headers).",
  )
  parser.add_argument(
    "--insert-gemini",
    action="store_true",
    help="Fetch/cache indike.org Gemini 3.8 Flash translations and insert above मूलम् in sarvASh_TIkAH/.",
  )
  parser.add_argument("--force-fetch", action="store_true", help="Re-download indike.org pages.")
  args = parser.parse_args()
  if args.insert_gemini:
    print("Gemini insert:", insert_gemini_into_yajnavalkya_static(force_fetch=args.force_fetch, dry_run=args.dry_run))
  elif args.update_existing:
    print("Post-cleanup update:", update_existing_prastuti_and_footnotes(dry_run=args.dry_run))
  else:
    s_cnt, h_cnt = migrate(dry_run=args.dry_run)
    print(f"Migrated {s_cnt} sarvASh_TIkAH verse files and {h_cnt} sarva-prastutiH prakaraNa files.")

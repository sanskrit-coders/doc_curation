"""Consolidate Viṣṇu Purāṇa commentaries into ``viShNu-purANam/sarva-prastutiH``.

Uses :mod:`doc_curation.md.content_processor.commentary.sarva_merger` to align,
reconcile, and wrap:
- Host: Gita Press Gorakhpur text + Hindi translation (``मूलम् (गोरक्षपुरम्)``).
- Śrīdhara + Viṣṇucitta + Jīva Gosvāmī (hyphenated ``shrIdhara-viShNu-chittau/``).
- Viṣṇucitta fallback / aṃśas 2.9–4.24 + scan-corruption repair (``viShNu-chitta-TIkA/mUlam_me/``).
- AN Narasimhan English classes (``viShNu-chitta-TIkA/en/``).
- Villivalam Yati avatārikā for 3.7.20 (``villivalam-yatiH/_index.md``).
"""

from __future__ import annotations

from collections import Counter, defaultdict
from pathlib import Path
import re
from typing import Dict, List, Optional, Sequence, Tuple

from doc_curation.md.content_processor.commentary.lemma_aligner import strip_frontmatter
from doc_curation.md.content_processor.commentary.sarva_merger import (
  CommentaryItem,
  HostCluster,
  ReconciliationReport,
  align_items_dp,
  align_lecture_runs_dp,
  assemble_and_wrap_chapter,
  clean_lecture_pdf_artifacts,
  format_detail,
  has_balanced_details,
  insert_commentaries_into_wrapped_host,
  parse_bold_mula_multi_commentator,
  parse_host_clusters,
  parse_interleaved_mula_commentary,
  parse_shloka_header_lecture,
  parse_wrapped_host_clusters,
  reconcile_commentary_sources,
  transform_details_bodies_recursive,
  verify_merged_markdown,
)
from doc_curation.md.content_processor.details.common import parse_details

VISHNU_SAMPRADAYA_GROUP_ORDER: Tuple[str, ...] = (
  "रामानुजीयाः",
  "शाङ्करादि",
)


def is_vishnu_pre_mula_title(title: str) -> bool:
  """Return True for translation/footnote blocks kept above ``मूलम् (गोरक्षपुरम्)``."""
  t = title.strip()
  return (
    t == "अनुवाद (हिन्दी)"
    or t == "पादटिप्पनी"
    or t == "Wilson"
    or t.startswith("Wilson (")
    or t == "Dutt"
    or t.startswith("Dutt (")
  )


def is_vishnu_mula_title(title: str) -> bool:
  """Return True for inner mūla blocks placed right before the commentary wrappers."""
  t = title.strip()
  return t == "मूलम् (गोरक्षपुरम्)" or t == "मूलम्"


def classify_vishnu_sampradaya(title: str) -> Optional[str]:
  """Classify a Viṣṇu Purāṇa ``<summary>`` title into ``रामानुजीयाः`` or ``शाङ्करादि``."""
  t = title.strip()
  if (
    "विष्णुचित्त" in t
    or "विष्णु-चित्त" in t
    or "AN Narasimhan" in t
    or "विल्लिवलं" in t
  ):
    return "रामानुजीयाः"
  if "श्रीधर" in t:
    return "शाङ्करादि"
  return None


def group_vishnu_sampradaya_in_markdown(md_text: str) -> str:
  """Idempotently wrap Viṣṇu Purāṇa commentaries inside ``सर्वाष् टीकाः`` into ``रामानुजीयाः`` and ``शाङ्करादि``."""
  fm, tokens, _ = parse_wrapped_host_clusters(md_text)
  return insert_commentaries_into_wrapped_host(
    fm,
    tokens,
    {},
    rename_mula_to=None,
    subgroup_classifier=classify_vishnu_sampradaya,
    subgroup_order=VISHNU_SAMPRADAYA_GROUP_ORDER,
    pre_leading_predicate=is_vishnu_pre_mula_title,
    leading_predicate=is_vishnu_mula_title,
    wrappers_after_leading=True,
  )

# ---------------------------------------------------------------------------
# Viṣṇu Purāṇa source-specific regex configs
# ---------------------------------------------------------------------------

SVC_HEADER_HANDLERS = (
  (
    re.compile(r"^\*\*विष्णु-?चित्तः\s*,\s*\*{0,4}श्रीधरः\*{0,4}\s*[:—–\-]+\s*([^*\n]+?)\*\*\s*(.*)$"),
    lambda m: (("vishnuchitta", "sridhara"), f"**{m.group(1).strip()}** {m.group(2).strip()}".strip()),
  ),
  (
    re.compile(r"^\*\*विष्णु-?चित्तः\s*,\s*श्रीधरः\s*[:—–\-]*\s*\*\*\s*[:—–\-]*\s*(.*)$"),
    lambda m: (("vishnuchitta", "sridhara"), m.group(1).strip()),
  ),
  (
    re.compile(r"^\*\*श्रीजीवः\s*(\([^*\n]+\))\*\*\s*[:—–\-]*\s*(.*)$"),
    lambda m: (("jiva",), f"{m.group(1).replace(chr(92)+')', ')').replace(chr(92)+'(', '(').strip()}: {m.group(2).strip()}".strip()),
  ),
  (
    re.compile(r"^\*\*(प्रीति-सन्दर्भः)\*\*\s*(\([^:\n]+\))\s*[:—–\-]*\s*(.*)$"),
    lambda m: (("jiva",), f"({m.group(1)} {m.group(2).replace(chr(92)+')', ')').replace(chr(92)+'(', '(').strip()}): {m.group(3).strip()}".strip()),
  ),
  (
    re.compile(r"^\*\*जीव-गोस्वामी\*\*\s*[:—–\-]*\s*(.*)$"),
    lambda m: (("jiva",), m.group(1).strip()),
  ),
  (
    re.compile(r"^(?:श्रीमते\s+रामानुजाय\s+नमः\s*[।॥\.]?\s*)?अथ\s+\*\*विष्णु-?चित्ती\*\*\s*[।॥:—–\-]*\s*(.*)$"),
    lambda m: (("vishnuchitta",), m.group(1).strip()),
  ),
  (
    re.compile(r"^अथ\s+\*\*श्रीधरी\*\*\s*[।॥:—–\-]*\s*(.*)$"),
    lambda m: (("sridhara",), m.group(1).strip()),
  ),
  (
    re.compile(r"^\*\*(?:श्रीधरः?|श्रीधरह्)\s*[:—–\-]+\s*([^*\n]+?)\*\*\s*(.*)$"),
    lambda m: (("sridhara",), f"**{m.group(1).strip()}** {m.group(2).strip()}".strip()),
  ),
  (
    re.compile(r"^\*\*(?:विष्णु-?चित्तः?|विष्नुचित्तः?|विश्णुचित्तः?)\s*[:—–\-]+\s*([^*\n]+?)\*\*\s*(.*)$"),
    lambda m: (("vishnuchitta",), f"**{m.group(1).strip()}** {m.group(2).strip()}".strip()),
  ),
  (
    re.compile(r"^\*\*(?:श्रीधरः?|श्रीधरह्)\s*[:—–\-]*\s*\*\*\s*[:—–\-]*\s*(.*)$"),
    lambda m: (("sridhara",), m.group(1).strip()),
  ),
  (
    re.compile(r"^\*\*(?:विष्णु-?चित्तः?|विष्नुचित्तः?|विश्णुचित्तः?)\s*[:—–\-]*\s*\*\*\s*[:—–\-]*\s*(.*)$"),
    lambda m: (("vishnuchitta",), m.group(1).strip()),
  ),
  (re.compile(r"^श्रीधरः\s*[:—–]+\s*(.*)$"), lambda m: (("sridhara",), m.group(1).strip())),
  (re.compile(r"^विष्णु-?चित्तः\s*[:—–]+\s*(.*)$"), lambda m: (("vishnuchitta",), m.group(1).strip())),
)

SVC_SKIP_LINE_RE = re.compile(
  r"^(?:(?:\\?\()*[०-९0-9\-–—,\s]+(?:\\?\))*\s*)?\*?(?:विष्णु-?चित्तः\s*:\s*\*?\s*)?न\s+(?:कतरेणापि|कतरेण|कतमे\*?)\s*(?:न\s+)?व्याख्य[ा]?[त]?म्[\.।\*]*$|"
  r"^\*?न\s+व्याख्यातम्[\.।\*]*$|"
  r"^विष्णु-?चित्तः\s*:\s*\*\s*न\s+व्याख्यातम्\*$|"
  r"^[॥\s]*(?:[अ-हक्षत्रज्ञ्ा-ौंः\-]+ऽ?ध्यायः|[अ-हक्षत्रज्ञ्ा-ौंः\-]+ंशः\s+(?:समाप्तः|सम्पूर्णः)|श्रीमति[^\n]{0,40}समाप्तः|श्री-विष्णु-परत्व-निर्णायके[^\n]{0,40})[।॥\s]*$"
)

VCM_HEADER_RE = re.compile(
  r"^[\*\s॥]*(?:श्रीमते\s*रामानुजाय\s*नमः|श्रीविष्णु(?:महा)?पुराणम्|श्रीपराशरमहर्षिप्रणीत|"
  r"पुराणरत्नापरनामधेयं|श्रीविष्णुपुराणम्सव्याख्यम्|एङ्गलाल्वानिति|[^\n]{0,45}ऽ?ध्यायः?)[\*\s।॥०-९0-9]*$"
)

VCE_SHLOKA_HEADER_RE = re.compile(
  r"(?P<prefix>\*{1,4}\s*)?"
  r"(?:Sri\s+Vishnu\s+Puraa[nṇ]a[m]?\s*[-–—,:]?\s*)?"
  r"(?:Amsha\s*(?P<amsha>\d+)\s*[-–—,:]?\s*)?"
  r"(?:Chapter\s*(?P<chap>\d+)\s*[-–—,:]?\s*)?"
  r"Shloka[a-z]*\s+(?P<nums>[0-9]+(?:\s*(?:,|and|&|-|–|to)\s*[0-9]+)*)\s*:",
  re.I,
)


def classify_svc_colophon(line: str) -> str:
  if any(k in line for k in ("श्रीधर", "आत्म-प्रकाश", "आत्मप्रकाश", "स्वप्रकाश")):
    return "sridhara"
  if "विष्णुचित्त" in line or "विष्णु-चित्त" in line:
    return "vishnuchitta"
  return "mula"


def merge_chapter_texts(
  amsha: int,
  chapter: int,
  gp_md: str,
  svc_md: str,
  vcm_md: str,
  vce_md: str,
  *,
  villivalam_md: Optional[str] = None,
  global_svc_fns: Optional[Dict[str, str]] = None,
  group_sampradaya: bool = True,
) -> Tuple[str, ReconciliationReport]:
  """Merge all Viṣṇu Purāṇa commentary sources for one ``(amsha, chapter)`` in memory."""
  existing_map = {"विष्णुचित्तः": "vishnuchitta"}
  if amsha == 2 and chapter == 8:
    existing_map["विस्तारः (द्रष्टुं नोद्यम्)"] = "vishnuchitta"

  fm, tokens, clusters = parse_host_clusters(
    gp_md,
    existing_commentary_map=existing_map,
  )

  def _unlabeled_hook(s: str):
    if amsha == 4 and (
      (chapter == 6 and s.startswith("**सोमस्य तारायां बुधः**"))
      or (chapter == 10 and s.startswith("ननु सा दुस्त्यजेति"))
    ):
      return (("sridhara",), s)
    return None

  svc_res = parse_bold_mula_multi_commentator(
    svc_md,
    SVC_HEADER_HANDLERS,
    source_label="SVC",
    colophon_classifier=classify_svc_colophon,
    skip_line_re=SVC_SKIP_LINE_RE,
    unlabeled_line_hook=_unlabeled_hook,
  )
  sri_items = svc_res.items_by_author.get("sridhara", [])
  svc_vc = svc_res.items_by_author.get("vishnuchitta", [])
  jiva_items = svc_res.items_by_author.get("jiva", [])

  vcm_vc, vcm_cols = parse_interleaved_mula_commentary(
    vcm_md,
    clusters,
    author="vishnuchitta",
    source_label="VCM",
    extra_mula_slp1=svc_res.mula_slp1_lines,
    header_re=VCM_HEADER_RE,
    drop_predicate=(
      (lambda s: "नारायणंनमस्कृत्य" in s or "नारायणं नमस्कृत्य" in s)
      if (amsha == 1 and chapter == 1)
      else None
    ),
  )

  vce_pre, vce_items = parse_shloka_header_lecture(
    vce_md,
    VCE_SHLOKA_HEADER_RE,
    author="narasimhan",
    source_label="VCE",
    expected_book=amsha,
    expected_chapter=chapter,
  )

  chapter_avatarikas: List[Tuple[str, str]] = []
  if amsha == 1 and chapter == 1:
    mangala, rem = [], []
    for it in sri_items:
      if len(mangala) < 3 and any(k in it.preceding_mula_raw for k in ("जितं ते", "सद्-अक्षरं", "प्रणम्य विष्णुं")):
        mangala.append(it)
      else:
        rem.append(it)
    if mangala:
      parts = [
        f"{it.preceding_mula_raw.strip()}\n\n{it.text.strip()}" if it.preceding_mula_raw.strip() else it.text.strip()
        for it in mangala
      ]
      chapter_avatarikas.append(("श्रीधरः - अवतारिका", "\n\n".join(parts)))
      sri_items = rem

  if vce_pre and len(vce_pre) > 20:
    chapter_avatarikas.append(("AN Narasimhan - अवतारिका", vce_pre))

  sri_assign, _ = align_items_dp(sri_items, clusters)
  sri_by_cl: Dict[int, List[CommentaryItem]] = defaultdict(list)
  for it, cj in zip(sri_items, sri_assign):
    sri_by_cl[cj].append(it)

  vc_by_cl, vc_report = reconcile_commentary_sources(
    clusters,
    svc_vc,
    vcm_vc,
    author="vishnuchitta",
    existing_key="vishnuchitta",
    ignore_primary_mula=(amsha == 1 and chapter == 1),
  )

  jiva_by_cl: Dict[int, List[CommentaryItem]] = defaultdict(list)
  if jiva_items:
    j_assign, _ = align_items_dp(jiva_items, clusters)
    for it, cj in zip(jiva_items, j_assign):
      jiva_by_cl[cj].append(it)

  vce_assign, _ = align_lecture_runs_dp(vce_items, clusters)
  vce_by_cl: Dict[int, List[CommentaryItem]] = defaultdict(list)
  for it, cj in zip(vce_items, vce_assign):
    vce_by_cl[cj].append(it)

  pre_cluster_avatarikas: Dict[int, List[Tuple[str, str]]] = {}
  if amsha == 3 and chapter == 7 and villivalam_md:
    _, villi_body = strip_frontmatter(villivalam_md)
    for cl in clusters:
      if 20 in cl.verse_nums or "न चलति निज-वर्ण-धर्मतो" in cl.vp_body:
        pre_cluster_avatarikas[cl.idx] = [("विल्लिवलं-यतिः - अवतारिका", villi_body.strip())]
        break

  vc_cols = [t for a, t in svc_res.colophons if a == "vishnuchitta"]
  if not vc_cols:
    vc_cols = [t for t in vcm_cols if "विष्णुचित्त" in t or "विष्णु-चित्त" in t]
  sri_cols = [t for a, t in svc_res.colophons if a == "sridhara"]
  closing_colophons: List[Tuple[str, str]] = []
  if vc_cols:
    closing_colophons.append(("विष्णुचित्तः", "\n\n".join(dict.fromkeys(vc_cols))))
  if sri_cols:
    closing_colophons.append(("श्रीधरः", "\n\n".join(dict.fromkeys(sri_cols))))

  fns_pool = global_svc_fns or {}

  def _inline_fn_hook(it: CommentaryItem) -> Tuple[str, Dict[str, str]]:
    text = it.text
    ef: Dict[str, str] = {}
    if amsha == 4 and chapter == 1 and "प्रवेक्ष्यति२" in text and "२" in fns_pool:
      text = text.replace("प्रवेक्ष्यति२", "प्रवेक्ष्यति[^२]")
      ef["२"] = "Check here. This word (*प्रवेक्ष्यति*) was added to complete the sense."
    if amsha == 6 and chapter == 5 and "शोफः८६४" in text and "८६४" in fns_pool:
      text = text.replace("शोफः८६४", "शोफः[^८६४]")
      ef["८६४"] = fns_pool["८६४"]
    return text, ef

  merged = assemble_and_wrap_chapter(
    fm,
    tokens,
    commentary_layers=(
      ("विष्णुचित्तः", vc_by_cl),
      ("AN Narasimhan", vce_by_cl),
      ("श्रीधरः", sri_by_cl),
      ("जीव-गोस्वामी", jiva_by_cl),
    ),
    mula_summary="मूलम् (गोरक्षपुरम्)",
    chapter_avatarikas=chapter_avatarikas,
    pre_cluster_avatarikas=pre_cluster_avatarikas,
    closing_colophons=closing_colophons,
    text_hook=_inline_fn_hook,
  )
  if group_sampradaya:
    merged = group_vishnu_sampradaya_in_markdown(merged)
  return merged, vc_report


# Tail patterns where the next Amsha's introduction leaked onto the previous Amsha's last chapter
_NEXT_AMSHA_INTRO_SPLITS: Dict[str, Tuple[str, re.Pattern]] = {
  "01/22.md": ("02/_index.md", re.compile(r"(?=\*{2,3}\|\|\s*Atha\s+Dviteeya\s+Amshah)", re.I)),
  "02/16.md": ("03/_index.md", re.compile(r"(?=\*{2,3}\|\|\s*Atha\s+Triteeyah\s+Amshah)", re.I)),
  "03/18.md": ("04/_index.md", re.compile(r"(?=\*{2,3}\|\|\s*Atha\s+Chaturtho\s+Amshah)", re.I)),
  "04/24.md": ("05/_index.md", re.compile(r"(?=\*Sri\s+Krishnaya\s+Parabrahmane\s+Namaha)", re.I)),
}


def clean_narasimhan_tree(
  sarva_dir: str | Path,
  *,
  apply: bool = False,
) -> Dict[str, object]:
  """Clean PDF headers, footers, page numbers, and repeated covers across all AN Narasimhan blocks.

  Preserves the single attribution header inside top-level ``_index.md`` (cleaning page numbers
  and divider lines from it too), leaves all non-Narasimhan blocks byte-for-byte untouched, and
  relocates leaked next-Amsha introductions from ``01/22``, ``02/16``, ``03/18``, ``04/24`` to
  ``02/_index.md`` .. ``05/_index.md`` as ``AN Narasimhan - अवतारिका``.
  """
  root = Path(sarva_dir)
  files_changed = 0
  blocks_cleaned = 0
  relocated_intros: Dict[str, str] = {}

  for md_path in sorted(root.rglob("*.md")):
    rel = md_path.relative_to(root).as_posix()
    orig = md_path.read_text(encoding="utf-8")
    if "AN Narasimhan" not in orig:
      continue
    is_top_index = (rel == "_index.md")
    split_spec = _NEXT_AMSHA_INTRO_SPLITS.get(rel)

    def _clean_block(title: str, body: str) -> str:
      nonlocal blocks_cleaned
      cleaned = clean_lecture_pdf_artifacts(body, strip_cover_credits=not is_top_index)
      if split_spec is not None:
        dest_idx, split_re = split_spec
        m = split_re.search(cleaned)
        if m:
          intro = cleaned[m.start() :].strip()
          cleaned = cleaned[: m.start()].rstrip()
          if intro:
            relocated_intros[dest_idx] = intro
      if cleaned != body.strip():
        blocks_cleaned += 1
      return cleaned

    updated = transform_details_bodies_recursive(
      orig,
      lambda t: "AN Narasimhan" in t,
      _clean_block,
    )
    if updated != orig:
      files_changed += 1
      if apply:
        md_path.write_text(updated, encoding="utf-8")

  # Place relocated next-Amsha introductions into 02/_index.md .. 05/_index.md (idempotent)
  intros_added: List[str] = []
  for dest_rel, intro_body in sorted(relocated_intros.items()):
    dest_path = root / dest_rel
    if not dest_path.exists():
      continue
    dest_orig = dest_path.read_text(encoding="utf-8")
    if "AN Narasimhan - अवतारिका" in dest_orig:
      continue
    block = format_detail("AN Narasimhan - अवतारिका", intro_body)
    dest_new = dest_orig.rstrip() + "\n\n" + block + "\n"
    intros_added.append(dest_rel)
    if apply:
      dest_path.write_text(dest_new, encoding="utf-8")

  return {
    "files_changed": files_changed,
    "blocks_cleaned": blocks_cleaned,
    "intros_relocated": intros_added,
  }


def _strip_ws(s: str) -> str:
  return re.sub(r"\s+", "", s or "")


def _leaf_multiset(md_text: str, wrapper_names: Sequence[str]) -> Counter:
  wset = set(wrapper_names)
  counts: Counter = Counter()
  for b in parse_details(md_text, skip_js_includes=True, recursive=True):
    t = b.title.strip()
    if t in wset:
      continue
    counts[(t, _strip_ws(b.body_raw))] += 1
  return counts


def wrap_sampradaya_tree(
  sarva_dir: str | Path,
  *,
  apply: bool = False,
  verify: bool = False,
) -> Dict[str, object]:
  """Idempotently wrap Viṣṇu Purāṇa commentaries into ``रामानुजीयाः`` and ``शाङ्करादि`` across ``sarva_dir``."""
  root = Path(sarva_dir)
  wrapper_names = ("सर्वाष् टीकाः",) + VISHNU_SAMPRADAYA_GROUP_ORDER
  files_scanned = 0
  files_updated = 0
  wrapper_counts: Counter = Counter()
  ver_failures: List[Tuple[str, str]] = []

  for md_path in sorted(root.rglob("*.md")):
    files_scanned += 1
    rel = md_path.relative_to(root).as_posix()
    orig = md_path.read_text(encoding="utf-8")
    if "सर्वाष् टीकाः" not in orig:
      continue
    updated = group_vishnu_sampradaya_in_markdown(orig)
    if updated != orig:
      files_updated += 1
      if apply:
        md_path.write_text(updated, encoding="utf-8")
    for b in parse_details(updated, skip_js_includes=True, recursive=True):
      t = b.title.strip()
      if t in VISHNU_SAMPRADAYA_GROUP_ORDER:
        wrapper_counts[t] += 1
    if verify:
      errs: List[str] = []
      if not has_balanced_details(updated):
        errs.append("unbalanced_details")
      if _leaf_multiset(orig, wrapper_names) != _leaf_multiset(updated, wrapper_names):
        errs.append("leaf_multiset_mismatch")
      for b in parse_details(updated, skip_js_includes=True, recursive=True):
        bt = b.title.strip()
        if bt in VISHNU_SAMPRADAYA_GROUP_ORDER:
          for ch in parse_details(b.body_raw, skip_js_includes=True, recursive=False):
            if ch.title.strip() in VISHNU_SAMPRADAYA_GROUP_ORDER:
              errs.append(f"double_nested:{bt}->{ch.title.strip()}")
      if errs:
        ver_failures.append((rel, "; ".join(errs)))

  return {
    "files_scanned": files_scanned,
    "files_updated": files_updated,
    "wrapper_counts": dict(wrapper_counts),
    "ver_failures": ver_failures,
  }

"""Corpus-wide diagnostic auditor for ``पद-पाठः (यान्त्रिकः)`` and ``विश्वास-प्रस्तुतिः`` Markdown files.

Rust port: heuristic audit logic, block extraction, and VP-ṭīkā checks live in
``src/sanskrit/accent/auditor.rs`` and are exposed via ``doc_curation._core`` bindings
(``auditor_*``). Validator/reconciler orchestration remains a Python-glue seam (their cores are
also Rust-backed). The out-of-crate dedup seam
(``doc_curation_projects.veda.dedup.commentary_merger``) remains Python by necessity.


Complements :mod:`doc_curation.sanskrit.accent.validator` (which enforces zero-tolerance structural
and grammatical invariants) with scholarly/editorial heuristics that surface candidate errors across
Vedic corpora (*EK*, *TA*, *TB*, *TS*, *ŚB*, etc.) for adjudication:

- ``validator_issue``: hard integrity errors from :mod:`validator`.
- ``reconciler_diff``: pending ``[[OLD|NEW]]`` or direct-VP updates from :mod:`reconciler`.
- ``commentator_missing_block`` / ``commentator_unstated_svara``: trailing ``— हरदत्तः`` / ``— भास्करः`` /
  ``— सायणः`` stamps where the commentator is absent or does not discuss svara/grammar for that pada.
- ``svarita_824_placement``: ``पा॰ ८.२.४`` citations where ``᳙`` does not sit on a ``यण्`` syllable.
- ``ekadesha_multi_accent_ar``: vyatyasta arrows whose ``ar`` carries ≥ 2 accents (candidate sandhi
  *ekādeśa* ``पा॰ ८.२.५`` boundary misattribution).
- ``non_initial_61198_vocative``: ``पा॰ ६.१.१९८`` vocatives not standing at mantra/pāda start.
- ``possible_missed_vocative``: 0-accent → accented arrows where commentary/VP marks a vocative
  (``हे <stem>`` or ``<stem>!``).
- ``mw_only_arrow``: vyatyasta arrows lacking both counted corpus tags and Pāṇinian/Phiṭ/Uṇādi sūtras.
- ``mula_svarita_misread``: vyatyasta arrows whose ``ar`` has ``᳓`` while ``to_US_accents(मूलम्)``
  shows independent svarita ``᳙`` on that word.
- ``false_compound_candidate``: hyphenated padas split by whitespace in ``विश्वास-प्रस्तुतिः`` or with
  inflected/enclitic first members on arrows.
- ``false_corpus_citation``: bare corpus tags ``*CORPUS*`` on ``OLD → **NEW**`` where ``VedicCorpusCounter``
  shows ``NEW`` has 0 attestations while ``OLD`` is attested (optional ``counter`` check).
- ``weak_rv_av_override``: ``*RV*``/``*AV*``-only non-Pāṇinian arrow overrides against YV-attested ``OLD``
  (or weak ≤2/bare ``*RV*``/``*AV*`` arrows offline).
- ``missing_yv_corpus_counts``: entries citing only unattested corpus tags (0 hits) while Yajurveda corpora
  attest that accented form (optional ``counter`` check).
- ``known_false_svara_antipattern``: ``मा ... हिंसीः᳓`` (``पा॰ ८.१.२८`` finite verb mis-marked),
  ``दीप्य᳓मान`` (``यक् पा॰ ३.१.६७`` instead of ``श्यन् पा॰ ३.१.६९``), ``कन्`` cited with
  ``पा॰ ३.१.३`` (omitting ``पा॰ ६.१.१९७``), false ``पा॰ ८.१.३`` on enclitics or unmatched
  words, relative ``यद्``-clause verbs stripped via ``पा॰ ८.१.२८``, ``लुट्`` forms marked
  ``पा॰ ८.१.२८``, and inverted ``पा॰ ८.१.७०`` / ``पा॰ ८.१.५७`` citations (arrows and non-arrows).
- ``non_arrow_8166_without_yad`` / ``non_tinanta_8128_8166``: direct-bullet ``पा॰ ८.१.६६`` with
  no preceding ``यद्``-word/conjunction in the block, and non-verbal pronouns/participles/nominals
  erroneously citing ``पा॰ ८.१.२८ तिङन्तम्`` or ``पा॰ ८.१.६६``.
- ``vp_includes_tiikaa``: ``vishvAsa-prastutiH/`` files including ``sarvASh_TIkAH/`` or embedding
  ``पद-पाठः (यान्त्रिकः)`` blocks.
- ``redundant_ek_external_padapatha``: ``ekAgnikANDam/sarvASh_TIkAH`` files retaining canonical
  ``पद-पाठः (यान्त्रिकः)`` blocks when the paired VP ``js_include``s an external mantra.
- ``redundant_ek_external_wrapper``: ``ekAgnikANDam/vishvAsa-prastutiH`` files still wrapping
  external mantras via ``js_include`` instead of deleting the wrapper pair.
- ``sandhi_leak_in_padapatha``: external sandhi mutations (e.g. ``टे``/``ट्वा``/``णय*``/``णुद*``/``षीद*``/``छिर*``/``र्ष*``/``र्ते``)
  leaked verbatim into padapāṭha bullets instead of restored to unsandhied padas.
- ``non_vocative_8119``: ``पा॰ ८.१.१९`` anudātta vocative bullets that carry udātta/svarita marks or
  display non-vocative shapes (halanta fragments, finite verb endings, oblique/accusative endings).
- ``unhyphenated_dual_accent_compound``: compound padas carrying ≥ 2 accents without a compound hyphen
  (e.g. ``बृ᳓हस्प᳓तिः`` instead of ``बृ᳓हस्-प᳓तिः``).
- ``possible_vocative_devih``: ``देवीः᳓`` in a 2nd-person plural / vocative context (e.g. with ``धत्त``,
  ``वहत``, ``हित``, ``वः``, ``यूयम्``, or ``देवीर्!`` in VP) where vocative ``दे᳓वीः`` (``पा॰ ६.१.१९८``)
  or anudātta ``देवीः`` (``पा॰ ८.१.१९``) is expected.
- ``split_tatpurusha_compound``: 0-accent bare-stem arrow ``X → **X́**`` immediately preceding accented
  nominal ``Ý`` where ``मूलम्`` has ``X`` directly adjacent to ``Ý`` (e.g. ``ब्रह्म → **ब्र᳓ह्म**`` +
  ``तत्त्व᳓म्`` splitting ``ब्रह्म-तत्त्व᳓म्``).

CLI usage::

  ~/gitland/python_venv/bin/python -m doc_curation.sanskrit.accent.auditor <dir1> [dir2 ...] [--with-reconciler] [--with-corpus-counter] [--json out.json]
"""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
import dataclasses
import json
import os
import re
from typing import Sequence

from md_curation.content_processor.include import seeker as include_seeker
from doc_curation.sanskrit.accent import reconciler, validator
from doc_curation.sanskrit.accent.provenance import VedicCorpusCounter

from doc_curation import _core

CORPUS_COUNT_TAG_RE = re.compile(r"\*(?:TS|RV|TB|TK|AV|SB-M|SB-K|ŚB|VS-M|VS-K|VS|KS|MS)\*-\d+(?:/\d+)?")
_PURE_VOC_SG_SET = frozenset({
  "अग्ने", "इन्द्र", "वरुण", "देव", "राजन्", "जातवेदः", "बृहस्पते", "प्रजापते",
  "पृथिवि", "सवितः", "वायो", "विष्णो", "सोम", "मघवन्", "शक्र", "रुद्र",
  "ब्रह्मन्", "भगवन्", "अश्विन्", "पूषन्", "वाचस्पते", "वनस्पते", "गृहपते", "विश्वकर्मन्",
  "देवि", "राज्ञि", "सरस्वति", "ओषधे", "अदिते", "इन्द्राणि", "वरुणानि", "अर्यमन्",
  "पते", "नृपते", "गोपते", "विश्पते", "भूतपते", "पशुपते", "क्षेत्रपते",
  "सखे", "ऋषे", "अद्रिवः", "हरिवः", "शचीवः", "वज्रिन्", "विभावसो",
})


@dataclasses.dataclass(frozen=True)
class CanonicalPadapathaBlock:
  """One canonical (non-``js_include``) ``पद-पाठः (यान्त्रिकः)`` block with its local context."""

  pp_summary: str
  pp_body: str
  mula: str
  vp: str
  commentaries: dict[str, str]


@dataclasses.dataclass(frozen=True)
class AuditFinding:
  """One diagnostic finding reported by :mod:`auditor`."""

  category: str
  path: str
  line: str
  detail: str = ""


@dataclasses.dataclass
class CorpusAuditReport:
  """Aggregated diagnostic audit results across one or more Markdown files or directory trees."""

  files_scanned: int = 0
  blocks_scanned: int = 0
  findings: list[AuditFinding] = dataclasses.field(default_factory=list)

  def counts(self) -> dict[str, int]:
    return dict(sorted(Counter(f.category for f in self.findings).items()))

  def by_category(self) -> dict[str, list[AuditFinding]]:
    grouped: dict[str, list[AuditFinding]] = defaultdict(list)
    for finding in self.findings:
      grouped[finding.category].append(finding)
    return dict(grouped)

  def to_dict(self) -> dict:
    return {
      "files_scanned": self.files_scanned,
      "blocks_scanned": self.blocks_scanned,
      "counts": self.counts(),
      "findings": [dataclasses.asdict(f) for f in self.findings],
    }

  def format_summary(self, *, max_per_category: int = 10) -> str:
    lines = [
      f"Files scanned: {self.files_scanned} | Canonical padapāṭha blocks: {self.blocks_scanned} | Findings: {len(self.findings)}",
    ]
    counts = self.counts()
    if not counts:
      lines.append("No findings.")
      return "\n".join(lines)
    lines.append("\nCounts by category:")
    for cat, cnt in counts.items():
      lines.append(f"  {cat}: {cnt}")
    if max_per_category > 0:
      grouped = self.by_category()
      for cat, items in sorted(grouped.items()):
        lines.append(f"\n--- {cat} ({len(items)}) ---")
        for it in items[:max_per_category]:
          suffix = f"  [{it.detail}]" if it.detail else ""
          lines.append(f"  {it.path}: {it.line}{suffix}")
        if len(items) > max_per_category:
          lines.append(f"  ... ({len(items) - max_per_category} more)")
    return "\n".join(lines)


def _strip_js_includes(text: str) -> str:
  return _core.auditor_strip_js_includes(text)


def _strip_marks_for_probe(s: str) -> str:
  return _core.auditor_strip_marks_for_probe(s)


def extract_canonical_padapatha_blocks(
  markdown_text: str,
  *,
  paired_vp_text: str | None = None,
  summary_include_substring: str | None = None,
) -> list[CanonicalPadapathaBlock]:
  """Extract canonical (non-``js_include``) ``पद-पाठः (यान्त्रिकः)`` blocks with surrounding ``मूलम्``, ``विश्वास-प्रस्तुतिः``, and commentaries."""
  raw = _core.auditor_extract_canonical_padapatha_blocks(markdown_text, paired_vp_text, summary_include_substring)
  out: list[CanonicalPadapathaBlock] = []
  for b in raw:
    out.append(CanonicalPadapathaBlock(
      pp_summary=b["pp_summary"],
      pp_body=b["pp_body"],
      mula=b["mula"],
      vp=b["vp"],
      commentaries=dict(b.get("commentaries", {})),
    ))
  return out


def _finding_from_dict(d: dict) -> AuditFinding:
  return AuditFinding(category=d["category"], path=d.get("path", ""), line=d.get("line", ""), detail=d.get("detail", ""))


def audit_vp_file_for_tiikaa_includes(vp_text: str, *, path: str = "") -> list[AuditFinding]:
  """Flag ``vishvAsa-prastutiH/`` files that ``js_include`` a ``sarvASh_TIkAH/`` file or embed ``पद-पाठः (यान्त्रिकः)``."""
  return [_finding_from_dict(d) for d in _core.auditor_audit_vp_file_for_tiikaa_includes(vp_text, path)]


def _has_external_ek_vp_include(vp_text: str) -> bool:
  """Return True if ``vp_text`` ``js_include``s a ``vishvAsa-prastutiH`` outside ``ekAgnikANDam/``."""
  for blk in include_seeker.parse_js_includes(vp_text, recursive=True, require_url=True):
    if "/vishvAsa-prastutiH/" in blk.url and "ekAgnikANDam/" not in blk.url:
      return True
  return False


def audit_padapatha_markdown(
  markdown_text: str,
  *,
  path: str = "",
  paired_vp_text: str | None = None,
  include_validator_issues: bool = True,
  include_reconciler_diffs: bool = False,
  is_ekAgnikANDam: bool | None = None,
  counter: VedicCorpusCounter | None = None,
  summary_include_substring: str | None = None,
) -> tuple[list[AuditFinding], int]:
  """Audit all canonical ``पद-पाठः (यान्त्रिकः)`` blocks in ``markdown_text``.

  Returns ``(findings, blocks_scanned)``.
  """
  findings: list[AuditFinding] = []
  blocks = extract_canonical_padapatha_blocks(
    markdown_text,
    paired_vp_text=paired_vp_text,
    summary_include_substring=summary_include_substring,
  )

  # Validator/reconciler orchestration: Python-glue seam (documented). Rust cores exist in
  # validator/reconciler modules; keeping orchestration here preserves existing behavior.
  if include_validator_issues:
    if summary_include_substring:
      for blk in blocks:
        val_issues = validator.validate_padapatha_block(blk.pp_summary, blk.pp_body, blk.mula)
        for iss in val_issues:
          findings.append(AuditFinding("validator_issue", path, iss.line or iss.kind, f"{iss.kind}: {iss.message}"))
    else:
      if paired_vp_text is not None:
        val_issues = validator.validate_paired_vp_and_tk(paired_vp_text, markdown_text)
      else:
        val_issues = validator.validate_accented_markdown(markdown_text)
      for iss in val_issues:
        findings.append(AuditFinding("validator_issue", path, iss.line or iss.kind, f"{iss.kind}: {iss.message}"))

  if include_reconciler_diffs:
    if paired_vp_text is not None:
      new_vp, logs = reconciler.reconcile_vprastuti_and_tiikaa_texts(paired_vp_text, markdown_text)
      if new_vp != paired_vp_text:
        findings.append(AuditFinding("reconciler_diff", path, f"{len(logs)} VP ops", "; ".join(logs[:3])))
    elif "विश्वास-प्रस्तुतिः" in markdown_text:
      new_md, logs = reconciler.reconcile_markdown_blocks(markdown_text)
      if new_md != markdown_text:
        findings.append(AuditFinding("reconciler_diff", path, f"{len(logs)} inline VP ops", "; ".join(logs[:3])))

  norm_path = path.replace(os.sep, "/")
  check_ek = is_ekAgnikANDam if is_ekAgnikANDam is not None else (
    "/ekAgnikANDam/" in norm_path or norm_path.startswith("ekAgnikANDam/")
  )

  # Core heuristic audit in Rust (authoritative).
  raw_findings, n_blocks = _core.auditor_audit_padapatha_heuristics(
    markdown_text,
    path,
    paired_vp_text,
    check_ek,
    counter,
    summary_include_substring,
  )
  findings.extend(_finding_from_dict(d) for d in raw_findings)

  # Out-of-crate dedup seam (doc_curation_projects.veda.dedup) — Python-primary by necessity.
  if "यान्त्रिकः" in markdown_text and ("पद-पाठः" in markdown_text or "पदपाठः" in markdown_text):
    try:
      from doc_curation_projects.veda.dedup import commentary_merger as _cm
    except Exception:
      _cm = None
    if _cm is not None:
      for u_ttl, u_action, u_info in _cm.find_uncompacted_variant_padapathas(
        markdown_text,
        file_path=path,
        summary_include_substring=summary_include_substring,
      ):
        if u_action == "prune":
          detail = (
            f"redundant with sibling canonical padapāṭha (reason={u_info.get('reason')}); "
            "run prune_redundant_mechanical_padapathas"
          )
        else:
          detail = (
            f"near-identical to sibling canonical padapāṭha ({u_info.get('ref')}, "
            f"{u_info.get('copied')}/{u_info.get('total')} matching padas); "
            "run compact_variant_mechanical_padapathas"
          )
        findings.append(AuditFinding("uncompacted_variant_padapatha", path, u_ttl, detail))
      for mm in _cm.find_canon_padapatha_split_mismatches_in_markdown(
        markdown_text,
        summary_include_substring=summary_include_substring,
      ):
        c_str = " | ".join(mm["canon_padas"])  # type: ignore[arg-type]
        y_str = " + ".join(mm["yantrika_padas"])  # type: ignore[arg-type]
        findings.append(
          AuditFinding(
            "canon_padapatha_split_mismatch",
            path,
            f"{mm['title']}: {c_str} ≠ {y_str}",
            f"sibling {mm['canon_title']} (ratio={mm['ratio']}, join_sim={mm['join_sim']}) splits differently; align with canonical padapāṭha",
          )
        )

  return findings, n_blocks

def _paired_vp_path(tk_path: str) -> str | None:
  if "/sarvASh_TIkAH/" in tk_path:
    vp = tk_path.replace("/sarvASh_TIkAH/", "/vishvAsa-prastutiH/")
    if os.path.exists(vp):
      return vp
  return None


def audit_directory_trees(
  roots: Sequence[str],
  *,
  include_validator_issues: bool = True,
  include_reconciler_diffs: bool = False,
  check_vp_tiikaa_includes: bool = True,
  base_dir: str | None = None,
  counter: VedicCorpusCounter | None = None,
  summary_include_substring: str | None = None,
) -> CorpusAuditReport:
  """Walk ``roots`` and audit all Markdown files containing canonical ``पद-पाठः (यान्त्रिकः)`` blocks."""
  report = CorpusAuditReport()
  seen: set[str] = set()
  for root in roots:
    if not os.path.exists(root):
      continue
    if os.path.isfile(root):
      candidates = [root]
    else:
      candidates = []
      for dp, _, fns in os.walk(root):
        for fn in sorted(fns):
          if fn.endswith(".md"):
            candidates.append(os.path.join(dp, fn))
    for path in candidates:
      ap = os.path.abspath(path)
      if ap in seen:
        continue
      seen.add(ap)
      rel = os.path.relpath(ap, base_dir) if base_dir else ap
      with open(ap, encoding="utf-8", errors="ignore") as f:
        txt = f.read()

      if "/vishvAsa-prastutiH/" in ap:
        if check_vp_tiikaa_includes:
          report.findings.extend(audit_vp_file_for_tiikaa_includes(txt, path=rel))
        norm_ap = ap.replace(os.sep, "/")
        if "/ekAgnikANDam/vishvAsa-prastutiH/" in norm_ap and _has_external_ek_vp_include(txt):
          report.findings.append(
            AuditFinding(
              "redundant_ek_external_wrapper",
              rel,
              "js_include",
              "ekAgnikANDam VP js_includes external mantra; delete wrapper pair and replace host refs",
            )
          )
        continue

      if "पद-पाठः (यान्त्रिकः" not in txt:
        continue

      vp_path = _paired_vp_path(ap)
      vp_txt = open(vp_path, encoding="utf-8", errors="ignore").read() if vp_path else None
      report.files_scanned += 1
      file_findings, n_blocks = audit_padapatha_markdown(
        txt,
        path=rel,
        paired_vp_text=vp_txt,
        include_validator_issues=include_validator_issues,
        include_reconciler_diffs=include_reconciler_diffs,
        is_ekAgnikANDam=("/ekAgnikANDam/" in ap.replace(os.sep, "/")),
        counter=counter,
        summary_include_substring=summary_include_substring,
      )
      report.blocks_scanned += n_blocks
      report.findings.extend(file_findings)
  return report


def audit_shaunaka_padapatha_vs_samhita(
  tika_dir: str,
  vp_dir: str | None = None,
  with_corpus_counts: bool = False,
) -> dict:
  """3-way syllable-level audit of classical ``पदपाठः`` vs ``मूलम् - शौनकम्`` and ``विश्वास-प्रस्तुतिः`` (Rust-backed)."""
  return json.loads(_core.auditor_audit_shaunaka_padapatha_vs_samhita(tika_dir, vp_dir, with_corpus_counts))


def apply_shaunaka_token_fixes(
  tika_dir: str,
  fixes: Sequence[dict[str, str]],
  vp_dir: str | None = None,
  dry_run: bool = False,
) -> list[str]:
  """Apply surgical token-level fixes to ``मूलम् - शौनकम्``, ``विश्वास-प्रस्तुतिः``, and/or ``पदपाठः`` blocks (Rust-backed).

  Each item in ``fixes`` is a dict ``{"rel_path", "target", "old_word", "new_word"}`` where
  ``target`` is one of ``"mula"``, ``"vp"``, ``"both"``, or ``"pp"``.
  """
  return list(_core.auditor_apply_shaunaka_token_fixes(tika_dir, json.dumps(list(fixes)), vp_dir, dry_run))


def us_marks_to_classical_pada(pp_raw: str, us_marks: Sequence[str]) -> str | None:
  """Convert a classical padapāṭha surface token (preserving ``ऽ``) to canonical dependent accents for ``us_marks``."""
  return _core.auditor_us_marks_to_classical_pada(pp_raw, list(us_marks))


def main(argv: Sequence[str] | None = None) -> int:
  parser = argparse.ArgumentParser(
    description="Audit Vedic padapāṭha (पद-पाठः (यान्त्रिकः)) and विश्वास-प्रस्तुतिः Markdown files."
  )
  parser.add_argument("roots", nargs="+", help="Markdown files or directories to audit")
  parser.add_argument("--base-dir", default=None, help="Base directory for relative paths in report output")
  parser.add_argument("--no-validator", action="store_true", help="Skip validator.py checks")
  parser.add_argument("--with-reconciler", action="store_true", help="Check for pending reconciler VP diffs")
  parser.add_argument(
    "--with-corpus-counter",
    action="store_true",
    help="Load VedicCorpusCounter to check bare corpus tags and YV attestations",
  )
  parser.add_argument("--categories", nargs="*", default=None, help="Filter reported findings to these categories")
  parser.add_argument("--summary-filter", default=None, help="Audit only padapāṭha blocks whose summary contains this substring (e.g. पैप्पलाद)")
  parser.add_argument("--max-per-category", type=int, default=15, help="Max sample findings printed per category")
  parser.add_argument("--json", dest="json_out", default=None, help="Write full JSON audit report to this file")
  args = parser.parse_args(argv)

  counter = VedicCorpusCounter.load_or_build() if args.with_corpus_counter else None
  report = audit_directory_trees(
    args.roots,
    include_validator_issues=not args.no_validator,
    include_reconciler_diffs=args.with_reconciler,
    base_dir=args.base_dir,
    counter=counter,
    summary_include_substring=args.summary_filter,
  )
  if args.categories:
    allowed = set(args.categories)
    report.findings = [f for f in report.findings if f.category in allowed]

  print(report.format_summary(max_per_category=args.max_per_category))
  if args.json_out:
    with open(args.json_out, "w", encoding="utf-8") as f:
      json.dump(report.to_dict(), f, ensure_ascii=False, indent=2)
    print(f"\nWrote JSON report to {args.json_out}")
  return 0


if __name__ == "__main__":
  raise SystemExit(main())

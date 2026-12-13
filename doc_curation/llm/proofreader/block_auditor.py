"""Structural and fidelity auditor for ``विश्वास-प्रस्तुतिः`` / ``मूलम्`` block files.

Pure checks ported to Rust (``doc_curation._core``). Git subprocess fetch stays Python glue.
"""
from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
import subprocess
import regex

from doc_curation import _core
from doc_curation.sanskrit.accent.validator import AccentValidationIssue

DEFAULT_COLOPHON_PATTERNS = ("इति शुक्लयजुः",)
DEFAULT_HEADING_TITLE_PATTERN = r"(?:ध्यायः|दशकः|प्रपाठकः|काण्डम्|अनुवाकः)"


@dataclass
class VipraMulaAuditReport:
  total_blocks: int = 0
  tag_unbalanced: bool = False
  validator_issues: list[AccentValidationIssue] = field(default_factory=list)
  vp_integrity_issues: list[tuple[int, list[str]]] = field(default_factory=list)
  source_diff: tuple[int, int] | None = None
  colophons_inside_blocks: list[tuple[int, str]] = field(default_factory=list)
  orphan_danda_starts: list[tuple[int, str]] = field(default_factory=list)
  avagraha_diffs: list[tuple[int, int, int, str]] = field(default_factory=list)
  skeleton_diffs: list[tuple[int, str, str]] = field(default_factory=list)
  halant_hyph_vowels: list[tuple[int, str]] = field(default_factory=list)
  short_multiline_vp_lines: list[tuple[int, int, str, str]] = field(default_factory=list)
  giant_blocks: list[tuple[int, int, int, str]] = field(default_factory=list)

  @property
  def ok(self) -> bool:
    return (
      not self.tag_unbalanced
      and not self.validator_issues
      and not self.vp_integrity_issues
      and self.source_diff is None
      and not self.colophons_inside_blocks
      and not self.avagraha_diffs
      and not self.halant_hyph_vowels
    )


def extract_vipra_mula_pairs(md_text: str) -> list[tuple[str, str]]:
  """Extract ``(vp_body, mula_body)`` pairs from clusters even when extra layers intervene."""
  return [(a, b) for a, b in _core.ba_extract_vipra_mula_pairs(md_text)]


def check_source_roundtrip(
  rendered_md: str,
  source_md: str,
  *,
  heading_prefix_re: regex.Pattern | None = None,
  strip_source_glosses: bool = True,
) -> tuple[int, int] | None:
  """Verify ``rendered_md`` preserves ``source_md`` characters across bare headings & ``मूलम्``."""
  pat = heading_prefix_re.pattern if heading_prefix_re is not None else None
  res = _core.ba_check_source_roundtrip(rendered_md, source_md, heading_prefix_re=pat, strip_source_glosses=strip_source_glosses)
  return tuple(res) if res is not None else None


def audit_vipra_mula_blocks(
  rendered_md: str,
  *,
  source_md: str | None = None,
  colophon_patterns: tuple[str, ...] = DEFAULT_COLOPHON_PATTERNS,
  max_vp_chars: int = 500,
  max_mula_dandas: int = 6,
) -> VipraMulaAuditReport:
  """Audit a Markdown document produced by ``text_to_vipra_mula_blocks``."""
  d = _core.ba_audit_vipra_mula_blocks(
    rendered_md,
    source_md=source_md,
    colophon_patterns=list(colophon_patterns),
    max_vp_chars=max_vp_chars,
    max_mula_dandas=max_mula_dandas,
  )
  rep = VipraMulaAuditReport()
  rep.total_blocks = d["total_blocks"]
  rep.tag_unbalanced = d["tag_unbalanced"]
  rep.validator_issues = [AccentValidationIssue(line=t[0], message=t[1]) for t in d["validator_issues"]]
  rep.vp_integrity_issues = [(t[0], list(t[1])) for t in d["vp_integrity_issues"]]
  rep.source_diff = tuple(d["source_diff"]) if d["source_diff"] is not None else None
  rep.colophons_inside_blocks = [(t[0], t[1]) for t in d["colophons_inside_blocks"]]
  rep.orphan_danda_starts = [(t[0], t[1]) for t in d["orphan_danda_starts"]]
  rep.avagraha_diffs = [(t[0], t[1], t[2], t[3]) for t in d["avagraha_diffs"]]
  rep.skeleton_diffs = [(t[0], t[1], t[2]) for t in d["skeleton_diffs"]]
  rep.halant_hyph_vowels = [(t[0], t[1]) for t in d["halant_hyph_vowels"]]
  rep.short_multiline_vp_lines = [(t[0], t[1], t[2], t[3]) for t in d["short_multiline_vp_lines"]]
  rep.giant_blocks = [(t[0], t[1], t[2], t[3]) for t in d["giant_blocks"]]
  return rep


def audit_vipra_mula_dir(
  dir_path: str | Path,
  *,
  source_dir: str | Path | None = None,
  git_repo: str | Path | None = None,
  git_rel_dir: str | None = None,
  file_pattern: str = "[0-9][0-9].md",
  colophon_patterns: tuple[str, ...] = DEFAULT_COLOPHON_PATTERNS,
) -> dict[str, object]:
  """Audit every matching Markdown file under ``dir_path`` against optional source/git HEAD."""
  root = Path(dir_path)
  by_file: dict[str, VipraMulaAuditReport] = {}
  total_blocks = 0
  failed_files: list[str] = []
  for p in sorted(root.glob(file_pattern)):
    src: str | None = None
    if source_dir is not None:
      sp = Path(source_dir) / p.name
      if sp.is_file():
        src = sp.read_text(encoding="utf-8")
    elif git_repo is not None and git_rel_dir is not None:
      src = subprocess.check_output(
        ["git", "-C", str(git_repo), "show", f"HEAD:{git_rel_dir}/{p.name}"],
        text=True,
      )
    rep = audit_vipra_mula_blocks(p.read_text(encoding="utf-8"), source_md=src, colophon_patterns=colophon_patterns)
    by_file[p.name] = rep
    total_blocks += rep.total_blocks
    if not rep.ok:
      failed_files.append(p.name)
  return {
    "files": len(by_file),
    "total_blocks": total_blocks,
    "failed_files": failed_files,
    "reports": by_file,
  }

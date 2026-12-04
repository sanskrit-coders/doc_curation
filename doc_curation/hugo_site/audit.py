"""Cross-repo Hugo site integrity & Pramāṇa duplicate auditor."""
from __future__ import annotations

import argparse
import os
import re
import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Sequence

from doc_curation.hugo_site import VISHVASA_DIR
from doc_curation.hugo_site.catalog.indike_library import PRAMANA_URL_RE

_TOML_FM_RE = re.compile(r"^\+\+\+\r?\n(.*?)\r?\n\+\+\+", re.S)
_YAML_FM_RE = re.compile(r"^---\r?\n(.*?)\r?\n---", re.S)
_DETAILS_OPEN_RE = re.compile(r"<details\b")
_DETAILS_CLOSE_RE = re.compile(r"</details>")


@dataclass
class AuditReport:
  collisions: list[tuple[Path, Path]] = field(default_factory=list)
  missing_index: list[Path] = field(default_factory=list)
  bad_frontmatter: list[tuple[Path, str]] = field(default_factory=list)
  unbalanced_details: list[tuple[Path, int, int]] = field(default_factory=list)
  duplicate_pramana: dict[str, list[Path]] = field(default_factory=dict)
  catalog_new: list[dict[str, str]] = field(default_factory=list)
  catalog_moved: dict[str, tuple[str, str]] = field(default_factory=dict)

  @property
  def ok(self) -> bool:
    return not (
      self.collisions
      or self.missing_index
      or self.bad_frontmatter
      or self.unbalanced_details
      or self.duplicate_pramana
      or self.catalog_new
      or self.catalog_moved
    )


def _is_hidden(path: Path, root: Path) -> bool:
  try:
    rel = path.relative_to(root)
  except ValueError:
    rel = path
  return any(p.startswith(".") for p in rel.parts)


def audit_hugo_collisions(roots: Sequence[str | os.PathLike[str]]) -> list[tuple[Path, Path]]:
  """Find Hugo URL collisions where both ``foo/`` and ``foo.md`` exist in the same directory."""
  collisions: list[tuple[Path, Path]] = []
  for raw_root in roots:
    root = Path(raw_root)
    if not root.is_dir():
      continue
    for d in sorted(root.rglob("*")):
      if not d.is_dir() or _is_hidden(d, root):
        continue
      sibling_md = d.parent / f"{d.name}.md"
      if sibling_md.is_file():
        collisions.append((d, sibling_md))
  return collisions


def audit_markdown_tree(
  roots: Sequence[str | os.PathLike[str]],
  *,
  check_missing_index: bool = True,
  check_frontmatter: bool = True,
  check_details_balance: bool = True,
) -> AuditReport:
  """Audit Hugo content roots for URL collisions, missing ``_index.md``, frontmatter, and ``<details>`` balance."""
  report = AuditReport(collisions=audit_hugo_collisions(roots))
  for raw_root in roots:
    root = Path(raw_root)
    if not root.is_dir():
      continue
    if check_missing_index:
      for d in sorted([root] + [p for p in root.rglob("*") if p.is_dir()]):
        if _is_hidden(d, root):
          continue
        has_md = any(
          f.is_file() and f.suffix == ".md" and f.name != "_index.md"
          for f in d.rglob("*.md")
          if not _is_hidden(f, root)
        )
        if has_md and not (d / "_index.md").is_file() and not (d / "index.md").is_file():
          report.missing_index.append(d)

    for f in sorted(root.rglob("*.md")):
      if _is_hidden(f, root):
        continue
      txt = f.read_text(encoding="utf-8", errors="ignore")
      if check_frontmatter:
        m_toml = _TOML_FM_RE.match(txt)
        if m_toml:
          try:
            data = tomllib.loads(m_toml.group(1))
            if "title" not in data:
              report.bad_frontmatter.append((f, "missing title"))
          except Exception as exc:
            report.bad_frontmatter.append((f, f"TOML error: {exc}"))
        elif not _YAML_FM_RE.match(txt):
          report.bad_frontmatter.append((f, "missing frontmatter"))
      if check_details_balance:
        opens = len(_DETAILS_OPEN_RE.findall(txt))
        closes = len(_DETAILS_CLOSE_RE.findall(txt))
        if opens != closes:
          report.unbalanced_details.append((f, opens, closes))
  return report


def audit_duplicate_pramana_urls(
  vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
  *,
  repos: Sequence[str] | None = None,
) -> dict[str, list[Path]]:
  """Return ``{pramana_node: [index_paths...]}`` for Pramāṇa works cited in multiple distinct directories."""
  root = Path(vishvasa_dir)
  seen: dict[str, list[Path]] = {}
  if repos:
    content_dirs = [root / r / "content" for r in repos]
  else:
    content_dirs = sorted(root.glob("*/content"))

  for cdir in content_dirs:
    if not cdir.is_dir():
      continue
    for idx in sorted(cdir.rglob("_index.md")):
      if _is_hidden(idx, cdir):
        continue
      txt = idx.read_text(encoding="utf-8", errors="ignore")
      if "indike.org/pramana/" not in txt:
        continue
      for m in PRAMANA_URL_RE.finditer(txt):
        node = m.group(1).rstrip(").,;:]")
        if not node or node.startswith("api/"):
          continue
        paths = seen.setdefault(node, [])
        if idx not in paths:
          paths.append(idx)

  # Exclude parent-child nesting where a child _index.md re-cites its ancestor's node
  dups: dict[str, list[Path]] = {}
  for node, paths in sorted(seen.items()):
    independent: list[Path] = []
    for p in sorted(paths, key=lambda x: len(x.parts)):
      if not any(anc.parent in p.parents for anc in independent):
        independent.append(p)
    if len(independent) > 1:
      dups[node] = independent
  return dups


def audit_catalog_sync(
  vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
  *,
  tsv_path: str | os.PathLike[str] | None = None,
) -> tuple[list[dict[str, str]], dict[str, tuple[str, str]]]:
  """Check ``indike:`` mappings in ``vishvasa_dir`` against ``map.tsv``; return ``(new_rows, moved_map)``."""
  from doc_curation.hugo_site.catalog import indike_library, tsv_store

  mappings = indike_library.discover_indike_mappings(vishvasa_dir)
  sheet = tsv_store.read_tsv(tsv_path) if tsv_path is not None else tsv_store.read_tsv()
  rows = sheet.get("rows", [])
  existing = {str(r.get("source_path", "")) for r in rows}
  new_rows = indike_library.build_new_indike_rows(mappings, existing)
  moved = indike_library.build_moved_indike_updates(mappings, rows)
  return new_rows, moved


def main(argv: Sequence[str] | None = None) -> int:
  ap = argparse.ArgumentParser(
    description="Audit Hugo content directories for URL collisions, frontmatter/details integrity, duplicate Pramāṇa citations, and map.tsv catalog drift."
  )
  ap.add_argument("dirs", nargs="*", help="Content directories to audit.")
  ap.add_argument("--pramana-dups", action="store_true", help="Also check for duplicate Pramāṇa citations across vishvAsa repos.")
  ap.add_argument("--check-catalog", action="store_true", help="Also verify indike: mappings against map.tsv for new or moved rows.")
  ap.add_argument("--vishvasa-dir", default=VISHVASA_DIR)
  ap.add_argument("--repos", nargs="*", default=None, help="Limit --pramana-dups to specific repo names.")
  args = ap.parse_args(argv)

  report = audit_markdown_tree(args.dirs) if args.dirs else AuditReport()
  if args.pramana_dups:
    report.duplicate_pramana = audit_duplicate_pramana_urls(args.vishvasa_dir, repos=args.repos)
  if args.check_catalog:
    report.catalog_new, report.catalog_moved = audit_catalog_sync(args.vishvasa_dir)

  print(
    f"Audit: collisions={len(report.collisions)}, missing_index={len(report.missing_index)}, "
    f"bad_frontmatter={len(report.bad_frontmatter)}, unbalanced_details={len(report.unbalanced_details)}, "
    f"duplicate_pramana={len(report.duplicate_pramana)}, "
    f"catalog_new={len(report.catalog_new)}, catalog_moved={len(report.catalog_moved)}"
  )
  for d, f in report.collisions:
    print(f"  COLLISION: {d} <-> {f}")
  for d in report.missing_index:
    print(f"  MISSING _index.md: {d}")
  for f, msg in report.bad_frontmatter[:20]:
    print(f"  FRONTMATTER: {f}: {msg}")
  for f, o, c in report.unbalanced_details[:20]:
    print(f"  UNBALANCED <details>: {f} ({o} open vs {c} close)")
  for node, paths in list(report.duplicate_pramana.items())[:20]:
    print(f"  DUP PRAMANA {node}: {[str(p) for p in paths]}")
  for r in report.catalog_new[:20]:
    print(f"  CATALOG NEW {r['source_path']} -> {r['site_path']}")
  for sp, (old_u, new_u) in list(report.catalog_moved.items())[:20]:
    print(f"  CATALOG MOVED {sp}: {old_u} -> {new_u}")
  return 0 if report.ok else 1


if __name__ == "__main__":
  raise SystemExit(main())

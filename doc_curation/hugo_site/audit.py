"""Cross-repo Hugo site integrity & Pramāṇa duplicate auditor."""
from __future__ import annotations

import argparse
import os
import re
import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Sequence
from urllib.parse import unquote

from doc_curation.hugo_site import SITE_BASE, VISHVASA_DIR
from doc_curation.hugo_site.catalog.indike_library import PRAMANA_URL_RE

_TOML_FM_RE = re.compile(r"^\+\+\+\r?\n(.*?)\r?\n\+\+\+", re.S)
_YAML_FM_RE = re.compile(r"^---\r?\n(.*?)\r?\n---", re.S)
_FM_TITLE_LINE_RE = re.compile(r'^\s*title\s*[:=]\s*["\']?([^"\'\r\n]+)', re.M | re.I)
_DETAILS_OPEN_RE = re.compile(r"<details\b")
_DETAILS_CLOSE_RE = re.compile(r"</details>")
_STATIC_SITE_ROOTS = frozenset({"book-pub"})


def _norm_sanskrit_skeleton(text: str) -> str:
  """Normalize Devanāgarī/IAST/Optitrans/HK strings to a vowel- & sandhi-tolerant Latin skeleton."""
  import unicodedata

  s = text or ""
  if any(0x0900 <= ord(ch) <= 0x097F for ch in s):
    try:
      from indic_transliteration import sanscript

      s = sanscript.transliterate(s, sanscript.DEVANAGARI, sanscript.IAST)
    except Exception:
      pass
  s = unicodedata.normalize("NFKD", s)
  s = "".join(ch for ch in s if unicodedata.category(ch) != "Mn").lower()
  # Fold HK/Optitrans/IAST orthographic variants (tApinI/tApiny, chapeTikA/capetika, kautUhalam/kutUhalam, etc.)
  for src, dst in (
    ("sh", "s"),
    ("ch", "c"),
    ("kh", "k"),
    ("gh", "g"),
    ("th", "t"),
    ("dh", "d"),
    ("ph", "p"),
    ("bh", "b"),
    ("jn", "gn"),
    ("zh", "l"),
    ("au", "u"),
    ("ai", "i"),
    ("x", "ks"),
    ("v", "w"),
  ):
    s = s.replace(src, dst)
  s = re.sub(r"[iy]+", "i", s)
  return re.sub(r"[^a-z0-9]+", "", s)


def _tokenize_dup_query(query: str | Sequence[str], *, min_token_len: int = 4) -> list[str]:
  raw_tokens = [query] if isinstance(query, str) else list(query)
  tokens: list[str] = []
  for item in raw_tokens:
    for part in re.split(r"[\s/_.,;:\-()\[\]]+", str(item)):
      sk = _norm_sanskrit_skeleton(part)
      if len(sk) >= min_token_len and sk not in tokens:
        tokens.append(sk)
  return tokens


def find_vishvasa_duplicates_batch(
  queries: Sequence[str | Sequence[str]],
  vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
  *,
  min_token_len: int = 4,
  limit: int = 30,
) -> list[list[tuple[str, str, str]]]:
  """Batch-search ALL ``<vishvasa_dir>/*/content/`` repos with a single directory walk."""
  from doc_curation.hugo_site import md_to_site_path

  tokenized = [_tokenize_dup_query(q, min_token_len=min_token_len) for q in queries]
  if not any(tokenized):
    return [[] for _ in queries]

  root = Path(vishvasa_dir)
  skip_dir_names = {".git", "node_modules", "themes", ".hugo_build_lock", "images"}
  entries: list[tuple[str, str, str]] = []  # (rel, title, hay)

  for cdir in sorted(root.glob("*/content")):
    if not cdir.is_dir() or cdir.parent.name.startswith("vishvAsa.github"):
      continue
    for cur_root, dirs, files in os.walk(cdir):
      dirs[:] = [
        d for d in sorted(dirs)
        if d not in skip_dir_names and not d.startswith(".") and not d.startswith("build_")
      ]
      cur_path = Path(cur_root)
      for fn in sorted(files):
        if not fn.endswith(".md"):
          continue
        fpath = cur_path / fn
        rel = fpath.relative_to(root).as_posix()
        title = ""
        try:
          with open(fpath, encoding="utf-8", errors="ignore") as fp:
            head = fp.read(600)
          m_t = _FM_TITLE_LINE_RE.search(head)
          if m_t:
            title = m_t.group(1).strip()
        except OSError:
          pass
        entries.append((rel, title, _norm_sanskrit_skeleton(rel + " " + title)))

  # Build a 4-gram inverted index over entries so batch lookups only scan matching candidates (100x faster).
  ngram_idx: dict[str, list[int]] = {}
  for idx, (_, _, hay) in enumerate(entries):
    seen_grams: set[str] = set()
    for pos in range(max(0, len(hay) - 3)):
      g = hay[pos : pos + 4]
      if g not in seen_grams:
        seen_grams.add(g)
        ngram_idx.setdefault(g, []).append(idx)

  results: list[list[tuple[str, str, str]]] = []
  for tokens in tokenized:
    if not tokens:
      results.append([])
      continue
    # Since score == len(tokens) (for <=2 tokens) or >= len(tokens)-1 (for >=3 tokens),
    # any matching entry must contain at least one of the 2 longest tokens (or tokens[0] when len<=2).
    sorted_toks = sorted(tokens, key=len, reverse=True)
    probe_toks = sorted_toks[:1] if len(tokens) <= 2 else sorted_toks[:2]
    cand_indices: set[int] = set()
    for pt in probe_toks:
      if len(pt) >= 4:
        cand_indices.update(ngram_idx.get(pt[:4], ()))
      else:
        cand_indices = set(range(len(entries)))
        break
    hits: list[tuple[int, int, str, str, str]] = []
    for ei in cand_indices:
      rel, title, hay = entries[ei]
      score = sum(1 for tok in tokens if tok in hay)
      if score == len(tokens) or (len(tokens) >= 3 and score >= len(tokens) - 1):
        hits.append((-score, len(rel), rel, title, md_to_site_path(rel)))
    hits.sort()
    results.append([(rel, title, url) for _, _, rel, title, url in hits[:limit]])
  return results


def find_vishvasa_duplicates(
  query: str | Sequence[str],
  vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
  *,
  min_token_len: int = 4,
  limit: int = 30,
) -> list[tuple[str, str, str]]:
  """Search ALL ``<vishvasa_dir>/*/content/`` repos for pages matching ``query`` by path OR frontmatter ``title``.

  Transliterates Devanāgarī titles/queries and normalizes IAST/Optitrans/HK spelling variants
  (e.g. ``tApinI`` vs ``tApiny``, ``chapeTikA`` vs ``capetika``, ``kautUhalam`` vs ``kutUhalam``)
  so cross-repo duplicates are never missed. Returns ``[(rel_path, title, site_url), ...]``.
  """
  return find_vishvasa_duplicates_batch(
    [query], vishvasa_dir, min_token_len=min_token_len, limit=limit
  )[0]


@dataclass
class AuditReport:
  collisions: list[tuple[Path, Path]] = field(default_factory=list)
  missing_index: list[Path] = field(default_factory=list)
  bad_frontmatter: list[tuple[Path, str]] = field(default_factory=list)
  unbalanced_details: list[tuple[Path, int, int]] = field(default_factory=list)
  duplicate_pramana: dict[str, list[Path]] = field(default_factory=dict)
  catalog_new: list[dict[str, str]] = field(default_factory=list)
  catalog_moved: dict[str, tuple[str, str]] = field(default_factory=dict)
  catalog_multi_url: list[tuple[str, str]] = field(default_factory=list)
  catalog_dead_urls: list[tuple[str, str]] = field(default_factory=list)
  catalog_collisions: dict[str, list[str]] = field(default_factory=dict)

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
      or self.catalog_multi_url
      or self.catalog_dead_urls
      or self.catalog_collisions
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


def _site_url_exists_on_disk(url: str, vishvasa_dir: Path) -> bool:
  u = url.strip()
  if not u.startswith(SITE_BASE):
    return True
  rel = unquote(u[len(SITE_BASE):]).strip("/")
  if not rel:
    return True
  parts = rel.split("/")
  repo = parts[0]
  if repo in _STATIC_SITE_ROOTS:
    return True
  base = vishvasa_dir / repo / "content"
  if not base.is_dir():
    return False
  sub = "/".join(parts[1:])
  if not sub:
    return True
  return (base / sub).exists() or (base / f"{sub}.md").exists()


def audit_catalog_site_paths(
  vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
  *,
  tsv_path: str | os.PathLike[str] | None = None,
  source_prefix: str | None = None,
  collision_threshold: int = 4,
) -> tuple[list[tuple[str, str]], list[tuple[str, str]], dict[str, list[str]]]:
  """Audit ``map.tsv`` ``site_path`` cells for multi-URL cells, dead on-disk URLs, and cross-directory collision clusters.

  Returns ``(multi_url_rows, dead_url_rows, collision_clusters)`` where:
  - ``multi_url_rows`` lists ``(source_path, site_path)`` entries containing whitespace-separated multiple URLs.
  - ``dead_url_rows`` lists ``(source_path, site_path)`` entries whose ``vishvasa.github.io`` path is missing on disk.
  - ``collision_clusters`` maps ``site_path -> [source_paths...]`` for URLs mapped by ``>= collision_threshold``
    ``vv-pdfs:`` entries spanning at least 2 distinct source parent directories (filtering out genuine multi-volume
    books living in one folder).
  """
  from doc_curation.hugo_site.catalog import tsv_store

  root = Path(vishvasa_dir)
  sheet = tsv_store.read_tsv(tsv_path) if tsv_path is not None else tsv_store.read_tsv()
  rows = sheet.get("rows", [])

  multi_url: list[tuple[str, str]] = []
  dead_urls: list[tuple[str, str]] = []
  by_site_vv: dict[str, list[str]] = {}

  for r in rows:
    sp = str(r.get("source_path", "")).strip()
    url = str(r.get("site_path", "")).strip()
    if not sp or not url:
      continue
    if source_prefix and not sp.startswith(source_prefix):
      continue
    if any(ch.isspace() for ch in url):
      multi_url.append((sp, url))
      continue
    if not _site_url_exists_on_disk(url, root):
      dead_urls.append((sp, url))
    if sp.startswith("vv-pdfs:"):
      by_site_vv.setdefault(url, []).append(sp)

  collisions: dict[str, list[str]] = {}
  if collision_threshold > 1:
    for url, sps in sorted(by_site_vv.items()):
      if len(sps) < collision_threshold:
        continue
      parent_dirs = {sp.rsplit("/", 1)[0] if "/" in sp else "" for sp in sps}
      if len(parent_dirs) >= 2:
        collisions[url] = sorted(sps)

  return multi_url, dead_urls, collisions


def main(argv: Sequence[str] | None = None) -> int:
  ap = argparse.ArgumentParser(
    description="Audit Hugo content directories for URL collisions, frontmatter/details integrity, duplicate Pramāṇa citations, and map.tsv catalog drift."
  )
  ap.add_argument("dirs", nargs="*", help="Content directories to audit.")
  ap.add_argument("--pramana-dups", action="store_true", help="Also check for duplicate Pramāṇa citations across vishvAsa repos.")
  ap.add_argument("--check-catalog", action="store_true", help="Also verify indike: mappings against map.tsv for new or moved rows.")
  ap.add_argument(
    "--check-catalog-urls",
    action="store_true",
    help="Also audit map.tsv site_path cells for multi-URL entries, dead on-disk URLs, and cross-directory vv-pdfs collision clusters.",
  )
  ap.add_argument("--collision-threshold", type=int, default=4, help="Minimum vv-pdfs count across >=2 directories to flag a collision cluster (default: 4).")
  ap.add_argument("--find-dup", default=None, help="Search ALL vishvAsa/*/content repos (paths + titles, Devanāgarī/IAST/HK normalized) for existing conversions matching this query.")
  ap.add_argument("--vishvasa-dir", default=VISHVASA_DIR)
  ap.add_argument("--repos", nargs="*", default=None, help="Limit --pramana-dups to specific repo names.")
  args = ap.parse_args(argv)

  if args.find_dup:
    dups = find_vishvasa_duplicates(args.find_dup, args.vishvasa_dir)
    print(f"Found {len(dups)} cross-repo match(es) for {args.find_dup!r}:")
    for rel, title, url in dups:
      print(f"  {rel} | title={title!r} | {url}")
    return 0

  report = audit_markdown_tree(args.dirs) if args.dirs else AuditReport()
  if args.pramana_dups:
    report.duplicate_pramana = audit_duplicate_pramana_urls(args.vishvasa_dir, repos=args.repos)
  if args.check_catalog:
    report.catalog_new, report.catalog_moved = audit_catalog_sync(args.vishvasa_dir)
  if args.check_catalog_urls:
    report.catalog_multi_url, report.catalog_dead_urls, report.catalog_collisions = audit_catalog_site_paths(
      args.vishvasa_dir, collision_threshold=args.collision_threshold
    )

  print(
    f"Audit: collisions={len(report.collisions)}, missing_index={len(report.missing_index)}, "
    f"bad_frontmatter={len(report.bad_frontmatter)}, unbalanced_details={len(report.unbalanced_details)}, "
    f"duplicate_pramana={len(report.duplicate_pramana)}, "
    f"catalog_new={len(report.catalog_new)}, catalog_moved={len(report.catalog_moved)}, "
    f"catalog_multi_url={len(report.catalog_multi_url)}, catalog_dead_urls={len(report.catalog_dead_urls)}, "
    f"catalog_collisions={len(report.catalog_collisions)}"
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
  for sp, url in report.catalog_multi_url[:20]:
    print(f"  CATALOG MULTI-URL {sp}: {url}")
  for sp, url in report.catalog_dead_urls[:20]:
    print(f"  CATALOG DEAD URL {sp}: {url}")
  for url, sps in list(report.catalog_collisions.items())[:20]:
    print(f"  CATALOG COLLISION [{len(sps)}] {url}: {sps[:4]}")
  return 0 if report.ok else 1


if __name__ == "__main__":
  raise SystemExit(main())

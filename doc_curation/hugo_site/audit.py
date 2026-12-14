"""Cross-repo Hugo site integrity & Pramāṇa duplicate auditor."""
from __future__ import annotations

import argparse
import os
from dataclasses import dataclass, field
from pathlib import Path
from typing import Sequence

from doc_curation.hugo_site import VISHVASA_DIR
from doc_curation._core import (
    audit_norm_sanskrit_skeleton as _norm_sanskrit_skeleton,
    audit_tokenize_dup_query as _tokenize_dup_query,
    audit_hugo_collisions as _audit_hugo_collisions,
    audit_markdown_tree as _audit_markdown_tree,
    audit_duplicate_pramana_urls as _audit_duplicate_pramana_urls,
    audit_find_vishvasa_duplicates_batch as _find_vishvasa_duplicates_batch,
    audit_find_vishvasa_duplicates as _find_vishvasa_duplicates,
    audit_find_vishvasa_content_duplicates_batch as _find_vishvasa_content_duplicates_batch,
    audit_catalog_sync as _audit_catalog_sync,
    audit_catalog_site_paths as _audit_catalog_site_paths,
)


def _P(s: str) -> Path:
    return Path(s)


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


def audit_hugo_collisions(roots: Sequence[str | os.PathLike[str]]) -> list[tuple[Path, Path]]:
    return [(_P(a), _P(b)) for a, b in _audit_hugo_collisions([str(r) for r in roots])]


def audit_markdown_tree(
    roots: Sequence[str | os.PathLike[str]],
    *,
    check_missing_index: bool = True,
    check_frontmatter: bool = True,
    check_details_balance: bool = True,
) -> AuditReport:
    d = _audit_markdown_tree([str(r) for r in roots], check_missing_index, check_frontmatter, check_details_balance)
    return AuditReport(
        collisions=[(_P(a), _P(b)) for a, b in d.get("collisions", [])],
        missing_index=[_P(x) for x in d.get("missing_index", [])],
        bad_frontmatter=[(_P(p), msg) for p, msg in d.get("bad_frontmatter", [])],
        unbalanced_details=[(_P(p), int(o), int(c)) for p, o, c in d.get("unbalanced_details", [])],
        duplicate_pramana={k: [_P(x) for x in v] for k, v in d.get("duplicate_pramana", {}).items()},
        catalog_new=list(d.get("catalog_new", [])),
        catalog_moved={k: tuple(v) for k, v in d.get("catalog_moved", {}).items()},
        catalog_multi_url=[tuple(x) for x in d.get("catalog_multi_url", [])],
        catalog_dead_urls=[tuple(x) for x in d.get("catalog_dead_urls", [])],
        catalog_collisions={k: list(v) for k, v in d.get("catalog_collisions", {}).items()},
    )


def audit_duplicate_pramana_urls(
    vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
    *,
    repos: Sequence[str] | None = None,
) -> dict[str, list[Path]]:
    res = _audit_duplicate_pramana_urls(str(vishvasa_dir), list(repos) if repos is not None else None)
    return {k: [_P(x) for x in v] for k, v in res.items()}


def audit_catalog_sync(
    vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
    *,
    tsv_path: str | os.PathLike[str] | None = None,
) -> tuple[list[dict[str, str]], dict[str, tuple[str, str]]]:
    new_rows, moved = _audit_catalog_sync(str(vishvasa_dir), str(tsv_path) if tsv_path is not None else None)
    return list(new_rows), {k: tuple(v) for k, v in moved.items()}


def audit_catalog_site_paths(
    vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
    *,
    tsv_path: str | os.PathLike[str] | None = None,
    source_prefix: str | None = None,
    collision_threshold: int = 4,
) -> tuple[list[tuple[str, str]], list[tuple[str, str]], dict[str, list[str]]]:
    multi, dead, collisions = _audit_catalog_site_paths(
        str(vishvasa_dir),
        str(tsv_path) if tsv_path is not None else None,
        source_prefix,
        int(collision_threshold),
    )
    return [tuple(x) for x in multi], [tuple(x) for x in dead], {k: list(v) for k, v in collisions.items()}


def find_vishvasa_duplicates_batch(
    queries: Sequence[str | Sequence[str]],
    vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
    *,
    min_token_len: int = 4,
    limit: int = 30,
) -> list[list[tuple[str, str, str]]]:
    norm_queries: list[list[str]] = []
    for q in queries:
        if isinstance(q, str):
            norm_queries.append([q])
        else:
            norm_queries.append([str(x) for x in q])
    res = _find_vishvasa_duplicates_batch(norm_queries, str(vishvasa_dir), min_token_len, limit)
    return [[tuple(x) for x in group] for group in res]


def find_vishvasa_duplicates(
    query: str | Sequence[str],
    vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
    *,
    min_token_len: int = 4,
    limit: int = 30,
) -> list[tuple[str, str, str]]:
    parts = [query] if isinstance(query, str) else [str(x) for x in query]
    res = _find_vishvasa_duplicates(parts, str(vishvasa_dir), min_token_len, limit)
    return [tuple(x) for x in res]


def find_vishvasa_content_duplicates_batch(
    queries: Sequence[str],
    vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
    *,
    repos: Sequence[str] | None = None,
    min_token_len: int = 5,
    max_query_tokens: int = 48,
    limit: int = 20,
) -> list[list[tuple[str, str, str, int, int]]]:
    """Content-aware cross-repo duplicate finder (multi-script + body sampling)."""
    res = _find_vishvasa_content_duplicates_batch(
        [str(q) for q in queries],
        str(vishvasa_dir),
        list(repos) if repos is not None else None,
        int(min_token_len),
        int(max_query_tokens),
        int(limit),
    )
    return [[tuple(x) for x in group] for group in res]


def find_vishvasa_content_duplicates(
    query: str,
    vishvasa_dir: str | os.PathLike[str] = VISHVASA_DIR,
    *,
    repos: Sequence[str] | None = None,
    min_token_len: int = 5,
    max_query_tokens: int = 48,
    limit: int = 20,
) -> list[tuple[str, str, str, int, int]]:
    batch = find_vishvasa_content_duplicates_batch(
        [query],
        vishvasa_dir,
        repos=repos,
        min_token_len=min_token_len,
        max_query_tokens=max_query_tokens,
        limit=limit,
    )
    return batch[0] if batch else []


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
    ap.add_argument("--find-content-dup", default=None, help="Search vishvAsa/*/content repos across paths, titles, AND sampled body text (multi-script normalized) for existing conversions matching this query.")
    ap.add_argument("--vishvasa-dir", default=VISHVASA_DIR)
    ap.add_argument("--repos", nargs="*", default=None, help="Limit --pramana-dups / --find-content-dup to specific repo names.")
    args = ap.parse_args(argv)

    if args.find_dup:
        dups = find_vishvasa_duplicates(args.find_dup, args.vishvasa_dir)
        print(f"Found {len(dups)} cross-repo match(es) for {args.find_dup!r}:")
        for rel, title, url in dups:
            print(f"  {rel} | title={title!r} | {url}")
        return 0
    if args.find_content_dup:
        dups = find_vishvasa_content_duplicates(args.find_content_dup, args.vishvasa_dir, repos=args.repos)
        print(f"Found {len(dups)} content match(es) for query ({len(args.find_content_dup)} chars):")
        for rel, title, url, score, total in dups:
            print(f"  [score={score}/{total}] {rel} | title={title!r} | {url}")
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
    for f, msg in report.bad_frontmatter:
        print(f"  FRONTMATTER: {f}: {msg}")
    for f, o, c in report.unbalanced_details:
        print(f"  UNBALANCED <details>: {f} ({o} open vs {c} close)")
    for node, paths in list(report.duplicate_pramana.items()):
        print(f"  DUP PRAMANA {node}: {[str(p) for p in paths]}")
    for r in report.catalog_new:
        print(f"  CATALOG NEW {r['source_path']} -> {r['site_path']}")
    for sp, (old_u, new_u) in list(report.catalog_moved.items()):
        print(f"  CATALOG MOVED {sp}: {old_u} -> {new_u}")
    for sp, url in report.catalog_multi_url:
        print(f"  CATALOG MULTI-URL {sp}: {url}")
    for sp, url in report.catalog_dead_urls:
        print(f"  CATALOG DEAD URL {sp}: {url}")
    for url, sps in list(report.catalog_collisions.items()):
        print(f"  CATALOG COLLISION [{len(sps)}] {url}: {sps[:4]}")
    return 0 if report.ok else 1


if __name__ == "__main__":
    raise SystemExit(main())

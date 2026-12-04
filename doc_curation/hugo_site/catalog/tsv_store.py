"""Concurrency-safe local TSV catalog store backing pdf-lib/map.tsv.

Replaces Google Sheets / Apps Script with a fast, version-controlled, single-line-per-row
TSV file (`vishvAsa.github.io/content/interests/private/pdf-lib/map.tsv`).

Concurrency guarantees across simultaneous local sessions:
- Every mutating operation acquires an exclusive OS advisory lock (`fcntl.flock(LOCK_EX)`)
  on a sibling lockfile (`map.tsv.lock`) before reading.
- Inside the lock, the latest file on disk is read, merged/updated in memory, sorted
  deterministically by `source_path`, written to a unique temp file with `fsync()`, and
  swapped into place via atomic `os.replace()`.
- Every cell is sanitized to strip tabs/newlines (multi-URL cells are space-joined),
  so every catalog record is strictly one physical line for clean Git diffs and merges.
"""
from __future__ import annotations

import contextlib
import fcntl
import os
import tempfile
import threading
from pathlib import Path
from typing import Any, Iterable, Iterator, Mapping, Sequence

from doc_curation.hugo_site.catalog import get_catalog_source_path

PDF_LIB_DIR = Path(os.path.expanduser(
    "~/gitland/vishvAsa/vishvAsa.github.io/content/interests/private/pdf-lib"
))
DEFAULT_TSV_PATH = PDF_LIB_DIR / "map.tsv"
HEADER: tuple[str, ...] = ("source_path", "archive_urls", "site_path", "map_source", "Pending")


def default_tsv_path(fallback: str | os.PathLike[str] = DEFAULT_TSV_PATH) -> Path:
    """Resolve the map.tsv path: PDF_LIB_TSV_PATH env var > default repo path."""
    env = os.environ.get("PDF_LIB_TSV_PATH", "").strip()
    return Path(os.path.expanduser(env)) if env else Path(fallback)


def _clean_cell(val: Any, *, multi_url: bool = False) -> str:
    s = "" if val is None else str(val)
    if multi_url:
        parts = [p.strip() for p in s.replace("\t", " ").split() if p.strip()]
        return " ".join(parts)
    return " ".join(s.replace("\t", " ").splitlines()).strip()


def _normalize_row(row: Mapping[str, Any], *, default_pending: str = "") -> dict[str, str]:
    sp = get_catalog_source_path(_clean_cell(row.get("source_path", "")))
    return {
        "source_path": sp,
        "archive_urls": _clean_cell(row.get("archive_urls", ""), multi_url=True),
        "site_path": _clean_cell(row.get("site_path", ""), multi_url=True),
        "map_source": _clean_cell(row.get("map_source", "")),
        "Pending": _clean_cell(row.get("Pending", default_pending)),
    }


@contextlib.contextmanager
def _exclusive_lock(tsv_path: Path) -> Iterator[None]:
    """Acquire an OS-level exclusive lock on ``<tsv_path>.lock``."""
    tsv_path.parent.mkdir(parents=True, exist_ok=True)
    lock_path = tsv_path.with_name(tsv_path.name + ".lock")
    with open(lock_path, "a+", encoding="utf-8") as lf:
        fcntl.flock(lf.fileno(), fcntl.LOCK_EX)
        try:
            yield
        finally:
            fcntl.flock(lf.fileno(), fcntl.LOCK_UN)


def _parse_tsv_unlocked(tsv_path: Path) -> tuple[list[str], list[dict[str, Any]]]:
    if not tsv_path.exists():
        return list(HEADER), []
    text = tsv_path.read_text(encoding="utf-8")
    lines = text.splitlines()
    if not lines:
        return list(HEADER), []
    hdr = lines[0].split("\t")
    rows: list[dict[str, Any]] = []
    for row_num, line in enumerate(lines[1:], start=2):
        if not line.strip():
            continue
        cols = line.split("\t")
        rec: dict[str, Any] = {
            col: (cols[i] if i < len(cols) else "")
            for i, col in enumerate(hdr)
        }
        rec["__row"] = row_num
        rows.append(rec)
    return hdr, rows


def _write_tsv_atomic_unlocked(tsv_path: Path, rows: Sequence[Mapping[str, Any]]) -> None:
    """Sort rows deterministically by ``source_path`` and atomically replace ``tsv_path``."""
    tsv_path.parent.mkdir(parents=True, exist_ok=True)
    sorted_rows = sorted(
        rows,
        key=lambda r: (str(r.get("source_path", "")), str(r.get("Pending", "")), str(r.get("site_path", ""))),
    )
    out_lines = ["\t".join(HEADER)]
    for r in sorted_rows:
        out_lines.append("\t".join([
            _clean_cell(r.get("source_path", "")),
            _clean_cell(r.get("archive_urls", ""), multi_url=True),
            _clean_cell(r.get("site_path", ""), multi_url=True),
            _clean_cell(r.get("map_source", "")),
            _clean_cell(r.get("Pending", "")),
        ]))
    payload = "\n".join(out_lines) + "\n"
    fd, tmp_name = tempfile.mkstemp(
        prefix=f".{tsv_path.name}.{os.getpid()}.{threading.get_ident()}.",
        suffix=".tmp",
        dir=str(tsv_path.parent),
    )
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(payload)
            f.flush()
            os.fsync(f.fileno())
        os.chmod(tmp_name, 0o644)
        os.replace(tmp_name, tsv_path)
    except BaseException:
        try:
            os.unlink(tmp_name)
        except OSError:
            pass
        raise


def read_tsv(tsv_path: str | os.PathLike[str] | None = None) -> dict[str, Any]:
    """Read ``map.tsv`` and return ``{ok, header, rows}`` matching the legacy sheet contract."""
    path = Path(tsv_path) if tsv_path is not None else default_tsv_path()
    hdr, rows = _parse_tsv_unlocked(path)
    return {"ok": True, "header": hdr, "rows": rows, "path": str(path)}


def write_tsv(
    rows: Sequence[Mapping[str, Any]],
    *,
    tsv_path: str | os.PathLike[str] | None = None,
    normalize_source_paths: bool = False,
) -> dict[str, Any]:
    """Overwrite ``map.tsv`` atomically under an exclusive lock."""
    path = Path(tsv_path) if tsv_path is not None else default_tsv_path()
    normed = [
        _normalize_row(r) if normalize_source_paths else {col: _clean_cell(r.get(col, ""), multi_url=col in ("archive_urls", "site_path")) for col in HEADER}
        for r in rows
        if _clean_cell(r.get("source_path", "")) or _clean_cell(r.get("archive_urls", "")) or _clean_cell(r.get("site_path", ""))
    ]
    with _exclusive_lock(path):
        _write_tsv_atomic_unlocked(path, normed)
    return {"ok": True, "rows": len(normed), "path": str(path)}


def append_rows(
    rows: Sequence[Mapping[str, Any]],
    *,
    tsv_path: str | os.PathLike[str] | None = None,
    pending: str = "add",
    dry_run: bool = False,
) -> dict[str, Any]:
    """Concurrency-safe append of new rows to ``map.tsv`` (skips existing ``source_path`` keys)."""
    path = Path(tsv_path) if tsv_path is not None else default_tsv_path()
    incoming = [_normalize_row(r, default_pending=pending) for r in rows]
    with _exclusive_lock(path):
        _, cur_rows = _parse_tsv_unlocked(path)
        existing = {str(r.get("source_path", "")) for r in cur_rows}
        to_add: list[dict[str, str]] = []
        skipped = 0
        for r in incoming:
            sp = r["source_path"]
            if not sp or sp in existing:
                skipped += 1
                continue
            existing.add(sp)
            to_add.append(r)
        if not dry_run and to_add:
            _write_tsv_atomic_unlocked(path, cur_rows + to_add)
        total_rows = len(cur_rows) + len(to_add)
    return {
        "ok": True,
        "action": "appendRowsTsv",
        "added": len(to_add),
        "skipped": skipped,
        "sheetRows": total_rows + 1,
        "dry_run": dry_run,
        "path": str(path),
    }


def update_site_paths(
    updates: Mapping[str, str],
    *,
    tsv_path: str | os.PathLike[str] | None = None,
    dry_run: bool = False,
) -> dict[str, Any]:
    """Update ``site_path`` in-place for existing ``source_path`` rows under an exclusive lock."""
    path = Path(tsv_path) if tsv_path is not None else default_tsv_path()
    norm_updates = {get_catalog_source_path(k): _clean_cell(v, multi_url=True) for k, v in updates.items()}
    if not norm_updates:
        return {"ok": True, "updated": 0, "missing": [], "dry_run": dry_run}
    with _exclusive_lock(path):
        _, cur_rows = _parse_tsv_unlocked(path)
        seen: set[str] = set()
        updated = 0
        for r in cur_rows:
            sp = str(r.get("source_path", ""))
            if sp in norm_updates:
                seen.add(sp)
                new_url = norm_updates[sp]
                if str(r.get("site_path", "")) != new_url:
                    r["site_path"] = new_url
                    updated += 1
        missing = sorted(sp for sp in norm_updates if sp not in seen)
        if not dry_run and updated:
            _write_tsv_atomic_unlocked(path, cur_rows)
    return {"ok": True, "updated": updated, "missing": missing, "dry_run": dry_run, "path": str(path)}


def update_map_sources(
    replacements: Mapping[str, str],
    *,
    tsv_path: str | os.PathLike[str] | None = None,
    dry_run: bool = False,
) -> dict[str, Any]:
    """Replace ``map_source`` values in-place under an exclusive lock."""
    path = Path(tsv_path) if tsv_path is not None else default_tsv_path()
    if not replacements:
        return {"ok": True, "updated": 0, "dry_run": dry_run}
    with _exclusive_lock(path):
        _, cur_rows = _parse_tsv_unlocked(path)
        updated = 0
        for r in cur_rows:
            ms = str(r.get("map_source", ""))
            if ms in replacements and replacements[ms] != ms:
                r["map_source"] = _clean_cell(replacements[ms])
                updated += 1
        if not dry_run and updated:
            _write_tsv_atomic_unlocked(path, cur_rows)
    return {"ok": True, "updated": updated, "dry_run": dry_run, "path": str(path)}


def delete_rows_by_source_path(
    source_paths: Iterable[str],
    *,
    tsv_path: str | os.PathLike[str] | None = None,
    dry_run: bool = False,
) -> dict[str, Any]:
    """Delete rows matching ``source_paths`` under an exclusive lock."""
    path = Path(tsv_path) if tsv_path is not None else default_tsv_path()
    targets = {get_catalog_source_path(sp) for sp in source_paths}
    if not targets:
        return {"ok": True, "deleted": 0, "dry_run": dry_run}
    with _exclusive_lock(path):
        _, cur_rows = _parse_tsv_unlocked(path)
        kept = [r for r in cur_rows if str(r.get("source_path", "")) not in targets]
        deleted = len(cur_rows) - len(kept)
        if not dry_run and deleted:
            _write_tsv_atomic_unlocked(path, kept)
    return {"ok": True, "deleted": deleted, "dry_run": dry_run, "path": str(path)}


def clear_pending(
    *,
    tsv_path: str | os.PathLike[str] | None = None,
    dry_run: bool = False,
) -> dict[str, Any]:
    """Clear the ``Pending`` column on all rows under an exclusive lock."""
    path = Path(tsv_path) if tsv_path is not None else default_tsv_path()
    with _exclusive_lock(path):
        _, cur_rows = _parse_tsv_unlocked(path)
        cleared = 0
        for r in cur_rows:
            if str(r.get("Pending", "")).strip():
                r["Pending"] = ""
                cleared += 1
        if not dry_run and cleared:
            _write_tsv_atomic_unlocked(path, cur_rows)
    return {"ok": True, "cleared": cleared, "dry_run": dry_run, "path": str(path)}

"""Concurrency-safe local TSV catalog store backing pdf-lib/map.tsv.

Pure TSV parsing, normalization, sorting, and row operations delegate to Rust
(``doc_curation._core``); file locking and atomic replacement stay in Python.
"""
from __future__ import annotations

import contextlib
import fcntl
import os
import tempfile
import threading
from pathlib import Path
from typing import Any, Iterable, Iterator, Mapping, Sequence

from doc_curation import _core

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
    return _core.catalog_clean_cell("" if val is None else str(val), multi_url)


def _str_row(row: Mapping[str, Any]) -> dict[str, str]:
    return {str(k): ("" if v is None else str(v)) for k, v in row.items()}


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


def _read_text_unlocked(tsv_path: Path) -> str:
    return tsv_path.read_text(encoding="utf-8") if tsv_path.exists() else ""


def _write_payload_atomic_unlocked(tsv_path: Path, payload: str) -> None:
    tsv_path.parent.mkdir(parents=True, exist_ok=True)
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
    hdr, rows = _core.catalog_parse_tsv_text(_read_text_unlocked(path))
    return {"ok": True, "header": hdr, "rows": rows, "path": str(path)}


def write_tsv(
    rows: Sequence[Mapping[str, Any]],
    *,
    tsv_path: str | os.PathLike[str] | None = None,
    normalize_source_paths: bool = False,
) -> dict[str, Any]:
    """Overwrite ``map.tsv`` atomically under an exclusive lock."""
    path = Path(tsv_path) if tsv_path is not None else default_tsv_path()
    payload, count = _core.catalog_prepare_write_tsv(
        [_str_row(r) for r in rows], normalize_source_paths
    )
    with _exclusive_lock(path):
        _write_payload_atomic_unlocked(path, payload)
    return {"ok": True, "rows": count, "path": str(path)}


def append_rows(
    rows: Sequence[Mapping[str, Any]],
    *,
    tsv_path: str | os.PathLike[str] | None = None,
    pending: str = "add",
    dry_run: bool = False,
) -> dict[str, Any]:
    """Concurrency-safe append of new rows to ``map.tsv`` (skips existing ``source_path`` keys)."""
    path = Path(tsv_path) if tsv_path is not None else default_tsv_path()
    incoming = [_str_row(r) for r in rows]
    with _exclusive_lock(path):
        payload, added, skipped, total_rows = _core.catalog_append_rows_pure(
            _read_text_unlocked(path), incoming, pending
        )
        if not dry_run and payload is not None:
            _write_payload_atomic_unlocked(path, payload)
    return {
        "ok": True,
        "action": "appendRowsTsv",
        "added": added,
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
    if not updates:
        return {"ok": True, "updated": 0, "missing": [], "dry_run": dry_run}
    str_updates = {str(k): str(v) for k, v in updates.items()}
    with _exclusive_lock(path):
        payload, updated, missing = _core.catalog_update_site_paths_pure(
            _read_text_unlocked(path), str_updates
        )
        if not dry_run and payload is not None:
            _write_payload_atomic_unlocked(path, payload)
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
    str_reps = {str(k): str(v) for k, v in replacements.items()}
    with _exclusive_lock(path):
        payload, updated = _core.catalog_update_map_sources_pure(
            _read_text_unlocked(path), str_reps
        )
        if not dry_run and payload is not None:
            _write_payload_atomic_unlocked(path, payload)
    return {"ok": True, "updated": updated, "dry_run": dry_run, "path": str(path)}


def delete_rows_by_source_path(
    source_paths: Iterable[str],
    *,
    tsv_path: str | os.PathLike[str] | None = None,
    dry_run: bool = False,
) -> dict[str, Any]:
    """Delete rows matching ``source_paths`` under an exclusive lock."""
    path = Path(tsv_path) if tsv_path is not None else default_tsv_path()
    sp_list = [str(sp) for sp in source_paths]
    if not sp_list:
        return {"ok": True, "deleted": 0, "dry_run": dry_run}
    with _exclusive_lock(path):
        payload, deleted = _core.catalog_delete_rows_pure(
            _read_text_unlocked(path), sp_list
        )
        if not dry_run and payload is not None:
            _write_payload_atomic_unlocked(path, payload)
    return {"ok": True, "deleted": deleted, "dry_run": dry_run, "path": str(path)}


def clear_pending(
    *,
    tsv_path: str | os.PathLike[str] | None = None,
    dry_run: bool = False,
) -> dict[str, Any]:
    """Clear the ``Pending`` column on all rows under an exclusive lock."""
    path = Path(tsv_path) if tsv_path is not None else default_tsv_path()
    with _exclusive_lock(path):
        payload, cleared = _core.catalog_clear_pending_pure(_read_text_unlocked(path))
        if not dry_run and payload is not None:
            _write_payload_atomic_unlocked(path, payload)
    return {"ok": True, "cleared": cleared, "dry_run": dry_run, "path": str(path)}

"""Download documents/PDFs from a Telegram channel with dedupe and resume.

This module was promoted from a long-lived ad-hoc Granthamala channel
downloader. It handles the problems that surfaced there:

* channels that re-post the same file under several message ids
  (``--unique-by-size`` keeps only the newest id per exact size),
* files already present in a local library (``--dedupe-dir`` skips exact
  size matches, a very reliable duplicate signal for scanned PDFs),
* interrupted runs (a JSONL download log is used to resume),
* flaky Telegram transfers (stall watchdog + per-file retries, see
  :mod:`curation_utils.social.telegram`).

Usage::

    python -m doc_curation.scraping.telegram.channel_pdfs \\
        --chat -1003707039636 \\
        --out-dir /media/vvasuki/vData/tmp_granthamala \\
        --dedupe-dir /media/vvasuki/vData/text/granthasangrahaH \\
        --unique-by-size

Unlike :mod:`curation_utils.social.telegram`, which downloads the messages
matching a date/id filter, this module downloads a *deduplicated set of
documents by message id*, which is what backfilling an entire channel needs.
"""

from __future__ import annotations

import argparse
import asyncio
import json
import logging
import os
from pathlib import Path
import sys
import time
from typing import Any, Iterable, Mapping, Sequence

from curation_utils.social import telegram

logger = logging.getLogger(__name__)

DEFAULT_EXTENSIONS = (".pdf",)
BATCH_SIZE = 50


# ---------------------------------------------------------------------------
# Message index and selection (pure functions, unit-testable without network)
# ---------------------------------------------------------------------------


def load_message_index(path: str | os.PathLike[str]) -> list[dict[str, Any]]:
    """Load a cached message index (list of serialized messages)."""
    return json.loads(Path(path).read_text(encoding="utf-8"))


def save_message_index(messages: Sequence[Mapping[str, Any]], path: str | os.PathLike[str]) -> None:
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(list(messages), ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def fetch_message_index(
    chat: str,
    *,
    limit: int = 0,
    extensions: Sequence[str] = DEFAULT_EXTENSIONS,
    tokens_toml: str | None = None,
) -> list[dict[str, Any]]:
    """Fetch all document messages of a channel via Telethon."""
    return telegram.fetch_messages(
        chat,
        limit=limit,
        media_only=True,
        extensions=list(extensions),
        tokens_toml=tokens_toml,
    )


def _normalized_extensions(extensions: Sequence[str]) -> tuple[str, ...]:
    return tuple(e.lower() if e.startswith(".") else f".{e.lower()}" for e in extensions)


def _document_of(message: Mapping[str, Any]) -> Mapping[str, Any] | None:
    doc = message.get("document")
    return doc if isinstance(doc, Mapping) else None


def document_size(message: Mapping[str, Any]) -> int:
    doc = _document_of(message) or {}
    return int(doc.get("size_bytes") or 0)


def _matches_extensions(filename: str, extensions: Sequence[str]) -> bool:
    if not extensions:
        return True
    return Path(filename).suffix.lower() in _normalized_extensions(extensions)


def existing_sizes(
    dirs: Iterable[str | os.PathLike[str]],
    *,
    extensions: Sequence[str] = DEFAULT_EXTENSIONS,
) -> set[int]:
    """Collect exact byte sizes of local files, for size-based duplicate skipping."""
    sizes: set[int] = set()
    for root in dirs:
        root = Path(os.path.expanduser(str(root)))
        if not root.exists():
            logger.warning("dedupe dir does not exist: %s", root)
            continue
        for dirpath, _dirnames, filenames in os.walk(root):
            for filename in filenames:
                if filename.endswith(".part") or not _matches_extensions(filename, extensions):
                    continue
                try:
                    sizes.add((Path(dirpath) / filename).stat().st_size)
                except OSError:
                    continue
    return sizes


def parse_download_log(path: str | os.PathLike[str]) -> set[int]:
    """Return ids already recorded in a JSONL download log (tolerating garbage lines)."""
    path = Path(path)
    done: set[int] = set()
    if not path.exists():
        return done
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        try:
            done.add(int(json.loads(line)["id"]))
        except (ValueError, KeyError, TypeError):
            logger.warning("ignoring malformed download-log line: %r", line[:120])
    return done


def read_size_snapshot(path: str | os.PathLike[str]) -> set[int]:
    """Read a JSON size snapshot: either a list of sizes or a dict keyed by size.

    Useful when the dedupe library gets recompressed over time: capture the
    exact sizes *before* compression and keep passing the snapshot here.
    """
    data = json.loads(Path(path).read_text(encoding="utf-8"))
    if isinstance(data, dict):
        keys = data.keys()
    elif isinstance(data, list):
        keys = data
    else:
        raise ValueError(f"size snapshot must be a JSON list or dict, got {type(data).__name__}")
    sizes: set[int] = set()
    for key in keys:
        try:
            sizes.add(int(key))
        except (TypeError, ValueError):
            continue
    return sizes


def logged_sizes(path: str | os.PathLike[str]) -> set[int]:
    """Return sizes of files already downloaded according to the JSONL log."""
    path = Path(path)
    sizes: set[int] = set()
    if not path.exists():
        return sizes
    for line in path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        try:
            size = int(json.loads(line).get("size_bytes") or 0)
        except (ValueError, TypeError):
            continue
        if size > 0:
            sizes.add(size)
    return sizes


def select_pending(
    messages: Sequence[Mapping[str, Any]],
    *,
    extensions: Sequence[str] = DEFAULT_EXTENSIONS,
    skip_sizes: Iterable[int] = (),
    done_ids: Iterable[int] = (),
    unique_by_size: bool = False,
) -> list[dict[str, Any]]:
    """Select messages still to download, smallest-first.

    Args:
        messages: serialized Telegram messages (``fetch_messages`` format).
        extensions: filename extensions to keep.
        skip_sizes: exact sizes already present locally (dedupe).
        done_ids: message ids already downloaded.
        unique_by_size: when the channel re-posted a file under several ids,
            keep only the newest id per exact size.
    """
    done = {int(i) for i in done_ids}
    sizes = {int(s) for s in skip_sizes}
    rows: list[dict[str, Any]] = []
    for message in messages:
        doc = _document_of(message)
        if doc is None:
            continue
        if not _matches_extensions(str(doc.get("filename") or ""), extensions):
            continue
        if int(message["id"]) in done:
            continue
        if document_size(message) in sizes:
            continue
        rows.append(dict(message))
    if unique_by_size:
        newest_by_size: dict[int, dict[str, Any]] = {}
        for message in sorted(rows, key=lambda m: int(m["id"]), reverse=True):
            newest_by_size.setdefault(document_size(message), message)
        rows = list(newest_by_size.values())
    rows.sort(key=document_size)
    return rows


# ---------------------------------------------------------------------------
# Downloading
# ---------------------------------------------------------------------------


def _append_jsonl(path: Path, record: Mapping[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "a", encoding="utf-8") as handle:
        handle.write(json.dumps(dict(record), ensure_ascii=False) + "\n")


def _record_from_message(meta: Mapping[str, Any], doc: Mapping[str, Any], target: Path) -> dict[str, Any]:
    return {
        "id": int(meta["id"]),
        "filename": doc.get("filename", ""),
        "size_bytes": int(doc.get("size_bytes") or 0),
        "local_path": str(target),
        "caption": meta.get("text", ""),
        "date": meta.get("date", ""),
    }


async def _download_pending_async(
    creds: Mapping[str, Any],
    *,
    chat: str,
    pending: Sequence[Mapping[str, Any]],
    out_dir: Path,
    log_file: Path,
    failed_file: Path,
    retries: int = 4,
    stall_timeout: float = 120.0,
    file_timeout: float | None = 3600.0,
) -> dict[str, Any]:
    client = telegram._build_client(creds)
    await client.connect()
    summary: dict[str, Any] = {
        "queued": len(pending),
        "downloaded": 0,
        "failed": 0,
        "skipped_existing": 0,
        "bytes": 0,
        "items": [],
    }
    try:
        if not await client.is_user_authorized():
            raise RuntimeError(
                "Telegram session is not authorized yet. Run `python -m curation_utils.social.telegram auth` first."
            )
        entity = await telegram._resolve_entity(client, chat)

        for start in range(0, len(pending), BATCH_SIZE):
            batch = pending[start : start + BATCH_SIZE]
            tg_messages = await client.get_messages(entity, ids=[int(m["id"]) for m in batch])
            if tg_messages is None:
                tg_messages = [None] * len(batch)
            elif not isinstance(tg_messages, list):
                tg_messages = [tg_messages]
            for meta, tg_message in zip(batch, tg_messages):
                if tg_message is None:
                    summary["failed"] += 1
                    summary["items"].append({"id": int(meta["id"]), "status": "missing"})
                    _append_jsonl(failed_file, {"id": int(meta["id"]), "filename": (meta.get("document") or {}).get("filename", ""), "error": "message not found"})
                    continue
                doc_info = telegram.extract_document_info(tg_message)
                if not doc_info:
                    continue
                target, already_exists = telegram.plan_download_path(
                    out_dir,
                    doc_info["filename"],
                    int(tg_message.id),
                    expected_size=int(doc_info.get("size_bytes") or 0),
                )
                record = _record_from_message(meta, doc_info, target)
                if already_exists:
                    summary["skipped_existing"] += 1
                    record["status"] = "skipped_existing"
                    summary["items"].append(record)
                    _append_jsonl(log_file, record)
                    continue

                part = target.with_name(target.name + ".part")
                saved = None
                last_error = ""
                start_time = time.monotonic()
                for attempt in range(1, max(1, retries) + 1):
                    if part.exists():
                        part.unlink()
                    try:
                        if not client.is_connected():
                            await client.connect()
                        fresh = tg_message if attempt == 1 else await client.get_messages(entity, ids=tg_message.id)
                        saved = await telegram._download_media_with_watchdog(
                            client,
                            fresh,
                            part,
                            stall_timeout=stall_timeout,
                            file_timeout=file_timeout,
                        )
                        break
                    except Exception as exc:  # noqa: BLE001 - network/flood/stall errors are all retried
                        last_error = f"{type(exc).__name__}: {exc}"
                        flood_seconds = getattr(exc, "seconds", None)
                        wait = float(flood_seconds) + 2 if flood_seconds else 8.0 * attempt
                        print(f"Retry {attempt}/{retries} on [{meta['id']}] ({doc_info['filename']}): {last_error}", flush=True)
                        if attempt < retries:
                            await asyncio.sleep(wait)

                if saved and Path(saved).exists():
                    Path(saved).replace(target)
                    elapsed = time.monotonic() - start_time
                    size_mb = target.stat().st_size / 1024 ** 2
                    record["status"] = "downloaded"
                    record["size_bytes"] = target.stat().st_size
                    summary["downloaded"] += 1
                    summary["bytes"] += target.stat().st_size
                    _append_jsonl(log_file, record)
                    print(
                        f"[{meta['id']}] {target.name} ({size_mb:.1f} MiB, {elapsed:.1f}s, "
                        f"{size_mb / max(elapsed, 0.01):.2f} MiB/s)",
                        flush=True,
                    )
                    summary["items"].append(record)
                else:
                    if part.exists():
                        part.unlink()
                    record["status"] = "failed"
                    record["error"] = last_error
                    summary["failed"] += 1
                    _append_jsonl(failed_file, {"id": int(meta["id"]), "filename": doc_info["filename"], "error": last_error})
                    print(f"FAILED [{meta['id']}] {doc_info['filename']}: {last_error}", flush=True)
                    summary["items"].append(record)
    finally:
        await client.disconnect()
    return summary


def _dry_run_summary(pending: Sequence[Mapping[str, Any]], out_dir: Path) -> dict[str, Any]:
    """Plan a run using only a cached message index (no Telegram connection)."""
    summary: dict[str, Any] = {
        "queued": len(pending),
        "downloaded": 0,
        "failed": 0,
        "skipped_existing": 0,
        "bytes": 0,
        "items": [],
    }
    for meta in pending:
        doc = _document_of(meta) or {}
        target, already_exists = telegram.plan_download_path(
            out_dir,
            str(doc.get("filename") or ""),
            int(meta["id"]),
            expected_size=document_size(meta),
        )
        record = _record_from_message(meta, doc, target)
        if already_exists:
            record["status"] = "skipped_existing"
            summary["skipped_existing"] += 1
        else:
            record["status"] = "would_download"
            summary["bytes"] += document_size(meta)
        summary["items"].append(record)
    return summary


def download_channel_pdfs(
    chat: str,
    out_dir: str | os.PathLike[str],
    *,
    dedupe_dirs: Iterable[str | os.PathLike[str]] = (),
    dedupe_sizes_file: str | os.PathLike[str] | None = None,
    extensions: Sequence[str] = DEFAULT_EXTENSIONS,
    index_file: str | os.PathLike[str] | None = None,
    log_file: str | os.PathLike[str] | None = None,
    failed_file: str | os.PathLike[str] | None = None,
    unique_by_size: bool = False,
    limit: int = 0,
    retries: int = 4,
    stall_timeout: float = 120.0,
    file_timeout: float | None = 3600.0,
    dry_run: bool = False,
    tokens_toml: str | None = None,
    api_id: int | str | None = None,
    api_hash: int | str | None = None,
    session_file: str | None = None,
) -> dict[str, Any]:
    """Download all not-yet-present documents of a Telegram channel.

    Returns a summary dict with ``queued``, ``downloaded``, ``failed``,
    ``skipped_existing``, ``bytes`` and per-item ``items``.
    """
    out_dir = Path(os.path.expanduser(str(out_dir)))
    log_file = Path(log_file) if log_file else out_dir / "download_log.jsonl"
    failed_file = Path(failed_file) if failed_file else out_dir / "failed_ids.jsonl"
    if not dry_run:
        out_dir.mkdir(parents=True, exist_ok=True)

    if index_file and Path(index_file).exists():
        messages = load_message_index(index_file)
    else:
        messages = fetch_message_index(chat, extensions=extensions, tokens_toml=tokens_toml)
        if index_file:
            save_message_index(messages, index_file)

    sizes = existing_sizes(dedupe_dirs, extensions=extensions)
    sizes |= logged_sizes(log_file)
    if dedupe_sizes_file:
        sizes |= read_size_snapshot(dedupe_sizes_file)
    done_ids = parse_download_log(log_file)
    pending = select_pending(
        messages,
        extensions=extensions,
        skip_sizes=sizes,
        done_ids=done_ids,
        unique_by_size=unique_by_size,
    )
    if limit > 0:
        pending = pending[:limit]
    total_gib = sum(document_size(m) for m in pending) / 1024 ** 3
    print(
        f"Resuming: {len(done_ids)} already logged; queued {len(pending)} files "
        f"({total_gib:.2f} GiB) smallest-first.",
        flush=True,
    )

    if dry_run:
        return _dry_run_summary(pending, out_dir)

    creds = telegram.resolve_credentials(
        api_id=api_id,
        api_hash=api_hash,
        session_file=session_file,
        tokens_toml=tokens_toml,
    )
    return asyncio.run(
        _download_pending_async(
            creds,
            chat=chat,
            pending=pending,
            out_dir=out_dir,
            log_file=log_file,
            failed_file=failed_file,
            retries=retries,
            stall_timeout=stall_timeout,
            file_timeout=file_timeout,
        )
    )


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------


def _build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Download a Telegram channel's documents with dedupe, resume, and stall watchdog."
    )
    parser.add_argument("--chat", required=True, help="Channel title, @username, t.me URL, or numeric ID")
    parser.add_argument("--out-dir", required=True, help="Destination directory for downloaded files")
    parser.add_argument(
        "--dedupe-dir",
        action="append",
        default=[],
        help="Skip files whose exact byte size exists under this directory (repeatable)",
    )
    parser.add_argument(
        "--dedupe-sizes-file",
        default=None,
        help="JSON list/dict of byte sizes to skip (useful when the library gets recompressed after a size snapshot)",
    )
    parser.add_argument("--ext", default=".pdf", help="Comma-separated extensions to include (default: .pdf)")
    parser.add_argument("--index-file", default=None, help="Cached message-index JSON (fetched and saved if missing)")
    parser.add_argument("--log-file", default=None, help="JSONL download log for resume (default: OUT_DIR/download_log.jsonl)")
    parser.add_argument("--failed-file", default=None, help="JSONL failure log (default: OUT_DIR/failed_ids.jsonl)")
    parser.add_argument("--unique-by-size", action="store_true", help="Download only the newest message id per exact size")
    parser.add_argument("--limit", type=int, default=0, help="Max files to download this run (0 for all)")
    parser.add_argument("--retries", type=int, default=4, help="Attempts per file (default: 4)")
    parser.add_argument("--stall-timeout", type=float, default=120.0, help="Abort if no bytes arrive for N seconds")
    parser.add_argument("--file-timeout", type=float, default=3600.0, help="Absolute per-file timeout in seconds (0 to disable)")
    parser.add_argument("--dry-run", action="store_true", help="List pending files without downloading")
    parser.add_argument("--json", action="store_true", help="Print the summary as JSON")
    parser.add_argument("--tokens-toml", default=None, help="Path to tokens.toml")
    return parser


def main(argv: Sequence[str] | None = None) -> int:
    logging.basicConfig(level=logging.INFO, format="%(levelname)s:%(name)s:%(message)s")
    args = _build_parser().parse_args(argv)
    extensions = [e for e in args.ext.split(",") if e.strip()]
    summary = download_channel_pdfs(
        args.chat,
        args.out_dir,
        dedupe_dirs=args.dedupe_dir,
        dedupe_sizes_file=args.dedupe_sizes_file,
        extensions=extensions,
        index_file=args.index_file,
        log_file=args.log_file,
        failed_file=args.failed_file,
        unique_by_size=args.unique_by_size,
        limit=args.limit,
        retries=args.retries,
        stall_timeout=args.stall_timeout,
        file_timeout=args.file_timeout if args.file_timeout > 0 else None,
        dry_run=args.dry_run,
        tokens_toml=args.tokens_toml,
    )
    if args.json:
        print(json.dumps(summary, ensure_ascii=False, indent=2))
        return 0
    prefix = "DRY RUN — " if args.dry_run else ""
    print(
        f"{prefix}chat={args.chat} queued={summary['queued']} downloaded={summary['downloaded']} "
        f"failed={summary['failed']} skipped_existing={summary['skipped_existing']} "
        f"bytes={summary['bytes']}"
    )
    return 0 if summary["failed"] == 0 else 1


if __name__ == "__main__":
    sys.exit(main())

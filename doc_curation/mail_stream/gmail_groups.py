"""Gmail-API incremental archiver for subscribed Google Groups (thin Python shell).

Deduplication, header parsing, banner formatting, and file writing live in the Rust
`doc_curation._core` crate (`src/mail_stream/gmail_groups.rs`); Gmail API calls live
in `curation_utils.google.gmail` (also Rust-backed). This shell glues them together
and converts HTML bodies to Markdown via `doc_curation.ebook.pandoc_helper`.

Complements (does not replace) `doc_curation.mail_stream.google_groups` (Selenium):
only mail actually delivered to your Gmail inbox under an Each-email subscription
can be archived here (Digest/Abridged bundles are skipped by default with a warning).
"""

from __future__ import annotations

import argparse
import logging
import os
import re
from typing import Any, Mapping, Sequence

from curation_utils import file_helper
from curation_utils.google import gmail


_DIGEST_SUBJECT_RE = re.compile(
    r"^(?:\[[^\]]+\]\s*)?(?:digest for|abridged summary of)\b",
    re.IGNORECASE,
)


def is_digest_message(msg: Mapping[str, str]) -> bool:
    """Detect Google Groups Digest/Abridged bundled emails (not clean single messages)."""
    subj = (msg.get("subject") or "").strip()
    if _DIGEST_SUBJECT_RE.search(subj):
        return True
    from_hdr = (msg.get("from") or "").lower()
    if "noreply@googlegroups.com" in from_hdr and "digest" in subj.lower():
        return True
    return False


def _body_to_markdown(msg: Mapping[str, str]) -> str:
    body = msg.get("body") or ""
    fmt = (msg.get("body_format") or "").lower()
    if not body:
        return msg.get("snippet") or ""
    if fmt == "html":
        from doc_curation.ebook import pandoc_helper

        try:
            return pandoc_helper.get_md_with_pandoc(content_in=body, source_format="html")
        except Exception as exc:
            logging.warning("pandoc conversion failed (%s); keeping stripped text", exc)
            from bs4 import BeautifulSoup

            return BeautifulSoup(body, "html.parser").get_text("\n")
    return body


def build_group_query(group: str, *, after: str | None = None) -> str:
    """Build a Gmail search query matching messages delivered for `<group>@googlegroups.com`."""
    slug = group.strip().removesuffix("@googlegroups.com").removesuffix(".googlegroups.com")
    q = f"(list:{slug}.googlegroups.com OR list:{slug}@googlegroups.com)"
    if after:
        q = f"{q} after:{after.strip()}"
    return q


def archive_group_from_gmail(
    group: str,
    dest_dir: str | os.PathLike[str],
    *,
    after: str | None = None,
    max_threads: int | None = None,
    skip_digests: bool = True,
    dry_run: bool = False,
    service: Any = None,
    interactive: bool = True,
) -> dict[str, int]:
    """Incrementally archive Gmail-delivered messages for `group` into `dest_dir`."""
    from doc_curation import _core

    if service is None:
        service = gmail.build_service(interactive=interactive)

    dest = str(dest_dir)
    index = _core.gmail_groups_scan_archive_index(dest)
    query = build_group_query(group, after=after)
    threads = gmail.list_threads(service, query=query, max_results=max_threads)

    stats = {
        "threads_listed": len(threads),
        "threads_fetched": 0,
        "written": 0,
        "skipped_existing": 0,
        "skipped_digests": 0,
    }

    for thr in threads:
        tid = str(thr.get("id") or "").strip()
        if not tid:
            continue
        raw_msgs = gmail.get_thread_messages(service, tid, include_body=True)
        stats["threads_fetched"] += 1
        if not raw_msgs:
            continue

        # Fast-skip threads whose every message is already indexed before running pandoc.
        rfc_set = set(index["rfc_message_ids"])
        gid_set = set(index["gmail_ids"])
        if all(
            (m.get("message_id", "").strip() in rfc_set if m.get("message_id", "").strip() else False)
            or (m.get("id", "").strip() in gid_set if m.get("id", "").strip() else False)
            for m in raw_msgs
        ):
            stats["skipped_existing"] += len(raw_msgs)
            continue

        prepared: list[dict[str, str]] = []
        file_stems: list[str] = []
        subj_for_dir = ""
        for idx_in_thr, m in enumerate(raw_msgs):
            if skip_digests and is_digest_message(m):
                stats["skipped_digests"] += 1
                continue
            if not subj_for_dir:
                subj_for_dir = _core.gmail_groups_clean_subject_for_dir(m.get("subject") or "")
            author_display, _ = _core.gmail_groups_parse_from_header(m.get("from") or "")
            stem = file_helper.get_storage_name(f"{idx_in_thr:03d} {author_display}")
            file_stems.append(stem)
            prepared.append(
                {
                    "id": m.get("id", ""),
                    "threadId": m.get("threadId", tid),
                    "from": m.get("from", ""),
                    "subject": m.get("subject", ""),
                    "date": m.get("date", ""),
                    "message_id": m.get("message_id", ""),
                    "body_md": _body_to_markdown(m),
                }
            )

        if not prepared:
            continue

        thread_subdir = f"{file_helper.get_storage_name(subj_for_dir)}__{tid[:2]}"
        rep = _core.gmail_groups_write_thread(
            dest,
            prepared,
            thread_subdir,
            file_stems,
            index,
            dry_run=dry_run,
        )
        stats["written"] += int(rep["written"])
        stats["skipped_existing"] += int(rep["skipped"])

    return stats


def _build_parser() -> argparse.ArgumentParser:
    p = argparse.ArgumentParser(description="Incrementally archive a Google Group from Gmail API.")
    p.add_argument("--group", required=True, help="Group slug or email (e.g. sanskrit-programmers)")
    p.add_argument("--dest-dir", required=True, help="Archive root directory")
    p.add_argument("--after", default=None, help="Gmail date filter YYYY/MM/DD (or YYYY-MM-DD)")
    p.add_argument("--max-threads", type=int, default=None, help="Maximum Gmail threads to scan")
    p.add_argument("--include-digests", action="store_true", help="Do not skip Digest/Abridged messages")
    p.add_argument("--dry-run", action="store_true", help="Scan and convert without writing files")
    p.add_argument("--no-interactive", action="store_true", help="Fail instead of opening browser OAuth")
    return p


def main(argv: Sequence[str] | None = None) -> int:
    logging.basicConfig(level=logging.INFO, format="%(levelname)s:%(message)s")
    args = _build_parser().parse_args(argv)
    stats = archive_group_from_gmail(
        group=args.group,
        dest_dir=args.dest_dir,
        after=args.after,
        max_threads=args.max_threads,
        skip_digests=not args.include_digests,
        dry_run=args.dry_run,
        interactive=not args.no_interactive,
    )
    print(stats)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

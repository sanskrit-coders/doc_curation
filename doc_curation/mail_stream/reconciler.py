"""Reconcile archived Markdown mail-stream threads against Gmail and build reply manifests.

Pure parsing/reconciliation cores are ported to Rust (`doc_curation._core`); this
module is a thin Python shell preserving the public API. Gmail message building/
sending remains Python glue via `curation_utils.google.gmail`.
"""

from __future__ import annotations

import datetime as dt
from email.utils import parsedate_to_datetime
import json
import os
from pathlib import Path
import re
from typing import Mapping, Sequence

try:
    from curation_utils.google import gmail
except ImportError:
    gmail = None

from doc_curation._core import (
    reconciler_strip_archive_boilerplate as _strip_archive_boilerplate,
    reconciler_scan_archive_threads as _scan_archive_threads,
    reconciler_match_gmail_thread as _match_gmail_thread,
    reconciler_make_draft_slug as _make_draft_slug,
)



def strip_archive_boilerplate(md_text: str) -> str:
    """Remove Hugo TOML frontmatter and `[[... [Source](...)]]` banners before text matching."""
    return _strip_archive_boilerplate(md_text or "")


def scan_archive_threads(
    archive_root: str | os.PathLike[str],
    *,
    author_substring: str | None = None,
) -> list[dict]:
    """Scan a `YYYY/MM/DD/<slug>` mail-stream archive directory into structured thread metadata."""
    return _scan_archive_threads(str(archive_root), author_substring)


def match_gmail_thread(
    local_thread: Mapping[str, object],
    gmail_threads: Sequence[Mapping[str, object]],
    *,
    max_date_diff_days: int = 14,
) -> dict | None:
    """Match one archived thread against Gmail thread summaries using snippet overlap & date."""
    return _match_gmail_thread(dict(local_thread), list(gmail_threads), max_date_diff_days)


def make_draft_slug(rel: str) -> str:
    return _make_draft_slug(rel)


def build_reply_manifest(
    researched_items: Sequence[Mapping[str, object]],
    gmail_threads_by_rel: Mapping[str, Mapping[str, object]],
    *,
    drafts_dir: str | os.PathLike[str],
    llm_name: str,
    prompt: str,
    default_to: str,
    preferred_recipient: str | None = None,
    include_review_header: bool = True,
    optional_duplicate_notes: Mapping[str, str] | None = None,
    excluded_groups: Sequence[str] = ("bvparishat",),
) -> dict:
    """Validate and write attributed reply drafts and return a `send_manifest.json` dict.

    Validates every `ANSWER` item with `curation_utils.google.gmail.build_message_payload`
    without sending any live emails. Compatible with `curation_utils.google.gmail.send_manifest`.
    """
    if gmail is None:
        raise ImportError(
            "curation_utils>=0.2.12 with google.gmail is required to build reply manifests"
        )
    out_dir = Path(drafts_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    dup_notes = optional_duplicate_notes or {}
    preferred = preferred_recipient or default_to.split("@")[0]

    sorted_items = sorted(researched_items, key=lambda x: str(x.get("rel", "")))
    drafts: list[dict] = []
    optional_dups: list[dict] = []
    already_answered: list[dict] = []
    skips: list[dict] = []
    draft_num = 0

    for item in sorted_items:
        rel = str(item["rel"])
        verdict = str(item.get("verdict", "")).upper()
        if verdict == "ALREADY_ANSWERED":
            already_answered.append(
                {
                    "rel": rel,
                    "subject": str(item.get("subject", "")),
                    "reason": str(item.get("skip_reason", "")),
                }
            )
            continue
        if verdict != "ANSWER":
            skips.append(
                {
                    "rel": rel,
                    "subject": str(item.get("subject", "")),
                    "reason": str(item.get("skip_reason", "")),
                }
            )
            continue

        ginfo = gmail_threads_by_rel.get(rel)
        if not ginfo or not ginfo.get("messages"):
            raise RuntimeError(f"Missing Gmail thread metadata for ANSWER item: {rel}")
        msgs = list(ginfo["messages"])  # type: ignore[arg-type]
        parent_msg, had_later_offlist = gmail.pick_reply_parent(
            msgs, preferred_recipient=preferred
        )
        all_groups_raw = gmail.extract_group_addresses(msgs, exclude_substrings=())
        excludes = tuple(x.lower() for x in excluded_groups if x)
        stripped_excluded = any(
            any(ex in g.lower() for ex in excludes) for g in all_groups_raw
        )
        other_groups = [
            g
            for g in gmail.extract_group_addresses(msgs, exclude_substrings=excluded_groups)
            if preferred.lower() not in g.lower()
        ]

        raw_body = str(item.get("draft_body") or "").strip()
        if not raw_body:
            raise RuntimeError(f"Empty draft_body for ANSWER item: {rel}")
        body = raw_body
        if include_review_header:
            body = gmail.prepend_review_header(
                body,
                confidence=str(item.get("confidence", "")),
                open_question=str(item.get("open_question", "")),
            )
        attributed_body = gmail.prepend_agent_attribution(body, llm_name=llm_name, prompt=prompt)

        subject = gmail.normalize_reply_subject(
            str(parent_msg.get("subject") or item.get("subject") or "")
        )
        reply_to = {
            "threadId": str(ginfo["threadId"]),
            "message_id": str(parent_msg.get("message_id", "")),
            "references": str(parent_msg.get("references", "")),
            "subject": str(parent_msg.get("subject", "")),
        }
        email_msg, payload = gmail.build_message_payload(
            to=default_to,
            subject=subject,
            body=attributed_body,
            reply_to=reply_to,
            markdown_html=True,
        )

        is_dup = rel in dup_notes
        if is_dup:
            draft_id = f"DUP{len(optional_dups) + 1:02d}"
        else:
            draft_num += 1
            draft_id = f"D{draft_num:02d}"

        draft_file = out_dir / f"{draft_id}_{make_draft_slug(rel)}.md"
        draft_file.write_text(attributed_body + "\n", encoding="utf-8")

        rec = {
            "id": draft_id,
            "rel": rel,
            "threadId": str(ginfo["threadId"]),
            "n_gmail_msgs": len(msgs),
            "to": default_to,
            "other_groups": other_groups,
            "stripped_excluded_groups": stripped_excluded,
            "had_later_offlist_msg": had_later_offlist,
            "subject": subject,
            "in_reply_to": str(parent_msg.get("message_id", "")),
            "references": str(email_msg.get("References", "")),
            "confidence": str(item.get("confidence", "")),
            "open_question": str(item.get("open_question", "")),
            "body_file": str(draft_file),
            "raw_bytes": len(payload["raw"]),
            "duplicate_note": dup_notes.get(rel),
        }
        if is_dup:
            optional_dups.append(rec)
        else:
            drafts.append(rec)

    return {
        "llm_name": llm_name,
        "prompt": prompt,
        "default_to": default_to,
        "counts": {
            "researched": len(sorted_items),
            "drafts_ready": len(drafts),
            "optional_duplicates": len(optional_dups),
            "already_answered": len(already_answered),
            "skipped": len(skips),
        },
        "drafts": drafts,
        "optional_duplicates": optional_dups,
        "already_answered": already_answered,
        "skips": skips,
    }


def save_manifest(manifest: Mapping[str, object], path: str | os.PathLike[str]) -> Path:
    from doc_curation import _core
    return Path(_core.reconciler_save_manifest(dict(manifest), str(path)))


def render_drafts_markdown(
    manifest: Mapping[str, object],
    *,
    sent_log: Mapping[str, Mapping[str, object]] | None = None,
    archive_root: str | os.PathLike[str] | None = None,
    title: str = "Mail-Stream Reply Drafts",
) -> str:
    """Render all drafts (including already-sent ones) as proper Markdown in `<details open>` blocks."""
    from doc_curation import _core
    return _core.reconciler_render_drafts_markdown(
        dict(manifest),
        sent_log=dict(sent_log) if sent_log is not None else None,
        archive_root=str(archive_root) if archive_root is not None else None,
        title=title,
    )

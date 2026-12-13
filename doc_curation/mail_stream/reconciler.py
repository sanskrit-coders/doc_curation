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

try:
    from doc_curation._core import (
        reconciler_strip_archive_boilerplate as _strip_archive_boilerplate,
        reconciler_scan_archive_threads as _scan_archive_threads,
        reconciler_match_gmail_thread as _match_gmail_thread,
        reconciler_make_draft_slug as _make_draft_slug,
        reconciler_save_manifest as _save_manifest,
        reconciler_render_drafts_markdown as _render_drafts_markdown,
    )
except Exception:
    _strip_archive_boilerplate = None
    _scan_archive_threads = None
    _match_gmail_thread = None
    _make_draft_slug = None
    _save_manifest = None
    _render_drafts_markdown = None

_FRONTMATTER_RE = re.compile(r"^\+\+\+\s*\n.*?\n\+\+\+\s*\n", re.DOTALL)
_SOURCE_LINE_RE = re.compile(r"^\[\[.*?\[Source\]\(https?://.*?\)\]\]\s*$", re.MULTILINE)
_DATE_DIR_RE = re.compile(r"^(\d{4})/(\d{2})/(\d{2})/")
_IMAGE_RE = re.compile(r"!\[[^\]]*\]\([^)]+\)|image\.png|<img\b", re.IGNORECASE)


def strip_archive_boilerplate(md_text: str) -> str:
    """Remove Hugo TOML frontmatter and `[[... [Source](...)]]` banners before text matching."""
    if _strip_archive_boilerplate is not None:
        return _strip_archive_boilerplate(md_text or "")
    cleaned = _FRONTMATTER_RE.sub("", md_text or "", count=1)
    cleaned = _SOURCE_LINE_RE.sub("", cleaned)
    return cleaned.strip()


def scan_archive_threads(
    archive_root: str | os.PathLike[str],
    *,
    author_substring: str | None = None,
) -> list[dict]:
    """Scan a `YYYY/MM/DD/<slug>` mail-stream archive directory into structured thread metadata."""
    if _scan_archive_threads is not None:
        return _scan_archive_threads(str(archive_root), author_substring)
    root = Path(archive_root)
    threads: list[dict] = []
    for dirpath, _dirnames, filenames in os.walk(root):
        md_files = sorted(
            f for f in filenames if f.endswith(".md") and f != "_index.md"
        )
        if not md_files:
            continue
        rel = Path(dirpath).relative_to(root).as_posix()
        date_match = _DATE_DIR_RE.match(rel)
        if not date_match:
            continue
        date_str = f"{date_match.group(1)}-{date_match.group(2)}-{date_match.group(3)}"
        messages = []
        has_author = author_substring is None
        has_image = False
        for fname in md_files:
            raw = (Path(dirpath) / fname).read_text(encoding="utf-8", errors="ignore")
            cleaned = strip_archive_boilerplate(raw)
            if author_substring and (
                author_substring.lower() in fname.lower()
                or author_substring.lower() in raw[:500].lower()
            ):
                has_author = True
            if _IMAGE_RE.search(cleaned):
                has_image = True
            messages.append(
                {
                    "file": fname,
                    "snippet": " ".join(cleaned.split())[:240],
                }
            )
        if not has_author:
            continue
        threads.append(
            {
                "rel": rel,
                "date": date_str,
                "n_local_msgs": len(md_files),
                "has_image": has_image,
                "messages": messages,
            }
        )
    threads.sort(key=lambda x: x["rel"])
    return threads


def _normalize_for_match(text: str) -> str:
    return re.sub(r"[\s\W_]+", "", (text or "").lower())


def match_gmail_thread(
    local_thread: Mapping[str, object],
    gmail_threads: Sequence[Mapping[str, object]],
    *,
    max_date_diff_days: int = 14,
) -> dict | None:
    """Match one archived thread against Gmail thread summaries using snippet overlap & date."""
    if _match_gmail_thread is not None:
        return _match_gmail_thread(dict(local_thread), list(gmail_threads), max_date_diff_days)
    local_msgs = local_thread.get("messages") or ()
    if not local_msgs:
        return None
    local_snips = [_normalize_for_match(str(m.get("snippet", ""))) for m in local_msgs]
    local_snips = [s for s in local_snips if len(s) >= 12]
    if not local_snips:
        return None

    local_date = None
    if local_thread.get("date"):
        try:
            local_date = dt.date.fromisoformat(str(local_thread["date"]))
        except ValueError:
            local_date = None

    best_score = 0
    best_thread: dict | None = None
    for gthread in gmail_threads:
        gsnip = _normalize_for_match(str(gthread.get("snippet", "")))
        if len(gsnip) < 12:
            continue
        # Check prefix/substring overlap across local message snippets
        score = 0
        for ls in local_snips:
            probe = gsnip[:40]
            if probe in ls or ls[:40] in gsnip:
                score = max(score, min(len(probe), len(ls)))
        if score == 0:
            continue
        # Optional date proximity guard when Gmail thread includes message dates
        gmsgs = gthread.get("messages") or ()
        if local_date and gmsgs:
            first_date_raw = str(gmsgs[0].get("date", ""))
            if first_date_raw:
                try:
                    gdate = parsedate_to_datetime(first_date_raw).date()
                    if abs((gdate - local_date).days) > max_date_diff_days:
                        continue
                except (TypeError, ValueError):
                    pass
        if score > best_score:
            best_score = score
            best_thread = dict(gthread)
    return best_thread


def make_draft_slug(rel: str) -> str:
    if _make_draft_slug is not None:
        return _make_draft_slug(rel)
    parts = rel.split("/")
    date_part = "".join(parts[:3]) if len(parts) >= 3 else "00000000"
    tail = parts[-1] if parts else "thread"
    tail = re.sub(r"[^A-Za-z0-9_-]+", "_", tail)[:48].strip("_")
    return f"{date_part}_{tail}"
    return f"{date_part}_{tail}"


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
    dest = Path(path)
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(json.dumps(manifest, ensure_ascii=False, indent=2), encoding="utf-8")
    return dest


def render_drafts_markdown(
    manifest: Mapping[str, object],
    *,
    sent_log: Mapping[str, Mapping[str, object]] | None = None,
    archive_root: str | os.PathLike[str] | None = None,
    title: str = "Mail-Stream Reply Drafts",
) -> str:
    """Render all drafts (including already-sent ones) as proper Markdown in `<details open>` blocks."""
    sent = sent_log or {}
    root = Path(archive_root) if archive_root else None
    drafts = list(manifest.get("drafts") or ())
    opt_dups = list(manifest.get("optional_duplicates") or ())
    skips = list(manifest.get("skips") or ())
    already = list(manifest.get("already_answered") or ())

    sent_count = sum(1 for d in drafts if str(d.get("id")) in sent)
    lines: list[str] = [
        f"# {title}",
        "",
        f"- **Total drafts:** {len(drafts)} (**{sent_count} sent**, **{len(drafts) - sent_count} remaining**) | "
        f"**Optional duplicates:** {len(opt_dups)} | **Skipped:** {len(skips)}",
        "- **Email format for sends:** Gmail HTML (`font-size: large`) rendered from Markdown + plain-text fallback.",
        "",
    ]

    def _append_draft_block(d: Mapping[str, object]) -> None:
        did = str(d["id"])
        is_sent = did in sent
        badge = "SENT" if is_sent else "READY"
        subj = str(d.get("subject", ""))
        rel = str(d.get("rel", ""))
        body_path = Path(str(d["body_file"])) if d.get("body_file") else None
        body_text = (
            body_path.read_text(encoding="utf-8").strip()
            if body_path and body_path.exists()
            else str(d.get("attributed_body") or "").strip()
        )
        other_groups = list(d.get("other_groups") or ())
        cc_note = f" | **Cross-posted groups:** `{', '.join(other_groups)}`" if other_groups else ""
        sent_note = ""
        if is_sent:
            sinfo = sent[did]
            sent_note = f" | **Sent:** `{sinfo.get('sent_at', '')}` (Gmail `id={sinfo.get('gmail_id', '')}`)"
        local_link = (
            f"[{rel}](file://{root / rel})" if root else f"`{rel}`"
        )
        draft_link = (
            f" | **Draft file:** [{body_path.name}](file://{body_path})"
            if body_path
            else ""
        )

        lines.append(f"### <a id=\"{did.lower()}\"></a>{did} `[{badge}]` — {subj}")
        lines.append("")
        lines.append(
            f"- **Thread:** {local_link}{draft_link}\n"
            f"- **To:** `{d.get('to', '')}`{cc_note} | **Gmail `threadId`:** `{d.get('threadId', '')}`"
            f" | **In-Reply-To:** `{d.get('in_reply_to', '')}`{sent_note}"
        )
        if d.get("duplicate_note"):
            lines.append(f"- **Duplicate note:** {d['duplicate_note']}")
        lines.append("")
        lines.append(f"<details open><summary><b>{did} [{badge}] — {subj}</b></summary>")
        lines.append("")
        lines.append(body_text)
        lines.append("")
        lines.append("</details>")
        lines.append("")

    lines.append("## Draft Replies")
    lines.append("")
    for d in drafts:
        _append_draft_block(d)

    if opt_dups:
        lines.append("---")
        lines.append("")
        lines.append("## Optional Duplicate Drafts (Not Queued by Default)")
        lines.append("")
        for d in opt_dups:
            _append_draft_block(d)

    if skips:
        lines.append("---")
        lines.append("")
        lines.append(f"## Skipped Threads ({len(skips)})")
        lines.append("")
        lines.append("| # | Thread | Subject | Reason |")
        lines.append("|---|---|---|---|")
        for idx, s in enumerate(skips, 1):
            rel = str(s.get("rel", ""))
            tlink = f"[{rel}](file://{root / rel})" if root else f"`{rel}`"
            subj_esc = str(s.get("subject", "")).replace("|", "\\|")
            rsn_esc = str(s.get("reason") or s.get("skip_reason") or "").replace("|", "\\|").replace("\n", " ")
            lines.append(f"| S{idx:02d} | {tlink} | {subj_esc} | {rsn_esc} |")
        lines.append("")

    if already:
        lines.append(f"## Already Resolved Threads ({len(already)})")
        lines.append("")
        lines.append("| Thread | Subject | Note |")
        lines.append("|---|---|---|")
        for a in already:
            rel = str(a.get("rel", ""))
            tlink = f"[{rel}](file://{root / rel})" if root else f"`{rel}`"
            subj_esc = str(a.get("subject", "")).replace("|", "\\|")
            rsn_esc = str(a.get("reason") or a.get("skip_reason") or "").replace("|", "\\|").replace("\n", " ")
            lines.append(f"| {tlink} | {subj_esc} | {rsn_esc} |")
        lines.append("")

    return "\n".join(lines)

from pathlib import Path

from doc_curation.mail_stream import gmail_groups, reconciler


class _FakeGmailService:
    pass


def test_build_group_query_and_digest_detection():
    assert (
        gmail_groups.build_group_query("advaitin@googlegroups.com", after="2026/01/01")
        == "(list:advaitin.googlegroups.com OR list:advaitin@googlegroups.com) after:2026/01/01"
    )
    assert gmail_groups.is_digest_message({"subject": "[advaitin] Digest for advaitin@googlegroups.com - 3 updates"})
    assert not gmail_groups.is_digest_message({"subject": "Re: Vedanta question", "from": "Scholar <s@example.com>"})


def test_archive_group_from_gmail_writes_dedupes_and_skips_digests(tmp_path, monkeypatch):
    threads_payload = [
        {"id": "thr_plain"},
        {"id": "thr_digest"},
    ]
    messages_by_thread = {
        "thr_plain": [
            {
                "id": "gid_1",
                "threadId": "thr_plain",
                "from": '"Sri Rama" <rama@example.org>',
                "subject": "Sutra Bhashya",
                "date": "Tue, 15 Dec 2026 04:00:00 +0000",
                "message_id": "<msg1@example.org>",
                "body": "नमस्ते\n\nDiscussion text.",
                "body_format": "plain",
            },
            {
                "id": "gid_2",
                "threadId": "thr_plain",
                "from": "Sita <sita@example.org>",
                "subject": "Re: Sutra Bhashya",
                "date": "Tue, 15 Dec 2026 05:30:00 +0000",
                "message_id": "<msg2@example.org>",
                "body": "<p>Reply paragraph.</p>",
                "body_format": "html",
            },
        ],
        "thr_digest": [
            {
                "id": "gid_dig",
                "threadId": "thr_digest",
                "from": "noreply@googlegroups.com",
                "subject": "Digest for advaitin@googlegroups.com - 5 updates",
                "date": "Tue, 15 Dec 2026 06:00:00 +0000",
                "message_id": "<dig@googlegroups.com>",
                "body": "bundled digest",
                "body_format": "plain",
            }
        ],
    }

    monkeypatch.setattr(gmail_groups.gmail, "list_threads", lambda svc, query, max_results=None: threads_payload)
    monkeypatch.setattr(
        gmail_groups.gmail,
        "get_thread_messages",
        lambda svc, tid, include_body=False: messages_by_thread[tid] if include_body else [],
    )
    monkeypatch.setattr(
        "doc_curation.ebook.pandoc_helper.get_md_with_pandoc",
        lambda content_in, source_format="html": "Reply paragraph.\n",
    )

    stats1 = gmail_groups.archive_group_from_gmail(
        "advaitin",
        tmp_path,
        service=_FakeGmailService(),
    )
    assert stats1 == {
        "threads_listed": 2,
        "threads_fetched": 2,
        "written": 2,
        "skipped_existing": 0,
        "skipped_digests": 1,
    }

    written = sorted(tmp_path.rglob("*.md"))
    assert len(written) == 2
    assert "2026/12/15/" in str(written[0])
    # Compatible with reconciler thread scanner
    scanned = reconciler.scan_archive_threads(tmp_path)
    assert len(scanned) == 1
    assert scanned[0]["n_local_msgs"] == 2
    assert "Discussion text." in scanned[0]["messages"][0]["snippet"]

    # Second run skips both already-archived messages (and digest) without duplicating files.
    stats2 = gmail_groups.archive_group_from_gmail(
        "advaitin",
        tmp_path,
        service=_FakeGmailService(),
    )
    assert stats2["written"] == 0
    assert stats2["skipped_existing"] == 2
    assert len(list(tmp_path.rglob("*.md"))) == 2

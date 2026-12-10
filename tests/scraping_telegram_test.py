"""Tests for the promoted Telegram channel PDF downloader."""

import json
from pathlib import Path

from doc_curation.scraping.telegram import channel_pdfs


def _msg(mid, filename="book.pdf", size=100, date="2026-01-01T00:00:00+00:00", text=""):
    return {
        "id": mid,
        "date": date,
        "text": text,
        "document": {"filename": filename, "mime_type": "application/pdf", "size_bytes": size},
    }


def test_parse_download_log_tolerates_garbage(tmp_path):
    log = tmp_path / "download_log.jsonl"
    log.write_text(
        '{"id": 5, "filename": "a.pdf"}\n'
        "not json\n"
        '{"filename": "missing-id.pdf"}\n'
        '\n'
        '{"id": "7"}\n',
        encoding="utf-8",
    )
    assert channel_pdfs.parse_download_log(log) == {5, 7}
    assert channel_pdfs.parse_download_log(tmp_path / "does-not-exist.jsonl") == set()


def test_existing_sizes_walks_and_skips_part_files(tmp_path):
    (tmp_path / "sub").mkdir()
    (tmp_path / "a.pdf").write_bytes(b"x" * 123)
    (tmp_path / "sub" / "b.PDF").write_bytes(b"y" * 456)
    (tmp_path / "c.txt").write_bytes(b"z" * 789)
    (tmp_path / "d.pdf.part").write_bytes(b"w" * 11)
    assert channel_pdfs.existing_sizes([tmp_path]) == {123, 456}


def test_select_pending_filters_done_sizes_and_extensions():
    messages = [
        _msg(10, "small.pdf", 100),
        _msg(11, "already.pdf", 200),
        _msg(12, "cover.jpg", 300),
        _msg(13, "done.pdf", 400),
    ]
    pending = channel_pdfs.select_pending(
        messages,
        skip_sizes={200},
        done_ids={13},
    )
    assert [m["id"] for m in pending] == [10]


def test_select_pending_unique_by_size_keeps_newest_then_sorts_smallest_first():
    messages = [
        _msg(30, "dup-old-id.pdf", 100),
        _msg(31, "dup.pdf", 100),
        _msg(32, "big.pdf", 500),
    ]
    pending = channel_pdfs.select_pending(messages, unique_by_size=True)
    assert [(m["id"], m["document"]["size_bytes"]) for m in pending] == [(31, 100), (32, 500)]


def test_save_and_load_message_index_roundtrip(tmp_path):
    index = tmp_path / "idx" / "msgs.json"
    messages = [_msg(1, "a.pdf", 10), _msg(2, "b.pdf", 20)]
    channel_pdfs.save_message_index(messages, index)
    assert channel_pdfs.load_message_index(index) == messages


class _FakeFile:
    def __init__(self, name, size):
        self.name = name
        self.mime_type = "application/pdf"
        self.size = size
        self.ext = ".pdf"


class _FakeMessage:
    def __init__(self, mid, filename, size):
        self.id = mid
        self.document = _FakeFile(filename, size)
        self.file = self.document
        self.raw_text = ""
        self.message = ""


class _FakeClient:
    def __init__(self, fail_ids=()):
        self.fail_ids = set(fail_ids)
        self.downloaded = []

    def is_connected(self):
        return True

    async def connect(self):
        pass

    async def disconnect(self):
        pass

    async def is_user_authorized(self):
        return True

    async def get_messages(self, entity, ids):
        if isinstance(ids, int):
            return _FakeMessage(ids, f"file-{ids}.pdf", 10)
        return [_FakeMessage(i, f"file-{i}.pdf", 10) for i in ids]

    async def get_entity(self, chat):
        return type("_Entity", (), {"id": -100123, "title": "Test channel"})()

    async def download_media(self, msg, file, progress_callback=None):
        if msg.id in self.fail_ids:
            raise RuntimeError("simulated download failure")
        Path(file).write_bytes(b"P" * 10)
        if progress_callback:
            progress_callback(10, 10)
        return file


def test_download_channel_pdfs_writes_log_and_records_failures(tmp_path, monkeypatch):
    import asyncio
    from curation_utils.social import telegram

    index = tmp_path / "msgs.json"
    channel_pdfs.save_message_index([_msg(1, "file-1.pdf", 10), _msg(2, "file-2.pdf", 10)], index)

    fake = _FakeClient(fail_ids={2})
    monkeypatch.setattr(telegram, "_build_client", lambda creds: fake)
    monkeypatch.setattr(telegram, "resolve_credentials", lambda **kwargs: {})
    monkeypatch.setattr(asyncio, "sleep", _noop_sleep)

    out = tmp_path / "out"
    summary = channel_pdfs.download_channel_pdfs(
        "-100123",
        out,
        index_file=index,
        retries=2,
        stall_timeout=5,
    )
    assert summary["downloaded"] == 1
    assert summary["failed"] == 1
    log_rows = [json.loads(line) for line in (out / "download_log.jsonl").read_text().splitlines()]
    assert [row["id"] for row in log_rows] == [1]
    failed_rows = [json.loads(line) for line in (out / "failed_ids.jsonl").read_text().splitlines()]
    assert failed_rows[0]["id"] == 2
    assert failed_rows[0]["error"].startswith("RuntimeError")


async def _noop_sleep(seconds):
    return None


def test_dry_run_does_not_connect_and_reports_queued_bytes(tmp_path, monkeypatch):
    from curation_utils.social import telegram

    def _boom(*args, **kwargs):
        raise AssertionError("dry-run must not connect to Telegram")

    monkeypatch.setattr(telegram, "_build_client", _boom)
    monkeypatch.setattr(telegram, "resolve_credentials", _boom)

    index = tmp_path / "msgs.json"
    channel_pdfs.save_message_index([_msg(1, "file-1.pdf", 10), _msg(2, "file-2.pdf", 20)], index)
    summary = channel_pdfs.download_channel_pdfs("-100123", tmp_path / "out", index_file=index, dry_run=True)
    assert summary["queued"] == 2
    assert summary["downloaded"] == 0
    assert summary["bytes"] == 30
    assert [item["status"] for item in summary["items"]] == ["would_download", "would_download"]


def test_read_size_snapshot_accepts_list_and_dict(tmp_path):
    lst = tmp_path / "sizes_list.json"
    lst.write_text('["100", 200]', encoding="utf-8")
    assert channel_pdfs.read_size_snapshot(lst) == {100, 200}
    dct = tmp_path / "sizes_dict.json"
    dct.write_text('{"100": 1, "300": 2}', encoding="utf-8")
    assert channel_pdfs.read_size_snapshot(dct) == {100, 300}


def test_logged_sizes_skips_previously_downloaded_sizes(tmp_path):
    log = tmp_path / "download_log.jsonl"
    log.write_text('{"id": 1, "size_bytes": 100}\n{"id": 2}\ngarbage\n', encoding="utf-8")
    assert channel_pdfs.logged_sizes(log) == {100}


def test_select_pending_skips_logged_sizes_across_runs():
    messages = [_msg(1, "newest.pdf", 100), _msg(2, "old-duplicate.pdf", 100), _msg(3, "fresh.pdf", 300)]
    pending = channel_pdfs.select_pending(
        messages,
        skip_sizes={100},
        unique_by_size=True,
    )
    assert [m["id"] for m in pending] == [3]

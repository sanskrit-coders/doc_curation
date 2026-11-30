import json
from pathlib import Path

from doc_curation.mail_stream import reconciler


def test_strip_archive_boilerplate_removes_frontmatter_and_source():
    raw = (
        '+++\ntitle = "000 Vishvas"\n+++\n'
        '[[विश्वासः\t2024-02-20 [Source](https://groups.google.com/g/shabda-shAstram/c/abc)]]\n\n'
        "कम् इति शब्दस्य कस् स्वरः?\n"
    )
    cleaned = reconciler.strip_archive_boilerplate(raw)
    assert "groups.google.com" not in cleaned
    assert "title =" not in cleaned
    assert cleaned == "कम् इति शब्दस्य कस् स्वरः?"


def test_scan_archive_threads_and_match_gmail(tmp_path):
    tdir = tmp_path / "2024" / "02" / "20" / "kam_svaraH__ab"
    tdir.mkdir(parents=True)
    (tdir / "_index.md").write_text('+++\ntitle = "kam"\n+++\n', encoding="utf-8")
    (tdir / "000_vishvas.md").write_text(
        '+++\ntitle = "000 Vishvas"\n+++\n'
        '[[Vishvas [Source](https://groups.google.com/g/shabda-shAstram/c/x)]]\n'
        "कम् इति शब्दस्य कस् स्वरः वेदेषु दृश्यते?\n",
        encoding="utf-8",
    )
    other = tmp_path / "2024" / "02" / "21" / "other_author__cd"
    other.mkdir(parents=True)
    (other / "000_alice.md").write_text("Some other thread with image.png", encoding="utf-8")

    scanned = reconciler.scan_archive_threads(tmp_path, author_substring="vishvas")
    assert len(scanned) == 1
    assert scanned[0]["rel"] == "2024/02/20/kam_svaraH__ab"
    assert scanned[0]["has_image"] is False

    gmail_threads = [
        {
            "id": "thr-bad-date",
            "snippet": "कम् इति शब्दस्य कस् स्वरः वेदेषु दृश्यते?",
            "messages": [{"date": "Mon, 01 Jan 2022 10:00:00 +0530"}],
        },
        {
            "id": "thr-good",
            "snippet": "कम् इति शब्दस्य कस् स्वरः वेदेषु दृश्यते?",
            "messages": [{"date": "Tue, 20 Feb 2024 10:00:00 +0530"}],
        },
    ]
    matched = reconciler.match_gmail_thread(scanned[0], gmail_threads)
    assert matched is not None
    assert matched["id"] == "thr-good"


def test_build_reply_manifest_validates_headers_and_prepends_review_line(tmp_path):
    researched = [
        {
            "rel": "2024/02/20/kam_svaraH__ab",
            "subject": "कम् - स्वरः",
            "verdict": "ANSWER",
            "confidence": "HIGH",
            "open_question": "Why does कम् have two accents in RV?",
            "draft_body": "अत्र द्वौ भिन्नौ शब्दौ स्तः।",
        },
        {
            "rel": "2024/02/21/scan_needed__cd",
            "subject": "भ्रष्ट-श्लोकः",
            "verdict": "SKIP",
            "skip_reason": "Missing scan image.",
        },
    ]
    gmail_by_rel = {
        "2024/02/20/kam_svaraH__ab": {
            "threadId": "thr-good",
            "messages": [
                {
                    "message_id": "<list-msg@mail>",
                    "references": "",
                    "subject": "कम् - स्वरः",
                    "to": "shabda-shAstram@googlegroups.com, bvparishat@googlegroups.com",
                    "cc": "hindu-vidya@googlegroups.com",
                    "list_id": "<shabda-shastram.googlegroups.com>",
                },
                {
                    "message_id": "<private-followup@mail>",
                    "references": "<list-msg@mail>",
                    "subject": "Re: कम् - स्वरः",
                    "to": "private@example.com",
                    "cc": "",
                    "list_id": "",
                },
            ],
        }
    }

    manifest = reconciler.build_reply_manifest(
        researched,
        gmail_by_rel,
        drafts_dir=tmp_path / "drafts",
        llm_name="Gemini 4 Neon",
        prompt="answer unanswered questions",
        default_to="shabda-shAstram@googlegroups.com",
        include_review_header=True,
    )
    assert manifest["counts"]["drafts_ready"] == 1
    assert manifest["counts"]["skipped"] == 1
    d = manifest["drafts"][0]
    assert d["id"] == "D01"
    assert d["in_reply_to"] == "<list-msg@mail>"
    assert d["had_later_offlist_msg"] is True
    assert d["stripped_excluded_groups"] is True
    assert d["other_groups"] == ["hindu-vidya@googlegroups.com"]

    draft_text = Path(d["body_file"]).read_text(encoding="utf-8")
    assert Path(d["body_file"]).suffix == ".md"
    assert draft_text.startswith(
        "Sent by Gemini 4 Neon on behest of vishvAsa's prompt - {answer unanswered questions}\n\n"
        "**Confidence:** HIGH | **Open question:** Why does कम् have two accents in RV?\n\n"
        "अत्र द्वौ भिन्नौ शब्दौ स्तः।"
    )
    mpath = reconciler.save_manifest(manifest, tmp_path / "send_manifest.json")
    assert json.loads(mpath.read_text(encoding="utf-8"))["counts"]["drafts_ready"] == 1

    rendered = reconciler.render_drafts_markdown(
        manifest,
        sent_log={"D01": {"gmail_id": "msg-1", "sent_at": "2026-11-30T19:50:00+0530"}},
    )
    assert "<details open><summary><b>D01 [SENT]" in rendered
    assert "```" not in rendered
    assert "**Confidence:** HIGH" in rendered

from pathlib import Path

from doc_curation.scraping.misc_sites import indike_builder as ib


def test_sa_deva_quotes_and_gretil_dandas():
    assert ib.to_deva_num("1.23") == "१.२३"
    out = ib.sa_deva("dhvaniriti . 'apekṣate’ .. 1 ..")
    assert "।" in out
    assert "॥ १ ॥" in out
    assert "ऽअ" not in out
    assert "‘अपेक्षते’" in out


def test_is_reliable_exact_rejects_flat_integer_collision():
    r_keys = [str(i) for i in range(1, 19)]
    # 92 flat sequential paragraphs colliding with 1..18 must be rejected
    flat_locs = [str(i) for i in range(1, 93)]
    assert not ib.is_reliable_exact(r_keys, flat_locs, is_en=False)
    # Exact 18 mantra locs should be accepted
    exact_locs = [str(i) for i in range(1, 19)]
    assert ib.is_reliable_exact(r_keys, exact_locs, is_en=True)


def test_align_exact_en_with_notes():
    payload = {
        "passages": [
            {"loc": "1.1", "text": "All this is pervaded by the Lord."},
            {"loc": "1.1.n1", "text": "Compare Vājasaneyi 40.1."},
            {"loc": "1.2", "text": "Doing works here."},
        ]
    }
    aligned, cnt = ib.align_exact_en(payload, {"1.1", "1.2"})
    assert cnt == 2
    assert "**Notes:**" in aligned["1.1"]
    assert "Compare Vājasaneyi 40.1." in aligned["1.1"]
    assert aligned["1.2"] == "Doing works here."


def test_align_sa_comm_monotonic_and_render_audit(tmp_path: Path):
    r_units = [
        ("1.1", "duḥkhatrayābhighātāj jijñāsā tadapaghātake hetau"),
        ("1.2", "dṛṣṭavad ānuśravikaḥ sa hy aviśuddhikṣayātiśayayuktaḥ"),
        ("1.3", "mūlaprakṛtir avikṛtir mahadādyāḥ prakṛtivikṛtayaḥ sapta"),
        ("1.4", "dṛṣṭam anumānam āptavacanaṃ ca sarvapramāṇasiddhatvāt"),
    ]
    payload = {
        "passages": [
            {"loc": "p1", "text": "maṅgalācaraṇam oṃ namaḥ kapilāya"},
            {"loc": "p2", "text": "duḥkhatrayābhighātād iti vyākhyānam"},
            {"loc": "p3", "text": "dṛṣṭavad ānuśravikaḥ iti dvitīyakārikā"},
            {"loc": "p4", "text": "mūlaprakṛtir avikṛtir iti tṛtīyakārikā"},
            {"loc": "p5", "text": "dṛṣṭam anumānam āptavacanaṃ ceti caturthī"},
        ]
    }
    aligned, intro, cnt, mode = ib.align_sa_comm(payload, r_units)
    assert mode == "mono"
    assert cnt == 4
    assert len(intro) == 1

    ib.write_root_index(tmp_path, [("in.darsana.samkhya.samkhyakarika", "ईश्वरकृष्णः", {"source": "GRETIL"})])
    md = ib.render_unit(
        "1.1",
        "दुःखत्रयाभिघातात्",
        vp_deva="दुःख-त्रयाभिघातात्",
        en_blocks=[("English", "From the torment of threefold misery.")],
        sa_comms=[("गौडपादः", aligned["1.1"])],
        heading="१.१",
    )
    (tmp_path / "01.md").write_text('+++\ntitle = "०१"\n+++\n\n' + md + "\n", encoding="utf-8")

    rep = ib.audit_markdown_tree(tmp_path)
    assert rep.ok, rep.summary_line("test")
    assert rep.files == 2
    assert rep.blocks == 6  # 1 attribution + 1 vp + 1 en + 1 sarva-tika + 1 mula + 1 comm


def test_insert_after_frontmatter_and_audit_catches_broken_fm(tmp_path: Path):
    src = '+++\ntitle = "०१"\n+++\n\nBody text\n'
    out = ib.insert_after_frontmatter(src, "<details><summary>Intro</summary>\n\nHi\n</details>")
    assert out.startswith('+++\ntitle = "०१"\n+++\n\n<details>')
    (tmp_path / "good.md").write_text(out, encoding="utf-8")
    assert ib.audit_markdown_tree(tmp_path).ok

    (tmp_path / "bad.md").write_text('+++\n<details><summary>X</summary>\nHi\n</details>\ntitle = "०१"\n+++\n', encoding="utf-8")
    assert ib.audit_markdown_tree(tmp_path).bad == 1

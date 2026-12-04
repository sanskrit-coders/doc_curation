from pathlib import Path

from doc_curation.scraping.misc_sites import indike_builder as ib


def test_sa_deva_quotes_and_gretil_dandas():
    assert ib.to_deva_num("1.23") == "१.२३"
    out = ib.sa_deva("dhvaniriti . 'apekṣate’ .. 1 .. ‘ayam pitā'")
    assert "।" in out
    assert "॥ १ ॥" in out
    assert "ऽअ" not in out
    assert "‘अपेक्षते’" in out
    assert "‘अयम् पिता’" in out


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

    (tmp_path / "ocr_junk.md").write_text('+++\ntitle = "०२"\n+++\n\nजैनेलिब्रर्य्.ओर्ग्\n', encoding="utf-8")
    assert ib.audit_markdown_tree(tmp_path).bad == 2


def test_norm_sa_ascii_iast_and_devanagari():
    iast = "duḥkhatrayābhighātāj jijñāsā tadapaghātake hetau"
    deva = "दुःख-त्रयाभिघाताज् +++(आध्यात्मिकादेः)+++ जिज्ञासा तदपघातके हेतौ"
    assert ib.norm_sa_ascii(iast) == ib.norm_sa_ascii(deva)
    assert len(ib.char_ngrams("abcdef", 4)) == 3
    assert ib.char_ngrams("abc", 4) == set()


def test_align_comm_entries_by_content_shifted_and_mixed_script():
    # Root has an extra verse inserted at 1.2 so edition numbers shift by +1
    r_units = [
        ("1.1", "पुरतः प्रसृतं पयोधिमम्बुदैः समाक्रान्तं विलोक्य चातकः"),
        ("1.2", "अतिरिक्तः श्लोकः यस्य टीका नास्ति कदाचिदपि ग्रन्थे"),
        ("1.3", "आपातमात्रमधुरं विषयं विहाय धीराः प्रयान्ति परमां गतिम्"),
        ("1.4", "गङ्गातरङ्गकणशीकरशीतलानि विद्याधराध्युषितचारुशिलातलानि"),
    ]
    c_entries = [
        ("1.0", "अथ प्रणयप्रकाशः प्रारभ्यते गणेशाय नमः"),
        ("1.1", "purataḥ prasṛtaṃ payodhim ambudaiḥ samākrāntam iti prathamaślokasya vyākhyā"),
        ("1.2", "āpātamātramadhuraṃ viṣayaṃ vihāya dhīrāḥ prayānti iti dvitīyaślokārthaḥ"),
        ("1.3", "gaṅgātaraṅgakaṇaśīkaraśītalāni vidyādharādhyuṣita iti tṛtīyasyārthaḥ"),
    ]
    res = ib.align_comm_entries_by_content(r_units, c_entries)
    assert res.matched_entries == 3
    assert res.matched_roots == 3
    assert len(res.unmatched) == 1
    assert res.unmatched[0][0] == "1.0"
    assert set(res.aligned.keys()) == {"1.1", "1.3", "1.4"}
    assert "prathamaślokasya" in res.aligned["1.1"][0]
    assert "dvitīyaślokārthaḥ" in res.aligned["1.3"][0]
    assert "tṛtīyasyārthaḥ" in res.aligned["1.4"][0]


def test_align_comm_payload_by_content_and_verify_shift():
    r_units = [
        ("1.1", "purataḥ prasṛtaṃ payodhim ambudaiḥ samākrāntaṃ vilokya cātakaḥ"),
        ("1.2", "atiriktaḥ śloko yasya vyākhyā nāsti kvacid api granthe"),
        ("1.3", "āpātamātramadhuraṃ viṣayaṃ vihāya dhīrāḥ prayānti paramāṃ gatim"),
        ("1.4", "gaṅgātaraṅgakaṇaśīkaraśītalāni vidyādharādhyuṣitacāruśilātalāni"),
    ]
    payload = {
        "passages": [
            {"loc": "1.p0", "text": "maṅgalācaraṇam śrīgaṇeśāya namaḥ"},
            {"loc": "1.1_1", "text": "purataḥ prasṛtaṃ payodhim ambudaiḥ iti"},
            {"loc": "1.1_2", "text": "samākrāntaṃ vilokya cātakaḥ iti śeṣaḥ"},
            {"loc": "1.2", "text": "āpātamātramadhuraṃ viṣayaṃ vihāya dhīrāḥ prayānti"},
            {"loc": "1.3", "text": "gaṅgātaraṅgakaṇaśīkaraśītalāni vidyādharādhyuṣita iti"},
        ]
    }
    # Naive exact-loc map fails content verification because 1.2 and 1.3 are shifted!
    naive_exact = {
        "1.1": "purataḥ prasṛtaṃ payodhim ambudaiḥ iti",
        "1.2": "āpātamātramadhuraṃ viṣayaṃ vihāya dhīrāḥ prayānti",
        "1.3": "gaṅgātaraṅgakaṇaśīkaraśītalāni vidyādharādhyuṣita iti",
    }
    ok_naive, rate_naive = ib.verify_exact_loc_content(r_units, naive_exact)
    assert not ok_naive
    assert rate_naive < 0.50

    aligned, intros, stats = ib.align_comm_payload_by_content(payload, {"1": r_units})
    assert stats["1"].matched_entries == 3
    assert set(aligned.keys()) == {"1.1", "1.3", "1.4"}
    assert "मङ्गलाचरणम्" in intros["1"][0]
    assert "पुरतः" in aligned["1.1"] and "शेषः" in aligned["1.1"]

    ok_fixed, rate_fixed = ib.verify_exact_loc_content(r_units, aligned)
    assert ok_fixed
    assert rate_fixed == 1.0


def test_is_duplicate_payload():
    p_root = {"passages": [{"loc": "1", "text": "atha tarkāmṛtam"}, {"loc": "2", "text": "padārthāḥ sapta"}]}
    p_dup = {"passages": [{"loc": "1", "text": "atha tarkāmṛtam"}, {"loc": "2", "text": "padārthāḥ sapta"}]}
    p_comm = {"passages": [{"loc": "1", "text": "tarkāmṛtasya caṣakākhyā vyākhyā"}]}
    assert ib.is_duplicate_payload(p_root, p_dup)
    assert not ib.is_duplicate_payload(p_root, p_comm)


def test_clean_sa_deva_prakrit_and_chunked_comm(tmp_path: Path):
    assert "।" in ib.clean_sa_deva("sāṃkhyās/ †kārikā^1")
    assert "†" not in ib.clean_sa_deva("†kārikā^1")
    pk = ib.prakrit_deva("pasuvaïṇo rosāruṇa")
    assert "पसुवइणो" in pk
    assert "वै" not in pk

    payload = {
        "source": "GRETIL",
        "passages": [
            {"loc": "p1", "text": "prathamam vākyam"},
            {"loc": "p2", "text": "dvitīyam vākyam"},
            {"loc": "p3", "text": "tṛtīyam vākyam"},
        ],
    }
    ib.write_chunked_comm_dir(
        tmp_path, "in.test.work!comm", "+टीका", "टीकाकारः", payload, chunk_size=2,
    )
    assert (tmp_path / "_index.md").exists()
    assert (tmp_path / "01.md").exists()
    assert (tmp_path / "02.md").exists()
    md1 = (tmp_path / "01.md").read_text(encoding="utf-8")
    assert 'title = "०१ भागः १ (१–२)"' in md1
    assert ib.audit_markdown_tree(tmp_path).ok


def test_build_chunked_work_tree_chapters_and_comm(tmp_path: Path):
    root_payload = {
        "source": "GRETIL",
        "passages": [
            {"loc": "1.1", "text": "dharmaḥ prathamaḥ"},
            {"loc": "1.2", "text": "arthaḥ dvitīyaḥ"},
            {"loc": "2.1", "text": "kāmaḥ tṛtīyaḥ"},
        ],
    }
    comm_payload = {
        "source": "GRETIL",
        "passages": [{"loc": "p1", "text": "dharmasya vyākhyā"}],
    }
    reps = ib.build_chunked_work_tree(
        tmp_path / "work",
        "+ग्रन्थः",
        "in.test.work",
        "कर्ता (ग्रन्थः)",
        root_payload,
        extra_comms=[("tika", "in.test.work!tika", "+टीका", "टीकाकारः", comm_payload, False)],
    )
    assert all(r.ok for r in reps.values())
    assert (tmp_path / "work" / "sarva-prastutiH" / "01.md").exists()
    assert (tmp_path / "work" / "sarva-prastutiH" / "02.md").exists()
    assert (tmp_path / "work" / "tika" / "01.md").exists()


def test_is_clean_payload_and_pali_elision_avagraha():
    assert ib.is_clean_payload({"passages": [{"text": "atha yogānuśāsanam"}]})
    assert not ib.is_clean_payload({"passages": []})
    assert not ib.is_clean_payload({"passages": [{"text": "For Private Use Only - jainelibrary.org"}]})
    out = ib.sa_deva("vaṭṭan tesaṃ n'atthi kiñ ca c'etaṃ")
    assert "ऽअ" not in out
    assert "ऽए" not in out


def test_toml_str_escaping_and_audit_catches_invalid_toml(tmp_path: Path):
    import tomllib

    tricky_title = r'''+Mir-át-i 'Álam, \ of "Bakhtáwar" Khán'''
    ib.write_root_index(tmp_path / "idx", [("in.test.work", "Label", {"source": "PD"})], title=tricky_title)
    idx_txt = (tmp_path / "idx" / "_index.md").read_text(encoding="utf-8")
    fm = idx_txt.split("+++")[1]
    assert tomllib.loads(fm)["title"] == tricky_title
    assert ib.audit_markdown_tree(tmp_path / "idx").ok

    ib.write_native_dir(
        tmp_path / "native",
        "in.test.work",
        tricky_title,
        "Label",
        {"passages": [{"loc": r'1\a', "text": "Hello world."}]},
        unicode_script="latin",
    )
    assert ib.audit_markdown_tree(tmp_path / "native").ok

    bad_dir = tmp_path / "bad_toml"
    bad_dir.mkdir()
    (bad_dir / "_index.md").write_text(
        '+++\ntitle = "+Mir-át-i \'Álam, \\ of Bakhtáwar Khán"\n+++\n',
        encoding="utf-8",
    )
    assert ib.audit_markdown_tree(bad_dir).bad == 1



def test_write_native_dir(tmp_path: Path):
    payload = {
        "source": "Project Madurai",
        "passages": [
            {"loc": "1", "text": "அகர முதல எழுத்தெல்லாம்¹"},
            {"loc": "2", "text": "   "},
            {"loc": "3", "text": "கற்றதனால் ஆய பயனென்கொல்"},
        ],
    }
    ib.write_native_dir(
        tmp_path, "in.sangam.test", "+திருக்குறள்", "திருக்குறள்", payload,
        unicode_script=ib.LANG_SCRIPT_MAP["ta"], chunk_size=2,
    )
    assert (tmp_path / "_index.md").exists()
    md1 = (tmp_path / "01.md").read_text(encoding="utf-8")
    assert 'unicode_script = "tamil"' in md1
    assert "¹" not in md1
    assert ib.audit_markdown_tree(tmp_path).ok


def test_indike_batch_scan_and_ingest(tmp_path, monkeypatch):
    from collections import Counter
    from doc_curation.scraping.misc_sites import indike, indike_batch

    tree = {
        "in.test": [
            {"path": "in.test.w1", "lang": "sa", "passages": 2, "own_text": True, "children_count": 2, "tree": {"text_docs": 2}, "title": "Śāstra"},
            {"path": "in.test.w1~en-mt", "lang": "en", "passages": 2, "own_text": True, "children_count": 0, "tree": {"text_docs": 1}, "title": "MT"},
        ],
        "in.test.w1": [
            {"path": "in.test.w1!tika", "lang": "sa", "passages": 1, "own_text": True, "children_count": 0, "tree": {"text_docs": 1}, "title": "Ṭīkā"},
        ],
    }
    monkeypatch.setattr(indike, "list_node_children", lambda p: tree.get(p, []))
    recs = indike_batch.scan_pramana_roots(["in.test"], existing_nodes=set(), max_workers=2)
    assert [r["path"] for r in recs] == ["in.test.w1", "in.test.w1!tika"]

    payloads = {
        "in.test.w1": {"source": "GRETIL", "passages": [{"loc": "1", "text": "dharmaḥ prathamaḥ"}]},
        "in.test.w1!tika": {"source": "GRETIL", "passages": [{"loc": "1", "text": "dharmasya vyākhyā"}]},
    }
    monkeypatch.setattr(indike, "fetch_doc_json", lambda p: payloads[p])
    stats = Counter()
    added = indike_batch.ingest_prefix_from_manifest(recs, "in.test.", tmp_path / "out", "+परीक्षा", stats=stats)
    assert added == 2
    assert stats["ok_nodes"] == 2
    assert (tmp_path / "out" / "w1" / "sarva-prastutiH" / "01.md").exists()
    assert (tmp_path / "out" / "w1" / "tika" / "01.md").exists()




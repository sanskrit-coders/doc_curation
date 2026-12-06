"""Unit tests for doc_curation.scraping.misc_sites.indike_epigraphy."""
from __future__ import annotations

from doc_curation.scraping.misc_sites import indike_epigraphy as ie


def test_convert_inscription_text_indo_aryan_vs_dravidian():
    # Indo-Aryan Prākṛt/Sanskrit must use IAST long e/o (े/ो), never short ॆ/ॊ
    pra, did_pra = ie.convert_inscription_text("lājinā Piyadasinā duvāḍasa-vasābhisitenā", "pra", "Latn")
    assert did_pra is True
    assert "वसाभिसितेना" in pra
    assert "ॆ" not in pra and "ॊ" not in pra

    # Dravidian Tamil Latin preserves short/long e/o & ṟ/ḻ/ṉ via ISO
    ta, did_ta = ie.convert_inscription_text("svastiśrī koccaṭaiyapanmarāṉa Uṭaiyār śrīvallavadēvaṟku", "ta", "Latn")
    assert did_ta is True
    assert "कॊच्चटैयपन्मराऩ" in ta
    assert "दे" in ta

    # Native Kannada converts directly to Devanāgarī
    kn, did_kn = ie.convert_inscription_text("ಸ್ವಸ್ತಿ ಶ್ರೀ ವಿಜಯಾಭ್ಯುದಯ", "kn", "Knda")
    assert did_kn is True
    assert "स्वस्ति श्री विजयाभ्युदय" in kn


def test_extract_metadata_and_split_corpus():
    meta = ie.extract_metadata(
        "No. 5 — Ratnapur stone inscription of Jājalladeva, Chedi year 866",
        "Found at Ratnapur in Bilaspur district, Central Provinces, reign of Kalachuri Jajalladeva.",
        "India",
        "EI",
    )
    assert "Madhya Pradesh & Chhattisgarh" in meta["regions"]
    assert any("866" in d for d in meta["dates"])
    assert "Kalachuri" in meta["people"]
    assert "EI" in meta["tags"]

    passages = [
        {"loc": "1", "text": "EPIGRAPHIA ZEYLANICA\nCONTENTS\n1. JETAVANARAMA . . . 1\n2. VESSAGIRI . . . 5\n3. ABHAYAGIRI . . . 8"},
        {"loc": "2", "text": "No. 1. Jētavanārāma Sanskrit Inscription\nText of first inscription."},
        {"loc": "3", "text": "No. 2. Vessagiri Inscriptions\nText of second inscription."},
        {"loc": "4", "text": "No. 3. Abhayagiri Copper-Plate Inscription\nText of third inscription."},
    ]
    sections = ie.split_corpus_volume_passages(passages, "Epigraphia Zeylanica vol. 1")
    nos = [no for no, _, _ in sections if no is not None]
    assert nos == ["1", "2", "3"]


def test_match_regional_to_corpus_avoids_generic_false_positive():
    by_key = {
        ("ez", 1, "8"): {
            "url": "/epigraphy/corpora/ez/v01/no_008_anuradhapura_mahinda_iv",
            "title": "No. 8 — Anuradhapura Slab-Inscription of Mahinda IV",
            "tokens": ie.proper_noun_tokens("No. 8 — Anuradhapura Slab-Inscription of Mahinda IV"),
            "body_norm": "anuradhapuraslabinscriptionofmahindaivsrimeghavanna",
        },
        ("ez", 1, "21"): {
            "url": "/epigraphy/corpora/ez/v01/no_021_vevalkatiya",
            "title": "No. 21 — Vēvälkäṭiya Slab-Inscription",
            "tokens": ie.proper_noun_tokens("No. 21 — Vēvälkäṭiya Slab-Inscription"),
            "body_norm": "vevalkatiyaslabinscriptiondifferenttextaltogether",
        },
    }
    by_vol = {("ez", 1): list(by_key.values())}

    # Exact match succeeds
    hit = ie.match_regional_to_corpus(
        "Anuradhapura Slab Inscription of Mahinda IV",
        "anuradhapura slab inscription of mahinda iv",
        "Anuradhapura Slab Inscription of Mahinda IV Epigraphia Zeylanica Vol. 1 No. 8",
        by_key,
        by_vol,
    )
    assert hit is not None and hit["url"].endswith("no_008_anuradhapura_mahinda_iv")

    # Different king ("Kassapa V") in same volume must NOT false-match Vēvälkäṭiya on generic "Slab Inscription"
    miss = ie.match_regional_to_corpus(
        "Anuradhapura Slab Inscription of Kassapa V",
        "completely unrelated kassapa text",
        "Anuradhapura Slab Inscription of Kassapa V Epigraphia Zeylanica Vol. 1",
        by_key,
        by_vol,
    )
    assert miss is None


def test_convert_coin_legend_and_chronology():
    # Greek legend stays untouched; Gāndhārī Prākṛt transliterates cleanly to Devanāgarī
    grk, did_grk = ie.convert_coin_legend("ΒΑΣΙΛΙΣΣΗΣ ΑΓΑΘΟΚΛΕΙΑΣ", "pgd", "Latn")
    assert not did_grk and "ΒΑΣΙΛΙΣΣΗΣ" in grk

    pgd, did_pgd = ie.convert_coin_legend("maharajasa tratarasa dhramikasa stratasa", "pgd", "Latn")
    assert did_pgd and "महरजस त्रतरस" in pgd

    vij, did_vij = ie.convert_coin_legend("S'ri Pratâpa Achyuta Râya", "sa", "Latn")
    assert did_vij and "श्री प्रताप अच्युत राय" in vij

    ar, did_ar = ie.convert_coin_legend("ضرب پتن سنه ۱۱۹۵", "arabic", "Arab")
    assert not did_ar and "ضرب" in ar

    # Chronological list starts with punch-marked and ends with Mysore
    assert ie.COIN_DYNASTIES[0][1] == "punch-marked"
    assert ie.COIN_DYNASTIES[-1][1] == "mysore"


def test_collate_short_inscriptions(tmp_path):
    sub = tmp_path / "central" / "sanchi"
    sub.mkdir(parents=True)
    (sub / "_index.md").write_text('+++\ntitle = "+Sanchi"\n+++\n', encoding="utf-8")
    (sub / "b.md").write_text(
        '+++\ntitle = "Gift B"\n+++\n\n- **Pramāṇa:** `b` · **Date:** 100\n\n<details open><summary>मूलम्</summary>\n\nब दानं\n</details>\n',
        encoding="utf-8",
    )
    (sub / "a.md").write_text(
        '+++\ntitle = "Gift A"\n+++\n\n- **Pramāṇa:** `a` · **Date:** -200\n\n<details open><summary>मूलम्</summary>\n\nअ दानं\n</details>\n',
        encoding="utf-8",
    )
    (sub / "long.md").write_text(
        '+++\ntitle = "Long"\n+++\n\n<details open><summary>मूलम्</summary>\n\n' + ("दीर्घलेखः " * 60) + "\n</details>\n",
        encoding="utf-8",
    )
    (sub / "inc.md").write_text(
        '+++\ntitle = "Dedup"\n+++\n\n<div class="js_include" url="/epigraphy/corpora/cii/v01/x"></div>\n',
        encoding="utf-8",
    )

    st = ie.collate_short_inscriptions(tmp_path, max_body_bytes=300)
    assert st["collated_files"] == 2
    assert st["removed_files"] == 2
    assert not (sub / "a.md").exists() and not (sub / "b.md").exists()
    assert (sub / "long.md").exists() and (sub / "inc.md").exists()
    bundle = (sub / "00_short_inscriptions.md").read_text(encoding="utf-8")
    # Sorted chronologically: -200 (Gift A) before 100 (Gift B)
    assert bundle.index("## Gift A") < bundle.index("## Gift B")



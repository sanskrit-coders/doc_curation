import json
from pathlib import Path

import pytest

from doc_curation.sanskrit import grammar_lookup as gl


@pytest.fixture
def sample_grammar_data(tmp_path):
    sutraani = tmp_path / "ashtadhyayi" / "sutraani"
    sutraani.mkdir(parents=True)
    data = {
        "name": "sutraani",
        "data": [
            {"i": "61223", "a": 6, "p": 1, "n": 223, "s": "समासस्य", "ss": "अन्तः उदात्तः"},
            {"i": "62049", "a": 6, "p": 2, "n": 49, "s": "गतिरनन्तरः", "ss": "क्ते कर्मणि पूर्वपदं प्रकृतिस्वरम्"},
            {"i": "81028", "a": 8, "p": 1, "n": 28, "s": "तिङ्ङतिङः", "ss": "अनुदात्तं सर्वमपादादौ"},
        ],
    }
    (sutraani / "data.txt").write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
    (sutraani / "kashika.txt").write_text(
        json.dumps({"62049": "थाथादिस्वरापवादो योगः। समुब्जितः।"}, ensure_ascii=False),
        encoding="utf-8",
    )

    dicts = tmp_path / "dicts"
    svara_dir = dicts / "stardict-sanskrit-kAvya" / "rv-padasvara-dev"
    svara_dir.mkdir(parents=True)
    (svara_dir / "rv-padasvara-dev.babylon").write_text(
        "विष्णवे|viShNave\nवि᳓ष्णवे (13) 1.154.3\n\n"
        "अप्सु|apsu\nअप्-सु᳓ (51) 6.1.171\n",
        encoding="utf-8",
    )
    mw_dir = dicts / "stardict-sanskrit" / "sa-head" / "en-entries" / "mw-cologne"
    mw_dir.mkdir(parents=True)
    (mw_dir / "mw-cologne.babylon").write_text(
        "वार्त|vArta\nunsubstantial, worthless (असार)\n",
        encoding="utf-8",
    )
    return tmp_path / "ashtadhyayi", dicts


def test_to_sutra_id_handles_ascii_devanagari_and_raw():
    assert gl.to_sutra_id("6.1.223") == "61223"
    assert gl.to_sutra_id("६.२.४९") == "62049"
    assert gl.to_sutra_id("81028") == "81028"
    with pytest.raises(ValueError):
        gl.to_sutra_id("6.1")


def test_lookup_and_search_sutras(sample_grammar_data):
    data_dir, _ = sample_grammar_data
    info = gl.lookup_sutra("६.२.४९", comms=("kashika",), data_dir=data_dir)
    assert info is not None
    assert info["dotted"] == "6.2.49"
    assert info["sutra"] == "गतिरनन्तरः"
    assert "थाथादिस्वरापवाद" in info["commentaries"]["kashika"]

    hits = gl.search_sutras("कर्मणि", data_dir=data_dir)
    assert [h["dotted"] for h in hits] == ["6.2.49"]


def test_verify_sutra_citations_detects_mismatches_and_ignores_vedic(sample_grammar_data):
    data_dir, _ = sample_grammar_data
    ok_text = (
        "पा॰ ६.१.२२३ `समासस्य` इत्यनेन अन्तोदात्तः। "
        "तथा ऋग्वेदे 1.154.3 एवं तै॰ सं॰ २.३.१३ मध्ये दृष्टम्।"
    )
    assert gl.verify_sutra_citations(ok_text, data_dir=data_dir) == []

    bad_text = "पा॰ ६.२.४९ `समासस्य` इति तथा पा॰ ९.९.९९९ नास्ति, पा॰ ६.१.९९९ अशुद्धम्।"
    findings = gl.verify_sutra_citations(bad_text, data_dir=data_dir)
    kinds = {(f["kind"], f["dotted"]) for f in findings}
    assert ("text_mismatch", "6.2.49") in kinds
    assert ("invalid_id", "6.1.999") in kinds


def test_lookup_svara_and_mw(sample_grammar_data):
    _, dicts_dir = sample_grammar_data
    svara = gl.lookup_svara("विष्णवे", dicts_dir=dicts_dir)
    assert "rv-padasvara-dev" in svara
    assert "वि᳓ष्णवे" in svara["rv-padasvara-dev"][0]

    mw = gl.lookup_mw("वार्त", dicts_dir=dicts_dir)
    assert len(mw) == 1 and "unsubstantial" in mw[0]


def test_cli_sutra_and_verify(sample_grammar_data, tmp_path, capsys):
    data_dir, dicts_dir = sample_grammar_data
    rc = gl.main(["--data-dir", str(data_dir), "sutra", "6.2.49"])
    assert rc == 0
    assert "गतिरनन्तरः" in capsys.readouterr().out

    rc = gl.main(["--dicts-dir", str(dicts_dir), "svara", "अप्सु"])
    assert rc == 0
    assert "अप्-सु᳓" in capsys.readouterr().out

    draft = tmp_path / "draft.txt"
    draft.write_text("पा॰ ८.१.२८ `तिङ्ङतिङः` इति निघातः।", encoding="utf-8")
    rc = gl.main(["--data-dir", str(data_dir), "verify", str(draft)])
    assert rc == 0

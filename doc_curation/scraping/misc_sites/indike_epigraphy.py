"""Pramāṇa epigraphy (``inp.epigraphy``) & WhatIsIndia builder for ``vishvAsa/epigraphy``.

Pure parsing, transliteration (including native Tamil via ``sanscript::tamil`` in Rust),
metadata extraction, corpus splitting, citation matching, coin legend conversion, and
short-inscription collation are backed by ``doc_curation._core``.
"""
from __future__ import annotations

import json
import re
import shutil
import subprocess
from collections import defaultdict
from pathlib import Path
from typing import Any, Sequence

from doc_curation import _core

REGION_TITLES: dict[str, str] = {
    "asoka": "+अशोकस्य शिलालेखाः (Aśoka)",
    "northwest": "+उत्तरापथः (Northwest)",
    "north": "+मध्यदेशः (North India)",
    "west": "+अपरान्तः (West India)",
    "central": "+मध्यभारतम् (Central India)",
    "east": "+प्राच्यम् (East India)",
    "deccan": "+दक्षिणापथः (Deccan)",
    "south": "+तमिऴकम् (South India)",
    "nepal": "+नेपालः (Nepal)",
    "srilanka": "+लङ्का (Sri Lanka)",
    "seasia": "+सुवर्णभूमिः (Southeast Asia)",
    "abroad": "+द्वीपान्तरम् (Abroad)",
    "unlocated": "+अज्ञातदेशः (Unlocated)",
    "indus": "+सिन्धुमुद्राः (Indus Inscriptions)",
    "corpora": "+मुद्रितसङ्ग्रहाः (Printed Epigraphy Corpora — EI, CII, SII, EC, EZ, IA)",
}

CORPORA_TITLES: dict[str, tuple[str, str]] = {
    "arie": ("+Annual Report on Indian Epigraphy (ARIE)", "India"),
    "cii": ("+Corpus Inscriptionum Indicarum (CII)", "India"),
    "cpb": ("+Inscriptions in the Central Provinces and Berar (CPB)", "Central India"),
    "ctwi": ("+Inscriptions from the Cave-Temples of Western India (CTWI)", "Western India"),
    "eb": ("+Epigraphia Birmanica (EB)", "Myanmar"),
    "ec": ("+Epigraphia Carnatica (EC)", "Karnataka"),
    "ei": ("+Epigraphia Indica (EI)", "India"),
    "ez": ("+Epigraphia Zeylanica (EZ)", "Sri Lanka"),
    "ia": ("+Indian Antiquary (IA)", "India"),
    "ib": ("+Inscriptions of Bengal (IB)", "Bengal"),
    "sii": ("+South Indian Inscriptions (SII)", "South India"),
    "tas": ("+Travancore Archaeological Series (TAS)", "Kerala"),
}

INDIC_LATN_LANGS = frozenset({
    "sa", "pra", "pgd", "pi", "kn", "ta", "te", "ml", "si", "kaw",
    "mr", "hi", "gu", "bn", "or", "pa", "mai", "raj", "as",
    "okz", "omx", "ocm", "pyx", "mnw", "mwr", "kok", "tcy",
})
DRAVIDIAN_LATN_LANGS = frozenset({"kn", "ta", "te", "ml", "tcy", "si"})


def clean_epig_markup(text: str) -> str:
    """Strip TEI/OCR markup, stray details/script tags, mojibake, and superscript footnotes."""
    return _core.indike_epig_clean_markup(text or "")


def fix_deva_hygiene(text: str) -> str:
    """Fix stray avagraha-quote leftovers in Devanāgarī epigraphy text."""
    return _core.indike_epig_fix_deva_hygiene(text or "")


def transliterate_native_spans(text: str) -> str:
    """Transliterate any native non-Devanāgarī Indic script spans inside ``text`` to Devanāgarī."""
    return _core.indike_epig_transliterate_native_spans(text or "")


def latin_indic_to_deva(text: str, *, dravidian: bool = False) -> str:
    """Convert Latin-script Indic text to Devanāgarī (ISO for Dravidian, IAST for Indo-Aryan)."""
    return _core.indike_epig_latin_indic_to_deva(text or "", dravidian=dravidian)


def convert_inscription_text(text: str, lang: str, script: str) -> tuple[str, bool]:
    """Return ``(devanagari_or_cleaned_text, was_transliterated)`` for an inscription passage."""
    return _core.indike_epig_convert_inscription_text(text or "", lang or "", script or "")


def extract_metadata(title: str, body_sample: str, default_region: str, corpus_label: str) -> dict[str, list[str]]:
    """Extract ``regions``, ``dates``, ``people``, and Hugo ``tags`` from an inscription's title and opening text."""
    return _core.indike_epig_extract_metadata(title or "", body_sample or "", default_region or "", corpus_label or "")


def split_corpus_volume_passages(
    passages: Sequence[dict[str, Any]],
    vol_title: str,
) -> list[tuple[str | None, str, str]]:
    """Split a printed corpus volume's page-level passages into ``[(insc_no, title, body), ...]``."""
    return _core.indike_epig_split_corpus_volume_passages(list(passages), vol_title)


def proper_noun_tokens(text: str) -> set[str]:
    """Extract distinctive lowercase ASCII proper-noun tokens from an inscription title."""
    return _core.indike_epig_proper_noun_tokens(text or "")


def parse_corpus_citation(blob: str) -> list[tuple[str, int, str]]:
    """Extract ``(corpus_code, vol_int, insc_no_lower)`` citations from an edition/title string."""
    return _core.indike_epig_parse_corpus_citation(blob or "")


def match_regional_to_corpus(
    rtitle: str,
    rbody: str,
    cite_blob: str,
    by_key: dict[tuple[str, int, str], dict[str, Any]],
    by_vol: dict[tuple[str, int], list[dict[str, Any]]],
) -> dict[str, Any] | None:
    """Return a verified canonical ``/corpora/`` record duplicating a regional inscription, or None."""
    return _core.indike_epig_match_regional_to_corpus(rtitle or "", rbody or "", cite_blob or "", by_key, by_vol)


# Chronologically ordered (start_year, slug, display_title, default_region)
COIN_DYNASTIES: tuple[tuple[int, str, str, str], ...] = (
    (-600, "punch-marked", "Punch-marked Coins (Kārṣāpaṇa, c. 600–200 BCE)", "India"),
    (-500, "foreign", "Foreign Coins Found in India (Achaemenid, Roman, etc.)", "India"),
    (-350, "janapada", "Janapada, City & Tribal Coins (c. 350 BCE–300 CE)", "North India"),
    (-260, "indo-greek", "Graeco-Bactrian & Indo-Greek (c. 260–10 BCE)", "Northwest"),
    (-150, "satavahana", "Sātavāhana (c. 150 BCE–220 CE)", "Deccan"),
    (-125, "indo-scythian", "Indo-Scythian / Śaka (c. 125 BCE–10 CE)", "Northwest"),
    (-110, "indo-parthian", "Indo-Parthian (c. 110 BCE–100 CE)", "Northwest"),
    (-50, "kusana", "Kuṣāṇa (c. 50 BCE–375 CE)", "Northwest & North India"),
    (78, "western-ksatrapa", "Western Kṣatrapa (c. 78–395 CE)", "Gujarat & Malwa"),
    (100, "bodhi", "Bodhi Dynasty (c. 100–300 CE)", "Deccan"),
    (200, "cera", "Cēra (c. 200 BCE–1200 CE)", "Kerala & Tamil Nadu"),
    (200, "pandya", "Pāṇḍya (c. 200 BCE–1400 CE)", "Tamil Nadu"),
    (250, "traikutaka", "Traikūṭaka (c. 250–460 CE)", "Maharashtra & Gujarat"),
    (280, "gupta", "Gupta (c. 280–550 CE)", "North India"),
    (345, "kadamba", "Kadamba (c. 345–1250 CE)", "Karnataka"),
    (355, "hunnic", "Kidarite & Alchon Hun (c. 355–650 CE)", "Northwest"),
    (464, "nepal", "Nepal / Licchavi & Malla (c. 464–1768 CE)", "Nepal"),
    (500, "indo-sasanian", "Indo-Sasanian / Gadhaiya (c. 500–1200 CE)", "Western India"),
    (543, "western-calukya", "Cālukya (Bādāmi & Kalyāṇa, c. 543–1189 CE)", "Deccan"),
    (550, "later-gupta", "Later Gupta of Magadha (c. 550–720 CE)", "Bihar & Jharkhand"),
    (550, "maukhari", "Maukhari of Kanauj (c. 550–606 CE)", "Uttar Pradesh"),
    (550, "pallava", "Pallava (c. 550–897 CE)", "Tamil Nadu"),
    (600, "gauda", "Gauḍa / Śaśāṅka (c. 600–637 CE)", "Bengal"),
    (625, "kashmir", "Kashmir (Kārkoṭa, Utpala, Lohara, c. 625–1339 CE)", "Northwest & Kashmir"),
    (650, "turk-shahi", "Nezak & Turk Śāhi (c. 650–850 CE)", "Northwest"),
    (730, "gurjara-pratihara", "Gurjara-Pratīhāra (c. 730–1036 CE)", "North India"),
    (750, "pala", "Pāla & Sena (c. 750–1204 CE)", "Bengal & Bihar"),
    (753, "rastrakuta", "Rāṣṭrakūṭa (c. 753–982 CE)", "Deccan"),
    (831, "candella", "Candella of Jejākabhukti (c. 831–1315 CE)", "Madhya Pradesh & Chhattisgarh"),
    (848, "cola", "Cōḻa (c. 848–1279 CE)", "Tamil Nadu"),
    (850, "hindu-shahi", "Hindu Śāhi (c. 850–1026 CE)", "Northwest"),
    (875, "kalacuri", "Kalacuri of Tripurī (c. 875–1212 CE)", "Madhya Pradesh & Chhattisgarh"),
    (900, "medieval", "Other Medieval Dynasties (c. 500–1550 CE)", "India"),
    (900, "sri-lanka", "Sri Lanka (Anurādhapura, Polonnaruva & Kandy)", "Sri Lanka"),
    (940, "caulukya", "Caulukya / Solaṅkī (c. 940–1244 CE)", "Gujarat"),
    (950, "kacchapaghata", "Kacchapaghāta (c. 950–1150 CE)", "Madhya Pradesh & Chhattisgarh"),
    (978, "tomara", "Tomara of Delhi (c. 978–1152 CE)", "North India"),
    (980, "cahamana", "Cāhamāna / Cauhān (c. 980–1192 CE)", "Rajasthan & North India"),
    (1026, "hoysala", "Hoysaḷa (c. 1026–1343 CE)", "Karnataka"),
    (1089, "gahadavala", "Gāhaḍavāla of Kanauj (c. 1089–1194 CE)", "Uttar Pradesh"),
    (1163, "kakatiya", "Kākatīya (c. 1163–1323 CE)", "Andhra Pradesh & Telangana"),
    (1187, "yadava", "Yādava / Seuṇa of Devagiri (c. 1187–1317 CE)", "Maharashtra"),
    (1206, "later", "Sultanates, Mughals, Regional Kingdoms & Companies (c. 1206–1858 CE)", "India"),
    (1330, "kangra", "Kangra / Katoch (c. 1330–1810 CE)", "Northwest & Kashmir"),
    (1336, "vijayanagara", "Vijayanagara (c. 1336–1646 CE)", "South India"),
    (1559, "mysore", "Nāyakas & Mysore (c. 1559–1850 CE)", "Karnataka & Tamil Nadu"),
)

def convert_coin_legend(text: str, lang: str, script: str) -> tuple[str, bool]:
    """Convert an Indic coin legend to Devanāgarī while preserving Greek/Arabic/European legends."""
    return _core.indike_epig_convert_coin_legend(text or "", lang or "", script or "")


def _format_year_range(date_obj: Any) -> tuple[int | None, str]:
    if not isinstance(date_obj, dict):
        return None, ""
    lo = date_obj.get("start")
    hi = date_obj.get("end")
    if lo is None:
        return None, ""
    lo_i = int(round(float(lo)))
    hi_i = int(round(float(hi))) if hi is not None else lo_i
    def _yr(y: int) -> str:
        return f"{-y} BCE" if y < 0 else f"{y} CE"
    if lo_i == hi_i:
        return lo_i, _yr(lo_i)
    return lo_i, f"{_yr(lo_i)}–{_yr(hi_i)}"


def build_coins_tree(
    dump_zst: Path,
    out_dir: Path,
    meta_map: dict[str, Any] | None = None,
) -> dict[str, int]:
    """Collate all ``inp.coin.*`` records into 1 chronological page per geography/dynasty."""
    meta_map = meta_map or {}
    ruler_meta = meta_map.get("rulers") or {}
    dyn_meta = meta_map.get("dynasties") or {}

    by_dyn: dict[str, list[dict[str, Any]]] = defaultdict(list)
    p = subprocess.Popen(["zstd", "-dc", str(dump_zst)], stdout=subprocess.PIPE, text=True)
    for line in p.stdout:
        obj = json.loads(line)
        path = obj.get("path") or ""
        if not path.startswith("inp.coin.") or "~en-mt" in path:
            continue
        ps = [x for x in (obj.get("passages") or []) if (x.get("text") or "").strip()]
        if not ps:
            continue
        parts = path.split(".")
        dyn = parts[2] if len(parts) > 2 else "other"
        by_dyn[dyn].append(obj)
    p.wait()

    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / "_index.md").write_text(
        '+++\ntitle = "+मुद्राः (Indian Numismatics & Coin Legends)"\nunicode_script = "devanagari"\n+++\n\n'
        '- **Pramāṇa:** [`inp.coin`](https://indike.org/pramana/inp.coin) (4,331 coin types collated chronologically by dynasty/geography, with Indic legends transliterated to Devanāgarī)\n',
        encoding="utf-8",
    )

    chron_order = {slug: (idx, start_y, title, reg) for idx, (start_y, slug, title, reg) in enumerate(COIN_DYNASTIES, 1)}
    written_pages = 0
    written_coins = 0
    translit_coins = 0

    for dyn, coins in sorted(by_dyn.items(), key=lambda kv: chron_order.get(kv[0], (999, 9999, kv[0], "India"))[:2]):
        idx, start_y, disp_title, def_reg = chron_order.get(
            dyn, (99, 9999, (dyn_meta.get(dyn) or {}).get("title") or dyn.replace("-", " ").title(), "India")
        )
        fname = f"{idx:02d}_{dyn}.md"
        # Group coins within dynasty by level-4 ruler/place (parts[3])
        by_sub: dict[str, list[dict[str, Any]]] = defaultdict(list)
        for c in coins:
            parts = c["path"].split(".")
            sub_k = ".".join(parts[:4]) if len(parts) >= 4 else c["path"]
            by_sub[sub_k].append(c)

        # Sort sub-groups chronologically using earliest valid date in the sub-group
        def _sub_sort_key(item: tuple[str, list[dict[str, Any]]]) -> tuple[int, str]:
            sk, clist = item
            yrs = []
            for c in clist:
                y, _ = _format_year_range(c.get("date"))
                if y is not None:
                    yrs.append(y)
            rm_d = (ruler_meta.get(sk) or {}).get("date")
            ry, _ = _format_year_range(rm_d)
            if ry is not None:
                yrs.append(ry)
            return (min(yrs) if yrs else 999999, sk)

        # Sort each coin chronologically inside its ruler section
        def _coin_sort_key(c: dict[str, Any]) -> tuple[int, str]:
            y, _ = _format_year_range(c.get("date"))
            return (y if y is not None else 999999, c.get("path") or "")

        tags_str = f'["Coins", "{def_reg}"]'
        fm = (
            "+++\n"
            f'title = "{idx:02d} {disp_title}"\n'
            'unicode_script = "devanagari"\n'
            f"tags = {tags_str}\n"
            f'region = "{def_reg}"\n'
            "+++\n\n"
            f"- **Pramāṇa:** [`inp.coin.{dyn}`](https://indike.org/pramana/inp.coin.{dyn}) · **Coins:** {len(coins)}\n"
        )
        sections = [fm]
        for sk, clist in sorted(by_sub.items(), key=_sub_sort_key):
            rinfo = ruler_meta.get(sk) or {}
            r_title = rinfo.get("title") or sk.split(".")[-1].replace("-", " ").title()
            clist_sorted = sorted(clist, key=_coin_sort_key)
            # Determine full date span (start..end) for the ruler/sub-group
            lo_yrs: list[int] = []
            hi_yrs: list[int] = []
            for c in clist_sorted:
                d_obj = c.get("date")
                if isinstance(d_obj, dict) and d_obj.get("start") is not None:
                    lo_yrs.append(int(round(float(d_obj["start"]))))
                    hi_yrs.append(int(round(float(d_obj["end"] if d_obj.get("end") is not None else d_obj["start"]))))
            d_label = ""
            if lo_yrs:
                lo_y, hi_y = min(lo_yrs), max(hi_yrs)
                lo_s = f"{-lo_y} BCE" if lo_y < 0 else f"{lo_y} CE"
                hi_s = f"{-hi_y} BCE" if hi_y < 0 else f"{hi_y} CE"
                d_label = f" ({lo_s})" if lo_s == hi_s else f" ({lo_s}–{hi_s})"

            if len(by_sub) > 1 and sk != f"inp.coin.{dyn}":
                sections.append(f"## {r_title}{d_label}\n")
            for c in clist_sorted:
                written_coins += 1
                ctitle = (c.get("title") or c["path"].split(".")[-1]).replace("\n", " ").strip()
                clang = c.get("lang") or ""
                cscript = c.get("script") or ""
                _, cdstr = _format_year_range(c.get("date"))
                meta_bits = [f"[`{c['path'].split('.')[-1]}`](https://indike.org/pramana/{c['path']})"]
                if cdstr:
                    meta_bits.append(cdstr)
                if clang:
                    meta_bits.append(f"`{clang}`")
                lines = [f"- **{ctitle}** ({' · '.join(meta_bits)})"]
                did_any = False
                for ps in c.get("passages", []):
                    raw_t = (ps.get("text") or "").strip()
                    if not raw_t:
                        continue
                    side = ps.get("label") or ps.get("loc") or "Legend"
                    deva_t, did_tr = convert_coin_legend(raw_t, clang, cscript)
                    if did_tr:
                        did_any = True
                        lines.append(f"  - *{side} (देवनागरी):* {deva_t}  (`{clean_epig_markup(raw_t)}`)")
                    else:
                        lines.append(f"  - *{side}:* {deva_t}")
                if did_any:
                    translit_coins += 1
                sections.append("\n".join(lines))

        (out_dir / fname).write_text("\n\n".join(sections) + "\n", encoding="utf-8")
        written_pages += 1

    return {"pages": written_pages, "coins": written_coins, "transliterated": translit_coins}


def extract_inscription_body(md_text: str) -> str:
    """Extract the raw inscription text payload (excluding frontmatter, metadata, and details tags)."""
    return _core.indike_epig_extract_inscription_body(md_text or "")


def collate_short_inscriptions(
    epig_root: Path,
    *,
    max_body_bytes: int = 300,
    skip_top_dirs: Sequence[str] = ("corpora", "archaeology", "studies", "coins"),
) -> dict[str, int]:
    """Collate short regional inscription pages (``body <= max_body_bytes``) into one chronological file per subfolder.

    Leaves ``_index.md`` and ``js_include`` deduplicated pages untouched.
    """
    return _core.indike_epig_collate_short_inscriptions(
        str(epig_root),
        max_body_bytes=max_body_bytes,
        skip_top_dirs=list(skip_top_dirs),
    )



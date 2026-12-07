#!/usr/bin/env python3
"""Fix adhikāra-boundary leaks & mid-word splits in उत्तमूर्-वीरराघवः (यान्त्रिक-पाठः) across RTS sarva-prastutiH."""
from __future__ import annotations

from pathlib import Path
import re
import sys
from typing import Dict, List, Optional, Tuple

sys.path.insert(0, "/home/vvasuki/gitland/sanskrit-coders/doc_curation")
from doc_curation.md.content_processor.details.common import parse_details
from doc_curation.md.content_processor.details.model import Detail
from doc_curation_projects.vedaanta.rts.proofread_mada_bhusha import (
    SARVA_DIR,
    find_adh_sarva_files,
)

UV_TITLE = "उत्तमूर्-वीरराघवः (यान्त्रिक-पाठः)"
MB_PREFIX = "माडभूषण-कृष्णमाचार्यः"

# Recovered ending of ch. 27 (from ra-tra-sA_vIra_02.pdf idx 309, missing between 27 and 28)
CH27_RECOVERED_TAIL = (
    " इम् मन्त्रत्तिऱ्कु एकवाक्यम् वाक्य द्वयम् वाक्य त्रयम् ऎऩ्ऱ मूऩ्ऱु बोधन व्यापारङ्गळुमिरुप्पताल् "
    "अदिल् एकवाक्य पक्षत्तिल् प्रणवत्तिलुम् नमःशब्दत्तिलुम् उट्पिरिवु इरामैयाले अन्त वृत्ति स्थूल वृत्तियागुम्, "
    "आग स्थूलादियाऩ मुव्वगै वाक्यप् पिरिवुकळैयुम् विडात ऎऩ्ऱु अजहत् इत्यादि पदत्तिऱ्कु अर्थमागुम्.  \n"
    "इप्पडि इन्द श्लोकत्तिल् अक्षरम् पदम्, अक्षरार्थम् पदार्थम् अवान्तर वाक्यार्थमॆल्लाम् अऱिविक्कप्पट्टऩ.  \n"
    "फलऩै यरुळिच्चॆय्किऱार् **त्रैगुण्यप्रशममिति।**  \n"
    "**त्रयो गुणाः यस्य स त्रिगुणः** ऎऩ्ऱु गुणत्रय वश्यनान बद्धजीवऩैच् चॊल्लुकिऱतु.  \n"
    "**तस्य भावः त्रैगुण्यं—बन्धं;** अदऩुडैय निवृत्तियै **प्रयच्छति—** अळिक्किऱतु.  \n\n"
    "ऎट्टुमामूर्त्ति यॆऩ्किऱ पाट्टिले पल ऎट्टुक्कळैक् काट्टिऩाऱ्पोल् इङ्गे पल मूऩ्ऱुकळैक् काट्टुकिऱार्—इम् मन्त्रम् मूऩ्ऱिल् ऒऩ्ऱु.  \n"
    "इदिल् पदङ्गळ् मूऩ्ऱु; अवऱ्ऱिऩ् अक्षरङ्गळिऩ् ऎण्णिक्कै ऒऩ्ऱु इरण्डु ऐन्दु ऎऩ्ऱु मुव्वगैयाऩतु, तत्त्वादि रूपङ्गळाऩ अर्थङ्गळ् मूऩ्ऱु.  \n"
    "मुदऱ्पदत्तिल् अक्षरङ्गळ् मूऩ्ऱु. अदऩ् मूलमाऩ वेदङ्गळुम् मूऩ्ऱु.  \n"
    "नमः ऎऩ्बदिल् प्रयोजऩैयिल् अक्षरङ्गळ् मूऩ्ऱु. नमःशब्दत्तिऱ्कुप् पॊरुळ् मूऩ्ऱु.  \n"
    "अ-नर-नारायण ऎऩ्ऱु ऎम्बॆरुमाऩुक्कुच् चॊऱ्कळ् मूऩ्ऱु.  \n"
    "मुऴुमन्त्रत्तिऱ्कु एकवाक्यम् द्विवाक्यम् त्रिवाक्यम् ऎऩ्ऱु योजऩैकळ् मूऩ्ऱु.  \n"
    "इदऩाल् विलक्कप्पडुम् मिश्र गुणङ्गळ् मूऩ्ऱु, मन्त्रमूलमाऩ फलङ्गळ् ऐश्वर्यकैवल्यमोक्षङ्गळ् मूऩ्ऱु इम्मन्त्रम् मूऩ्ऱु वेदसारम् ऎऩ्ऱ चमत्कारम् इङ्गे करुत्तिलुळ्ळतु.  \n\n"
    "यत्र विष्णोश्च लक्ष्म्याश्च शेषित्वे तुल्यतोदिता ।  \n"
    "कठवल्ल्याम् इमं श्रेष्ठनारायणमनुं भजे ॥  \n\n"
    "श्रीमते निगमान्तगुरवे नमः  \n"
    "मूलमन्त्राधिकारम् मुऱ्ऱुम्. 27."
)


def _get_adh_uv_refs(adh: int) -> List[Tuple[Path, Detail]]:
    refs: List[Tuple[Path, Detail]] = []
    for fp in find_adh_sarva_files(adh):
        txt = fp.read_text(encoding="utf-8")
        for b in parse_details(txt, recursive=True, skip_js_includes=True):
            if b.title.strip() == UV_TITLE:
                refs.append((fp, b))
    return refs


def _replace_uv_blocks(updates: Dict[Path, List[Tuple[int, int, str]]]) -> int:
    """Apply exact span replacements (empty string removes the block cleanly)."""
    fc = 0
    for fp, repls in sorted(updates.items()):
        raw = fp.read_text(encoding="utf-8")
        out: List[str] = []
        pos = 0
        for s, e, new_body in sorted(repls):
            out.append(raw[pos:s])
            if new_body.strip():
                out.append(f"<details><summary>{UV_TITLE}</summary>\n\n{new_body.strip()}\n</details>")
            else:
                # Strip any extra blank line left behind
                if out and out[-1].endswith("\n\n"):
                    out[-1] = out[-1][:-1]
            pos = e
        out.append(raw[pos:])
        new_raw = re.sub(r"\n{3,}", "\n\n", "".join(out)).strip() + "\n"
        assert new_raw.count("<details") == new_raw.count("</details>"), fp
        if new_raw != raw:
            fp.write_text(new_raw, encoding="utf-8")
            fc += 1
    return fc


def _insert_uv_into_cluster(fp: Path, cluster_idx: int, body_txt: str) -> None:
    """Insert a new UV block into cluster ``cluster_idx`` inside ``सर्वाष् टीकाः`` before ``माडभूषण`` (or at end)."""
    raw = fp.read_text(encoding="utf-8")
    top = parse_details(raw, recursive=False, skip_js_includes=True)
    ci = -1
    target_tikah: Optional[Detail] = None
    for b in top:
        t = b.title.strip()
        if t.startswith("विश्वास-प्रस्तुतिः"):
            ci += 1
        elif t == "सर्वाष् टीकाः" and ci == cluster_idx:
            target_tikah = b
            break
    assert target_tikah is not None, f"Cluster {cluster_idx} सर्वाष् टीकाः not found in {fp}"
    inners = parse_details(target_tikah.body_raw, recursive=False, skip_js_includes=True)
    new_blk = f"<details><summary>{UV_TITLE}</summary>\n\n{body_txt.strip()}\n</details>"
    # Insert right before माडभूषण* if present, else at end of सर्वाष् टीकाः
    mb = next((ib for ib in inners if ib.title.strip().startswith(MB_PREFIX)), None)
    if mb is not None:
        base_off = target_tikah.start + target_tikah.raw.find(target_tikah.body_raw)
        ins_pos = base_off + mb.start
        new_raw = raw[:ins_pos] + new_blk + "\n\n" + raw[ins_pos:]
    else:
        cl_pos = target_tikah.end - len("</details>")
        new_raw = raw[:cl_pos].rstrip() + "\n\n" + new_blk + "\n</details>" + raw[target_tikah.end:]
    new_raw = re.sub(r"\n{3,}", "\n\n", new_raw).strip() + "\n"
    assert new_raw.count("<details") == new_raw.count("</details>"), fp
    fp.write_text(new_raw, encoding="utf-8")


def _split_at_marker(text: str, pat: str, *, include_match_in_left: bool) -> Tuple[str, str]:
    m = re.search(pat, text, flags=re.M)
    assert m is not None, f"Pattern {pat!r} not found in:\n{text[:400]}...{text[-400:]}"
    cut = m.end() if include_match_in_left else m.start()
    return text[:cut].strip(), text[cut:].strip()


def _join_clean(a: str, b: str, *, glue: str = "\n\n") -> str:
    a, b = a.strip(), b.strip()
    if not a:
        return b
    if not b:
        return a
    return f"{a}{glue}{b}"


def fix_all_boundaries() -> int:
    # Load every adhikara's UV blocks into mutable lists [(fp, Detail, text)]
    adh_uv: Dict[int, List[Tuple[Path, Detail, str]]] = {
        a: [(fp, d, d.body.strip()) for fp, d in _get_adh_uv_refs(a)]
        for a in range(33)
    }

    def _set(a: int, idx: int, new_text: str) -> None:
        fp, d, _ = adh_uv[a][idx]
        adh_uv[a][idx] = (fp, d, new_text.strip())

    def _get(a: int, idx: int) -> str:
        return adh_uv[a][idx][2]

    # 1. 00 -> 01: everything after `कुरुबरम्बरासारविस्तरम् मुऱ्ऱिऱ्ऱु.` moves to start of 01 (joining रहस् + यार्त्तङ्गळै)
    left0, right0 = _split_at_marker(_get(0, -1), r"कुरुबरम्बरासारविस्तरम्\s+मुऱ्ऱिऱ्ऱु\.", include_match_in_left=True)
    _set(0, -1, left0)
    assert right0.endswith("रहस्")
    _set(1, 0, right0 + _get(1, 0))

    # 2. 02 -> 03: move blk 0 + top of blk 1 (up through `सारनिष्कर्षादिगारम् मुऱ्ऱुम्.`) from 03 to end of 02
    l3_0 = _get(3, 0)
    l3_1_top, l3_1_rest = _split_at_marker(_get(3, 1), r"सारनिष्कर्षादिगारम्\s+मुऱ्ऱुम्\.", include_match_in_left=True)
    _set(2, -1, _join_clean(_get(2, -1), _join_clean(l3_0, l3_1_top)))
    _set(3, 0, "")
    _set(3, 1, l3_1_rest)

    # 3. 03 -> 04: split 03 last block at `प्रदाऩप्रदितन्त्रादिगारम् मुऱ्ऱुम्` (moving `अर्थबञ्जगादिगारम्...पञ्ज` to start of 04)
    l3_end, r3_end = _split_at_marker(_get(3, -1), r"प्रदाऩप्रदितन्त्रादिगारम्\s+मुऱ्ऱुम्", include_match_in_left=True)
    assert r3_end.startswith("अर्थबञ्जगादिगारम्") and r3_end.endswith("पञ्ज")
    _set(3, -1, l3_end)
    _set(4, 0, r3_end + _get(4, 0))

    # 4. 04 -> 05: move top of 05 blk 0 (up through `अर्थ पञ्जकादिगारम् मुऱ्ऱिऱ्ऱु.`) to end of 04 (तिव्य + दम्पति)
    l5_top, l5_rest = _split_at_marker(_get(5, 0), r"अर्थ\s+पञ्जकादिगारम्\s+मुऱ्ऱिऱ्ऱु\.", include_match_in_left=True)
    assert _get(4, -1).endswith("तिव्य") and l5_top.startswith("दम्पति")
    _set(4, -1, _get(4, -1) + l5_top)
    _set(5, 0, l5_rest)

    # 5. 06 -> 07: move trailing `श्रीमते निगमान्द महादेशिगाय नमः` from 06 to start of 07
    l6, r6 = _split_at_marker(_get(6, -1), r"श्रीमते\s+निगमान्द\s+महादेशिगाय\s+नमः", include_match_in_left=False)
    _set(6, -1, l6)
    _set(7, 0, _join_clean(r6, _get(7, 0), glue="\n"))

    # 6. 07 -> 08: move top of 08 blk 0 (up through `मुमुक्षुत्वादिगारम् मुऱ्ऱुम्.`) to end of 07 (श्रीभाष्य + कारर्)
    l8_top, l8_rest = _split_at_marker(_get(8, 0), r"मुमुक्षुत्वादिगारम्\s+मुऱ्ऱुम्\.", include_match_in_left=True)
    assert _get(7, -1).endswith("श्रीभाष्य") and l8_top.startswith("कारर्")
    _set(7, -1, _get(7, -1) + l8_top)
    _set(8, 0, l8_rest)

    # 7. 08 -> 09: move 09 blk 0 + top of 09 blk 1 (up through `अदिगारि विबागादिगारम् मुऱ्ऱुम्.`) to end of 08
    l9_0 = _get(9, 0)
    l9_1_top, l9_1_rest = _split_at_marker(_get(9, 1), r"अदिगारि\s+विबागादिगारम्\s+मुऱ्ऱुम्\.", include_match_in_left=True)
    _set(8, -1, _join_clean(_get(8, -1), _join_clean(l9_0, l9_1_top, glue=" ")))
    _set(9, 0, "")
    _set(9, 1, l9_1_rest)

    # 8. 09 -> 10: move top of 10 blk 0 (up through `उपायविबागादिगारम् मुऱ्ऱुम्.`) to end of 09
    l10_top, l10_rest = _split_at_marker(_get(10, 0), r"उपायविबागादिगारम्\s+मुऱ्ऱुम्\.", include_match_in_left=True)
    _set(9, -1, _join_clean(_get(9, -1), l10_top, glue=" "))
    _set(10, 0, l10_rest)

    # 9. 10 -> 11: move `श्रीमते निगमान्द कुरवे नमः... / परिगरविबागादिगारम् 11.` from end of 10 to start of 11
    l10_end, r10_end = _split_at_marker(_get(10, -1), r"प्रपत्ति\s+योक्यादिगारम्\s+मुऱ्ऱुम्", include_match_in_left=True)
    _set(10, -1, l10_end)
    _set(11, 0, _join_clean(r10_end, _get(11, 0)))

    # 10. 11 -> 12: move top of 12 blk 0 (up through `परिगरविबागादिगारम् मुऱ्ऱुम्.`) to end of 11
    l12_top, l12_rest = _split_at_marker(_get(12, 0), r"परिगरविबागादिगारम्\s+मुऱ्ऱुम्\.", include_match_in_left=True)
    _set(11, -1, _join_clean(_get(11, -1), l12_top, glue=" "))
    _set(12, 0, l12_rest)

    # 11. 13 -> 14: move top of 14 blk 0 (up through `कृतकृत्यादिगारम् मुऱ्ऱुम्.`) to end of 13
    l14_top, l14_rest = _split_at_marker(_get(14, 0), r"कृतकृत्यादिगारम्\s+मुऱ्ऱुम्\.", include_match_in_left=True)
    _set(13, -1, _join_clean(_get(13, -1), l14_top, glue=" "))
    _set(14, 0, l14_rest)

    # 12. 15 -> 16: move `श्रीमते निगमान्द कुरवे नमः / पुरुषार्त्त काष्टादिगारम्.` from end of 15 to start of 16
    l15_end, r15_end = _split_at_marker(_get(15, -1), r"उत्तर\s+कृत्यादिगारम्\s+मुऱ्ऱुम्\.", include_match_in_left=True)
    _set(15, -1, l15_end)
    _set(16, 0, _join_clean(r15_end, _get(16, 0), glue="\n"))

    # 13. 16 -> 17: move top of 17 blk 0 (up through `पुरुषार्त्त काष्ट्टादिगारम् मुऱ्ऱुम्.`) to end of 16
    l17_top, l17_rest = _split_at_marker(_get(17, 0), r"पुरुषार्त्त\s+काष्ट्टादिगारम्\s+मुऱ्ऱुम्\.", include_match_in_left=True)
    _set(16, -1, _join_clean(_get(16, -1), l17_top))
    _set(17, 0, l17_rest)

    # 14. 19 -> 20: move top of 20 blk 0 (up through `स्तान विशेषादिगारम् मुऱ्ऱुम्.`) to end of 19
    l20_top, l20_rest = _split_at_marker(_get(20, 0), r"स्तान\s+विशेषादिगारम्\s+मुऱ्ऱुम्\.", include_match_in_left=True)
    _set(19, -1, _join_clean(_get(19, -1), l20_top))
    _set(20, 0, l20_rest)

    # 15. 20 -> 21: move top of 21 blk 0 (up through `निर्याणदिगारम् मुऱ्ऱुम् 20`) to end of 20
    l21_top, l21_rest = _split_at_marker(_get(21, 0), r"निर्याणदिगारम्\s+मुऱ्ऱुम्\s+20", include_match_in_left=True)
    _set(20, -1, _join_clean(_get(20, -1), l21_top, glue=" "))
    _set(21, 0, l21_rest)

    # 16. 21 -> 22: move whole last block of 21 (`21 / श्रीमते ... पर्यङ्गा`) to start of 22 (`रोहणम्...`)
    b21_tail = re.sub(r"^21\s*\n+", "", _get(21, -1)).strip()
    assert b21_tail.endswith("पर्यङ्गा")
    _set(21, -1, "")
    _set(22, 0, b21_tail + _get(22, 0))

    # 17. 23 -> 24: split 23 last at `चित्तोबाय सोदऩादिगारम् मुऱ्ऱुम् 23.` + join `(अधिकरणमावदु—` + `अदिगारम्;`
    #     from 24/02_prayojanam.md blk 0, and place 24.1 sloka commentary into 24/01_sangatiH.md Cluster 1!
    l23_end, r23_end = _split_at_marker(_get(23, -1), r"चित्तोबाय\s+सोदऩादिगारम्\s+मुऱ्ऱुम्\s+23\.", include_match_in_left=True)
    _set(23, -1, l23_end)
    l24_top, l24_rest = _split_at_marker(_get(24, 0), r"दिशति—अळिक्किऱाऩ्\.", include_match_in_left=True)
    assert r23_end.endswith("(अधिकरणमावदु—") and l24_top.startswith("अदिगारम्;")
    ch24_01_body = r23_end + l24_top
    _set(24, 0, l24_rest)

    # 18. 24 -> 25: move tail of 24 after `साध्योपाय सोदनादिगारम् मुऱ्ऱुम्.` to start of 25
    l24_end, r24_end = _split_at_marker(_get(24, -1), r"साध्योपाय\s+सोदनादिगारम्\s+मुऱ्ऱुम्\.", include_match_in_left=True)
    _set(24, -1, l24_end)
    _set(25, 0, _join_clean(r24_end, _get(25, 0), glue=" "))

    # 19. 25 -> 26: move top of 26 blk 0 (up through `प्रबावव्यवस्तादिगारम् मुऱ्ऱुम्.\n25.`) to end of 25
    l26_top, l26_rest = _split_at_marker(_get(26, 0), r"प्रबावव्यवस्तादिगारम्\s+मुऱ्ऱुम्\.\s*\n+\s*25\.", include_match_in_left=True)
    _set(25, -1, _join_clean(_get(25, -1), l26_top, glue=" "))
    _set(26, 0, l26_rest)

    # 20. 27 -> 28: append recovered ending from v2 idx 309 to 27 last, and prepend 28's header above `28`
    _set(27, -1, _get(27, -1) + CH27_RECOVERED_TAIL)
    _set(28, 0, "श्रीः\nश्रीमते निगमान्दगुरवे नमः\nद्वयाधिकारम्.\n" + _get(28, 0))

    # 21. 28 -> 29: move `श्रीमते निगमान्दगुरवे नमः...` from end of 28 to start of 29
    l28_end, r28_end = _split_at_marker(_get(28, -1), r"त्वयादिगारम्\s*\(28\)\s*मुऱ्ऱुम्\.", include_match_in_left=True)
    _set(28, -1, l28_end)
    _set(29, 0, _join_clean(r28_end, _get(29, 0)))

    # 22. 29 -> 30: move top of 30 blk 0 (up through `पदवाक्ययोजनाबागम् मुऱ्ऱुम् (3)`) to end of 29 (प्र + पन्दि)
    l30_top, l30_rest = _split_at_marker(_get(30, 0), r"पदवाक्ययोजनाबागम्\s+मुऱ्ऱुम्\s*\(3\)", include_match_in_left=True)
    assert _get(29, -1).endswith("प्र") and l30_top.startswith("पन्दि")
    _set(29, -1, _get(29, -1) + l30_top)
    _set(30, 0, l30_rest)

    # 23. 30 -> 31: move `श्रीमते निगमान्दगुरवे नमः... / शिष्यकृत्यादिगारम्.` from end of 30 to start of 31
    l30_end, r30_end = _split_at_marker(_get(30, -1), r"आचार्यकृत्यादिगारम्\s+मुऱ्ऱुम्-30", include_match_in_left=True)
    _set(30, -1, l30_end)
    _set(31, 0, _join_clean(r30_end, _get(31, 0), glue="\n"))

    # 24. 31 -> 32: move top of 32 blk 0 (up through `शिष्यकृत्यादिगारम् मुऱ्ऱुम्.\n(31)`) to end of 31 (उत्क्रु + ष्टमाग)
    l32_top, l32_rest = _split_at_marker(_get(32, 0), r"शिष्यकृत्यादिगारम्\s+मुऱ्ऱुम्\.\s*\n+\s*\(31\)", include_match_in_left=True)
    assert _get(31, -1).endswith("उत्क्रु") and l32_top.startswith("ष्टमाग")
    _set(31, -1, _get(31, -1) + l32_top)
    _set(32, 0, l32_rest)

    # Write all modified UV blocks back
    updates: Dict[Path, List[Tuple[int, int, str]]] = {}
    for a, lst in adh_uv.items():
        for fp, d, new_txt in lst:
            if new_txt != d.body.strip():
                updates.setdefault(fp, []).append((d.start, d.end, new_txt))
    fc = _replace_uv_blocks(updates)

    # Insert ch24_01_body into 24/01_sangatiH.md Cluster 1 (यथाऽधिकरणं प्रभुर्...)
    p24_01 = find_adh_sarva_files(24)[0]
    _insert_uv_into_cluster(p24_01, cluster_idx=1, body_txt=ch24_01_body)
    print(f"Fixed all 24 adhikāra boundaries across {fc + 1} files.")
    return fc + 1


if __name__ == "__main__":
    fix_all_boundaries()

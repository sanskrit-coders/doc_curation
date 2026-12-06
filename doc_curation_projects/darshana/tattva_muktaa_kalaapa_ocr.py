"""Parsers and interleavers for Tattvamuktākalāpa OCR editions.

Covers:
1. ``rAghavAchAryaH_1900.pdf.txt`` (Saras 2–5): Sarvārthasiddhi, Uttamūr Vīrarāghava's
   *Alabhyalābha*, and Vādhūla-Śrīnivāsa's *Gūḍhārtha-vivṛti*.
2. ``AnandadAyinI_bhAvaprakAshaH_1..4.pdf.txt`` (Mysore Vols. 1–4: Sara 1 vv.1–70;
   Sara 2 vv.1–30; Sara 3 vv.1–80): Narasiṁha-deva's *Ānandadāyinī* and
   Abhinava-Raṅganātha's *Bhāvaprakāśa*.
3. ``subodhinI_kn`` (Saras 2, 4, 5): Koṭṭamaṅgalam Varadācārya's *Subodhinī* (Kannada).
4. ``kANiyam-pAkkam-devanAthaH`` & ``vAsudeva-tAtAryaH`` (Saras 1–3): Tamil commentaries.
"""

from collections import defaultdict
from dataclasses import dataclass
import glob
import os
import re
from typing import Dict, List, Optional, Tuple

from doc_curation.md.content_processor.details import common
from doc_curation.md.file import MdFile


STATIC_DIR_BASE = "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/static/tattvam/venkaTa-nAtha-shAkhA/venkaTanAthaH/tattva-muktA-kalApaH/sarvASh_TIkAH"
TMK_CONTENT_BASE = "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/venkaTanAthaH/tattva-muktA-kalApaH_sarvArtha-siddhiH"
TIKA_OCR_DIR = f"{TMK_CONTENT_BASE}/TIkAntarANi"
SUBODHINI_KN_DIR = f"{TMK_CONTENT_BASE}/navya-mangala-varadaH/subodhinI_kn"
PRAMANA_SS_SRINIVASA_01 = "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/pramANa-sankalanam/desika-vedanta_tattvamuktakalapa/sarvarthasiddhi_srinivasa/01.md"

DEV_DIGITS = str.maketrans("०१२३४५६७८९", "0123456789")
ASCII_TO_DEV = str.maketrans("0123456789", "०१२३४५६७८९")

RAGHAVA_SARAS = [
    ("2_jIva-saraH", 2, 75),
    ("3_nAyaka-saraH", 3, 80),
    ("4_buddhi-saraH", 4, 135),
    ("5_adravya-saraH", 5, 140),
]

CANONICAL_PREFIX_ORDER = [
    "मूलम्",
    "पाठाः",
    "वरदार्य-सर्वङ्-कषा",
    "वरदार्य-सर्वाङ्कषा",
    "वरदार्य-सर्वङ्-कषा-पाठान्तरम्",
    "वरदार्य-सर्वाङ्कषा-पाठान्तरम्",
    "वरदार्य-सुबोधिनी",
    "ಕನ್ನಡ",
    "काणियम्-पाक्कम् देवनाथः",
    "वासुदेव-तातार्यः",
    "सर्वार्थसिद्धिः",
    "नरसिंह-देवः आनन्ददायिनी",
    "उत्तमूरु-वीरराघवः अलभ्यलाभः",
    "वाधूल-श्रीनिवासः गूढार्थ-विवृतिः",
    "सौम्य-वरद-रामानुज",
    "अभिनव-रङ्गनाथः भाव-प्रकाशः",
    "विश्वास-टिप्पनी",
]


def norm_dev(s: str) -> str:
    return re.sub(r"[^अ-ह]", "", s)


def ocr_fold(s: str) -> str:
    return norm_dev(s).translate(str.maketrans("षपशसबवनणथधभम", "पपससबबणणततबम"))


def to_dev_num(num: int, pad2: bool = True) -> str:
    s = f"{num:02d}" if (pad2 and num < 100) else str(num)
    return s.translate(ASCII_TO_DEV)


def order_rank(title: str) -> int:
    if title.startswith("वरदार्य-सर्वङ्-कषा-पाठान्तरम्") or title.startswith("वरदार्य-सर्वाङ्कषा-पाठान्तरम्"):
        return 3
    if title.startswith("वरदार्य-सर्वङ्-कषा") or title.startswith("वरदार्य-सर्वाङ्कषा"):
        return 2
    for idx, pfx in enumerate(CANONICAL_PREFIX_ORDER):
        if title.startswith(pfx):
            return idx
    return len(CANONICAL_PREFIX_ORDER)


def make_details_block(summary: str, body: str) -> str:
    return f"<details><summary>{summary}</summary>\n\n{body.strip()}\n</details>"


def rebuild_details_content(existing_blocks: List[common.DetailBlock], new_blocks: List[Tuple[str, str]]) -> str:
    """Preserve existing top-level blocks verbatim, append non-colliding new blocks, and sort canonically."""
    combined = [(b.title, b.raw.strip()) for b in existing_blocks]
    existing_titles = [b.title for b in existing_blocks]
    for summary, body in new_blocks:
        if not body.strip():
            continue
        pfx = summary.split(" - ")[0].strip()
        if any(t.startswith(pfx) for t in existing_titles):
            continue
        combined.append((summary, make_details_block(summary, body)))

    indexed = [(order_rank(title), idx, raw_blk) for idx, (title, raw_blk) in enumerate(combined)]
    indexed.sort(key=lambda x: (x[0], x[1]))
    return "\n\n".join(x[2] for x in indexed) + "\n"


def load_sarash_verses(sarvash_dir: str = STATIC_DIR_BASE) -> Dict[str, List[dict]]:
    data = {}
    for sara_dir, _, count in RAGHAVA_SARAS:
        files = sorted(glob.glob(os.path.join(sarvash_dir, sara_dir, "[0-9]*.md")))
        assert len(files) == count, f"{sara_dir}: expected {count}, got {len(files)}"
        verses = []
        for idx, f in enumerate(files, 1):
            txt = open(f).read()
            m_mula = re.search(r"<details><summary>मूलम्</summary>\s*(.*?)\s*</details>", txt, re.S)
            m_ss = re.search(r"<details><summary>सर्वार्थसिद्धिः.*?</summary>\s*(.*?)\s*</details>", txt, re.S)
            verses.append({
                "num": idx,
                "file": f,
                "mula": m_mula.group(1).strip() if m_mula else "",
                "existing_ss": m_ss.group(1).strip() if m_ss else None,
            })
        data[sara_dir] = verses
    return data


# --- rAghavAchAryaH_1900.pdf.txt parser & interleaver ---

@dataclass
class TokenLine:
    raw_idx: int
    text: str
    page_break_before: bool = False
    page_num: Optional[int] = None


RUNNING_HDR_RE = re.compile(
    r"(?:सव्या[ख्यस्य]*\s*सर्वार्थसिद्धिसमेत[ः:]?|स[न्न्यम्ध]+्या[ख्यस्य]*\s*स[र्वव]*ार्थसिद्धिसमेत[ः:]?|तत्त्व?मुक्ता[कफ]लाप[ः:]?|त[त्तत्वस्त्य]+मुक्ता[कफ]लाप[ः:]?|नवमुक्ताकलाप[ः:]?|मुक्ता[कफ]लाप[ः:]?)"
    r"\s*[:ः]?\s*(?:1\s*[:ः]?\s*)?(?:स\.?\s*[0-9०-९]+\.?[,;]?\s*)?(?:[श्लोमोसलोनग्लो]+\.?\s*[,.:;\s]*[0-9०-९,\.\-\s]*)?$"
)
GENERAL_SHORT_HDR_RE = re.compile(
    r"^.{0,45}स\.?\s*[2-5][\.,\s]+(?:श्लो|लो|ग्लो|मो|सो|तलो|नलो)[.,\s0-9०-९\-]*$"
)
LEADING_HDR_RE = re.compile(
    r"^(?:सव्या[ख्यस्य]*\s*सर्वार्थसिद्धिसमेत[ः:]?|तत्त्व?मुक्ता[कफ]लाप[ः:]?|मुक्ता[कफ]लाप[ः:]?)\s*[:ः]?\s*स\.?\s*[0-9०-९]+\.?\s*[श्लोमोसलोनग्लो]+\.?\s*[0-9०-९,\.\-]+\s+"
)
MARKER_ONLY_RE = re.compile(r"^(?:श्री|प्र|अ|ए|15|LIC|LB|LLB|Q1|Q2|Q\]|Qf|Q|af|of|ai|al|ar|a|f|ff|B|L|बी|०१|१|२|2)\s*[-–—.]+$")
INLINE_MARKER_RE = re.compile(
    r"(?:^|(?<=[।॥\s]))((?:श्री|15|LIC|LB|LLB|Q1|Q2|Q\]|Qf|af|of|ai|al|ar|बी|०१)\s*[-–—]+)(?=\s*\S|\s*$)"
)
VS_PREFIX_RE = re.compile(r"^(?:प्र|15|45|LIC|LB|LLB|Q1|Q2|B|L|ए)\s*[-–—]+")
AL_PREFIX_RE = re.compile(r"^(?:श्री|अ|अं|Qf|बी|2|4)\s*[-–—]+")
ANY_FN_PREFIX_RE = re.compile(
    r"^(?:श्री|प्र|अ|अं|15|45|LIC|LB|LLB|Q1|Q2|Q\]|Qf|Q|af|of|ai|al|ar|a|f|ff|A|B|L|ए|बी|री|०१|१|२|2|4|9)\s*[-–—]+"
    r"|^[-–—]+\s+(?=\S)"
    r"|^[-–—]+$"
    r"|^•\s+"
)
SHLOKA_QUOTE_RE = re.compile(r"^(?:श्लो|लो|ग्लो)\s*[-–—]+")
SIG_MARK_RE = re.compile(
    r"^(?:[क-हऋएऐओऔA-Za-z$£]{1,2}\s*[-–—]+\s*\d{1,3}|[क-ह]\u094d[क-ह]\s*[-–—]+\s*\d{1,3}|[-–—]{1,2}\s*\d{2,3})$"
)
STRIP_MARKER_RE = re.compile(
    r"^(?:ai-\s*श्री\s+|(?:श्री|प्र|अ|अं|15|45|LIC|LB|LLB|Q1|Q2|Q\]|Qf|Q|af|of|ai|al|ar|a|f|ff|A|B|L|ए|बी|री|०१|१|२|2|4|9|@+)\s*[-–—]+\s*|[-–—]+\s+|•\s*)"
)


def fix_raghava_raw_lines(raw_lines: List[str]) -> List[str]:
    """Un-swap the 5 swapped 2-page spans and drop the 3 duplicated page blocks in lines 1..8832."""
    def sl(a: int, b: int) -> List[str]:
        return raw_lines[a - 1 : b]

    out = []
    out += sl(1, 2937)
    out += sl(2956, 2972)
    out += sl(2938, 2955)
    out += sl(2973, 4586)
    out += sl(4605, 4738)
    out += sl(4757, 4772)
    out += sl(4739, 4756)
    out += sl(4773, 6050)
    out += sl(6066, 6086)
    out += sl(6051, 6065)
    out += sl(6087, 6131)
    out += sl(6143, 6155)
    out += sl(6132, 6142)
    out += sl(6156, 6567)
    out += sl(6583, 8245)
    out += sl(8271, 8288)
    out += sl(8246, 8270)
    out += sl(8289, 8745)
    out += sl(8767, 8832)
    return out


def clean_raghava_stream(fixed_lines: List[str], start_1b: int, end_1b: int) -> List[TokenLine]:
    tokens: List[TokenLine] = []
    pending_pb = False
    pending_pg = None

    for idx in range(start_1b - 1, end_1b):
        line = fixed_lines[idx].strip()
        if not line:
            continue
        if re.fullmatch(r"\d{3}", line):
            n = int(line)
            if 200 <= n <= 820 or line == "007":
                pending_pb = True
                pending_pg = n
                continue
        m_lead = LEADING_HDR_RE.match(line)
        if m_lead:
            pending_pb = True
            line = line[m_lead.end():].strip()
            if not line:
                continue
        if (
            RUNNING_HDR_RE.match(line)
            or (len(line) < 75 and GENERAL_SHORT_HDR_RE.match(line))
            or (len(line) < 75 and re.search(r"(?:सव्या|सन्न्या|सम्या|सत्या|संध्या|तत्त्वमु|तत्वमु|तवमु|तस्त्यमु|तत्त्यमु|तस्वमु|नवमुक्ता|मुक्ता[कफ]लाप|सर्वार्थसिद्धिसमेत|सर्थसिद्धिसमेत|सपर्वसिद्धिसमेत)", line) and re.search(r"स\.?\s*[2-5]", line))
        ):
            pending_pb = True
            continue
        m_trail = re.search(
            r"(?:तत्त्व?मुक्ता[कफ]लाप|त[त्तत्वस्त्य]+मुक्ता[कफ]लाप|नवमुक्ताकलाप|मुक्ता[कफ]लाप|सव्या[ख्यस्य]*\s*सर्वार्थसिद्धिसमेत)[ः:]?\s*स\.?\s*[2-5].*$",
            line,
        )
        trailing_hdr = False
        if m_trail and m_trail.start() > 0:
            line = line[:m_trail.start()].strip()
            trailing_hdr = True

        if not re.search(r"[अ-ह०-९]", line) and not MARKER_ONLY_RE.match(line):
            continue
        if re.fullmatch(r"[0-9\-\.\s,;:'\"=><\]\[\(\)\{\}/\\|_*+~!?@#$%^&a-zA-Z।॥]+", line) and not MARKER_ONLY_RE.match(line):
            continue

        new_parts = []
        last = 0
        for m in re.finditer(r"[।॥]+\s*[०-९0-9]+\s*[।॥]+", line):
            after = line[m.end():].lstrip()
            if after and not re.match(r"^(?:इति\b|इत्यु|इती|इत्यादि)", after):
                seg = line[last:m.end()].strip()
                if seg:
                    new_parts.append(seg)
                last = m.end()
        rem = line[last:].strip()
        if rem:
            new_parts.append(rem)

        final_parts = []
        for p in new_parts:
            l1 = 0
            for m in INLINE_MARKER_RE.finditer(p):
                if m.start() > l1 + 3:
                    before = p[l1:m.start()].strip()
                    if before:
                        final_parts.append(before)
                    l1 = m.start()
            rem1 = p[l1:].strip()
            if rem1:
                l2 = 0
                for m2 in re.finditer(r"(?<=[।॥'])\s+\(\s*\d{2,3}\s*\)\s+\S", rem1):
                    b2 = rem1[l2:m2.start()].strip()
                    if b2:
                        final_parts.append(b2)
                    l2 = m2.start() + 1
                r2 = rem1[l2:].strip()
                if r2:
                    final_parts.append(r2)

        for fp in final_parts:
            tokens.append(TokenLine(raw_idx=idx + 1, text=fp, page_break_before=pending_pb, page_num=pending_pg))
            pending_pb = False
            pending_pg = None
        if trailing_hdr:
            pending_pb = True

    # Pass 2: signature marks, missing-closing-danda splits, inline splits, standalone markers
    out: List[TokenLine] = []
    for t in tokens:
        text = t.text
        if SIG_MARK_RE.match(text) or re.fullmatch(r"[०-९]?\d{3}", text) or re.fullmatch(r"[0-9०-९\.]+\s*(?:हो|लो|श्लो|मो)\.?\s*[0-9०-९\.,\-]+", text):
            out.append(TokenLine(raw_idx=t.raw_idx, text="__HDR_PB__", page_break_before=True))
            continue

        pieces = []
        last = 0
        for m in re.finditer(r"॥\s*([०-९0-9]+)(?=\s+(?!॥|इति|इत्य|इती|तत्र|अत्र)(\S.{8,}))", text):
            after = m.group(2)
            if re.match(r"^(?:\(\d+\)|(?:4|45|2|9|श्री|अ|प्र|af|ai|15|LIC|LB)?\s*[-–—])", after) or len(after) > 25:
                seg = text[last:m.end()].strip()
                if seg:
                    pieces.append(seg)
                last = m.end()
        rem = text[last:].strip()
        if rem:
            pieces.append(rem)

        final_pieces = []
        for p in pieces:
            l2 = 0
            for m in re.finditer(r"(?<=॥)\s+(?=(?:4|45|2|9|श्री|प्र|अ|af|of|ai|15|LIC|LB|Q1|Q2)?\s*[-–—]+\s*\S)", p):
                seg = p[l2:m.start()].strip()
                if seg:
                    final_pieces.append(seg)
                l2 = m.end()
            r2 = p[l2:].strip()
            if r2:
                final_pieces.append(r2)

        for idx_p, fp in enumerate(final_pieces):
            if len(fp) < 75 and re.search(r"(?:सर्वार्थसि|मुक्ता[कफ]ला|कलाप|स्यान्यसर्वार्थ).{0,20}[2-5]\s*[.,\s]+(?:श्लो|लो|ग्लो|से|मो|[0-9०-९]+)", fp):
                out.append(TokenLine(raw_idx=t.raw_idx, text="__HDR_PB__", page_break_before=True))
                continue
            out.append(TokenLine(
                raw_idx=t.raw_idx,
                text=fp,
                page_break_before=(t.page_break_before if idx_p == 0 else False),
                page_num=(t.page_num if idx_p == 0 else None),
            ))

    collapsed: List[TokenLine] = []
    pb_next = False
    pending_marker = ""
    for t in out:
        if t.text == "__HDR_PB__":
            pb_next = True
            continue
        txt = t.text.strip()
        m_al2 = re.search(r"अल[भम]्य\s*ला[भम]े\s*जीव.*$", txt)
        if m_al2 and m_al2.start() > 15:
            p1, p2 = txt[:m_al2.start()].strip(), txt[m_al2.start():].strip()
            collapsed.append(TokenLine(raw_idx=t.raw_idx, text=(pending_marker + " " + p1).strip() if pending_marker else p1, page_break_before=t.page_break_before or pb_next, page_num=t.page_num))
            collapsed.append(TokenLine(raw_idx=t.raw_idx, text=p2, page_break_before=False))
            pending_marker, pb_next = "", False
            continue
        if "बाधकाभावाच्श्चेति भावः ॥" in txt and "भाषायोगात्" in txt:
            idx_s = txt.find("भावः ॥") + len("भावः ॥")
            p1, p2 = txt[:idx_s].strip(), txt[idx_s:].strip()
            collapsed.append(TokenLine(raw_idx=t.raw_idx, text=(pending_marker + " " + p1).strip() if pending_marker else p1, page_break_before=t.page_break_before or pb_next, page_num=t.page_num))
            if p2:
                collapsed.append(TokenLine(raw_idx=t.raw_idx, text=p2, page_break_before=False))
            pending_marker, pb_next = "", False
            continue
        if re.fullmatch(r"(?:श्री|प्र|अ|अं|15|45|LIC|LB|LLB|Q1|Q2|Q\]|Qf|Q|af|of|ai|al|ar|a|f|ff|B|L|ए|बी|री|०१|१|२|2|4|9)\s*[-–—.]*", txt):
            pending_marker = (pending_marker + " " + txt).strip() if pending_marker else txt
            if t.page_break_before or pb_next:
                pb_next = True
            continue
        if pending_marker:
            txt = f"{pending_marker} {txt}" if txt else pending_marker
            pending_marker = ""
        collapsed.append(TokenLine(raw_idx=t.raw_idx, text=txt, page_break_before=t.page_break_before or pb_next, page_num=t.page_num))
        pb_next = False
    return collapsed


def _is_mula_end_tok(text: str, vnum: int) -> bool:
    for m in re.finditer(r"(?:^|[।॥]+|\s)\s*([०-९0-9]+)\s*[।॥!]*\s*$", text):
        try:
            if int(m.group(1).translate(DEV_DIGITS)) == vnum:
                return True
        except ValueError:
            pass
    for m in re.finditer(r"[।॥]+\s*([०-९0-9]+)\s*[।॥!]+", text):
        try:
            if int(m.group(1).translate(DEV_DIGITS)) == vnum:
                return True
        except ValueError:
            pass
    return False


def _ends_with_verse_num(text: str, vnum: int) -> bool:
    s = text.strip()
    m = re.search(r"(?:[।॥]+|\s)\s*([०-९0-9]+)\s*[।॥]*\s*$", s)
    if not m or not re.search(r"[।॥]", s[max(0, m.start() - 3):]):
        return False
    try:
        return int(m.group(1).translate(DEV_DIGITS)) == vnum
    except ValueError:
        return False


def match_mula_spans_dp(tokens: List[TokenLine], verses: List[dict]) -> Dict[int, Tuple[int, int, float, List[int]]]:
    n_tok = len(tokens)
    n_v = len(verses)
    norm_toks = [norm_dev(t.text) for t in tokens]
    cand_lists = []
    for v in verses:
        vnum = v["num"]
        nm = norm_dev(v["mula"])
        grams = [nm[j:j+4] for j in range(0, max(1, len(nm) - 4), 4)]
        head_grams = [nm[j:j+4] for j in range(0, min(28, max(1, len(nm) - 4)), 3)]
        tail_grams = [nm[j:j+4] for j in range(max(0, len(nm) - 28), max(1, len(nm) - 4), 3)]
        cands = []
        for i in range(n_tok):
            nt = norm_toks[i]
            if len(nt) < 4:
                continue
            head_hits = sum(1 for g in head_grams if g in nt)
            all_hits_i = sum(1 for g in grams if g in nt)
            fn_pfx = bool(ANY_FN_PREFIX_RE.match(tokens[i].text) and not SHLOKA_QUOTE_RE.match(tokens[i].text))
            if fn_pfx and head_hits < 3 and all_hits_i < 4:
                continue
            has_num_pfx = bool(re.match(r"^\(\s*\d+\s*\)", tokens[i].text))
            if not has_num_pfx and re.match(r"^(?:इति\s|अथ\s|एवं\s|इत्थं\s|ननु\s|अत्र\s|तत्र\s)", tokens[i].text):
                continue
            if head_hits < 2 and not (has_num_pfx and all_hits_i >= 1):
                continue
            mula_toks = [i]
            if not (_is_mula_end_tok(tokens[i].text, vnum) and (sum(1 for g in tail_grams if g in nt) >= 1 or len(nt) > 80)):
                seen_fn = False
                for k in range(i + 1, min(n_tok, i + 12)):
                    if re.match(r"^\(\s*\d+\s*\)", tokens[k].text):
                        break
                    is_ss_end = bool(re.search(r"(?:^|[।॥]\s*)इति\s+[^।॥]{2,55}[।॥]+\s*[०-९0-9]+", tokens[k].text))
                    if _is_mula_end_tok(tokens[k].text, vnum) and not is_ss_end:
                        mula_toks.append(k)
                        break
                    nk = norm_toks[k]
                    if not nk:
                        continue
                    ov = sum(1 for g in grams if g in nk)
                    th = sum(1 for g in tail_grams if g in nk)
                    if ANY_FN_PREFIX_RE.match(tokens[k].text) and not SHLOKA_QUOTE_RE.match(tokens[k].text):
                        ov_fold = sum(1 for g in grams if ocr_fold(g) in ocr_fold(tokens[k].text))
                        th_fold = sum(1 for g in tail_grams if ocr_fold(g) in ocr_fold(tokens[k].text))
                        cur_win_len = sum(len(norm_toks[x]) for x in mula_toks) + len(norm_toks[k])
                        if ov >= 2 or ov_fold >= 3 or th >= 2 or th_fold >= 2:
                            mula_toks.append(k)
                            if _is_mula_end_tok(tokens[k].text, vnum) or (max(th, th_fold) >= 2 and tokens[k].text.strip().endswith("।")) or (has_num_pfx and cur_win_len >= 40 and tokens[k].text.strip().endswith("।")):
                                break
                            continue
                        seen_fn = True
                        continue
                    if th >= 2 and (re.search(r"॥\s*॥\s*$", tokens[k].text) or re.search(r"[।॥]+\s*[०-९0-9]+\s*[।॥!]*\s*$", tokens[k].text)):
                        mula_toks.append(k)
                        break
                    cur_win = "".join(norm_toks[x] for x in mula_toks)
                    if sum(1 for g in tail_grams if g in cur_win) >= 2 and len(cur_win) >= 0.65 * len(nm) and (len(nk) > 35 or ov < 2):
                        break
                    if seen_fn and (len(tokens[k].text) > 100 or ov < 2):
                        continue
                    if len(tokens[k].text) > 130 and ov < 4:
                        continue
                    if ov >= 2 or (len(nk) < 28 and ov >= 1) or th >= 2:
                        mula_toks.append(k)
            win = "".join(norm_toks[k] for k in mula_toks)
            sc = sum(1 for g in grams if g in win) / max(1, len(grams))
            head_bonus = 0.25 * (head_hits / max(1, len(head_grams)))
            start_bonus = 0.25 if nm[:5] in nt[:25] else 0.0
            num_bonus = 0.35 if has_num_pfx else 0.0
            end_bonus = 0.20 if _is_mula_end_tok(tokens[mula_toks[-1]].text, vnum) else 0.0
            span_pen = 0.03 * max(0, len(mula_toks) - 4)
            if sc >= 0.35 or (has_num_pfx and sc >= 0.20):
                cands.append((i, mula_toks[-1] + 1, sc + head_bonus + start_bonus + num_bonus + end_bonus - span_pen, mula_toks))
        cand_lists.append(cands)

    dp_states = []
    prev_states = [(0, 0.0, None, -1)]
    for v_idx, v in enumerate(verses):
        cur_map = {}
        for pk, (pei, psc, _, _) in enumerate(prev_states):
            sc = psc - 2.0
            if pei not in cur_map or sc > cur_map[pei][0]:
                cur_map[pei] = (sc, None, pk)
        for i, ei, msc, mtoks in cand_lists[v_idx]:
            best_pk, best_psc = -1, -1e9
            for pk, (pei, psc, _, _) in enumerate(prev_states):
                if pei <= i and psc > best_psc:
                    best_psc, best_pk = psc, pk
            if best_pk != -1:
                tot = best_psc + msc
                if ei not in cur_map or tot > cur_map[ei][0]:
                    cur_map[ei] = (tot, (v["num"], i, ei, msc, mtoks), best_pk)
        sorted_states = sorted((ei, sc, m, pk) for ei, (sc, m, pk) in cur_map.items())
        pareto, best_so_far = [], -1e9
        for st in sorted_states:
            if st[1] > best_so_far:
                best_so_far = st[1]
                pareto.append(st)
        dp_states.append(pareto)
        prev_states = pareto

    best_k = max(range(len(dp_states[-1])), key=lambda k: dp_states[-1][k][1])
    out = {}
    k = best_k
    for v_idx in range(n_v - 1, -1, -1):
        _, _, m, pk = dp_states[v_idx][k]
        if m is not None:
            out[m[0]] = (m[1], m[2], m[3], m[4])
        k = pk
    return out


def _is_al_style(text: str, mula_fold: str, ss_fold: str = "") -> bool:
    s = text.strip()
    if AL_PREFIX_RE.match(s) or "श्लोकार्थ" in s or "अलभ्यलाभ" in s or "अलम्यलाभ" in s or "वात्स्यवीरराघव" in s:
        return True
    if re.search(r"(?:पूर्वार्ध|उत्तरार्ध|प्रथमपाद|द्वितीयपाद|तृतीयपाद|चतुर्थपाद|श्लोकस्य|श्लोके\s|श्लोकार्थ|उत्तरश्लोक|अथ\s+द्वाभ्यां)", s):
        return True
    if len(mula_fold) >= 6:
        mh = mula_fold[:4]
        for m in re.finditer(
            r"(?:इत्याह|प्रत्याह|आह|प्राह|निरूपयति|प्रतिपादयति|प्रस्तौति|व्युत्पादयति|परिहरति|दर्शयति|दूपयति|दूषयति|चोदयति|निराकरोति|स्थापयति|समर्थयति|साधयति|प्रत्याचष्टे|अवतारयति|उपालभते|शङ्कते|समाधत्ते|निरस्यति|खण्डयति|विशदयति|शोधयति|विवेचयति)\s+([^।॥]{2,25})इति\s*[।॥]",
            s[:500],
        ):
            w = ocr_fold(m.group(1))
            if mh[:3] in w or (len(w) >= 3 and w[:3] in mula_fold[:45]):
                return True
        for m in re.finditer(r"माह\s+([^।॥]{2,25})इति\s*[।॥]", s[:500]):
            w = ocr_fold(m.group(1))
            if mh[:3] in w or (len(w) >= 3 and w[:3] in mula_fold[:45]):
                return True
    m_open = re.match(r"^(?:[-–—\s]*|(?:af|of|ai|al|ar|a|f|ff|Q\]|Q|री|०१|१|२|9|A)\s*[-–—]+\s*)([^।॥]{3,35}?)\s*इति\s*[।॥]", s)
    starts_with_ss_pratika = bool(m_open and ss_fold and ocr_fold(m_open.group(1))[:6] in ss_fold)
    if m_open and not starts_with_ss_pratika:
        pf = ocr_fold(m_open.group(1))
        if len(pf) >= 4 and pf[:4] in mula_fold[:25]:
            return True
    if len(s) > 450 and not VS_PREFIX_RE.match(s) and not starts_with_ss_pratika:
        return True
    return False


def _is_vs_pratika_style(text: str, ss_fold: str, mula_fold: str) -> bool:
    s = text.strip()
    if VS_PREFIX_RE.match(s):
        return True
    if AL_PREFIX_RE.match(s) or re.search(r"(?:श्लोकार्थ|अलभ्यलाभ|अलम्यलाभ|वात्स्यवीरराघव|पूर्वार्ध|उत्तरार्ध|प्रथमपाद|द्वितीयपाद|तृतीयपाद|चतुर्थपाद|श्लोकस्य|श्लोके\s|उत्तरश्लोक|अथ\s+द्वाभ्यां)", s):
        return False
    m_open = re.match(r"^(?:[-–—\s]*|(?:af|of|ai|al|ar|a|f|ff|Q\]|Q|री|०१|१|२|9|A)\s*[-–—]+\s*)(?:•\s*)?([^।॥]{2,40}?)\s*इति\s*[।॥]", s)
    if m_open and ss_fold:
        pf = ocr_fold(m_open.group(1))
        if len(pf) >= 4 and pf[:5] in ss_fold and len(s) < 750:
            return True
    if len(s) < 320 and ("इत्यर्थः" in s or "इति भावः" in s or "इति शेषः" in s) and not _is_al_style(s, mula_fold, ss_fold):
        return True
    return False


def _format_raghava_body(tokens: List[TokenLine], indices: List[int]) -> str:
    if not indices:
        return ""
    paras: List[str] = []
    for k in indices:
        txt = STRIP_MARKER_RE.sub("", tokens[k].text.strip()).strip()
        if not txt:
            continue
        if paras and paras[-1].endswith("-") and re.match(r"^[अ-ह]", txt):
            paras[-1] = paras[-1][:-1] + txt
        else:
            paras.append(txt)
    return "\n\n".join(paras).strip()


def segment_raghava_sara(snum: int, count: int, toks: List[TokenLine], verses: List[dict]) -> dict:
    spans = match_mula_spans_dp(toks, verses)
    ss_tokens_by_v: Dict[int, List[int]] = defaultdict(list)
    fn_slots: Dict[int, List[int]] = defaultdict(list)
    ordered_vs = sorted(spans.keys())

    def token_matches_gt(tok_text: str, gt_ss_fold: str) -> bool:
        nt = ocr_fold(tok_text)
        if len(nt) < 4:
            return False
        if len(nt) <= 18:
            return nt in gt_ss_fold or (len(nt) >= 8 and nt[:8] in gt_ss_fold)
        grams = [nt[j:j+4] for j in range(0, max(1, len(nt) - 4), 4)]
        return sum(1 for g in grams if g in gt_ss_fold) / max(1, len(grams)) >= 0.45

    for idx_v, vnum in enumerate(ordered_vs):
        s_v, e_v, _, mtoks = spans[vnum]
        mt_set = set(mtoks)
        prev_v = ordered_vs[idx_v - 1] if idx_v > 0 else vnum
        v_obj = verses[vnum - 1]
        mula_fold = ocr_fold(v_obj["mula"])
        seen_prev_end_in_mula = False
        for k in range(s_v, e_v):
            if k not in mt_set and len(norm_dev(toks[k].text)) >= 6:
                txt_k = toks[k].text.strip()
                if prev_v != vnum and (seen_prev_end_in_mula or _is_al_style(txt_k, mula_fold)):
                    fn_slots[vnum].append(k)
                else:
                    fn_slots[prev_v].append(k)
                    if prev_v != vnum and _ends_with_verse_num(txt_k, prev_v):
                        seen_prev_end_in_mula = True
        nxt = spans[ordered_vs[idx_v + 1]][0] if idx_v + 1 < len(ordered_vs) else len(toks)

        subpages, cp = [], []
        for k in range(e_v, nxt):
            if toks[k].page_break_before and cp:
                subpages.append(cp)
                cp = []
            cp.append(k)
        if cp:
            subpages.append(cp)

        if v_obj["existing_ss"]:
            gt_fold = ocr_fold(v_obj["existing_ss"])
            ss_done = False
            for sp_idx, sp in enumerate(subpages):
                if ss_done:
                    fn_slots[vnum].extend(sp)
                    continue
                hit_fn = False
                for pos, k in enumerate(sp):
                    if hit_fn:
                        fn_slots[vnum].append(k)
                        continue
                    txt = toks[k].text
                    if ANY_FN_PREFIX_RE.match(txt) and not SHLOKA_QUOTE_RE.match(txt):
                        hit_fn = True
                        fn_slots[vnum].append(k)
                        continue
                    if token_matches_gt(txt, gt_fold):
                        ss_tokens_by_v[vnum].append(k)
                        if _ends_with_verse_num(txt, vnum):
                            later_has_ss = any(token_matches_gt(toks[lk].text, gt_fold) for lsp in subpages[sp_idx + 1:] for lk in lsp if len(ocr_fold(toks[lk].text)) > 15)
                            if not later_has_ss:
                                ss_done, hit_fn = True, True
                    elif pos + 1 < len(sp) and token_matches_gt(toks[sp[pos + 1]].text, gt_fold) and not ANY_FN_PREFIX_RE.match(txt) and len(ocr_fold(txt)) < 15:
                        ss_tokens_by_v[vnum].append(k)
                    else:
                        hit_fn = True
                        fn_slots[vnum].append(k)
        else:
            ss_norm, ss_done = "", False
            for sp_idx, sp in enumerate(subpages):
                if ss_done:
                    if vnum == count:
                        for k in sp:
                            if re.search(r"(?:कवितार्किक|वेदान्ताचार्यस्य\s+कृतिषु|सर्वार्थसिद्धिसमेते\s+त[त्च]+मुक्ताकलापे)", toks[k].text):
                                ss_tokens_by_v[vnum].append(k)
                            else:
                                fn_slots[vnum].append(k)
                    else:
                        fn_slots[vnum].extend(sp)
                    continue
                hit_fn = False
                for pos, k in enumerate(sp):
                    if hit_fn:
                        if vnum == count and re.search(r"(?:कवितार्किक|वेदान्ताचार्यस्य\s+कृतिषु|सर्वार्थसिद्धिसमेते\s+त[त्च]+मुक्ताकलापे)", toks[k].text):
                            ss_tokens_by_v[vnum].append(k)
                            continue
                        fn_slots[vnum].append(k)
                        continue
                    txt = toks[k].text
                    is_pb_top = (pos == 0 and sp_idx > 0 and toks[k].page_break_before)
                    is_fn = False
                    if not SHLOKA_QUOTE_RE.match(txt.strip()):
                        if ANY_FN_PREFIX_RE.match(txt.strip()) or (vnum > 1 and _ends_with_verse_num(txt, vnum - 1)):
                            is_fn = True
                        elif not is_pb_top:
                            m_prat = re.match(r"^([^।॥]{3,40}?)\s*इति\s*[।॥]", txt.strip())
                            if m_prat and ss_norm and len(norm_dev(m_prat.group(1))) >= 4 and norm_dev(m_prat.group(1))[:8] in ss_norm and any(x in txt for x in ("इत्यर्थः", "इति भावः", "इति शेषः", "इति यावत्")):
                                is_fn = True
                            elif len(ss_norm) > 80 and len(mula_fold) >= 6:
                                for m in re.finditer(r"(?:इत्याह|आह|प्राह|प्रत्याह|निरूपयति|प्रतिपादयति|प्रस्तौति|व्युत्पादयति|परिहरति|दर्शयति|दूपयति|दूषयति|चोदयति|निराकरोति|स्थापयति|समर्थयति|साधयति|प्रत्याचष्टे|अवतारयति)\s+([^।॥]{2,25})इति\s*[।॥]", txt[:350]):
                                    w = ocr_fold(m.group(1))
                                    if mula_fold[:3] in w or (len(w) >= 3 and w[:3] in mula_fold[:28]):
                                        is_fn = True
                                        break
                    if is_fn:
                        hit_fn = True
                        fn_slots[vnum].append(k)
                        continue
                    ss_tokens_by_v[vnum].append(k)
                    ss_norm += norm_dev(txt)
                    if _ends_with_verse_num(txt, vnum):
                        if re.search(r"(?:^|[।॥]\s*)इति\s+[^।॥]{2,55}[।॥]+\s*[०-९0-9]+\s*[।॥]*\s*$", txt) or sp_idx == len(subpages) - 1 or len(ss_norm) > 120:
                            ss_done, hit_fn = True, True

    ss_fold_by_v = {
        vnum: ocr_fold(verses[vnum - 1]["existing_ss"]) if verses[vnum - 1]["existing_ss"] else ocr_fold(" ".join(toks[k].text for k in ss_tokens_by_v[vnum]))
        for vnum in ordered_vs
    }

    vs_tokens_by_v: Dict[int, List[int]] = defaultdict(list)
    al_tokens_by_v: Dict[int, List[int]] = defaultdict(list)
    index_mangala = {"VS": [], "AL": []}
    prev_al_open, prev_vs_open = False, False

    for idx_v, slot_v in enumerate(ordered_vs):
        fn_ks = sorted(set(fn_slots.get(slot_v, [])))
        if not fn_ks:
            continue
        prev_v = ordered_vs[idx_v - 1] if idx_v > 0 else None
        fn_pages, cp = [], []
        for k in fn_ks:
            if toks[k].page_break_before and cp:
                fn_pages.append(cp)
                cp = []
            cp.append(k)
        if cp:
            fn_pages.append(cp)
        mula_fold_cur = ocr_fold(verses[slot_v - 1]["mula"])
        mula_fold_prev = ocr_fold(verses[prev_v - 1]["mula"]) if prev_v else ""

        for p_idx, page_ks in enumerate(fn_pages):
            page_seen_al_cur, in_al_mangala = False, False
            end_prev_idx = next((j for j, k in enumerate(page_ks) if prev_v and _ends_with_verse_num(toks[k].text, prev_v)), None)
            for j, k in enumerate(page_ks):
                txt = toks[k].text.strip()
                if slot_v == 1:
                    if re.search(r"तात्पर्य\s*प्रकाशिकायां\s*\S+सर", txt):
                        index_mangala["VS"].append(k)
                        continue
                    if re.search(r"अल[भम]्य\s*ला[भम]", txt) and len(txt) < 160:
                        index_mangala["AL"].append(k)
                        in_al_mangala = True
                        continue
                    if in_al_mangala:
                        if len(txt) < 160 and not re.search(r"(?:इत्याह|आह|निरूपयति|प्रतिपादयति|प्रस्तौति|साधयति|प्रथमं|प्रक्रमे|तत्र\s|ननु\s|श्रीभगवद्)", txt):
                            index_mangala["AL"].append(k)
                            continue
                        in_al_mangala, page_seen_al_cur = False, True
                    if snum == 5 and re.search(r"अद्रव्यविचारप्रधानप्रयोजनम्", txt):
                        ss_tokens_by_v[1].append(k)
                        continue

                target_v = slot_v
                ss_ks_slot = ss_tokens_by_v.get(slot_v, [])
                after_ss_slot = bool(ss_ks_slot and k > ss_ks_slot[-1])
                if prev_v is not None:
                    if end_prev_idx is not None and j <= end_prev_idx and (prev_al_open or prev_vs_open or not al_tokens_by_v.get(prev_v)):
                        if VS_PREFIX_RE.match(txt) or (_is_al_style(txt, mula_fold_cur, ss_fold_by_v.get(slot_v, "")) and not _is_al_style(txt, mula_fold_prev, ss_fold_by_v.get(prev_v, ""))):
                            target_v = slot_v
                        elif not AL_PREFIX_RE.match(txt) and not prev_al_open and ss_fold_by_v.get(slot_v) and _is_vs_pratika_style(txt, ss_fold_by_v[slot_v], mula_fold_cur):
                            target_v = slot_v
                        else:
                            target_v = prev_v
                    elif not after_ss_slot and not al_tokens_by_v.get(prev_v) and _is_al_style(txt, mula_fold_prev, ss_fold_by_v.get(prev_v, "")) and not _is_al_style(txt, mula_fold_cur, ss_fold_by_v.get(slot_v, "")):
                        target_v = prev_v
                    elif not after_ss_slot and prev_al_open and not page_seen_al_cur and not VS_PREFIX_RE.match(txt) and not _is_al_style(txt, mula_fold_cur, ss_fold_by_v.get(slot_v, "")) and not _is_vs_pratika_style(txt, ss_fold_by_v.get(slot_v, ""), mula_fold_cur):
                        target_v = prev_v
                    elif p_idx == 0 and j == 0 and (prev_al_open or prev_vs_open) and not ss_tokens_by_v.get(slot_v) and not _is_al_style(txt, mula_fold_cur, ss_fold_by_v.get(slot_v, "")):
                        target_v = prev_v

                if target_v == count and re.search(r"(?:कवितार्किक|वेदान्ताचार्यस्य\s+कृतिषु|सर्वार्थसिद्धिसमेते\s+त[त्चत्]+मुक्ताकलापे|मुक्ताकलापे\s+\S+सर)", txt) and not re.search(r"(?:तात्पर्यप्रकाशिकायां|अलभ्यलाभा)", txt):
                    if not verses[count - 1]["existing_ss"]:
                        ss_tokens_by_v[count].append(k)
                    continue

                m_fold = mula_fold_prev if target_v == prev_v else mula_fold_cur
                s_fold = ss_fold_by_v.get(target_v, "")
                if target_v == count and re.search(r"(?:वाधूल|तात्पर्यप्रकाशिकायां)", txt):
                    layer = "VS"
                elif target_v == count and (re.search(r"(?:अलभ्यलाभ|अलम्यलाभ|अलग्यलामा|वात्स्यवीरराघव|वीरराघव|प्रज्ञा-भक्ति|अवतारस्क्रम|द्रव्याद्रव्यविधा)", txt) or k >= (ss_ks_slot[-1] if ss_ks_slot else 0) + 2):
                    layer = "AL"
                elif VS_PREFIX_RE.match(txt):
                    layer = "VS"
                elif AL_PREFIX_RE.match(txt):
                    layer = "AL"
                elif target_v == prev_v and prev_al_open and not prev_vs_open and not _is_vs_pratika_style(txt, s_fold, m_fold):
                    layer = "AL"
                elif target_v == prev_v and prev_vs_open and not prev_al_open and not _is_al_style(txt, m_fold, s_fold):
                    layer = "VS"
                elif _is_vs_pratika_style(txt, s_fold, m_fold):
                    layer = "VS"
                elif _is_al_style(txt, m_fold, s_fold):
                    layer = "AL"
                elif target_v == slot_v and (page_seen_al_cur or (j == len(page_ks) - 1 and not al_tokens_by_v.get(target_v))):
                    layer = "AL"
                else:
                    layer = "VS"

                if layer == "VS":
                    vs_tokens_by_v[target_v].append(k)
                    prev_vs_open = not _ends_with_verse_num(txt, target_v)
                else:
                    al_tokens_by_v[target_v].append(k)
                    if target_v == slot_v:
                        page_seen_al_cur = True
                    prev_al_open = not _ends_with_verse_num(txt, target_v)

    return {"spans": spans, "index_mangala": index_mangala, "SS": ss_tokens_by_v, "VS": vs_tokens_by_v, "AL": al_tokens_by_v}


def interleave_raghavacharya_1900(
    pdf_txt_path: str = f"{TIKA_OCR_DIR}/rAghavAchAryaH_1900.pdf.txt",
    sarvash_dir: str = STATIC_DIR_BASE,
    dry_run: bool = True,
) -> dict:
    fixed = fix_raghava_raw_lines(open(pdf_txt_path).read().splitlines())
    sara_starts = []
    for _, snum, _ in RAGHAVA_SARAS:
        pat = {2: r"श्रीवसरः\s*द्वितीयः", 3: r"अथ\s+नायकसरस्तृतीय", 4: r"अथ\s+बुद्धिसं?रः\s*चतुर्थ", 5: r"अथ\s+अद्रव्यस\s*पश्चम"}[snum]
        hits = [i for i, l in enumerate(fixed) if i > 2700 and re.search(pat, l)]
        sara_starts.append(hits[0] + 1)
    sara_starts.append(len(fixed) + 1)

    verses_by_sara = load_sarash_verses(sarvash_dir)
    summary = {}
    for idx, (sara_dir, snum, count) in enumerate(RAGHAVA_SARAS):
        toks = clean_raghava_stream(fixed, sara_starts[idx], sara_starts[idx + 1] - 1)
        vs = verses_by_sara[sara_dir]
        res = segment_raghava_sara(snum, count, toks, vs)

        idx_path = os.path.join(sarvash_dir, sara_dir, "_index.md")
        md_idx = MdFile(file_path=idx_path)
        meta_idx, content_idx = md_idx.read()
        al_m_body = _format_raghava_body(toks, res["index_mangala"]["AL"])
        updated_idx = rebuild_details_content(
            common.parse_details(content_idx, require_summary=True),
            [("उत्तमूरु-वीरराघवः अलभ्यलाभः - ००", al_m_body)] if al_m_body else [],
        )
        assert common.has_balanced_details(updated_idx)
        if not dry_run and updated_idx != content_idx:
            md_idx.replace_content_metadata(new_content=updated_idx, new_metadata=meta_idx, dry_run=False)

        added = {"SS": 0, "AL": 0, "VS": 0}
        for v_obj in vs:
            vnum = v_obj["num"]
            fpath = v_obj["file"]
            md = MdFile(file_path=fpath)
            meta, content = md.read()
            existing_blocks = common.parse_details(content, require_summary=True)
            dev_num = to_dev_num(vnum, pad2=True)
            new_blocks = []
            if not any(b.title.startswith("सर्वार्थसिद्धिः") for b in existing_blocks):
                ss_body = _format_raghava_body(toks, res["SS"].get(vnum, []))
                if ss_body:
                    new_blocks.append((f"सर्वार्थसिद्धिः - {dev_num}", ss_body))
                    added["SS"] += 1
            al_body = _format_raghava_body(toks, res["AL"].get(vnum, []))
            if al_body:
                new_blocks.append((f"उत्तमूरु-वीरराघवः अलभ्यलाभः - {dev_num}", al_body))
                added["AL"] += 1
            vs_body = _format_raghava_body(toks, res["VS"].get(vnum, []))
            if vs_body:
                new_blocks.append((f"वाधूल-श्रीनिवासः गूढार्थ-विवृतिः - {dev_num}", vs_body))
                added["VS"] += 1
            updated = rebuild_details_content(existing_blocks, new_blocks)
            assert common.has_balanced_details(updated), f"Unbalanced details in {fpath}"
            if not dry_run and updated != content:
                md.replace_content_metadata(new_content=updated, new_metadata=meta, dry_run=False)
        summary[sara_dir] = added
    return summary


# --- Mysore Vols. 1-4 (Anandadayini & Bhavaprakasha) parser & interleaver ---

MY_MULA_HDR_RE = re.compile(r"^['\"]?(?:श्री\s*)?(?:तत्त्व|तत्व|तन्त्र|तस्व|तत्र|तख)\s*मुक्ता\s*क(?:ला|ल)प[ः:\.]*$")
MY_SS_HDR_RE = re.compile(r"^[।॥'\"]?\s*स[र्वव]+ार्थ\s*सिद्धि[ः:\.]*$")
MY_AD_HDR_RE = re.compile(r"^[।॥'\"]?\s*[आमा]नन्द\s*दा[यिवि]+नी?[ः:\.]?$")
MY_BP_HDR_RE = re.compile(r"^[।॥'\"]?\s*[भधमा][ा]*[वक]\s*प्रकाश[ः:\./]*$")
MY_RUNNING_HDR_RE = re.compile(
    r"^(?:सव्या[ख्यस्य]*\s*सर्वार्थसिद्धिसहित.*|\[?(?:जीव|जोव|नायक|जडद्रव्य)-?\s*[A-Za-z]*$|सर[ः:\.]?\s*(?:[0-9०-९]+\s*)?\].*|.*\[(?:जीव|जोव|नायक|जडद्रव्य).*|\d{1,3}\s+.*[अ-ह].*\[(?:जीव|जोव|नायक|जडद्रव्य)?\s*$|SARVARTHA.*|SARTA.*|1\*\d*\s*$|\d+\*\s*$)"
)
MY_PATHA_FN_RE = re.compile(
    r"^(?:[0-9०-९]{1,2}\s+.*[-–—]\s*(?:क|ख|ग|घ|पा|स्व|च)(?:[\.\s,]|$)|[0-9०-९]{1,2}\s+.*(?:क\.\s*ख|ख\.\s*ग|ग\.\s*घ|कोशे)|[क-घ]\.\s*(?:पा|कोशे)|.*-\s*पा\.?\s*$)"
)


def _detect_mysore_hdr(line: str) -> str:
    s = line.strip()
    if len(s) > 32:
        return ""
    if MY_MULA_HDR_RE.match(s):
        return "MULA"
    if MY_SS_HDR_RE.match(s):
        return "SS"
    if MY_AD_HDR_RE.match(s):
        return "AD"
    if MY_BP_HDR_RE.match(s):
        return "BP"
    return ""


def _is_mysore_noise(line: str) -> bool:
    s = line.strip()
    return (
        not s
        or bool(MY_RUNNING_HDR_RE.match(s))
        or bool(MY_PATHA_FN_RE.match(s))
        or bool(re.fullmatch(r"[\d\s\.,;:'\"\-–—=\[\]\(\)\{\}/\\|_*+~!?@#$%^&<>a-zA-Z।॥]+", s))
    )


def parse_mysore_chunks(filepath: str, start_1b: int, end_1b: int) -> List[Tuple[str, List[str]]]:
    lines = open(filepath).read().splitlines()[start_1b - 1 : end_1b]
    chunks: List[Tuple[str, List[str]]] = []
    cur_layer, cur_lines = "SS", []
    for raw_l in lines:
        s = raw_l.strip()
        h = _detect_mysore_hdr(s)
        if h:
            if cur_lines:
                chunks.append((cur_layer, cur_lines))
                cur_lines = []
            cur_layer = h
            continue
        m_mid = re.search(r"(?:^|\s)(श्रीतत्त्वमुक्ताकलापः|श्रीतत्वमुक्ताकलापः|तत्त्वमुक्ताकलापः|तत्वमुक्ताकलापः|सर्वार्थसिद्धिः|आनन्ददायिनी|भावप्रकाशः)(?=\s|$)", s)
        if m_mid:
            before, after = s[:m_mid.start()].strip(), s[m_mid.end():].strip()
            if before and not _is_mysore_noise(before) and not re.search(r"सव्याख्य", before):
                cur_lines.append(before)
            if cur_lines:
                chunks.append((cur_layer, cur_lines))
                cur_lines = []
            cur_layer = _detect_mysore_hdr(m_mid.group(1))
            if after and not _is_mysore_noise(after):
                cur_lines.append(after)
            continue
        if _is_mysore_noise(s):
            continue
        s = re.sub(r"\s*सव्याख्य\s*सर्वार्थसिद्धिसहित.*$", "", s).strip()
        if not s or (re.match(r"^[0-9०-९]{1,3}\s+\S", s) and re.search(r"-\s*(?:क|ख|ग|घ|पा)\b", s)):
            continue
        cur_lines.append(s)
    if cur_lines:
        chunks.append((cur_layer, cur_lines))
    return chunks


def _load_mysore_gt(sarvash_dir: str, sara_dir: str) -> List[dict]:
    out = []
    for idx, f in enumerate(sorted(glob.glob(os.path.join(sarvash_dir, sara_dir, "[0-9]*.md"))), 1):
        txt = open(f).read()
        m1 = re.search(r"<details><summary>मूलम्</summary>\s*(.*?)\s*</details>", txt, re.S)
        m2 = re.search(r"<details><summary>सर्वार्थसिद्धिः.*?</summary>\s*(.*?)\s*</details>", txt, re.S)
        out.append({
            "num": idx,
            "file": f,
            "mula_fold": ocr_fold(m1.group(1)) if m1 else "",
            "ss_fold": ocr_fold(m2.group(1)) if m2 else "",
        })
    return out


def _mysore_line_matches(line: str, ref_fold: str) -> bool:
    lf = ocr_fold(line)
    if len(lf) < 8:
        return True
    grams = [lf[j:j+4] for j in range(0, max(1, len(lf) - 4), 4)]
    return sum(1 for g in grams if g in ref_fold) / max(1, len(grams)) >= 0.35


def _align_mysore_chunks(fp: str, a: int, b: int, gt: List[dict], v_start: int, v_end: int) -> Dict[str, Dict[int, List[str]]]:
    chunks = parse_mysore_chunks(fp, a, b)
    sub_vs = [v for v in gt if v_start <= v["num"] <= v_end]
    all_ss_fold = "".join(v["ss_fold"] for v in sub_vs)
    refined = []
    for lyr, ls in chunks:
        if lyr == "SS":
            ss_buf, ad_buf, in_ad = [], [], False
            for l in ls:
                if in_ad:
                    ad_buf.append(l)
                elif len(ocr_fold(l)) >= 18 and not _mysore_line_matches(l, all_ss_fold) and re.search(r"(?:इति\s*[।.]|इत्यर्थः|इति भावः|दृष्टव्यम्|आह\s*[-–—]|सूचितमाह)", l):
                    in_ad = True
                    ad_buf.append(l)
                else:
                    ss_buf.append(l)
            if ss_buf:
                refined.append(("SS", ss_buf))
            if ad_buf:
                refined.append(("AD", ad_buf))
        else:
            refined.append((lyr, ls))

    anchors = [ci for ci, (lyr, ls) in enumerate(refined) if lyr in ("MULA", "SS") and len(ocr_fold(" ".join(ls))) >= 8]
    scores = []
    for ci in anchors:
        lyr, ls = refined[ci]
        txt_f = ocr_fold(" ".join(ls))
        grams = [txt_f[j:j+4] for j in range(0, max(1, len(txt_f) - 4), 4)]
        row = []
        for v in sub_vs:
            ref = v["mula_fold"] if lyr == "MULA" else (v["ss_fold"] or v["mula_fold"])
            ov = sum(1 for g in grams if g in ref) / max(1, len(grams)) if ref else 0.0
            if lyr == "MULA" and ov < 0.35 and v["ss_fold"]:
                ov = max(ov, 0.8 * sum(1 for g in grams if g in v["ss_fold"]) / max(1, len(grams)))
            row.append(ov)
        scores.append(row)

    n_a, n_v = len(anchors), len(sub_vs)
    dp = [[-1e9] * n_v for _ in range(n_a)]
    par = [[-1] * n_v for _ in range(n_a)]
    for vi in range(n_v):
        dp[0][vi] = scores[0][vi]
    for ai in range(1, n_a):
        best_sc, best_vi = -1e9, 0
        for vi in range(n_v):
            if dp[ai - 1][vi] > best_sc:
                best_sc, best_vi = dp[ai - 1][vi], vi
            dp[ai][vi] = best_sc + scores[ai][vi]
            par[ai][vi] = best_vi
    cur_vi = max(range(n_v), key=lambda vi: dp[n_a - 1][vi])
    anchor_v = [0] * n_a
    for ai in range(n_a - 1, -1, -1):
        anchor_v[ai] = sub_vs[cur_vi]["num"]
        cur_vi = par[ai][cur_vi]
    chunk_to_v = {ci: anchor_v[ai] for ai, ci in enumerate(anchors)}

    by_v = {lyr: defaultdict(list) for lyr in ("MULA", "SS", "AD", "BP")}
    active_v = v_start
    for ci, (lyr, ls) in enumerate(refined):
        if ci in chunk_to_v:
            active_v = chunk_to_v[ci]
        if lyr == "AD" and active_v < v_end and len(ls) >= 2:
            split_at = None
            for li in range(1, len(ls)):
                if re.search(r"(?:पूर्वसङ्गति|सङ्गतिमाह|अथ\s+)", ls[li][:35]) and re.search(r"[।॥\.]\s*$", ls[li - 1]):
                    nxt_v = next((chunk_to_v[nci] for nci in range(ci + 1, len(refined)) if nci in chunk_to_v), None)
                    if nxt_v and nxt_v >= active_v + 1:
                        split_at = li
                        break
            if split_at is not None:
                by_v["AD"][active_v].append("\n".join(ls[:split_at]))
                by_v["AD"][active_v + 1].append("\n".join(ls[split_at:]))
                continue
        by_v[lyr][active_v].append("\n".join(ls))

    for lyr in ("AD", "BP"):
        for v in range(v_start, v_end):
            if not by_v[lyr].get(v):
                continue
            nxt_mula = gt[v]["mula_fold"]
            if not nxt_mula:
                continue
            last_lines = by_v[lyr][v][-1].splitlines()
            while last_lines:
                cand = last_lines[-1].strip()
                cf = ocr_fold(cand)
                if not cf or _detect_mysore_hdr(cand) == "MULA" or re.fullmatch(r"['\"]?(?:श्री\s*)?(?:तत्त्व|तत्व|तन्त्र|तस्व|तत्र|तख)\s*मुक्ता.*", cand):
                    last_lines.pop()
                elif len(cf) >= 4 and _mysore_line_matches(cand, nxt_mula) and "इति" not in cand[:15]:
                    last_lines.pop()
                else:
                    break
            if last_lines:
                by_v[lyr][v][-1] = "\n".join(last_lines)
            else:
                by_v[lyr][v].pop()
    return by_v


def interleave_mysore_1(
    tika_ocr_dir: str = TIKA_OCR_DIR,
    sarvash_dir: str = STATIC_DIR_BASE,
    dry_run: bool = True,
) -> dict:
    """Fill missing Ānandadāyinī (e.g. v.3) and Bhāvaprakāśa blocks in Sara 1 from Vol 1."""
    fp1 = f"{tika_ocr_dir}/AnandadAyinI_bhAvaprakAshaH_1.pdf.txt"
    gt1 = _load_mysore_gt(sarvash_dir, "1_jaDa-dravya-saraH")
    by_v = _align_mysore_chunks(fp1, 1873, 8939, gt1, 1, 70)

    # Also check _index.md for mangala (L1834..1870)
    idx_chunks = parse_mysore_chunks(fp1, 1834, 1872)
    idx_ad = "\n\n".join("\n".join(ls) for lyr, ls in idx_chunks if lyr == "AD").strip()
    idx_bp = "\n\n".join("\n".join(ls) for lyr, ls in idx_chunks if lyr == "BP").strip()
    idx_path = os.path.join(sarvash_dir, "1_jaDa-dravya-saraH", "_index.md")
    md_idx = MdFile(file_path=idx_path)
    meta_idx, content_idx = md_idx.read()
    updated_idx = rebuild_details_content(
        common.parse_details(content_idx, require_summary=True),
        [
            ("नरसिंह-देवः आनन्ददायिनी - ००", idx_ad),
            ("अभिनव-रङ्गनाथः भाव-प्रकाशः - ००", idx_bp),
        ],
    )
    assert common.has_balanced_details(updated_idx)
    if not dry_run and updated_idx != content_idx:
        md_idx.replace_content_metadata(new_content=updated_idx, new_metadata=meta_idx, dry_run=False)

    ad_added, bp_added = 0, 0
    for v in range(1, 71):
        fpath = gt1[v - 1]["file"]
        dev_num = to_dev_num(v, pad2=True)
        md = MdFile(file_path=fpath)
        meta, content = md.read()
        existing_blocks = common.parse_details(content, require_summary=True)
        new_blocks = []
        if not any("आनन्ददायिनी" in b.title for b in existing_blocks):
            ad_body = "\n\n".join(p.strip() for p in by_v["AD"].get(v, []) if p.strip())
            if ad_body:
                new_blocks.append((f"नरसिंह-देवः आनन्ददायिनी - {dev_num}", ad_body))
                ad_added += 1
        if not any("भाव-प्रकाश" in b.title for b in existing_blocks):
            bp_body = "\n\n".join(p.strip() for p in by_v["BP"].get(v, []) if p.strip())
            if bp_body:
                new_blocks.append((f"अभिनव-रङ्गनाथः भाव-प्रकाशः - {dev_num}", bp_body))
                bp_added += 1
        updated = rebuild_details_content(existing_blocks, new_blocks)
        assert common.has_balanced_details(updated), f"Unbalanced details in {fpath}"
        if not dry_run and updated != content:
            md.replace_content_metadata(new_content=updated, new_metadata=meta, dry_run=False)
    return {"AD_added": ad_added, "BP_added": bp_added}


def interleave_mysore_2_to_4(
    tika_ocr_dir: str = TIKA_OCR_DIR,
    sarvash_dir: str = STATIC_DIR_BASE,
    dry_run: bool = True,
    refresh_verses: Optional[Dict[str, set]] = None,
) -> dict:
    gt2, gt3 = _load_mysore_gt(sarvash_dir, "2_jIva-saraH"), _load_mysore_gt(sarvash_dir, "3_nAyaka-saraH")
    jobs = [
        ("Vol 2 (Sara 2 v.1-24)", f"{tika_ocr_dir}/AnandadAyinI_bhAvaprakAshaH_2.pdf.txt", 712, 6287, "2_jIva-saraH", gt2, (1, 24), True),
        ("Vol 3 (Sara 2 v.25-30)", f"{tika_ocr_dir}/AnandadAyinI_bhAvaprakAshaH_3.pdf.txt", 5390, 10704, "2_jIva-saraH", gt2, (25, 30), True),
        ("Vol 4 (Sara 3 v.1-80)", f"{tika_ocr_dir}/AnandadAyinI_bhAvaprakAshaH_4.pdf.txt", 4522, 9317, "3_nAyaka-saraH", gt3, (1, 80), False),
    ]
    summary = {}
    for name, fp, a, b, sara_dir, gt, (v_start, v_end), has_bp in jobs:
        by_v = _align_mysore_chunks(fp, a, b, gt, v_start, v_end)
        ad_cnt, bp_cnt = 0, 0
        for v in range(v_start, v_end + 1):
            fpath = gt[v - 1]["file"]
            dev_num = to_dev_num(v, pad2=True)
            md = MdFile(file_path=fpath)
            meta, content = md.read()
            existing_blocks = common.parse_details(content, require_summary=True)
            if refresh_verses and v in refresh_verses.get(sara_dir, set()):
                existing_blocks = [
                    blk for blk in existing_blocks
                    if not blk.title.startswith("नरसिंह-देवः आनन्ददायिनी")
                    and not (has_bp and blk.title.startswith("अभिनव-रङ्गनाथः भाव-प्रकाशः"))
                ]
            new_blocks = []
            ad_body = "\n\n".join(p.strip() for p in by_v["AD"].get(v, []) if p.strip())
            if ad_body:
                new_blocks.append((f"नरसिंह-देवः आनन्ददायिनी - {dev_num}", ad_body))
                ad_cnt += 1
            if has_bp:
                bp_body = "\n\n".join(p.strip() for p in by_v["BP"].get(v, []) if p.strip())
                if bp_body:
                    new_blocks.append((f"अभिनव-रङ्गनाथः भाव-प्रकाशः - {dev_num}", bp_body))
                    bp_cnt += 1
            updated = rebuild_details_content(existing_blocks, new_blocks)
            assert common.has_balanced_details(updated), f"Unbalanced details in {fpath}"
            if not dry_run and updated != content:
                md.replace_content_metadata(new_content=updated, new_metadata=meta, dry_run=False)
        summary[name] = {"AD": ad_cnt, "BP": bp_cnt}
    return summary


# --- Varadārya Subodhinī (Kannada) Saras 2, 4, 5 ---

def _is_kn_noise(p: str) -> bool:
    s = p.strip()
    if not s:
        return True
    if re.fullmatch(r"[-–—\s]*\d{1,3}[-–—\s]*", s):
        return True
    if re.fullmatch(r"(?:जीवसर|नायकसर|बुद्धिसर|अद्रव्य\s*सर|श्लोक\s*\d+\]?|\[?श्लोक\s*\d+\]?|-\s*\d+\s*-)", s):
        return True
    return False


def interleave_subodhini_kn_245(
    subodhini_dir: str = SUBODHINI_KN_DIR,
    sarvash_dir: str = STATIC_DIR_BASE,
    dry_run: bool = True,
) -> dict:
    """Interleave Kannada Subodhinī commentaries for Saras 2, 4, 5."""
    jobs = [
        ("2_jIva-saraH", "2_jIva-saraH.md", 75),
        ("4_buddhi-saraH", "4_buddi-saraH.md", 135),
        ("5_adravya-saraH", "5_adravya-saraH.md", 140),
    ]
    summary = {}
    for sara_dir, src_name, cnt in jobs:
        txt = open(os.path.join(subodhini_dir, src_name)).read()
        txt = re.sub(r"^\+\+\+.*?\+\+\+\s*", "", txt, flags=re.S)
        paras = [p.strip() for p in re.split(r"\n\s*\n", txt) if p.strip() and not _is_kn_noise(p)]
        n_p = len(paras)

        files = sorted(glob.glob(os.path.join(sarvash_dir, sara_dir, "[0-9]*.md")))
        assert len(files) == cnt
        vs = []
        for idx, f in enumerate(files, 1):
            t = open(f).read()
            m1 = re.search(r"<details><summary>मूलम्</summary>\s*(.*?)\s*</details>", t, re.S)
            mf = ocr_fold(m1.group(1)) if m1 else ""
            vs.append({
                "num": idx,
                "file": f,
                "mf": mf,
                "head": [mf[j:j+4] for j in range(0, min(40, max(1, len(mf)-4)), 3)],
                "grams": [mf[j:j+4] for j in range(0, max(1, len(mf)-4), 4)],
            })

        p_folds = [ocr_fold(p) for p in paras]
        p_end_nums = []
        for p in paras:
            m = re.search(r"॥\s*([0-9०-९]{1,3})\s*॥?\s*$", p)
            p_end_nums.append(int(m.group(1).translate(DEV_DIGITS)) if m else None)

        cand_starts = []
        for vi, v in enumerate(vs):
            vnum = v["num"]
            cands = []
            for pi in range(n_p):
                win = "".join(p_folds[pi:min(n_p, pi + 3)])
                ov = sum(1 for g in v["grams"] if g in win) / max(1, len(v["grams"])) if v["grams"] else 0.0
                hh = sum(1 for g in v["head"] if g in p_folds[pi]) / max(1, len(v["head"])) if v["head"] else 0.0
                prev_end_ok = (pi > 0 and p_end_nums[pi - 1] == vnum - 1)
                has_topic = paras[pi].startswith("[")
                bonus = (0.35 if prev_end_ok else 0.0) + (0.15 if has_topic else 0.0) + 0.5 * hh
                if ov >= 0.12 or hh >= 0.20 or prev_end_ok:
                    cands.append((pi, ov + bonus))
            if not cands:
                cands = [(0, 0.0)]
            cand_starts.append(cands)

        # Monotonic strictly-increasing DP over verse start paragraph indices
        dp_prev = {pi: sc for pi, sc in cand_starts[0]}
        back = []
        for vi in range(1, cnt):
            dp_cur = {}
            bk_cur = {}
            sorted_prev = sorted(dp_prev.items())
            best_sc, best_pi = -1e9, -1
            p_idx = 0
            for pi, sc in sorted(cand_starts[vi]):
                while p_idx < len(sorted_prev) and sorted_prev[p_idx][0] < pi:
                    if sorted_prev[p_idx][1] > best_sc:
                        best_sc, best_pi = sorted_prev[p_idx][1], sorted_prev[p_idx][0]
                    p_idx += 1
                if best_pi != -1:
                    dp_cur[pi] = best_sc + sc
                    bk_cur[pi] = best_pi
            if not dp_cur:
                # Fallback: allow non-decreasing if needed
                max_p_sc, max_p_pi = max(sorted_prev, key=lambda x: x[1])
                for pi, sc in cand_starts[vi]:
                    dp_cur[pi] = max_p_sc + sc
                    bk_cur[pi] = max_p_pi
            dp_prev = dp_cur
            back.append(bk_cur)

        cur_pi = max(dp_prev, key=lambda k: dp_prev[k])
        starts = [0] * cnt
        starts[cnt - 1] = cur_pi
        for vi in range(cnt - 2, -1, -1):
            cur_pi = back[vi][cur_pi]
            starts[vi] = cur_pi
        starts[0] = 0

        added = 0
        for vi in range(cnt):
            s_i = starts[vi]
            e_i = starts[vi + 1] if vi + 1 < cnt else n_p
            body = "\n\n".join(paras[s_i:e_i]).strip()
            if not body:
                continue
            fpath = vs[vi]["file"]
            dev_num = to_dev_num(vi + 1, pad2=True)
            md = MdFile(file_path=fpath)
            meta, content = md.read()
            existing_blocks = common.parse_details(content, require_summary=True)
            updated = rebuild_details_content(
                existing_blocks,
                [(f"वरदार्य-सुबोधिनी (कन्नड) - {dev_num}", body)],
            )
            assert common.has_balanced_details(updated), f"Unbalanced details in {fpath}"
            if not dry_run and updated != content:
                md.replace_content_metadata(new_content=updated, new_metadata=meta, dry_run=False)
            added += 1
        summary[sara_dir] = added
    return summary


# --- Tamil commentaries (Kāṇiyam-pākkam Devanātha & Vāsudeva Tātārya) ---

def _strip_leading_mula_from_tamil(body: str, mula_fold: str) -> str:
    lines = body.strip().splitlines()
    if not lines:
        return ""
    # Skip optional leading title/verse number if it's purely the verse text
    out = list(lines)
    while out and (not out[0].strip() or re.fullmatch(r"[\d०-९\.\)\s]+", out[0].strip())):
        out.pop(0)
    # Strip up to 5 leading Sanskrit-only lines that match the Mūla śloka verbatim
    stripped_mula = 0
    while out and stripped_mula < 6:
        ln = out[0].strip()
        lf = ocr_fold(ln)
        # Tamil commentaries use Tamil Devanagari chars like ऩ, ऱ, ऴ, ऎ, ऒ
        if re.search(r"[ऩऱऴऎऒ]", ln) or len(lf) < 8:
            break
        grams = [lf[j:j+4] for j in range(0, max(1, len(lf) - 4), 4)]
        ov = sum(1 for g in grams if g in mula_fold) / max(1, len(grams))
        if ov >= 0.45:
            out.pop(0)
            stripped_mula += 1
        else:
            break
    return "\n".join(out).strip()


def interleave_tamil_commentaries(
    tika_ocr_dir: str = TIKA_OCR_DIR,
    sarvash_dir: str = STATIC_DIR_BASE,
    dry_run: bool = True,
) -> dict:
    """Interleave Kāṇiyam-pākkam Devanātha & Vāsudeva Tātārya Tamil commentaries for Saras 1–3."""
    sources = [
        ("काणियम्-पाक्कम् देवनाथः (तमिळ्)", "kANiyam-pAkkam-devanAthaH"),
        ("वासुदेव-तातार्यः (तमिळ्)", "vAsudeva-tAtAryaH"),
    ]
    sara_map = [
        ("1_jaDa-dravya-saraH", "01_jaDa-saraH.md", 0),
        ("2_jIva-saraH", "02_jIva-saraH.md", 70),
        ("3_nAyaka-saraH", "03_nAyaka-saraH.md", 145),
    ]
    summary = {}
    for pfx, subdir in sources:
        src_counts = {}
        for sara_dir, fn, offset in sara_map:
            src_path = os.path.join(tika_ocr_dir, subdir, fn)
            txt = open(src_path).read()
            txt = re.sub(r"^\+\+\+.*?\+\+\+\s*", "", txt, flags=re.S)
            parts = re.split(r"(?m)^\*\*([१२३])\.([०-९]+)\*\*\s*$", txt)
            by_v = {}
            for i in range(1, len(parts), 3):
                v_global = int(parts[i + 1].translate(DEV_DIGITS))
                v_local = 0 if v_global == 0 else v_global - offset
                by_v[v_local] = parts[i + 2].strip()

            cnt = 0
            if 0 in by_v and by_v[0]:
                idx_path = os.path.join(sarvash_dir, sara_dir, "_index.md")
                md_idx = MdFile(file_path=idx_path)
                meta_idx, content_idx = md_idx.read()
                updated_idx = rebuild_details_content(
                    common.parse_details(content_idx, require_summary=True),
                    [(f"{pfx} - ००", by_v[0])],
                )
                assert common.has_balanced_details(updated_idx)
                if not dry_run and updated_idx != content_idx:
                    md_idx.replace_content_metadata(new_content=updated_idx, new_metadata=meta_idx, dry_run=False)
                cnt += 1

            files = sorted(glob.glob(os.path.join(sarvash_dir, sara_dir, "[0-9]*.md")))
            for v_local, fpath in enumerate(files, 1):
                raw_body = by_v.get(v_local, "")
                if not raw_body:
                    continue
                md = MdFile(file_path=fpath)
                meta, content = md.read()
                m1 = re.search(r"<details><summary>मूलम्</summary>\s*(.*?)\s*</details>", content, re.S)
                mf = ocr_fold(m1.group(1)) if m1 else ""
                cleaned_body = _strip_leading_mula_from_tamil(raw_body, mf) or raw_body
                dev_num = to_dev_num(v_local, pad2=True)
                existing_blocks = common.parse_details(content, require_summary=True)
                updated = rebuild_details_content(existing_blocks, [(f"{pfx} - {dev_num}", cleaned_body)])
                assert common.has_balanced_details(updated), f"Unbalanced details in {fpath}"
                if not dry_run and updated != content:
                    md.replace_content_metadata(new_content=updated, new_metadata=meta, dry_run=False)
                cnt += 1
            src_counts[sara_dir] = cnt
        summary[subdir] = src_counts
    return summary


# --- Proofreading & Hyphenation across sarvASh_TIkAH ---

def is_block_proofread(title: str, body: str) -> bool:
    if title.startswith(("मूलम्", "पाठाः", "विश्वास")):
        return True
    hyphs = len(re.findall(r"[अ-ह]-[अ-ह]", body))
    soft = sum(1 for l in body.splitlines() if l.endswith("  "))
    L = max(1, len(body.strip()))
    if "कन्नड" in title or "ಕನ್ನಡ" in title:
        return soft >= 5 and hyphs >= 2 and not re.search(r"[\u0c80-\u0cff]|[0-9०-९]+\s*\]|RSS|୧୫", body)
    if "तमिळ्" in title:
        return soft >= 10 and "  \n" in body
    return (hyphs * 1000 / L >= 4.0) or (soft >= 10 and hyphs >= 3)


def strip_embedded_mula_ascii(body: str, sara_mulas: List[str]) -> str:
    """Remove redundant embedded Mūla śloka blocks ending in ASCII ``॥N॥`` inside OCR commentaries."""
    if not sara_mulas:
        return body
    out = body
    matches = list(re.finditer(r"॥\s*([0-9]+)\s*॥", out))
    for m in reversed(matches):
        vnum = int(m.group(1))
        if not (1 <= vnum <= len(sara_mulas)):
            continue
        ref = sara_mulas[vnum - 1]
        if len(ref) < 20:
            continue
        win_start = max(0, m.start() - 550)
        window = out[win_start:m.start()]
        w_lines = window.splitlines(keepends=True)
        cut_line_idx = len(w_lines)
        acc_mula = ""
        grams = [ref[j:j+4] for j in range(0, max(1, len(ref) - 4), 4)]
        for li in range(len(w_lines) - 1, -1, -1):
            st = w_lines[li].strip()
            if not st:
                cut_line_idx = li
                continue
            lf = ocr_fold(st)
            hits = sum(1 for g in grams if g in lf)
            is_hdr = bool(re.fullmatch(r"(?:\d{1,3}\.?|\[.*?\]|.*?\]\s*)", st)) and len(st) < 70
            if (len(lf) >= 4 and hits >= max(1, len(lf) // 16)) or is_hdr:
                acc_mula = lf + acc_mula
                cut_line_idx = li
            else:
                break
        ov = sum(1 for g in grams if g in acc_mula) / max(1, len(grams))
        if ov >= 0.35:
            abs_start = win_start + sum(len(x) for x in w_lines[:cut_line_idx])
            kept_pg = "\n\n".join(re.findall(r"\[\[(?:P?\d+)\]\]", out[abs_start:m.start()]))
            prefix = out[:abs_start].rstrip()
            if kept_pg:
                prefix = (prefix + "\n\n" + kept_pg).strip()
            out = prefix + "\n\n" + out[m.end():].lstrip()
    return out.strip()


def clean_and_hyphenate_sanskrit_block(body: str, sara_mulas: Optional[List[str]] = None) -> str:
    """Clean OCR noise, normalize Sanskrit spelling/sandhi markers, and hyphenate with clause breaks."""
    from doc_curation.llm.proofreader.guards import rejoin_merger_violations
    from doc_curation.sanskrit import fixer
    from doc_curation.sanskrit.hyphenator import hyphene

    s = body.strip()
    if sara_mulas:
        s = strip_embedded_mula_ascii(s, sara_mulas)

    # Remove stray leading fragment lines like "ः ]" or ", "
    s = re.sub(r"^(?:[अ-हःं\s]{0,6}\]\s*\n+|[,।॥\s]+\n+)", "", s).strip()

    clean_lines = []
    for l in s.splitlines():
        st = l.strip()
        if re.fullmatch(r"(?:[TIl•\*\.,;:\-=+|_]|म्\s*|न्\s*|\d{1,3})", st):
            continue
        if re.fullmatch(r"(?:सव्याख्य.*|\[?(?:जीव|जोव|नायक|बुद्धि|अद्रव्य|जडद्रव्य)-?\s*(?:सरः?|A-Za-z]*)?\s*\]?|\d{1,3}\s+.*\[(?:जीव|नायक).*|SARVARTHA.*|SARTA.*|\d+\*)", st):
            continue
        clean_lines.append(l)
    s = "\n".join(clean_lines)

    # Fix common OCR punctuation & spacing errors
    s = re.sub(r"(?<=[ओएेोअ-ह])s(?=[अ-ह])", "ऽ", s)
    s = re.sub(r"([अ-ह])\s+([\u093e-\u094d\u0902\u0903])", r"\1\2", s)
    s = re.sub(r"([अ-ह])\s*-\s*\n+\s*([अ-ह])", r"\1\2", s)
    s = re.sub(r"([अ-ह])- ([अ-ह])", r"\1\2", s)
    s = re.sub(r"इति\s*\.\s*", "इति। ", s)
    s = re.sub(r"\(\s+", "(", s)
    s = re.sub(r"\s+\)", ")", s)

    for old, new in (
        ("शन्यविवर्त", "शून्यविवर्त"),
        ("दूपयति", "दूषयति"),
        ("दूपण", "दूषण"),
        ("विपय", "विषय"),
        ("वुद्धि", "बुद्धि"),
        ("दुख", "दुःख"),
    ):
        s = s.replace(old, new)

    s = fixer.fix_avagrahas(s)
    s = fixer.fix_lazy_anusvaara(s)

    # Unwrap arbitrary hard line-wraps inside paragraphs while preserving blockquotes & footnotes
    paras = re.split(r"\n\s*\n+", s)
    unwrapped = []
    for p in paras:
        p = p.strip()
        if not p:
            continue
        # Format standalone [Topic] labels inside details as bold lines
        if re.fullmatch(r"\[\s*([^\[\]\n]{2,70})\s*\]", p):
            unwrapped.append(f"**[{p[1:-1].strip()}]**")
        elif p.startswith((">", "[^")):
            unwrapped.append(p)
        else:
            unwrapped.append(re.sub(r"\s*\n\s*", " ", p))
    s = "\n\n".join(unwrapped)

    # Protect [[...]], +++(...)+++, [^...]
    masks: Dict[str, str] = {}
    def _mk(m):
        k = f" §M{len(masks)}§ "
        masks[k] = m.group(0)
        return k

    masked = re.sub(r"\+\+\+\(.*?\)\+\+\+|\[\[[^\]]+\]\]|\[\^[^\]]+\]:?", _mk, s, flags=re.DOTALL)
    out = hyphene(masked, clause_newlines=True)
    out = rejoin_merger_violations(masked, out)
    for k, orig in masks.items():
        out = out.replace(k.strip(), orig).replace(k, orig)

    # Never leave a newline inside **...** bold spans or stray space before visarga
    out = re.sub(r"\*\*([^\n*]*?)\s*\n+\s*([^\n*]*?)\*\*", r"**\1 \2**", out)
    out = re.sub(r"([अ-ह])\s+\*\*([ःं])\*\*", r"\1\2**", out)
    out = re.sub(r"\*\*\s+", "**", out)
    out = re.sub(r"(\*\*|(?<=[अ-ह]))=\s*", r"\1 = ", out)
    out = re.sub(r"([ओएेो])ऽ\s+", r"\1 ऽ", out)
    out = re.sub(r"इत्य्-आदिना", "इत्य् आदिना", out)

    out_lines = [
        ("" if not ln.strip() else ln.rstrip(" \t") + ("  " if ln.endswith("  ") else ""))
        for ln in out.splitlines()
    ]
    out = "\n".join(out_lines)
    out = re.sub(r"\n{3,}", "\n\n", out).strip()
    return out


def clean_kannada_block(body: str) -> str:
    """Clean OCR headers/wraps in Kannada Subodhinī blocks and hyphenate embedded Sanskrit spans."""
    from doc_curation.sanskrit.hyphenator.mixed import hyphenate_mixed_markdown

    s = body.strip()
    clean_lines = []
    for l in s.splitlines():
        st = l.strip()
        if re.fullmatch(r"(?:[-–—\s]*\d{1,3}[-–—\s]*|जीवसर|नायकसर|बुद्धिसर|अद्रव्य\s*सर|श्लोक\s*\d+\]?|\[?श्लोक\s*\d+\]?|-\s*\d+\s*-|RSS|୧୫|[TIl•\*\.]+)", st):
            continue
        # Strip inline running headers like "श्लोक 2]" at end of line or "240 - 206- तत्त्वमुकाकलाप [नित्य विभूति"
        st = re.sub(r"\s*\[?श्लोक\s*\d+\]?\s*$", "", st)
        st = re.sub(r"^\d+\s*-\s*\d+-\s*तत्त्वमु[क्तका]+कलाप.*$", "", st)
        st = re.sub(r"^नायकसर\s*\[.*$", "", st)
        if st:
            clean_lines.append(st)
    s = "\n".join(clean_lines)
    s = re.sub(r"(?<=[ओएेोअ-ह])s(?=[अ-ह])", "ऽ", s)
    s = re.sub(r"([अ-ह])\s*-\s*\n+\s*([अ-ह])", r"\1\2", s)

    paras = re.split(r"\n\s*\n+", s)
    out_paras = []
    for p in paras:
        p = re.sub(r"\s*\n\s*", " ", p.strip())
        if not p:
            continue
        if re.fullmatch(r"\[([^\[\]\n]{2,90})\]?", p):
            lbl = p.strip("[] ").strip()
            out_paras.append(f"**[{lbl}]**")
            continue
        # Break sentences onto soft-break lines after ". " or "। " or "॥ "
        p = re.sub(r"([\.।॥\?])\s+(?=\S)", r"\1  \n", p)
        out_paras.append(p)
    joined = "\n\n".join(out_paras)
    joined = hyphenate_mixed_markdown(joined)
    return re.sub(r"\n{3,}", "\n\n", joined).strip()


def clean_tamil_block(body: str) -> str:
    """Normalize line breaks in Tamil Devanāgarī commentary and hyphenate embedded Sanskrit spans."""
    from doc_curation.sanskrit.hyphenator.mixed import hyphenate_mixed_markdown

    s = body.strip()
    paras = re.split(r"\n\s*\n+", s)
    out_paras = []
    for p in paras:
        lines = [ln.strip() for ln in p.splitlines() if ln.strip()]
        if not lines:
            continue
        joined = " ".join(lines)
        joined = re.sub(r"([।॥\?\.])\s+(?=[^\s\.\)0-9०-९])", r"\1  \n", joined)
        out_paras.append(joined)
    out = "\n\n".join(out_paras)
    out = hyphenate_mixed_markdown(out)
    return re.sub(r"\n{3,}", "\n\n", out).strip()


def proofread_sarvash_tikah(
    sarvash_dir: str = STATIC_DIR_BASE,
    target_prefixes: Optional[Tuple[str, ...]] = None,
    saras: Optional[List[str]] = None,
    dry_run: bool = True,
) -> dict:
    """Clean & hyphenate all unproofread blocks across Saras 1–5 while leaving proofread blocks untouched."""
    sara_dirs = saras or [
        "1_jaDa-dravya-saraH",
        "2_jIva-saraH",
        "3_nAyaka-saraH",
        "4_buddhi-saraH",
        "5_adravya-saraH",
    ]
    stats = defaultdict(int)
    for sara in sara_dirs:
        p = os.path.join(sarvash_dir, sara)
        files = sorted(glob.glob(os.path.join(p, "*.md")))
        sara_mulas = []
        for f in files:
            if os.path.basename(f) == "_index.md":
                continue
            bs = common.parse_details(open(f).read(), require_summary=True)
            sara_mulas.append(ocr_fold(bs[0].body) if bs and bs[0].title == "मूलम्" else "")

        for f in files:
            md = MdFile(file_path=f)
            meta, content = md.read()
            blocks = common.parse_details(content, require_summary=True)
            changed = False
            new_raws = []
            for b in blocks:
                if b.title.startswith(("मूलम्", "पाठाः", "विश्वास")):
                    new_raws.append(b.raw.strip())
                    continue
                if target_prefixes and not any(b.title.startswith(pfx) for pfx in target_prefixes):
                    new_raws.append(b.raw.strip())
                    continue
                if is_block_proofread(b.title, b.body):
                    stats["skipped_proofread"] += 1
                    new_raws.append(b.raw.strip())
                    continue
                if "कन्नड" in b.title or "ಕನ್ನಡ" in b.title:
                    cleaned = clean_kannada_block(b.body)
                    stats["kannada_cleaned"] += 1
                elif "तमिळ्" in b.title:
                    cleaned = clean_tamil_block(b.body)
                    stats["tamil_cleaned"] += 1
                else:
                    cleaned = clean_and_hyphenate_sanskrit_block(b.body, sara_mulas=sara_mulas)
                    stats["sanskrit_cleaned"] += 1
                if cleaned != b.body.strip():
                    changed = True
                new_raws.append(make_details_block(b.title, cleaned))
            if changed:
                updated = "\n\n".join(new_raws) + "\n"
                assert common.has_balanced_details(updated), f"Unbalanced in {f}"
                if not dry_run:
                    md.replace_content_metadata(new_content=updated, new_metadata=meta, dry_run=False)
                stats["files_modified"] += 1
    return dict(stats)


# --- LLM OCR Proofreading via Antigravity (gemini-4-hydrogen#medium) ---

_AGY_BIN = "/opt/ai/antigravity/bin/agy"
_SA_PROMPT_PATH = os.path.expanduser(
    "~/gitland/vishvAsa/sanskrit/content/lekhanam/proofreader/llm/prompt/Sanskrit_devanAgarI_markdown.md"
)


def _split_body_for_llm(body: str, max_chars: int = 5500) -> List[str]:
    paras = [p.strip() for p in re.split(r"\n\s*\n+", body.strip()) if p.strip()]
    if not paras:
        return []
    chunks, buf, cur_len = [], [], 0
    for p in paras:
        if len(p) > max_chars:
            if buf:
                chunks.append("\n\n".join(buf))
                buf, cur_len = [], 0
            # Split oversized single paragraph at sentence boundaries
            lines = p.splitlines(keepends=True)
            s_buf, s_len = [], 0
            for ln in lines:
                if s_buf and s_len + len(ln) > max_chars:
                    chunks.append("".join(s_buf).strip())
                    s_buf, s_len = [], 0
                s_buf.append(ln)
                s_len += len(ln)
            if s_buf:
                chunks.append("".join(s_buf).strip())
            continue
        if buf and cur_len + len(p) + 2 > max_chars:
            chunks.append("\n\n".join(buf))
            buf, cur_len = [], 0
        buf.append(p)
        cur_len += len(p) + 2
    if buf:
        chunks.append("\n\n".join(buf))
    return chunks


def _call_agy_proofread(prompt_text: str, model: str = "gemini-4-hydrogen", effort: str = "medium", timeout: int = 480) -> str:
    import json
    import subprocess
    from doc_curation.llm.proofreader.guards import strip_llm_wrappers

    cmd = [
        "systemd-run", "--user", "--scope", "-p", "MemoryMax=4G",
        "env", "GOMEMLIMIT=3500MiB",
        _AGY_BIN, "-p", prompt_text,
        "--disable-slash-commands",
        "--model", model,
        "--effort", effort,
        "--output-format", "json",
    ]
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
    if p.returncode != 0:
        raise RuntimeError(f"agy failed rc={p.returncode}: {p.stderr[-400:]}")
    for line in reversed(p.stdout.splitlines()):
        s = line.strip()
        if s.startswith("{"):
            d = json.loads(s)
            if d.get("status") != "SUCCESS":
                raise RuntimeError(f"agy non-success: {d}")
            resp = d.get("response", "").strip()
            if "```markdown" in resp:
                resp = resp.split("```markdown")[-1]
            resp = strip_llm_wrappers(resp)
            resp = re.sub(r"(?m)^`{3,4}(?:markdown|md)?\s*$", "", resp)
            return resp.strip()
    raise RuntimeError(f"agy returned no JSON payload: {p.stdout[-300:]}")


def _is_head_block_proofread(sarvash_dir: str, sara_dir: str, bn: str, layer_prefix: str) -> bool:
    import subprocess
    top = subprocess.run(["git", "-C", sarvash_dir, "rev-parse", "--show-toplevel"], capture_output=True, text=True)
    if top.returncode != 0:
        return False
    repo_root = top.stdout.strip()
    rel = os.path.relpath(os.path.join(sarvash_dir, sara_dir, bn), repo_root)
    p = subprocess.run(["git", "-C", repo_root, "show", f"HEAD:{rel}"], capture_output=True, text=True)
    if p.returncode != 0:
        return False
    for b in common.parse_details(p.stdout, require_summary=True):
        if b.title.startswith(layer_prefix):
            return is_block_proofread(b.title, b.body)
    return False


def llm_proofread_layer_with_agy(
    sara_dir: str,
    layer_prefix: str = "वरदार्य-सर्वङ्-कषा",
    *,
    skip_basenames: Optional[set] = None,
    only_basenames: Optional[set] = None,
    skip_head_proofread: bool = True,
    sarvash_dir: str = STATIC_DIR_BASE,
    model: str = "gemini-4-hydrogen",
    effort: str = "medium",
    max_workers: int = 2,
    dry_run: bool = True,
) -> dict:
    """Run actual contextual LLM OCR proofreading ([[OLD|NEW]], [[??]], sandhi/clause breaks) on one commentary layer."""
    from concurrent.futures import ThreadPoolExecutor, as_completed
    import threading
    from doc_curation import llm
    from doc_curation.llm.proofreader.guards import rejoin_merger_violations
    from doc_curation.md.content_processor import ocr_helper

    sara_path = os.path.join(sarvash_dir, sara_dir)
    idx_path = os.path.join(sara_path, "_index.md")
    state_txt = ocr_helper.get_llm_proofreading_state(idx_path) or ""
    done_files = set(re.findall(rf"DONE:{re.escape(layer_prefix)}:(\S+)", state_txt))
    lock = threading.Lock()

    base_prompt = llm.get_prompt(_SA_PROMPT_PATH)
    is_kn = "कन्नड" in layer_prefix or "ಕನ್ನಡ" in layer_prefix
    is_ta = "तमिळ्" in layer_prefix

    if is_kn:
        lang_note = (
            "Language: Kannada commentary in Devanāgarī with embedded Sanskrit ślokas/pratīkas. "
            "Fix OCR errors (both Kannada and Sanskrit) inline as `[[OLD|NEW]]`, remove stray page/running headers, "
            "hyphenate ONLY embedded Sanskrit (never hyphenate Kannada words). "
            "Preserve ALL sentences and content in the commentary body; do NOT drop paragraphs or quoted verses. "
            "Do NOT use `#` Markdown headings inside `<details>` blocks (use `**...**  ` bold lines). "
            "Output ONLY the proofread commentary body inside a single ```markdown ... ``` block (do NOT include `<details>`/`<summary>` tags or `मूलम्`)."
        )
    elif is_ta:
        lang_note = (
            "Language: Tamil commentary in Devanāgarī with embedded Sanskrit ślokas/pratīkas. "
            "Fix clear OCR/Sanskrit errors inline as `[[OLD|NEW]]` while preserving Tamil-Devanāgarī phonetic orthography (e.g. `प्रम्ह`, `पोदायनर्`, `पाष्यगारराऩ`), "
            "hyphenate ONLY embedded Sanskrit (never hyphenate Tamil words). "
            "Preserve ALL sentences and content in the commentary body; do NOT drop paragraphs or quoted verses. "
            "Do NOT use `#` Markdown headings inside `<details>` blocks (use `**...**  ` bold lines). "
            "Output ONLY the proofread commentary body inside a single ```markdown ... ``` block (do NOT include `<details>`/`<summary>` tags or `मूलम्`)."
        )
    else:
        lang_note = (
            "Language: Sanskrit commentary (`" + layer_prefix + "`). A read-only `<details><summary>मूलम्</summary>` block may be given for verse context ONLY. "
            "Fix all clear OCR/source errors in the commentary inline as `[[OLD|NEW]]` (or mark illegible text `[[??]]`); never emit an empty replacement `[[OLD|]]` (either omit pure non-Indic OCR garbage or include adjacent context in `[[OLD|NEW]]`), and keep spaces around `[[Pnnn]]` page markers. "
            "Ensure clean sandhi-preserving hyphenation and `  \\n` clause breaks, "
            "preserve ALL sentences, topic headers, and any quoted verses present in the commentary body (do NOT delete quoted verses even if they also appear in `मूलम्`), "
            "and never use `#` Markdown headings inside `<details>` blocks (use `**...**  ` bold lines instead). "
            "Output ONLY the proofread commentary body inside a single ```markdown ... ``` block (do NOT include `<details>`, `<summary>`, or `मूलम्`)."
        )

    files = sorted(glob.glob(os.path.join(sara_path, "[0-9]*.md")))
    stats = {"processed": 0, "skipped_done": 0, "skipped_head": 0, "failed": 0, "suggestions_added": 0}
    work_items = []
    for f in files:
        bn = os.path.basename(f)
        if skip_basenames and bn in skip_basenames:
            continue
        if only_basenames and bn not in only_basenames:
            continue
        if bn in done_files:
            stats["skipped_done"] += 1
            continue
        if skip_head_proofread and _is_head_block_proofread(sarvash_dir, sara_dir, bn, layer_prefix):
            stats["skipped_head"] += 1
            continue
        work_items.append(f)

    def _process_file(f: str):
        bn = os.path.basename(f)
        md = MdFile(file_path=f)
        meta, content = md.read()
        blocks = common.parse_details(content, require_summary=True)
        mula_block = next((b for b in blocks if b.title.startswith("मूलम्")), None)
        mula_ctx = f"<details><summary>मूलम्</summary>\n\n{mula_block.body.strip()}\n</details>\n\n" if mula_block else ""

        target_idx = next((i for i, b in enumerate(blocks) if b.title.startswith(layer_prefix)), None)
        if target_idx is None:
            return
        tb = blocks[target_idx]
        chunks = _split_body_for_llm(tb.body, max_chars=4200)
        if not chunks:
            return

        out_chunks = []
        for ci, ch in enumerate(chunks):
            prompt = (
                f"{base_prompt}\n\n---\n\n{lang_note}\n\n"
                f"{mula_ctx}"
                f"Commentary section (`{tb.title}`, chunk {ci+1}/{len(chunks)}) to proofread:\n\n{ch}"
            )
            try:
                res = _call_agy_proofread(prompt, model=model, effort=effort)
            except Exception as exc:
                print(f"[FAIL] {bn} chunk {ci+1}: {exc}", flush=True)
                with lock:
                    stats["failed"] += 1
                return
            res = re.sub(r"<details><summary>मूलम्.*?</details>\s*", "", res, flags=re.S)
            m_det = re.match(r"^\s*<details><summary>[^<]*</summary>\s*(.*?)\s*</details>\s*$", res, flags=re.S)
            if m_det:
                res = m_det.group(1).strip()
            res = re.sub(r"(?m)^#{1,6}\s+(.+?)\s*$", r"**\1**  ", res)
            res = rejoin_merger_violations(ch, res)
            if len(ch) > 400 and len(res) < 0.60 * len(ch):
                print(f"[FAIL trunc] {bn} chunk {ci+1}: len {len(ch)}->{len(res)}", flush=True)
                with lock:
                    stats["failed"] += 1
                return
            out_chunks.append(res.strip())

        new_body = "\n\n".join(out_chunks).strip()
        rep = ocr_helper.validate_proofread_markdown(
            new_body, strict_markers=True, ignore_html_tags=("details", "summary", "img", "br")
        )
        if not rep.get("ok"):
            print(f"[WARN strict] {bn}: { {k: v for k, v in rep.items() if k != 'ok' and v} }", flush=True)

        new_raws = [
            make_details_block(b.title, new_body) if i == target_idx else b.raw.strip()
            for i, b in enumerate(blocks)
        ]
        updated = "\n\n".join(new_raws) + "\n"
        assert common.has_balanced_details(updated), f"Unbalanced in {f}"
        n_sugs = len(re.findall(r"\[\[[^|\]]+\|[^\]]+\]\]|\[\[\?\?\]\]", new_body))
        print(f"[OK] {sara_dir}/{bn} ({tb.title}): len {len(tb.body)}->{len(new_body)}, markers={n_sugs}", flush=True)

        with lock:
            stats["suggestions_added"] += n_sugs
            stats["processed"] += 1
            done_files.add(bn)
            if not dry_run:
                md.replace_content_metadata(new_content=updated, new_metadata=meta, dry_run=False)
                cur_state = ocr_helper.get_llm_proofreading_state(idx_path) or ""
                done_lines = "\n".join(f"- DONE:{layer_prefix}:{x}" for x in sorted(done_files))
                other_lines = "\n".join(
                    l for l in cur_state.splitlines()
                    if l.strip() and not l.strip().startswith(f"- DONE:{layer_prefix}:") and not l.strip().startswith("- **Model / updated:**")
                )
                state_body = f"- **Model / updated:** {model}#{effort}, 2026-12-04\n{other_lines}\n{done_lines}".strip()
                ocr_helper.set_llm_proofreading_state(idx_path, state_body, dry_run=False)

    with ThreadPoolExecutor(max_workers=max_workers) as ex:
        for fut in as_completed([ex.submit(_process_file, f) for f in work_items]):
            fut.result()

    return stats


# --- Interleave Sarvārthasiddhi subcommentaries into सर्वार्थसिद्धिः ---

SARVARTHASIDDHI_SUBCOMM_PREFIXES: Tuple[str, ...] = (
    "नरसिंह-देवः आनन्ददायिनी",
    "उत्तमूरु-वीरराघवः अलभ्यलाभः",
    "वाधूल-श्रीनिवासः गूढार्थ-विवृतिः",
    "सौम्य-वरद-रामानुज-गूढार्थ-प्रकाशः",
    "अभिनव-रङ्गनाथः भाव-प्रकाशः",
)

_FN_DEF_RE = re.compile(
    r"(?m)^\[\^([^\]]+)\]:[ \t]*(.*?)(?=\n(?:\[\^[^\]]+\]:|\s*$)|\Z)", re.DOTALL
)
_FN_REF_RE = re.compile(r"\[\^([^\]]+)\](?!:)")


def _extract_footnotes(body: str) -> Tuple[str, Dict[str, str]]:
    defs: Dict[str, str] = {}

    def _collect(m: re.Match) -> str:
        defs[m.group(1)] = m.group(0).strip()
        return ""

    prose = _FN_DEF_RE.sub(_collect, body or "")
    prose = re.sub(r"\n{3,}", "\n\n", prose).strip()
    return prose, defs


def _split_quote_safe_bounded(text: str) -> List[str]:
    """Split prose into sentence/paragraph segments safely across quotes, parens, and [[OLD|NEW]]."""
    if not text or not text.strip():
        return []
    segments: List[str] = []
    for raw_para in re.split(r"\n\s*\n+", text.strip()):
        para = raw_para.strip()
        if not para:
            continue
        buf: List[str] = []
        paren_depth = 0
        bracket_depth = 0
        in_dquote = False
        in_squote = False
        in_plus = False
        n = len(para)
        i = 0
        while i < n:
            if para[i : i + 3] == "+++":
                if in_plus or ("+++" in para[i + 3 : i + 400]):
                    in_plus = not in_plus
                buf.append("+++")
                i += 3
                continue
            ch = para[i]
            buf.append(ch)
            if not in_plus:
                if ch == "[":
                    if bracket_depth > 0 or ("]" in para[i + 1 : i + 400]):
                        bracket_depth += 1
                elif ch == "]" and bracket_depth > 0:
                    bracket_depth -= 1
                elif bracket_depth == 0:
                    if ch == '"' and (i == 0 or para[i - 1] != "\\"):
                        if in_dquote or ('"' in para[i + 1 : i + 600]):
                            in_dquote = not in_dquote
                    elif not in_dquote:
                        if ch == "'" and not (i > 0 and para[i - 1].isascii() and para[i - 1].isalpha()):
                            if in_squote or ("'" in para[i + 1 : i + 200]):
                                in_squote = not in_squote
                        elif not in_squote:
                            if ch in "(“‘":
                                closer = ")" if ch == "(" else ("”" if ch == "“" else "’")
                                if paren_depth > 0 or (closer in para[i + 1 : i + 500]):
                                    paren_depth += 1
                            elif ch in ")”’" and paren_depth > 0:
                                paren_depth -= 1

            if not in_plus and not in_dquote and not in_squote and paren_depth == 0 and bracket_depth == 0:
                is_period_break = False
                if ch in "?!":
                    is_period_break = i + 1 < n and para[i + 1].isspace()
                elif ch == "." and i + 1 < n and para[i + 1].isspace():
                    # Do not split short Devanāgarī abbreviations like `प्र. `, `बृ. `, `वि. पु. `
                    is_abbr = bool(re.search(r"(?:^|\s)[\u0900-\u097f]{1,3}$", para[:i]))
                    if not is_abbr and re.search(r"[A-Za-z]{2,}", para[max(0, i - 30) : i]):
                        is_period_break = True
                if ch in "।॥" or is_period_break:
                    while i + 1 < n and para[i + 1] in "।॥०१२३४५६७८९0123456789*":
                        i += 1
                        buf.append(para[i])
                    seg = "".join(buf).strip()
                    if seg:
                        segments.append(seg)
                    buf = []
            i += 1
        tail = "".join(buf).strip()
        if tail:
            segments.append(tail)
    return segments


def _clean_interleave_segments(raw_segs: List[str]) -> List[str]:
    merged: List[str] = []
    carry_fwd = ""
    for seg in raw_segs:
        s = seg.strip()
        if not s:
            continue
        if carry_fwd:
            sep = "\n\n" if s.startswith(">") or carry_fwd.startswith(">") else "  \n"
            s = f"{carry_fwd}{sep}{s}"
            carry_fwd = ""
        if merged and merged[-1].lstrip().startswith(">") and (
            s.lstrip().startswith(">") or re.match(r"^इत[ि्य]", s)
        ):
            sep = "\n" if (merged[-1].lstrip().startswith(">") and s.lstrip().startswith(">")) else "\n\n"
            merged[-1] = merged[-1].rstrip() + sep + s
            continue
        if merged and (
            re.fullmatch(r"[\s।॥०-९0-9\*\.]+", s)
            or (len(s) <= 45 and re.match(r"^(?:॥\s*)?[०-९0-9]+\s*॥(?:\s*इति\s+.*)?$", s))
            or re.match(r"^इति\s+[^।॥]{2,60}॥\s*$", s)
        ):
            sep = " " if re.fullmatch(r"[\s।॥०-९0-9\*\.]+", s) or re.match(r"^[०-९0-9]+\s*॥", s) else "  \n"
            merged[-1] = merged[-1].rstrip() + sep + s
            continue
        if re.fullmatch(r"\*\*[^*\n]+(?:॥|।)?\*\*", s) or (len(s) <= 35 and re.search(r"[:\-–—]\s*$", s)):
            carry_fwd = s
            continue
        if len(s) <= 28 and re.match(r"^.{1,25}इति\s*[।॥]?\s*$", s):
            carry_fwd = s
            continue
        merged.append(s)
    if carry_fwd:
        if merged:
            merged[-1] = merged[-1].rstrip() + "  \n" + carry_fwd
        else:
            merged.append(carry_fwd)
    return merged


def _attach_footnotes_near_use(segs: List[str], defs: Dict[str, str]) -> List[str]:
    used = set()
    out: List[str] = []
    for s in segs:
        refs = _FN_REF_RE.findall(s)
        my_defs = [defs[r] for r in refs if r in defs and r not in used]
        used.update(r for r in refs if r in defs)
        out.append(s + ("\n\n" + "\n".join(my_defs) if my_defs else ""))
    rem = [defs[r] for r in defs if r not in used]
    if rem and out:
        out[-1] = out[-1] + "\n\n" + "\n".join(rem)
    return out


def interleave_sarvarthasiddhi_in_markdown(
    content: str,
    *,
    is_verse1: bool = False,
) -> Tuple[Optional[str], dict]:
    """Sentence-level DP interleave of Sarvārthasiddhi subcommentaries into the सर्वार्थसिद्धिः block,
    wrapped in nested ``<details><summary>सर्वाष् टीकाः</summary>`` containers."""
    from doc_curation.llm.proofreader.interleave_aligner import align_commentary_segments

    blocks = common.parse_details(content, skip_js_includes=False, recursive=False, require_summary=True)
    ss_idx = next((i for i, b in enumerate(blocks) if b.title.startswith("सर्वार्थसिद्धिः")), None)
    if ss_idx is None:
        return None, {"skipped_no_ss": 1}

    sub_indices = [
        i for i, b in enumerate(blocks)
        if any(b.title.startswith(pfx) for pfx in SARVARTHASIDDHI_SUBCOMM_PREFIXES)
    ]
    if not sub_indices:
        return None, {"skipped_no_subcomm": 1}

    ss_block = blocks[ss_idx]
    if "<details><summary>सर्वाष् टीकाः</summary>" in ss_block.body:
        return None, {"skipped_already_interleaved": 1}

    ss_prose, ss_defs = _extract_footnotes(ss_block.body)
    cores = _clean_interleave_segments(_split_quote_safe_bounded(ss_prose))
    if not cores:
        return None, {"skipped_empty_ss": 1}

    # Preserve canonical subcommentary order
    ordered_subs = []
    for pfx in SARVARTHASIDDHI_SUBCOMM_PREFIXES:
        for i in sub_indices:
            if blocks[i].title.startswith(pfx):
                ordered_subs.append(blocks[i])

    buckets: Dict[int, List[Tuple[str, str]]] = {i: [] for i in range(-1, len(cores))}
    sub_slices_count = 0

    for sb in ordered_subs:
        s_prose, s_defs = _extract_footnotes(sb.body)
        segs = _clean_interleave_segments(_split_quote_safe_bounded(s_prose))
        if not segs:
            continue

        pre_segs: List[str] = []
        body_segs = segs
        if is_verse1:
            from doc_curation.llm.proofreader.interleave_aligner import score_segment_against_cores, extract_segment_cues, normalize_for_alignment
            core_norms = [normalize_for_alignment(c) for c in cores]
            cut = 0
            for idx, sg in enumerate(segs):
                sg_norm = re.sub(r"\[\[[^|\]]*\|([^\]]+)\]\]", r"\1", sg)
                if re.search(r"(?:आरिप्सित|लक्ष्मीति|मङ्गलम् आचरन्|अविघ्न|ताराकल्प|प्रथम-पद्य|प्रथमां)", sg_norm):
                    cut = idx
                    break
                sc, _ = score_segment_against_cores(extract_segment_cues(sg), normalize_for_alignment(sg), core_norms, {})
                if sc and max(sc) >= 10.0:
                    cut = idx
                    break
                cut = idx + 1
            pre_segs = segs[:cut]
            body_segs = segs[cut:]

        by_core: Dict[int, List[str]] = {}
        if pre_segs:
            by_core[-1] = pre_segs
        if body_segs:
            plan = align_commentary_segments(cores, body_segs, is_sarvash_tikah=True)
            for a in plan["assignments"]:
                by_core.setdefault(a["core"], []).append(body_segs[a["seg"]])

        used_sub_fns = set()
        for c_idx in sorted(by_core.keys()):
            c_segs = by_core[c_idx]
            txt = "  \n".join(c_segs)
            refs = _FN_REF_RE.findall(txt)
            c_defs = [s_defs[r] for r in refs if r in s_defs and r not in used_sub_fns]
            used_sub_fns.update(r for r in refs if r in s_defs)
            if c_defs:
                txt = txt + "\n\n" + "\n".join(c_defs)
            buckets[c_idx].append((sb.title, txt))
            sub_slices_count += 1

        rem_defs = [s_defs[r] for r in s_defs if r not in used_sub_fns]
        if rem_defs and by_core:
            last_c = max(by_core.keys())
            for k in range(len(buckets[last_c]) - 1, -1, -1):
                if buckets[last_c][k][0] == sb.title:
                    buckets[last_c][k] = (
                        sb.title,
                        buckets[last_c][k][1] + "\n\n" + "\n".join(rem_defs),
                    )
                    break

    cores_with_fns = _attach_footnotes_near_use(cores, ss_defs)

    def _fmt_tikah(items: List[Tuple[str, str]]) -> str:
        inner = "\n\n".join(f"<details><summary>{t}</summary>\n\n{b}\n</details>" for t, b in items)
        return f"<details><summary>सर्वाष् टीकाः</summary>\n\n{inner}\n</details>"

    parts: List[str] = []
    if buckets[-1]:
        parts.append(_fmt_tikah(buckets[-1]))
    for idx, c_txt in enumerate(cores_with_fns):
        parts.append(c_txt)
        if buckets[idx]:
            parts.append(_fmt_tikah(buckets[idx]))

    ss_new = f"<details><summary>{ss_block.title}</summary>\n\n" + "\n\n".join(parts) + "\n</details>"

    sub_idx_set = set(sub_indices)
    new_raws: List[str] = []
    for i, b in enumerate(blocks):
        if i == ss_idx:
            new_raws.append(ss_new)
        elif i in sub_idx_set:
            continue
        else:
            new_raws.append(b.raw.strip())

    updated = "\n\n".join(new_raws) + "\n"
    assert common.has_balanced_details(updated), "Unbalanced <details> after Sarvārthasiddhi interleaving"
    return updated, {
        "interleaved": 1,
        "ss_cores": len(cores),
        "sub_blocks_absorbed": len(ordered_subs),
        "sub_slices": sub_slices_count,
    }


def interleave_sarvarthasiddhi_subcommentaries(
    sarvash_dir: str = STATIC_DIR_BASE,
    saras: Optional[List[str]] = None,
    dry_run: bool = True,
) -> dict:
    """Interleave Sarvārthasiddhi subcommentaries into the सर्वार्थसिद्धिः block across Saras 1–5."""
    sara_dirs = saras or [
        "1_jaDa-dravya-saraH",
        "2_jIva-saraH",
        "3_nAyaka-saraH",
        "4_buddhi-saraH",
        "5_adravya-saraH",
    ]
    stats = defaultdict(int)
    for sara in sara_dirs:
        p = os.path.join(sarvash_dir, sara)
        for f in sorted(glob.glob(os.path.join(p, "[0-9]*.md"))):
            bn = os.path.basename(f)
            md = MdFile(file_path=f)
            meta, content = md.read()
            updated, st = interleave_sarvarthasiddhi_in_markdown(
                content, is_verse1=(sara == "1_jaDa-dravya-saraH" and bn.startswith("001_"))
            )
            for k, v in st.items():
                stats[k] += v
            if updated is not None and not dry_run:
                md.replace_content_metadata(new_content=updated, new_metadata=meta, dry_run=False)
                stats["files_written"] += 1
    return dict(stats)

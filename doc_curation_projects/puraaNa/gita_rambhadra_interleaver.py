import argparse
import pathlib
import re
from doc_curation.md.content_processor.commentary import book_segmenter
from doc_curation.md.content_processor import details, space_helper
from doc_curation.sanskrit import fixer

BASE_DIR = pathlib.Path("/home/vvasuki/gitland/vishvAsa/mahAbhAratam/static/vyAsaH/shlokashaH/06-bhIShma-parva/03-bhagavad-gItA-parva/saMskRtam")
TIKA_DIR = BASE_DIR / "anyAH_TIkAH"
MULA_DIR = BASE_DIR / "mUlam"

V1_PATH = pathlib.Path("/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/rAmAnandinaH/rAmabhadraH/gItA-bhAShyam/1.pdf.txt")
V2_PATH = pathlib.Path("/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/rAmAnandinaH/rAmabhadraH/gItA-bhAShyam/2.pdf.txt")

OUTER_SUMMARY = "रामभद्राचार्यः - राघवकृपाभाष्यम् (यान्त्रिक-पाठः)"
HINDI_SUMMARY = "रामभद्राचार्यः - राघवकृपाभाष्यम् (हि) (यान्त्रिक-पाठः)"
ROOT_SUMMARY = "रामभद्राचार्यः - राघवकृपाभाष्यम् (यान्त्रिक-पाठः) - उपोद्घातः"
ROOT_HINDI_SUMMARY = "रामभद्राचार्यः - राघवकृपाभाष्यम् (हि) (यान्त्रिक-पाठः) - उपोद्घातः"
CH_SUMMARY = "रामभद्राचार्यः - राघवकृपाभाष्यम् (यान्त्रिक-पाठः) - अवतारिका"
CH_HINDI_SUMMARY = "रामभद्राचार्यः - राघवकृपाभाष्यम् (हि) (यान्त्रिक-पाठः) - अवतारिका"

SOURCE_NOTE = "Source: Jagadguru Rāmabhadrācārya, Śrī-Rāghavakṛpābhāṣyam (Sanskrit & Hindi), Google Drive OCR"

MISSING_CH_INDEX_META = {
    1: ("01_arjuna-viShAda-yogaH", "+०१ अर्जुन-विषाद-योगः"),
    2: ("02_sAnkhya-yogaH_sarva-", "+०२ साङ्ख्य-योगः सर्व-"),
    5: ("05_karma-saMnyAsa-yogaH", "+०५ कर्म-संन्यास-योगः"),
    11: ("11_vishva-rUpa-darshana", "+११ विश्व-रूप-दर्शन"),
}

MISSING_VERSE_FILES = {
    (6, 24): ("24_sankalpaprabhavAn.md", "24 सङ्कल्पप्रभवान्कामांस्त्यक्त्वा"),
    (10, 4): ("04_buddhirjnAnamasam.md", "04 बुद्धिर्ज्ञानमसम्मोहः"),
    (11, 41): ("41_sakheti_matvA.md", "41 सखेति मत्वा"),
    (13, 1): ("01_prakRtim_puruSham.md", "01 प्रकृतिम् पुरुषम्"),
    (17, 5): ("05_ashAstravihita~N_.md", "05 अशास्त्रविहितङ् घोरम्"),
}

DEVA_DIGITS = str.maketrans("0123456789", "०१२३४५६७८९")
DEVA_TO_ASCII = str.maketrans("०१२३४५६७८९", "0123456789")

def to_deva_num(n: int) -> str:
    return str(n).translate(DEVA_DIGITS)

def load_lines(p: pathlib.Path) -> list[str]:
    return [x.rstrip("\r\n") for x in p.read_text(encoding="utf-8").splitlines()]

WM_INLINE_PATTERNS = [
    re.compile(r"https?://www\.jagadgururambhadracharya\.org/?"),
    re.compile(r"©?\s*Copyr[A-Za-z0-9]*(?:\s+20[0-9]{2})?(?:\s+Shri\s+Tulsi\s+Peeth(?:\s+Seva\s+Nyas)?)?(?:,?\s*All\s+Rights?\s+[Rr]eserved\.?)?"),
    re.compile(r"Shri\s+Tulsi\s+(?:Peeth|Seva)(?:\s+Seva)?(?:\s+Nyas)?(?:,?\s*All\s+Rights?\s+[Rr]eserved\.?)?"),
    re.compile(r",?\s*(?:All\s+)?[A-Za-z]*[Rr]ights?\s+[Rr]eserved\.?"),
    re.compile(r"[A-Za-z]*[Ee]served\.?"),
    re.compile(r"[A-Za-z]*[Rr]eserved\.?"),
]

RUNNING_HDR_RE = re.compile(
    r"^(?:['‘\"“]*(?:श्री\s*)?राघवकृपा\s*[-–]?\s*भाष्यम्['’\"”]*|प्रथम[ो]?\s*ऽ?ध्याय[ः]?|प्रथम अध्याय|द्वितीयोऽध्यायः|तृतीयोऽध्यायः|चतुर्थोऽध्यायः|प[ञच]्चमोऽध्यायः|षष्ठोऽध्यायः|सप्तमोऽध्यायः|अष्टमोऽध्यायः|नवमोऽध्याय[ः]?|दशमोऽयायः|दशमोऽध्यायः|एकादशोऽध्यायः|द्वादशोऽध्यायः|त्रयोदशोऽध्यायः|चतुर्दशोऽध्यायः|प[ञच]्चदशोऽध्यायः|षोडशोऽध्यायः|सप्तदशोऽध्यायः|अष्टादशोऽध्यायः|म[ंङ]्?गलाचरण[म्ं]?|[\"“']*\s*श्री\s*मद्राघवो\s*विजयते.*|[\"“']*\s*श्री\s*रामानन्दा?चार्या?य\s*नमः.*|[\"“']*\s*श्री\s*राघवः?\s*श[ंन]्तनोतु.*|अथ\s+प्रथमोऽध्यायः\s*[\"“”']*|[०-९0-9]+|[०-९0-9\s।|/\\\-_*.,\"'‘’“”()]+)$"
)

def clean_raw_line(l: str) -> str:
    s = l.strip()
    if not s:
        return ""
    s = s.replace("\\", "").replace("*", "")
    for pat in WM_INLINE_PATTERNS:
        s = pat.sub(" ", s)
    s = re.sub(r"(?:^|(?<=[\s।॥\"'‘’“”()\-]))[A-Za-z0-9©]+(?=$|[\s।॥\"'‘’“”()\-])", " ", s)
    s = re.sub(r"[A-Za-z]{2,}", " ", s)
    s = re.sub(r"\s+", " ", s).strip()
    s = re.sub(r"\s+[A-Za-z]$", "", s).strip()
    if not s or not re.search(r"[\u0900-\u097F]", s):
        return ""
    if RUNNING_HDR_RE.match(s):
        return ""
    if s in ("रा० कृ०", "रा. कृ.", "रा०", "० भा०-", "० भा०"):
        return ""
    return s

RAKRGBHA_RE = re.compile(r"(?:^|\s)(?:हिन्दी\s*)?रा\s*[.०]?\s*कृ\s*[.०]?\s*भा\s*[.०]?(?:\s*सा\s*[.०]?\s*(?:मान्यार्[थत]ा?)?)?")
SANGATI_RE = re.compile(r"^\s*संगति[ः:\s\-–—]*")
VYAKHYA_RE = re.compile(r"^\s*व्याख्या[ः:\s\-–—]*")
SHRI_END_RE = re.compile(r"(?:॥|।\s*।|\|\|)\s*श्री[ः:]?\s*(?:॥|।\s*।|\|\|)\s*$")
SHRI_INLINE_RE = re.compile(r"(?:(?:॥|।\s*।)\s*श्री[ः:]?\s*(?:॥|।\s*।)|\(श्री\)\s*।)")
COLOPHON_RE = re.compile(r"इति\s*(?:श्री)?\s*(?:महाभारते|चित्रकूट|जगद्गुरू?|तुलसी|राघवकृपा)")
SPEAKER_LINE_RE = re.compile(r"^[\"'‘“]*\s*(?:अर्जुन|श्री\s*भगवान्?|भगवान्?|धृतराष्ट्र|सञ्जय|संजय)\s*(?:उवाच|पप्रच्छ|आह)\s*[\"'’”]*$")
LEAD_START_RE = re.compile(r"^(?:संगति|अथ\b|ननु\b|कि[ंञ्च]\b|तत्र\b|पुन[ःर]\b|तमेव\b|पुनरपि\b|एव[ंम्]\s+(?:अर्जुन|पार्थ|भगवान्|उक्त्वा|विधाय)|यद्\s+दर्शित|अत्र\s+अर्जुन)")
LEAD_END_RE = re.compile(r"(?:आह|उच्यते|प्रस्तौति|विवृणोति|अवतारयति|प्रतिजानीते|निगमयति|विशिनष्टि|स्तौति|कहते\s*हैं|कह\s*रहे\s*हैं|प्रस्तुत\s*करते\s*हैं|वर्णन\s*करते\s*हैं|पूछते\s*हैं|उवाच)\s*[-–—:]*\s*$")
VERSE_TAG_INLINE_RE = re.compile(r"(?:॥|।\s*।)\s*(?:[0-9०-९]{1,2}\s*[/\-]\s*)?([0-9०-९]{1,2}(?:\s*[-–,/]\s*[0-9०-९]{1,2})*)\s*(?:॥|।\s*।)")

def load_canonical_mulas():
    ch_mulas_norm = {}
    for d in sorted(MULA_DIR.iterdir()):
        if not d.is_dir():
            continue
        ch = int(d.name.split("_")[0])
        ch_mulas_norm[ch] = {}
        for p in sorted(d.glob("*.md")):
            if p.name == "_index.md":
                continue
            v = int(p.name.split("_")[0])
            bs = details.common.parse_details(p.read_text(encoding="utf-8"))
            body = bs[0].body if bs else ""
            ls = [l.strip() for l in body.splitlines() if l.strip()]
            ls = [l for l in ls if not re.match(r"^(?:अर्जुन|श्री\s*भगवान्?|धृतराष्ट्र|सञ्जय)\s*उवाच$", l)]
            mula = re.sub(r"॥\s*[0-9०-९.]+\s*॥", "", " ".join(ls)).strip()
            ch_mulas_norm[ch][v] = book_segmenter.normalize_devanagari(mula)
    return ch_mulas_norm

def segment_section(src_lines, s_ln, e_ln, ch, lang, ch_mulas_norm):
    cleaned = [clean_raw_line(x) for x in src_lines[s_ln - 1 : e_ln]]
    cleaned = [x for x in cleaned if x]
    for i in range(max(0, len(cleaned) - 25), len(cleaned)):
        if COLOPHON_RE.search(cleaned[i]):
            cleaned = cleaned[:i]
            break
    while cleaned and re.search(r"(?:मयाऽ?ध्यायः|मयाध्यायः|यथामति|श्रीरामभद्राचार्य|रामभद्र\s*आचार्य|राघव\s*कृपा\s*(?:सुभाष्य|वर)|श्रीमद्भगवद्गीतासु.*अध्याय)", cleaned[-1]):
        cleaned.pop()

    # Pre-split inline (श्री) / ॥ श्रीः ॥ followed by text, and inline संगति -
    split_cleaned = []
    for ln in cleaned:
        parts = [ln]
        m = SHRI_INLINE_RE.search(ln)
        if m and m.end() < len(ln) - 3:
            parts = [ln[:m.end()].strip(), ln[m.end():].strip()]
        new_parts = []
        for p in parts:
            # Split inline रा० कृ० भा० preceded by ।।/॥/verse number or end of Mula
            mr = re.search(r"(?<=[।॥0-9०-९)\s])\s+((?:हिन्दी\s*)?रा\s*[.०]?\s*कृ\s*[.०]?\s*भा\s*[.०]?)", p)
            if mr and mr.start() > 10 and re.search(r"[।॥0-9०-९)]", p[:mr.start()]):
                new_parts.append(p[:mr.start()].strip())
                p = p[mr.start():].strip()
            ms = re.search(r"(?<=[।॥.\s])\s+(संगति\s*[-–—:])", p)
            if ms and ms.start() > 15:
                new_parts.append(p[:ms.start()].strip())
                new_parts.append(p[ms.start():].strip())
            else:
                new_parts.append(p)
        split_cleaned.extend([x for x in new_parts if x])
    cleaned = split_cleaned

    mulas = ch_mulas_norm[ch]
    max_v = max(mulas)
    mula_kgs = {v: book_segmenter.char_kgrams(m, k=5) for v, m in mulas.items()}
    norm_lines = [book_segmenter.normalize_devanagari(x) for x in cleaned]

    def tighten(mula_norm, i, span):
        m_kg = book_segmenter.char_kgrams(mula_norm, k=4)
        hi = min(len(cleaned) - 1, i + span - 1)
        for k in range(i + 1, hi + 1):
            if RAKRGBHA_RE.search(cleaned[k]) or SANGATI_RE.search(cleaned[k]):
                hi = k - 1
                break
        def in_mula(idx):
            ln = cleaned[idx]
            if SANGATI_RE.search(ln) or SHRI_END_RE.search(ln):
                return False
            if RAKRGBHA_RE.search(ln):
                m = RAKRGBHA_RE.search(ln)
                ln_head = ln[:m.start()].strip()
                if len(book_segmenter.normalize_devanagari(ln_head)) < 10:
                    return False
                n = book_segmenter.normalize_devanagari(ln_head)
            else:
                n = norm_lines[idx]
            if SPEAKER_LINE_RE.match(ln):
                return True
            if len(n) < 4:
                return bool(re.search(r"[०-९0-9/।॥]", ln))
            l_kg = book_segmenter.char_kgrams(n, k=4)
            return (len(l_kg & m_kg) / max(1, len(l_kg))) >= 0.28
        lo = i
        while lo <= hi and not in_mula(lo):
            lo += 1
        while hi >= lo and not in_mula(hi):
            hi -= 1
        if lo > hi:
            best = max(range(i, min(len(cleaned), i + span)), key=lambda idx: len(book_segmenter.char_kgrams(norm_lines[idx], k=4) & m_kg))
            return best, best
        if hi + 1 < len(cleaned) and re.match(r"^(?:[।॥\s]*[0-9०-९/\-–,]+[।॥\s]*|\(?गीता\s*[0-9०-९/\-–]+\)?)$", cleaned[hi + 1]):
            hi += 1
        if lo - 1 >= 0 and SPEAKER_LINE_RE.match(cleaned[lo - 1]) and not RAKRGBHA_RE.search(cleaned[lo]):
            lo -= 1
        return lo, hi

    hits = {v: [] for v in range(1, max_v + 1)}
    for i in range(len(cleaned)):
        if RAKRGBHA_RE.search(cleaned[i]) or SANGATI_RE.search(cleaned[i]):
            continue
        acc = ""
        best_for_i = {}
        for span in range(1, 7):
            if i + span - 1 >= len(norm_lines):
                break
            if span > 1 and (RAKRGBHA_RE.search(cleaned[i + span - 1]) or SANGATI_RE.search(cleaned[i + span - 1])):
                m_rk = RAKRGBHA_RE.search(cleaned[i + span - 1])
                if m_rk and m_rk.start() > 10:
                    acc += book_segmenter.normalize_devanagari(cleaned[i + span - 1][:m_rk.start()])
                else:
                    break
            else:
                acc += norm_lines[i + span - 1]
            if len(acc) < 12:
                continue
            if len(acc) > 380:
                break
            wkg = book_segmenter.char_kgrams(acc, k=5)
            for v, kg in mula_kgs.items():
                ov = len(kg & wkg) / max(1, len(kg))
                if ov >= 0.30 and ov > best_for_i.get(v, (0,))[0]:
                    best_for_i[v] = (ov, span)
        for v, (ov, sp) in best_for_i.items():
            m_lo, m_hi = tighten(mulas[v], i, sp)
            has_rk = any(RAKRGBHA_RE.search(cleaned[k]) for k in range(m_hi, min(len(cleaned), m_hi + 4)))
            has_vtag = False
            for k in range(m_lo, min(len(cleaned), m_hi + 2)):
                m_vt = VERSE_TAG_INLINE_RE.search(cleaned[k])
                if m_vt:
                    nums = [int(x.translate(DEVA_TO_ASCII)) for x in re.findall(r"[0-9०-९]+", m_vt.group(1))]
                    if v in nums:
                        has_vtag = True
            hits[v].append((m_lo, ov, m_hi - m_lo + 1, has_rk, has_vtag))

    peaks = {}
    for v in range(1, max_v + 1):
        hs = sorted(hits[v], key=lambda x: x[0])
        p = []
        for h in hs:
            sc = h[1] + (0.45 if h[3] else 0.0) + (0.20 if h[4] else 0.0)
            if p and abs(h[0] - p[-1][0]) <= 3:
                if sc > p[-1][5]:
                    p[-1] = (*h, sc)
            else:
                p.append((*h, sc))
        peaks[v] = p

    dp = {}
    for v in range(1, max_v + 1):
        opts = []
        if v == 1:
            opts.append((-0.45, None, -1, 0, 0.0))
            for i, ov, sp, rk, vt, sc in peaks[v]:
                opts.append((sc - 0.0005 * i, None, i, sp, ov))
        else:
            prev_opts = dp[v - 1]
            best_p = max(range(len(prev_opts)), key=lambda idx: prev_opts[idx][0])
            opts.append((prev_opts[best_p][0] - 0.45, best_p, prev_opts[best_p][2], prev_opts[best_p][3], 0.0))
            for i, ov, sp, rk, vt, sc in peaks[v]:
                best_val = -1e9
                best_p_idx = -1
                for p_idx, (psc, _, pi, psp, _) in enumerate(prev_opts):
                    if pi <= i:
                        gap = i - pi
                        pen = 0.0 if gap <= 40 else -0.002 * (gap - 40)
                        val = psc + sc + pen
                        if val > best_val:
                            best_val = val
                            best_p_idx = p_idx
                if best_p_idx >= 0:
                    opts.append((best_val, best_p_idx, i, sp, ov))
        dp[v] = opts

    cur = max(range(len(dp[max_v])), key=lambda idx: dp[max_v][idx][0])
    assign = {}
    for v in range(max_v, 0, -1):
        sc, prev_idx, li, sp, ov = dp[v][cur]
        assign[v] = None if cur == 0 else (li, li + sp - 1, ov)
        cur = prev_idx

    if ch == 1 and lang == "hi" and assign.get(28) and assign.get(29) and assign[28][0] < assign[29][0] - 5:
        assign[28] = assign[29]

    # Check if skipped v sits inside grouped Mula block of v-1
    for v in range(2, max_v + 1):
        if assign[v] is None and assign[v - 1] is not None:
            p_lo, p_hi, _ = assign[v - 1]
            for k in range(p_lo, min(len(cleaned), p_hi + 4)):
                if RAKRGBHA_RE.search(cleaned[k]):
                    break
                m_vt = VERSE_TAG_INLINE_RE.search(cleaned[k])
                if m_vt:
                    nums = [int(x.translate(DEVA_TO_ASCII)) for x in re.findall(r"[0-9०-९]+", m_vt.group(1))]
                    if v in nums:
                        assign[v] = (k, k, 1.0)
                        break

    rk_lines = [i for i, l in enumerate(cleaned) if RAKRGBHA_RE.search(l)]
    claimed_rk = set()
    for v in range(1, max_v + 1):
        if assign[v] is None:
            continue
        m_lo, m_hi, _ = assign[v]
        nxt_lo = len(cleaned)
        for nv in range(v + 1, max_v + 1):
            if assign[nv] is not None:
                nxt_lo = assign[nv][0]
                break
        for r in rk_lines:
            if m_lo <= r < nxt_lo:
                claimed_rk.add(r)
                break

    for v in range(1, max_v + 1):
        if assign[v] is not None:
            continue
        lo = 0
        for pv in range(v - 1, 0, -1):
            if assign[pv] is not None:
                lo = assign[pv][1] + 1
                break
        hi = len(cleaned)
        for nv in range(v + 1, max_v + 1):
            if assign[nv] is not None:
                hi = assign[nv][0]
                break
        unclaimed = [r for r in rk_lines if lo <= r < hi and r not in claimed_rk]
        if unclaimed:
            r = unclaimed[0]
            claimed_rk.add(r)
            assign[v] = (r, r - 1, 1.0)
        elif ch == 16 and lang == "hi" and v == 8:
            for idx in range(lo, hi):
                if SANGATI_RE.search(cleaned[idx]) and "असुर" in cleaned[idx]:
                    assign[v] = (idx, idx - 1, 1.0)
                    break

    groups = []
    for v in range(1, max_v + 1):
        if assign[v] is None:
            continue
        li, hi_ln, ov = assign[v]
        if not groups:
            groups.append(([v], li, hi_ln))
        else:
            g_vs, g_lo, g_hi = groups[-1]
            if li <= g_hi:
                groups[-1] = (g_vs + [v], g_lo, max(g_hi, hi_ln))
            else:
                between = cleaned[g_hi + 1 : li]
                has_comm = any(RAKRGBHA_RE.search(b) or SHRI_END_RE.search(b) or SANGATI_RE.search(b) for b in between)
                prose_lines = [b for b in between if not SPEAKER_LINE_RE.match(b) and len(book_segmenter.normalize_devanagari(b)) > 20]
                if not has_comm and len(prose_lines) == 0:
                    groups[-1] = (g_vs + [v], g_lo, max(g_hi, hi_ln))
                else:
                    groups.append(([v], li, hi_ln))

    first_vs, first_mlo, first_mhi = groups[0]
    lead0 = first_mlo
    for idx in range(first_mlo - 1, max(-1, first_mlo - 20), -1):
        ln = cleaned[idx]
        if SANGATI_RE.search(ln) or SPEAKER_LINE_RE.match(ln) or "धृतराष्ट्र उवाच" in ln:
            lead0 = idx
            if SANGATI_RE.search(ln):
                break
        elif SHRI_END_RE.search(ln):
            lead0 = idx + 1
            break
    if lead0 == first_mlo and first_mlo > 0 and (LEAD_START_RE.search(cleaned[first_mlo - 1]) or LEAD_END_RE.search(cleaned[first_mlo - 1])):
        lead0 = first_mlo - 1

    avatarika_lines = cleaned[:lead0]
    blocks = []
    prev_start = lead0
    for k in range(len(groups)):
        vs, m_lo, m_hi = groups[k]
        if k + 1 < len(groups):
            nxt_vs, nxt_mlo, nxt_mhi = groups[k + 1]
            split_at = nxt_mlo
            # Find last ॥ श्रीः ॥ before nxt_mlo that isn't followed by व्याख्या of the SAME verse
            shri_pos = [idx for idx in range(m_hi + 1, nxt_mlo) if SHRI_END_RE.search(cleaned[idx])]
            valid_shri = None
            for sp_idx in reversed(shri_pos):
                if not any(VYAKHYA_RE.search(cleaned[j]) for j in range(sp_idx + 1, nxt_mlo)):
                    valid_shri = sp_idx
                    break
            if valid_shri is not None:
                split_at = valid_shri + 1
            else:
                sang_pos = [idx for idx in range(max(m_hi + 1, nxt_mlo - 4), nxt_mlo) if SANGATI_RE.search(cleaned[idx])]
                if sang_pos and not any(VYAKHYA_RE.search(cleaned[j]) or RAKRGBHA_RE.search(cleaned[j]) for j in range(sang_pos[-1] + 1, nxt_mlo)):
                    split_at = sang_pos[-1]
                else:
                    cur = nxt_mlo
                    while cur - 1 > m_hi and nxt_mlo - cur < 3:
                        ln = cleaned[cur - 1]
                        if (LEAD_START_RE.search(ln) or LEAD_END_RE.search(ln) or SPEAKER_LINE_RE.match(ln)) and not RAKRGBHA_RE.search(ln) and not VYAKHYA_RE.search(ln):
                            cur -= 1
                            if LEAD_START_RE.search(ln):
                                break
                        else:
                            break
                    split_at = cur
        else:
            split_at = len(cleaned)

        blk_lines = cleaned[prev_start : split_at]
        rel_lo = m_lo - prev_start
        rel_hi = m_hi - prev_start
        kept = []
        # Also check if immediately after rel_hi (when rel_lo..rel_hi had inline रा० कृ० भा०)
        # there is a stray OCR-shifted 2nd half of the Mula sloka of `vs`
        mula_combo_kg = book_segmenter.char_kgrams("".join(mulas[v] for v in vs), k=4)
        for idx, ln in enumerate(blk_lines):
            if rel_lo <= idx <= rel_hi:
                m_rk = RAKRGBHA_RE.search(ln)
                if m_rk:
                    kept.append(ln[m_rk.start():].strip())
                continue
            # Also drop stray OCR-shifted Mula half-line right after rel_hi if it ends with ।। C/V ।। of vs
            if idx == rel_hi + 1 and len(ln) < 100 and not RAKRGBHA_RE.search(ln) and not VYAKHYA_RE.search(ln):
                m_vt = VERSE_TAG_INLINE_RE.search(ln)
                if m_vt:
                    nums = [int(x.translate(DEVA_TO_ASCII)) for x in re.findall(r"[0-9०-९]+", m_vt.group(1))]
                    if any(v in nums for v in vs):
                        ln_kg = book_segmenter.char_kgrams(book_segmenter.normalize_devanagari(ln), k=4)
                        if ln_kg and (len(ln_kg & mula_combo_kg) / len(ln_kg)) >= 0.45:
                            continue
            kept.append(ln)
        blocks.append((vs, kept))
        prev_start = split_at

    return avatarika_lines, blocks

def format_prose_lines(lines: list[str], is_sanskrit: bool) -> str:
    """Join lines safely and apply doc_curation cleaners."""
    if not lines:
        return ""
    out_lines = []
    # Paragraph breaks before structural labels and around standalone verse quotes
    STRUCT_LBL_RE = re.compile(
        r"^(?:संगति\s*[-–—:]|रा\s*[.०]?\s*कृ\s*[.०]?\s*भा\s*[.०]?|व्याख्या\s*[-–—:]|विशेष\s*[-–—:]|अर्थ\s*[-–—:]|सामान्यार्थ\s*[-–—:]|पूर्वपक्ष\s*[-–—:]|उत्तर\s*[-–—:]|दो\s+शब्द|द्वित्राः\s+शब्दाः|एतद्रूपान्तरम्|रूपान्तरा?णि|अवतरणिका)"
    )
    for ln in lines:
        s = ln.strip()
        if not s:
            continue
        # Strip leading accidental '#' headings if any
        s = re.sub(r"^#+\s*", "", s)
        if STRUCT_LBL_RE.match(s) and out_lines and out_lines[-1] != "":
            out_lines.append("")
        # If line looks like a standalone verse pāda ending in । or ॥ (short <= 95 chars)
        if len(s) <= 95 and re.search(r"[।॥]\s*(?:[0-9०-९/\-–]+)?\s*(?:[।॥])?\s*$", s) and not re.search(r"^(?:संगति|रा\s*[.०]?\s*कृ|व्याख्या)", s):
            out_lines.append(s + "  ")
        else:
            out_lines.append(s)

    raw = "\n".join(out_lines)
    raw = fixer.rejoin_devanagari_linewrap_hyphens(raw)
    raw = fixer.fix_misused_devanagari_symbols(raw, fix_ocr=True)
    if is_sanskrit:
        raw = fixer.fix_lazy_anusvaara(raw, preserve_brackets=True)
    raw = space_helper.remove_fake_newlines_safe(raw)
    # Bold key structural labels at start of paragraphs
    raw = re.sub(
        r"(?m)^(संगति\s*[-–—:]*|रा\s*[.०]?\s*कृ\s*[.०]?\s*भा\s*[.०]?(?:\s*सामान्यार्थ)?\s*[-–—:]*|व्याख्या\s*[-–—:]*|विशेष\s*[-–—:]*)",
        lambda m: f"**{m.group(1).strip()}** ",
        raw,
    )
    raw = re.sub(r"\n{3,}", "\n\n", raw).strip()
    return raw

def extract_root_upodghata(l1):
    # द्वित्राः शब्दाः (91..127) + दो शब्द (129..158) + Sanskrit Mangalacharana + Upodghata (299..599)
    dwitra = [clean_raw_line(x) for x in l1[90:127]]
    do_shabd = [clean_raw_line(x) for x in l1[128:158]]
    sa_upod = [clean_raw_line(x) for x in l1[298:599]]
    # Remove title page clutter before मंगलचरणं (already clean from 299)
    sa_lines = [x for x in (dwitra + [""] + sa_upod) if x != ""]
    # Hindi Upodghata: 1353..1842 (दो शब्द + मंगलचरणम् + अवतरणिका, before Ch 1 banner at 1843)
    hi_upod = [clean_raw_line(x) for x in l1[1352:1842]]
    hi_lines = [x for x in (do_shabd + [""] + hi_upod) if x != ""]

    sa_txt = format_prose_lines(sa_lines, is_sanskrit=True)
    hi_txt = format_prose_lines(hi_lines, is_sanskrit=False)
    body = (
        f"{SOURCE_NOTE}\n\n"
        f"{sa_txt}\n\n"
        f"<details><summary>{ROOT_HINDI_SUMMARY}</summary>\n\n"
        f"{hi_txt}\n\n"
        f"</details>"
    )
    return body

def make_detail_block(summary: str, body: str) -> str:
    return f"<details><summary>{summary}</summary>\n\n{body.strip()}\n\n</details>"

def upsert_detail_block(existing_md: str, summary_title: str, new_block: str) -> str:
    """Append or replace ONLY the target summary_title block, preserving all other bytes identically!"""
    # Check if summary_title already exists as a top-level detail
    top_blocks = details.common.parse_details(existing_md, recursive=False)
    for b in top_blocks:
        if b.title == summary_title:
            # Idempotent replace of ONLY this block using span indices or exact raw_text
            raw_b = existing_md[b.start : b.end] if hasattr(b, "start") else None
            if raw_b is not None:
                if raw_b.strip() == new_block.strip():
                    return existing_md
                return existing_md[:b.start] + new_block + existing_md[b.end:]
    # Otherwise append cleanly after existing content
    base = existing_md.rstrip()
    return base + "\n\n" + new_block + "\n"

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()

    l1 = load_lines(V1_PATH)
    l2 = load_lines(V2_PATH)
    ch_mulas_norm = load_canonical_mulas()

    SECTIONS = {
        (1, "sa"): (l1, 601, 1342), (1, "hi"): (l1, 1846, 2928),
        (2, "sa"): (l1, 2935, 5281), (2, "hi"): (l1, 5286, 8510),
        (3, "sa"): (l1, 8518, 9293), (3, "hi"): (l1, 9299, 10258),
        (4, "sa"): (l1, 10262, 10882), (4, "hi"): (l1, 10886, 11668),
        (5, "sa"): (l1, 11669, 11934), (5, "hi"): (l1, 11938, 12274),
        (6, "sa"): (l1, 12279, 12658), (6, "hi"): (l1, 12663, 13192),
        (7, "sa"): (l2, 303, 1015), (7, "hi"): (l2, 1033, 1810),
        (8, "sa"): (l2, 1815, 2345), (8, "hi"): (l2, 2348, 2949),
        (9, "sa"): (l2, 2955, 3812), (9, "hi"): (l2, 3817, 4836),
        (10, "sa"): (l2, 4842, 5336), (10, "hi"): (l2, 5341, 5922),
        (11, "sa"): (l2, 5927, 6511), (11, "hi"): (l2, 6517, 7172),
        (12, "sa"): (l2, 7174, 7408), (12, "hi"): (l2, 7414, 7709),
        (13, "sa"): (l2, 7711, 8140), (13, "hi"): (l2, 8145, 8809),
        (14, "sa"): (l2, 8811, 9041), (14, "hi"): (l2, 9046, 9391),
        (15, "sa"): (l2, 9394, 9592), (15, "hi"): (l2, 9599, 9873),
        (16, "sa"): (l2, 9877, 10101), (16, "hi"): (l2, 10105, 10348),
        (17, "sa"): (l2, 10350, 10574), (17, "hi"): (l2, 10576, 10900),
        (18, "sa"): (l2, 10903, 11599), (18, "hi"): (l2, 11602, 12616),
    }

    # Check parse_details attribute names
    test_b = details.common.parse_details("<details><summary>A</summary>\n\nx\n</details>", recursive=False)[0]
    print("DetailBlock fields:", [a for a in dir(test_b) if not a.startswith("_")])

    # 1. Root _index.md
    root_body = extract_root_upodghata(l1)
    root_block = make_detail_block(ROOT_SUMMARY, root_body)
    print(f"Root Upodghata len={len(root_block)}")

    # 2. Chapters 1..18
    total_direct = 0
    total_redir = 0
    total_bytes = 0
    written = 0

    ch_dirs = {int(d.name.split("_")[0]): d for d in sorted(TIKA_DIR.iterdir()) if d.is_dir()}

    for ch in range(1, 19):
        ch_dir = ch_dirs[ch]
        src_sa, s_sa, e_sa = SECTIONS[(ch, "sa")]
        src_hi, s_hi, e_hi = SECTIONS[(ch, "hi")]
        av_sa, blks_sa = segment_section(src_sa, s_sa, e_sa, ch, "sa", ch_mulas_norm)
        av_hi, blks_hi = segment_section(src_hi, s_hi, e_hi, ch, "hi", ch_mulas_norm)

        # Build per-verse mapping for SA and HI
        sa_map = {}  # v -> (is_head, head_v, text)
        for vs, ls in blks_sa:
            head = vs[0]
            txt = format_prose_lines(ls, is_sanskrit=True)
            sa_map[head] = (True, head, txt)
            for sib in vs[1:]:
                sa_map[sib] = (False, head, f"[[{to_deva_num(head)}-तमस्य संस्कृत-व्याख्या दृश्या।]]")

        hi_map = {}
        for vs, ls in blks_hi:
            head = vs[0]
            txt = format_prose_lines(ls, is_sanskrit=False)
            hi_map[head] = (True, head, txt)
            for sib in vs[1:]:
                hi_map[sib] = (False, head, f"[[{to_deva_num(head)}-तमस्य हिन्दी-व्याख्या दृश्या।]]")

        # Chapter _index.md
        av_sa_txt = format_prose_lines(av_sa, is_sanskrit=True)
        av_hi_txt = format_prose_lines(av_hi, is_sanskrit=False)
        if av_sa_txt or av_hi_txt:
            ch_av_body = (
                f"{av_sa_txt}\n\n"
                f"<details><summary>{CH_HINDI_SUMMARY}</summary>\n\n"
                f"{av_hi_txt}\n\n"
                f"</details>"
            )
            ch_av_block = make_detail_block(CH_SUMMARY, ch_av_body)
            idx_path = ch_dir / "_index.md"
            if not idx_path.exists():
                _, ch_title = MISSING_CH_INDEX_META[ch]
                orig_idx = f"+++\ntitle = \"{ch_title}\"\n+++\n"
            else:
                orig_idx = idx_path.read_text(encoding="utf-8")
            new_idx = upsert_detail_block(orig_idx, CH_SUMMARY, ch_av_block)
            if args.write and new_idx != orig_idx:
                idx_path.write_text(new_idx, encoding="utf-8")
                written += 1

        # Verse files
        verse_files = {int(p.name.split("_")[0]): p for p in ch_dir.glob("*.md") if p.name != "_index.md"}
        ch_direct = 0
        ch_redir = 0
        ch_bytes = 0
        for v in sorted(ch_mulas_norm[ch]):
            if v in verse_files:
                vp = verse_files[v]
                orig_v = vp.read_text(encoding="utf-8")
            else:
                fname, vtitle = MISSING_VERSE_FILES[(ch, v)]
                vp = ch_dir / fname
                orig_v = f"+++\ntitle = \"{vtitle}\"\n+++\n"

            sa_info = sa_map.get(v)
            hi_info = hi_map.get(v)

            # Check if BOTH SA and HI are non-head redirects pointing to the SAME head_v!
            if sa_info and hi_info and (not sa_info[0]) and (not hi_info[0]) and sa_info[1] == hi_info[1]:
                v_body = f"[[{to_deva_num(sa_info[1])}-तमस्य व्याख्या दृश्या।]]"
                ch_redir += 1
            else:
                ch_direct += 1
                if sa_info:
                    sa_part = sa_info[2]
                else:
                    sa_part = "*(मूलग्रन्थे संस्कृत-भाष्यं नोपलब्धम्।)*"
                if hi_info:
                    hi_part = f"<details><summary>{HINDI_SUMMARY}</summary>\n\n{hi_info[2]}\n\n</details>"
                else:
                    hi_part = ""
                v_body = f"{sa_part}\n\n{hi_part}".strip()

            v_block = make_detail_block(OUTER_SUMMARY, v_body)
            ch_bytes += len(v_block.encode("utf-8"))
            new_v = upsert_detail_block(orig_v, OUTER_SUMMARY, v_block)
            if args.write and new_v != orig_v:
                vp.write_text(new_v, encoding="utf-8")
                written += 1

        total_direct += ch_direct
        total_redir += ch_redir
        total_bytes += ch_bytes
        print(f"Ch {ch:02d}: direct={ch_direct:2d}, redir={ch_redir:2d}, total={ch_direct+ch_redir:2d}, bytes={ch_bytes:,}")

    # Root _index.md write
    root_idx_path = TIKA_DIR / "_index.md"
    orig_root = root_idx_path.read_text(encoding="utf-8")
    new_root = upsert_detail_block(orig_root, ROOT_SUMMARY, root_block)
    if args.write and new_root != orig_root:
        root_idx_path.write_text(new_root, encoding="utf-8")
        written += 1

    print(f"TOTAL: direct={total_direct}, redir={total_redir}, all={total_direct+total_redir}, bytes={total_bytes:,}, written={written}")

if __name__ == "__main__":
    main()

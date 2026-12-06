"""Pramāṇa epigraphy (``inp.epigraphy``) & WhatIsIndia builder for ``vishvAsa/epigraphy``.

Features:
- Streams Pramāṇa bulk dumps (``inp.epigraphy.jsonl.zst``) into 1-inscription-per-page
  Markdown under regional trees (``asoka/``, ``north/``, ``deccan/``, ``south/``, etc.),
  transliterating all Indic text spans to Devanāgarī (IAST for Indo-Aryan, ISO for
  Dravidian, ``aksharamukha_helper`` for native Tamil, ``sanscript`` for other Indic scripts).
- Splits printed epigraphy corpora (``corpora/{ei,cii,sii,ec,ez,ia,arie,tas,eb,cpb,ctwi,ib}``)
  into per-inscription pages using monotonic ``No. <N>`` boundary detection with TOC
  page-number fallback, tagging each page with ``tags``, ``region``, ``date_text``, and ``people``.
- Integrates the ``whatisindia`` raw_etexts archive into ``corpora/{sii,cii,ei,arie}/``
  (converting leaf ``index.md`` bundles into branch ``_index.md``).
- Deduplicates regional Pramāṇa pages that duplicate canonical ``/corpora/`` editions via
  Hugo ``js_include`` directives verified by citation key + proper-noun / 5-gram content overlap.
"""
from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any, Sequence

from indic_transliteration import sanscript

from doc_curation.scraping.misc_sites import indike_builder as ib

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

SCRIPT_SPANS = [
    (re.compile(r"[\u0C80-\u0CFF]+(?:[\s\u0C80-\u0CFF]+)*"), sanscript.KANNADA),
    (re.compile(r"[\u0C00-\u0C7F]+(?:[\s\u0C00-\u0C7F]+)*"), sanscript.TELUGU),
    (re.compile(r"[\u0D00-\u0D7F]+(?:[\s\u0D00-\u0D7F]+)*"), sanscript.MALAYALAM),
    (re.compile(r"[\u0A80-\u0AFF]+(?:[\s\u0A80-\u0AFF]+)*"), sanscript.GUJARATI),
    (re.compile(r"[\u0980-\u09FF]+(?:[\s\u0980-\u09FF]+)*"), sanscript.BENGALI),
    (re.compile(r"[\u0B00-\u0B7F]+(?:[\s\u0B00-\u0B7F]+)*"), sanscript.ORIYA),
    (re.compile(r"[\u0A00-\u0A7F]+(?:[\s\u0A00-\u0A7F]+)*"), sanscript.GURMUKHI),
    (re.compile(r"[\u0D80-\u0DFF]+(?:[\s\u0D80-\u0DFF]+)*"), "sinhala"),
    (re.compile(r"[\U00011000-\U0001107F]+(?:[\s\U00011000-\U0001107F]+)*"), "brahmi"),
    (re.compile(r"[\U00011300-\U0001137F]+(?:[\s\U00011300-\U0001137F]+)*"), "grantha"),
]
TAMIL_SPAN_RE = re.compile(r"[\u0B80-\u0BFF]+(?:[\s\u0B80-\u0BFF]+)*")
TEI_HI_RE = re.compile(r'<hi\s+rend="italic"[^>]*>(.*?)</hi>', re.S | re.I)
TEI_TAG_RE = re.compile(
    r"</?(?:hi|lb|gap|unclear|supplied|del|add|expan|abbr|ex|g|seg|pc|choice|reg|orig|sic|corr|note|details)\b[^>]*>",
    re.I,
)
IAST_DIAC_RE = re.compile(r"[āīūṛṝḷḹēōṃṁḥṅñṭḍṇśṣṟḻṉĀĪŪṚḸĒŌṂṀḤṄÑṬḌṆŚṢ]")
NON_INDIC_HINT_RE = re.compile(
    r"\b(?:the|and|with|from|this|that|which|plate|inscription|copper|stone|temple|king|year|lines?|side|obverse|reverse)\b",
    re.I,
)

REGION_PATTERNS = [
    ("Tamil Nadu", re.compile(r"\b(?:Tanjore|Thanjavur|Madurai|Kanchi|Kanchipuram|Chingleput|Tinnevelly|Tirunelveli|Trichinopoly|Tiruchirappalli|Coimbatore|Salem|Arcot|Chidambaram|Srirangam|Pudukkottai|Ramnad|Tiruvannamalai|Kumbakonam|Tiruvarur|Mamallapuram|Tamil)\b", re.I)),
    ("Karnataka", re.compile(r"\b(?:Mysore|Mysuru|Belur|Halebidu|Sravana.?Belgola|Hassan|Shimoga|Bellary|Dharwar|Dharwad|Bijapur|Badami|Aihole|Pattadakal|Kolar|Tumkur|Mandya|Coorg|Kodagu|Banavasi|Talakad|Hampi|Vijayanagara|Kannada|Karnatak)\b", re.I)),
    ("Andhra Pradesh & Telangana", re.compile(r"\b(?:Guntur|Krishna|Godavari|Nellore|Kurnool|Cuddapah|Kadapa|Anantapur|Chittoor|Tirupati|Srikakulam|Visakhapatnam|Warangal|Nalgonda|Amaravati|Nagarjunakonda|Draksharama|Simhachalam|Telugu|Vengi)\b", re.I)),
    ("Kerala", re.compile(r"\b(?:Travancore|Trivandrum|Thiruvananthapuram|Cochin|Malabar|Kollam|Quilon|Kanyakumari|Suchindram|Padmanabhapuram|Malayalam|Kerala)\b", re.I)),
    ("Maharashtra", re.compile(r"\b(?:Maharashtra|Poona|Pune|Nasik|Nashik|Ajanta|Ellora|Kanheri|Karle|Karli|Bedsa|Bhaja|Junnar|Kolhapur|Satara|Sholapur|Aurangabad|Paithan|Thana|Konkan|Vidarbha|Berar|Nagpur|Marathi)\b", re.I)),
    ("Gujarat", re.compile(r"\b(?:Gujarat|Kathiawar|Saurashtra|Valabhi|Junagadh|Girnar|Broach|Bharuch|Baroda|Vadodara|Surat|Cambay|Dabhoi|Patan|Kutch|Kachchh|Somnath)\b", re.I)),
    ("Rajasthan", re.compile(r"\b(?:Rajasthan|Rajputana|Mewar|Marwar|Chitor|Chittor|Udaipur|Jodhpur|Jaipur|Ajmer|Mount Abu|Abu|Bikaner|Jaisalmer|Bundi|Kotah|Kota|Sirohi|Alwar|Bharatpur)\b", re.I)),
    ("Madhya Pradesh & Chhattisgarh", re.compile(r"\b(?:Malwa|Ujjain|Sanchi|Bharhut|Khajuraho|Gwalior|Vidisha|Bhilsa|Eran|Mandasor|Dhar|Mandu|Rewa|Jabalpur|Tripuri|Bilaspur|Ratnapur|Raipur|Bastar|Dantewara|Central Provinces|Bundelkhand|Baghelkhand)\b", re.I)),
    ("Uttar Pradesh", re.compile(r"\b(?:Mathura|Allahabad|Prayag|Benares|Banaras|Varanasi|Sarnath|Kausambi|Kanauj|Kannauj|Ayodhya|Lucknow|Agra|Jhansi|Deogarh|Bhitari|Kasia|Kushinagar|Sravasti|Jaunpur|Garhwa)\b", re.I)),
    ("Bihar & Jharkhand", re.compile(r"\b(?:Magadha|Patna|Pataliputra|Gaya|Bodh.?Gaya|Nalanda|Rajgir|Barabar|Nagarjuni|Vaishali|Champaran|Bhagalpur|Monghyr|Munger|Shahabad|Bihar)\b", re.I)),
    ("Bengal", re.compile(r"\b(?:Bengal|Gauda|Vanga|Pundravardhana|Dinajpur|Rajshahi|Dacca|Dhaka|Burdwan|Birbhum|Midnapore|Chittagong|Sylhet|Comilla|Tippera|Nadia|Murshidabad)\b", re.I)),
    ("Odisha", re.compile(r"\b(?:Orissa|Odisha|Kalinga|Bhubaneswar|Puri|Konark|Cuttack|Ganjam|Jaugada|Dhauli|Udayagiri|Khandagiri|Mayurbhanj|Sambalpur)\b", re.I)),
    ("Assam", re.compile(r"\b(?:Assam|Kamarupa|Pragjyotisha|Guwahati|Gauhati|Tezpur|Sibsagar|Nowgong)\b", re.I)),
    ("Northwest & Kashmir", re.compile(r"\b(?:Gandhara|Taxila|Peshawar|Shahbazgarhi|Mansehra|Swat|Kashmir|Srinagar|Chamba|Kangra|Baijnath|Punjab|Lahore|Multan|Sindh|Sind)\b", re.I)),
    ("Nepal", re.compile(r"\b(?:Nepal|Kathmandu|Patan|Bhatgaon|Lumbini|Rummindei|Nigliva)\b", re.I)),
    ("Sri Lanka", re.compile(r"\b(?:Ceylon|Lanka|Anuradhapura|Polonnaruva|Polonnaruwa|Sigiriya|Mihintale|Dambulla|Vessagiri|Ritigala|Jetavanarama|Kandy|Galle)\b", re.I)),
    ("Myanmar", re.compile(r"\b(?:Burma|Myanmar|Pagan|Pegu|Prome|Arakan|Mon|Pyu|Talaing)\b", re.I)),
    ("Southeast Asia", re.compile(r"\b(?:Cambodia|Khmer|Angkor|Champa|Java|Sumatra|Bali|Borneo|Malay|Siam|Thailand)\b", re.I)),
]

DYNASTY_PEOPLE_PATTERNS = [
    ("Aśoka", re.compile(r"\bA[sś][oōô]ka\b", re.I)),
    ("Maurya", re.compile(r"\bMaurya\b", re.I)),
    ("Sātavāhana", re.compile(r"\bS[aā]tav[aā]hana\b|\bGautam[iī]putra\b", re.I)),
    ("Kuṣāṇa", re.compile(r"\bKu[sṣ][aā][nṇ]a\b|\bKani[sṣ]h?ka\b|\bHuvi[sṣ]h?ka\b", re.I)),
    ("Gupta", re.compile(r"\b(?:Samudra|Chandra|Kum[aā]ra|Skanda|Budha|Vi[sṣ][nṇ]u)?[Gg]upta\b")),
    ("Vākāṭaka", re.compile(r"\bV[aā]k[aā][tṭ]aka\b|\bPravarasena\b", re.I)),
    ("Harṣa", re.compile(r"\bHar[sṣ]h?a(?:vardhana)?\b")),
    ("Pallava", re.compile(r"\bPallava\b|\bMahendravarman\b|\bNarasimhavarman\b|\bNandivarman\b", re.I)),
    ("Chola", re.compile(r"\bCh[oōô][lḷ]a\b|\bC[oō][lḷ]a\b|\bR[aā]jar[aā]ja\b|\bR[aā]jendra\b|\bKulottu[nṅ]ga\b|\bPar[aā]ntaka\b", re.I)),
    ("Pāṇḍya", re.compile(r"\bP[aā][nṇ][dḍ]ya\b|\bJa[tṭ][aā]varman\b|\bM[aā][rṟ]avarman\b", re.I)),
    ("Chera", re.compile(r"\bChera\b|\bKula[sś]ekhara\b|\bRavi.?varman\b", re.I)),
    ("Chālukya", re.compile(r"\bCh[aā]lukya\b|\bC[aā]lukya\b|\bPulake[sś]in\b|\bVikram[aā]ditya\b|\bSome[sś]vara\b", re.I)),
    ("Rāṣṭrakūṭa", re.compile(r"\bR[aā][sṣ][tṭ]rak[uū][tṭ]a\b|\bAmoghavar[sṣ]a\b|\bGovinda\b|\bDhruva\b", re.I)),
    ("Hoysaḷa", re.compile(r"\bHoysa[lḷ]a\b|\bVi[sṣ][nṇ]uvardhana\b|\bBall[aā][lḷ]a\b", re.I)),
    ("Vijayanagara", re.compile(r"\bVijayanagara\b|\bK[rṛ][sṣ][nṇ]adevar[aā]ya\b|\bHarihara\b|\bBukka\b|\bDevar[aā]ya\b|\bAchyutar[aā]ya\b|\bSad[aā][sś]ivar[aā]ya\b", re.I)),
    ("Kadamba", re.compile(r"\bKadamba\b|\bMay[uū]ra[sś]arman\b", re.I)),
    ("Gaṅga", re.compile(r"\bGa[nṅ]ga\b|\bAnantavarman\b|\bSatyav[aā]kya\b|\bN[iī]tim[aā]rga\b", re.I)),
    ("Kākatiya", re.compile(r"\bK[aā]kat[iī]ya\b|\bGa[nṇ]apatideva\b|\bRudramadev[iī]\b", re.I)),
    ("Yādava", re.compile(r"\bY[aā]dava\b|\bSi[mṃ]gha[nṇ]a\b|\bR[aā]machandra\b", re.I)),
    ("Kalachuri", re.compile(r"\bKalachuri\b|\bKalacuri\b|\bKalacurya\b|\bChedi\b|\bJ[aā]jalladeva\b|\bRatnadeva\b|\bP[rṛ]ithv[iī]deva\b", re.I)),
    ("Paramāra", re.compile(r"\bParam[aā]ra\b|\bBhojadeva\b|\bUday[aā]ditya\b", re.I)),
    ("Chandella", re.compile(r"\bChandella\b|\bCandella\b|\bDha[nṅ]ga\b|\bYa[sś]ovarman\b|\bParamardin\b", re.I)),
    ("Pratīhāra", re.compile(r"\bPrat[iī]h[aā]ra\b|\bN[aā]gabha[tṭ]a\b|\bMihira.?Bhoja\b|\bMahendrap[aā]la\b", re.I)),
    ("Gāhaḍavāla", re.compile(r"\bG[aā]ha[dḍ]av[aā]la\b|\bGovindachandra\b|\bJayachandra\b", re.I)),
    ("Chāhamāna", re.compile(r"\bCh[aā]ham[aā]na\b|\bChauh[aā]n\b|\bVigrahar[aā]ja\b", re.I)),
    ("Pāla", re.compile(r"\bDharmap[aā]la\b|\bDevap[aā]la\b|\bMah[iī]p[aā]la\b|\bN[aā]r[aā]ya[nṇ]ap[aā]la\b|\bP[aā]la\b")),
    ("Sena", re.compile(r"\bVijayasena\b|\bBall[aā]lasena\b|\bLak[sṣ]ma[nṇ]asena\b")),
    ("Śilāhāra", re.compile(r"\b[SŚ]il[aā]h[aā]ra\b", re.I)),
    ("Maitraka", re.compile(r"\bMaitraka\b|\bDhruvasena\b|\b[SŚ][iī]l[aā]ditya\b", re.I)),
    ("Kassapa", re.compile(r"\bKassapa\b", re.I)),
    ("Mahinda", re.compile(r"\bMahinda\b", re.I)),
    ("Parākramabāhu", re.compile(r"\bPar[aā]kramab[aā]hu\b", re.I)),
    ("Niśśaṅkamalla", re.compile(r"\bNi[sś][sś]a[nṅ]ka.?[Mm]alla\b", re.I)),
]

DATE_PATTERNS = [
    re.compile(r"\b(?:A\.?\s*D\.?\s*(\d{3,4}(?:[-–]\d{2,4})?)|(\d{3,4})\s*A\.?\s*D\.?)\b"),
    re.compile(r"\b(?:B\.?\s*C\.?\s*(\d{2,4})|(\d{2,4})\s*B\.?\s*C\.?)\b"),
    re.compile(r"\b([SŚ]aka(?:\s+year|\s+Sa[mṃ]vat)?\s+\d{3,4})\b", re.I),
    re.compile(r"\b((?:Vikrama|V\.?\s*S\.?|Sa[mṃ]vat|Sa[mṃ]\.?)\s+\d{3,4})\b", re.I),
    re.compile(r"\b((?:Gupta|Valabh[iī]|Chedi|Kalachuri|Kollam|Har[sṣ]a)\s+(?:year|era|Sa[mṃ]vat)?\s*\d{2,4})\b", re.I),
]

OF_PERSON_RE = re.compile(
    r"\bof\s+(?:the\s+(?:reign|time)\s+of\s+)?(?:(?:King|Mah[aā]r[aā]ja(?:dhir[aā]ja)?|R[aā]ja|Emperor|Queen|Chola|Pallava|Pandya|Chalukya|Rashtrakuta|Hoysala|Ganga|Kadamba|Yadava|Kalachuri|Paramara|Chandella|Saka|Kshatrapa|Ruler)\s+)?([A-ZĀĪŪŚṢṬḌṆ][A-Za-zĀ-ž\-']+(?:\s+[A-ZĀĪŪŚṢṬḌṆ][A-Za-zĀ-ž\-']+){0,2})"
)

INSC_HDR_RE = re.compile(
    r"^\s*(?:\*{1,2})?(?:No\.?\s*(\d+[A-Za-z]?)\s*[.—–:\-]\s*(.*)|"
    r"No\.?\s*(\d+[A-Za-z]?)\s*\.?\s*$|"
    r"INSCRIPTION\s+No\.?\s*(\d+[A-Za-z]?)\s*[.—–:\-]?\s*(.*))",
    re.I,
)
TOC_ENTRY_RE = re.compile(
    r"^\s*(?:No\.?\s*)?(\d+)\.\s+([A-ZĀĪŪŚṢṬḌṆ][^\n]{6,140}?)(?:\s*[.\s]{2,}|\s+)(\d{1,4})(?:\s*[-–,]\s*\d{1,4})?\s*$"
)

GENERIC_TITLE_STOP = frozenset({
    "inscription", "inscriptions", "stone", "copper", "plate", "plates", "grant", "grants",
    "temple", "from", "with", "time", "slab", "pillar", "rock", "cave", "edict", "edicts",
    "record", "charter", "hero", "memorial", "broken", "fragment", "fragmentary", "statue",
    "image", "pedestal", "wall", "mandapa", "gopura", "shrine", "village", "taluk", "district",
    "saka", "samvat", "year", "reign", "king", "maharaja", "part", "dated", "near", "found",
    "preserved", "museum", "british", "madras", "mysore", "sanskrit", "tamil", "kannada",
    "telugu", "prakrit", "three", "two", "four", "five", "new", "old", "early", "later",
})

ROMAN_MAP = {
    "i": 1, "ii": 2, "iii": 3, "iv": 4, "v": 5, "vi": 6, "vii": 7, "viii": 8, "ix": 9, "x": 10,
    "xi": 11, "xii": 12, "xiii": 13, "xiv": 14, "xv": 15, "xvi": 16, "xvii": 17, "xviii": 18, "xix": 19, "xx": 20,
    "xxi": 21, "xxii": 22, "xxiii": 23, "xxiv": 24, "xxv": 25, "xxvi": 26, "xxvii": 27, "xxviii": 28, "xxix": 29, "xxx": 30,
    "xxxi": 31, "xxxii": 32, "xxxiii": 33, "xxxiv": 34, "xxxv": 35, "xxxvi": 36, "xxxvii": 37, "xxxviii": 38, "xxxix": 39, "xl": 40,
}

CITE_RES = [
    ("ei", re.compile(r"(?:Epigraphia\s+Indica|E\.?\s*I\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,6})\b(?:[^.\n]{0,40}?(?:No\.?|Art(?:icle)?\.?)\s*(\d+[A-Za-z]?))?", re.I)),
    ("sii", re.compile(r"(?:South\s+Indian\s+Inscriptions|S\.?\s*I\.?\s*I\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,6})\b(?:[^.\n]{0,40}?No\.?\s*(\d+[A-Za-z]?))?", re.I)),
    ("cii", re.compile(r"(?:Corpus\s+Inscriptionum\s+Indicarum|C\.?\s*I\.?\s*I\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,5})\b(?:[^.\n]{0,40}?No\.?\s*(\d+[A-Za-z]?))?", re.I)),
    ("ec", re.compile(r"(?:Epigraphia\s+Carnatica|E\.?\s*C\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,5})\b(?:[^.\n]{0,40}?(?:No\.?\s*|(?:\b[A-Za-z]{2,4}\s+))(\d+[A-Za-z]?))?", re.I)),
    ("ez", re.compile(r"(?:Epigraphia\s+Zeylanica|E\.?\s*Z\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,4})\b(?:[^.\n]{0,40}?No\.?\s*(\d+[A-Za-z]?))?", re.I)),
    ("ia", re.compile(r"(?:Indian\s+Antiquary|I\.?\s*A\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,6})\b(?:[^.\n]{0,40}?No\.?\s*(\d+[A-Za-z]?))?", re.I)),
    ("tas", re.compile(r"(?:Travancore\s+Archaeological\s+Series|T\.?\s*A\.?\s*S\.?)\s*,?\s*(?:Vol\.?\s*)?(\d+|[IVXL]{1,5})\b(?:[^.\n]{0,40}?No\.?\s*(\d+[A-Za-z]?))?", re.I)),
]


def clean_epig_markup(text: str) -> str:
    """Strip TEI/OCR markup, stray details/script tags, mojibake, and superscript footnotes."""
    s = ib.strip_sup((text or "").strip())
    s = TEI_HI_RE.sub(r"*\1*", s)
    s = re.sub(r"<lb\s*/?>", "  \n", s, flags=re.I)
    s = TEI_TAG_RE.sub("", s)
    s = s.replace("```", "'''").replace("~~~", "---")
    s = s.replace("<script", "&lt;script").replace("javascript:", "javascript&#58;")
    s = s.replace("Â¼", "¼").replace("Â½", "½").replace("Â¾", "¾").replace("Â°", "°")
    s = s.replace(r"\[", "[").replace(r"\]", "]").replace(r"\*", "*")
    s = re.sub(r"footnote\{([^}]+)\}", r" (\1)", s)
    s = re.sub(r"footnote\{", " (", s)
    return s.strip()


def fix_deva_hygiene(text: str) -> str:
    """Fix stray avagraha-quote leftovers in Devanāgarī epigraphy text."""
    d = text
    d = re.sub(r"्ऽ([अआइईउऊऋएऐओऔ])", r"् \1", d)
    d = re.sub(r"([अ-ह्ा-ौ])ऽ(?=[\s.,।॥)\]]|$)", r"\1’", d)
    d = re.sub(r"ऽ([अआइईउऊऋएऐओऔ])", r"’ \1", d)
    return d


def transliterate_native_spans(text: str) -> str:
    """Transliterate any native non-Devanāgarī Indic script spans inside ``text`` to Devanāgarī."""
    out = text
    for rx, scheme in SCRIPT_SPANS:
        if rx.search(out):
            out = rx.sub(lambda m, sc=scheme: sanscript.transliterate(m.group(0), sc, sanscript.DEVANAGARI), out)
    if TAMIL_SPAN_RE.search(out):
        from indic_transliteration import aksharamukha_helper
        out = TAMIL_SPAN_RE.sub(
            lambda m: aksharamukha_helper.transliterate_tamil(m.group(0), sanscript.DEVANAGARI),
            out,
        )
    return out


def latin_indic_to_deva(text: str, *, dravidian: bool = False) -> str:
    """Convert Latin-script Indic text to Devanāgarī (ISO for Dravidian, IAST for Indo-Aryan)."""
    s = text.replace("ï", "i").replace("ü", "u")
    s = re.sub(r"\[\|\|\*\]", "॥", s)
    s = re.sub(r"\[\|\*\]", "।", s)
    if dravidian:
        s = s.replace("ṃ", "ṁ").replace("Ṃ", "Ṁ")
        d = sanscript.transliterate(s.lower(), sanscript.ISO, sanscript.DEVANAGARI)
    else:
        s = s.replace("ē", "e").replace("ō", "o").replace("Ē", "E").replace("Ō", "O").replace("ṁ", "ṃ").replace("Ṁ", "Ṃ")
        d = sanscript.transliterate(s.lower(), sanscript.IAST, sanscript.DEVANAGARI)
    return fix_deva_hygiene(d)


def convert_inscription_text(text: str, lang: str, script: str) -> tuple[str, bool]:
    """Return ``(devanagari_or_cleaned_text, was_transliterated)`` for an inscription passage."""
    cleaned = clean_epig_markup(text)
    if not cleaned:
        return "", False
    is_drav = lang in DRAVIDIAN_LATN_LANGS

    span_conv = transliterate_native_spans(cleaned)
    if span_conv != cleaned:
        if lang in INDIC_LATN_LANGS and IAST_DIAC_RE.search(span_conv) and not NON_INDIC_HINT_RE.search(span_conv):
            return latin_indic_to_deva(span_conv, dravidian=is_drav), True
        return fix_deva_hygiene(span_conv), True

    if script == "Deva" or re.search(r"[\u0900-\u097F]", cleaned):
        return fix_deva_hygiene(cleaned), False

    if script == "Latn":
        if lang in INDIC_LATN_LANGS:
            out_lines = []
            did = False
            for ln in cleaned.splitlines():
                s = ln.strip()
                if not s:
                    out_lines.append("")
                elif NON_INDIC_HINT_RE.search(s) and not IAST_DIAC_RE.search(s):
                    out_lines.append(s)
                else:
                    out_lines.append(latin_indic_to_deva(s, dravidian=is_drav))
                    did = True
            return "\n".join(out_lines), did
        if lang == "und" and IAST_DIAC_RE.search(cleaned) and not NON_INDIC_HINT_RE.search(cleaned):
            return latin_indic_to_deva(cleaned, dravidian=False), True

    return fix_deva_hygiene(cleaned), False


def extract_metadata(title: str, body_sample: str, default_region: str, corpus_label: str) -> dict[str, list[str]]:
    """Extract ``regions``, ``dates``, ``people``, and Hugo ``tags`` from an inscription's title and opening text."""
    blob = f"{title}\n{body_sample[:1500]}"
    regions = [name for name, rx in REGION_PATTERNS if rx.search(blob)]
    if not regions and default_region:
        regions = [default_region]

    dates: list[str] = []
    for rx in DATE_PATTERNS:
        for m in rx.finditer(blob):
            val = m.group(0).strip()
            if val not in dates:
                dates.append(val)
            if len(dates) >= 3:
                break

    people = [name for name, rx in DYNASTY_PEOPLE_PATTERNS if rx.search(blob)]
    for m in OF_PERSON_RE.finditer(title):
        cand = m.group(1).strip()
        if len(cand) >= 4 and cand.lower() not in GENERIC_TITLE_STOP and cand not in people:
            people.append(cand)

    tags: list[str] = []
    seen: set[str] = set()
    for t in [corpus_label] + regions[:2] + people[:4]:
        tl = t.lower()
        if t and tl not in seen:
            seen.add(tl)
            tags.append(t)
    return {"regions": regions[:3], "dates": dates[:3], "people": people[:6], "tags": tags[:8]}


def split_corpus_volume_passages(
    passages: Sequence[dict[str, Any]],
    vol_title: str,
) -> list[tuple[str | None, str, str]]:
    """Split a printed corpus volume's page-level passages into ``[(insc_no, title, body), ...]``."""
    toc_by_no: dict[int, tuple[str, int]] = {}
    toc_by_page: dict[int, tuple[int, str]] = {}
    for x in passages[:25]:
        for ln in (x.get("text") or "").splitlines():
            m = TOC_ENTRY_RE.match(ln.strip())
            if m:
                n = int(m.group(1))
                t = re.sub(r"\s*\.{2,}\s*$", "", m.group(2)).strip(" .—–-")
                pg = int(m.group(3))
                if 1 <= n <= 1500 and 1 <= pg <= 2000 and n not in toc_by_no:
                    toc_by_no[n] = (t, pg)
                    toc_by_page.setdefault(pg, (n, t))

    splits: list[tuple[int, int, str, str]] = []
    last_n = 0
    start_idx = min(6, len(passages) // 5)
    for pidx in range(start_idx, len(passages)):
        lines = (passages[pidx].get("text") or "").splitlines()
        for lidx, ln in enumerate(lines):
            s = ln.strip()
            if not s or len(s) > 160:
                continue
            m = INSC_HDR_RE.match(s)
            if not m:
                continue
            no_str = (m.group(1) or m.group(3) or m.group(4) or "").strip()
            rest = (m.group(2) or m.group(5) or "").strip(" *._—–-")
            num_m = re.match(r"^(\d+)", no_str)
            if not num_m or re.match(r"^(?:and|see|of|in|p\.|pp\.|pl\.|vol\.)", rest, re.I):
                continue
            n = int(num_m.group(1))
            if n <= 0 or n > 2000:
                continue
            if last_n == 0 and n > 25:
                continue
            if last_n > 0 and (n <= last_n or (n - last_n) > 30):
                continue
            if not rest:
                if n in toc_by_no:
                    rest = toc_by_no[n][0]
                elif lidx + 1 < len(lines) and lines[lidx + 1].strip():
                    rest = lines[lidx + 1].strip()[:100]
            splits.append((pidx, lidx, no_str, rest or f"Inscription No. {no_str}"))
            last_n = n

    if len(splits) >= 3:
        out: list[tuple[str | None, str, str]] = []
        fp_idx, fl_idx = splits[0][0], splits[0][1]
        front = [passages[i].get("text") or "" for i in range(fp_idx)]
        pre_lines = (passages[fp_idx].get("text") or "").splitlines()[:fl_idx]
        if pre_lines:
            front.append("\n".join(pre_lines))
        front_txt = "\n\n".join(c.strip() for c in front if c.strip())
        if front_txt:
            out.append((None, f"00 Frontmatter — {vol_title}", front_txt))
        for s_i, (pidx, lidx, no_str, title) in enumerate(splits):
            npidx, nlidx = (splits[s_i + 1][0], splits[s_i + 1][1]) if s_i + 1 < len(splits) else (len(passages), 0)
            first_lines = (passages[pidx].get("text") or "").splitlines()
            chunks = ["\n".join(first_lines[lidx:nlidx])] if pidx == npidx else (
                ["\n".join(first_lines[lidx:])]
                + [passages[k].get("text") or "" for k in range(pidx + 1, npidx)]
                + (["\n".join((passages[npidx].get("text") or "").splitlines()[:nlidx])] if npidx < len(passages) and nlidx > 0 else [])
            )
            body = "\n\n".join(c.strip() for c in chunks if c.strip())
            if body:
                out.append((no_str, f"No. {no_str} — {title}", body))
        return out

    if len(toc_by_page) >= 3:
        loc_to_idx: dict[int, int] = {}
        for idx, x in enumerate(passages):
            loc = str(x.get("loc") or "").split(".")[0]
            if loc.isdigit() and int(loc) not in loc_to_idx:
                loc_to_idx[int(loc)] = idx
        best_pts: list[tuple[int, str, str]] = []
        for off in range(0, 25):
            pts = [(loc_to_idx[pg + off], str(n), t) for pg, (n, t) in sorted(toc_by_page.items()) if (pg + off) in loc_to_idx]
            if len(pts) > len(best_pts):
                best_pts = pts
        mono_pts: list[tuple[int, str, str]] = []
        prev_i = -1
        for pi, n_s, t in sorted(best_pts):
            if pi > prev_i:
                mono_pts.append((pi, n_s, t))
                prev_i = pi
        if len(mono_pts) >= 3:
            out = []
            if mono_pts[0][0] > 0:
                ft = "\n\n".join((passages[i].get("text") or "").strip() for i in range(mono_pts[0][0]) if (passages[i].get("text") or "").strip())
                if ft:
                    out.append((None, f"00 Frontmatter — {vol_title}", ft))
            for idx, (pi, n_s, t) in enumerate(mono_pts):
                nxt_pi = mono_pts[idx + 1][0] if idx + 1 < len(mono_pts) else len(passages)
                body = "\n\n".join((passages[k].get("text") or "").strip() for k in range(pi, nxt_pi) if (passages[k].get("text") or "").strip())
                if body:
                    out.append((n_s, f"No. {n_s} — {t}", body))
            return out

    out = []
    for c_i, i in enumerate(range(0, len(passages), 25), 1):
        sub = passages[i:i + 25]
        lo = str(sub[0].get("loc") or i + 1)
        hi = str(sub[-1].get("loc") or i + len(sub))
        body = "\n\n".join((x.get("text") or "").strip() for x in sub if (x.get("text") or "").strip())
        if body:
            out.append((None, f"Part {c_i:02d} (pp. {lo}–{hi}) — {vol_title}", body))
    return out


def proper_noun_tokens(text: str) -> set[str]:
    """Extract distinctive lowercase ASCII proper-noun tokens from an inscription title."""
    folded = re.sub(r"[^a-z\s]", " ", text.lower().translate(ib._ASCII_FOLD))
    return set(re.findall(r"[a-z]{4,}", folded)) - GENERIC_TITLE_STOP


def parse_corpus_citation(blob: str) -> list[tuple[str, int, str]]:
    """Extract ``(corpus_code, vol_int, insc_no_lower)`` citations from an edition/title string."""
    out: list[tuple[str, int, str]] = []
    for ccode, rx in CITE_RES:
        m = rx.search(blob)
        if not m:
            continue
        tok = m.group(1)
        vi = int(tok) if tok.isdigit() else ROMAN_MAP.get(tok.lower(), 0)
        if vi:
            out.append((ccode, vi, (m.group(2) or "").lower()))
    return out


def match_regional_to_corpus(
    rtitle: str,
    rbody: str,
    cite_blob: str,
    by_key: dict[tuple[str, int, str], dict[str, Any]],
    by_vol: dict[tuple[str, int], list[dict[str, Any]]],
) -> dict[str, Any] | None:
    """Return a verified canonical ``/corpora/`` record duplicating a regional inscription, or None."""
    rtoks = proper_noun_tokens(rtitle)
    rb_norm: str | None = None

    def _contain(a: str, b: str) -> float:
        if len(a) < 40 or len(b) < 40:
            return 0.0
        g1, g2 = ib.char_ngrams(a, 5), ib.char_ngrams(b, 5)
        return len(g1 & g2) / min(len(g1), len(g2)) if g1 and g2 else 0.0

    for ccode, vi, no_s in parse_corpus_citation(cite_blob):
        if no_s and (ccode, vi, no_s) in by_key:
            cand = by_key[(ccode, vi, no_s)]
            if len(rtoks & cand["tokens"]) >= 1:
                return cand
            if rb_norm is None:
                rb_norm = ib.norm_sa_ascii(rbody[:3000])
            if _contain(rb_norm, cand["body_norm"]) >= 0.30:
                return cand
        cands = by_vol.get((ccode, vi), [])
        if cands and len(rtoks) >= 2:
            best_c, best_ov = None, 0
            for c in cands:
                ov = len(rtoks & c["tokens"])
                if ov >= 2 and ov / min(len(rtoks), len(c["tokens"])) >= 0.75 and ov > best_ov:
                    best_ov, best_c = ov, c
            if best_c is not None:
                if best_ov >= 3:
                    return best_c
                if rb_norm is None:
                    rb_norm = ib.norm_sa_ascii(rbody[:3000])
                if _contain(rb_norm, best_c["body_norm"]) >= 0.25:
                    return best_c
    return None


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

_COIN_NON_INDIC_SCRIPT_RE = re.compile(r"[\u0370-\u03FF\u0600-\u06FF\u0590-\u05FF\u4E00-\u9FFF]")
_COIN_INDIC_LANGS = frozenset({
    "sa", "pra", "pgd", "pi", "tamil", "ta", "kannada", "kn",
    "telugu", "te", "malayalam", "ml", "sinhala", "si", "mr", "hi", "gu", "bn", "or",
})
_COIN_DRAVIDIAN_LANGS = frozenset({"tamil", "ta", "kannada", "kn", "telugu", "te", "malayalam", "ml", "si"})


def convert_coin_legend(text: str, lang: str, script: str) -> tuple[str, bool]:
    """Convert an Indic coin legend to Devanāgarī while preserving Greek/Arabic/European legends."""
    cleaned = clean_epig_markup(text)
    if not cleaned:
        return "", False
    # Never transliterate Greek, Arabic/Persian, Hebrew, or CJK legends
    if _COIN_NON_INDIC_SCRIPT_RE.search(cleaned):
        return cleaned, False
    # Native non-Devanāgarī Indic script spans
    span_conv = transliterate_native_spans(cleaned)
    if span_conv != cleaned:
        return fix_deva_hygiene(span_conv), True
    # Already Devanāgarī
    if script == "Deva" or re.search(r"[\u0900-\u097F]", cleaned):
        return fix_deva_hygiene(cleaned), False
    ll = (lang or "").lower()
    if ll in _COIN_INDIC_LANGS:
        # Normalize common catalog circumflexes & Hunterian spellings (chh->ch, ch->c, S'ri->Śrī)
        s = re.sub(r"\bS['’]r[iīî]", "Śrī", cleaned)
        is_drav = ll in _COIN_DRAVIDIAN_LANGS
        has_hunterian = bool(re.search(r"[âêîôûÂÊÎÔÛ]|S['’]r", cleaned))
        if has_hunterian:
            s = re.sub(r"chh", "ch", s, flags=re.I)
            s = re.sub(r"ch", "c", s, flags=re.I)
            s = re.sub(r"sh", "ś", s, flags=re.I)
        if is_drav:
            s = s.replace("â", "ā").replace("ê", "ē").replace("î", "ī").replace("ô", "ō").replace("û", "ū")
            s = s.replace("Â", "Ā").replace("Ê", "Ē").replace("Î", "Ī").replace("Ô", "Ō").replace("Û", "Ū")
        else:
            s = s.replace("â", "ā").replace("ê", "e").replace("î", "ī").replace("ô", "o").replace("û", "ū")
            s = s.replace("Â", "Ā").replace("Ê", "E").replace("Î", "Ī").replace("Ô", "O").replace("Û", "Ū")
        return latin_indic_to_deva(s, dravidian=is_drav), True
    return cleaned, False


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
    body = re.sub(r"^\+\+\+\n.*?\n\+\+\+\s*", "", md_text, flags=re.S)
    body = re.sub(r"^- \*\*(?:Pramāṇa|Published edition):\*\*[^\n]*\n*", "", body, flags=re.M)
    body = re.sub(r"</?details[^>]*>|<summary>.*?</summary>", "", body, flags=re.S)
    return body.strip()


def collate_short_inscriptions(
    epig_root: Path,
    *,
    max_body_bytes: int = 300,
    skip_top_dirs: Sequence[str] = ("corpora", "archaeology", "studies", "coins"),
) -> dict[str, int]:
    """Collate short regional inscription pages (``body <= max_body_bytes``) into one chronological file per subfolder.

    Leaves ``_index.md`` and ``js_include`` deduplicated pages untouched.
    """
    skip_set = set(skip_top_dirs)
    stats = {"collated_files": 0, "bundles_written": 0, "removed_files": 0}

    for top_dir in sorted(epig_root.iterdir()):
        if not top_dir.is_dir() or top_dir.name in skip_set or top_dir.name.startswith("."):
            continue
        by_folder: dict[Path, list[tuple[int, str, str, str, Path]]] = defaultdict(list)
        for md_f in sorted(top_dir.rglob("*.md")):
            if md_f.name == "_index.md" or md_f.name == "00_short_inscriptions.md":
                continue
            txt = md_f.read_text(encoding="utf-8", errors="ignore")
            if 'class="js_include"' in txt:
                continue
            body_text = extract_inscription_body(txt)
            if len(body_text.encode("utf-8")) > max_body_bytes:
                continue
            tm = re.search(r'^title\s*=\s*"([^"]+)"', txt, re.M)
            title = tm.group(1) if tm else md_f.stem
            dm = re.search(r"· \*\*Date:\*\* ([^\n]+)", txt)
            date_s = dm.group(1).strip() if dm else ""
            yr_m = re.search(r"-?\d+", date_s)
            sort_yr = int(yr_m.group(0)) if yr_m else 999999
            by_folder[md_f.parent].append((sort_yr, title, txt, date_s, md_f))

        for folder, items in sorted(by_folder.items()):
            # Only collate folders that actually have >= 2 short stubs (or all Indus stubs)
            if len(items) < 2 and top_dir.name != "indus":
                continue
            items.sort(key=lambda x: (x[0], x[1], x[4].name))
            idx_f = folder / "_index.md"
            folder_title = folder.name.replace("_", " ").replace("-", " ").title()
            if idx_f.exists():
                fm_t = re.search(r'^title\s*=\s*"([^"]+)"', idx_f.read_text(encoding="utf-8", errors="ignore"), re.M)
                if fm_t:
                    folder_title = fm_t.group(1).lstrip("+")

            parts = [
                f'+++\ntitle = "00 Short Inscriptions — {folder_title} (≤ {max_body_bytes} B)"\n'
                f'unicode_script = "devanagari"\n+++\n'
            ]
            for _, title, full_txt, _, md_f in items:
                content_body = re.sub(r"^\+\+\+\n.*?\n\+\+\+\s*", "", full_txt, flags=re.S).strip()
                # Demote any internal headings and wrap cleanly under ## <title>
                parts.append(f"## {title}\n\n{content_body}")
                md_f.unlink()
                stats["removed_files"] += 1

            bundle_path = folder / "00_short_inscriptions.md"
            bundle_path.write_text("\n\n".join(parts) + "\n", encoding="utf-8")
            stats["bundles_written"] += 1
            stats["collated_files"] += len(items)

    return stats



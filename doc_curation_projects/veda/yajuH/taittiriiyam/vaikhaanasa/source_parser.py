"""Parse Vaikhānasa Mantra-Saṁhitā sources (`te-1945`, `resnick`, Resnick PDF footnotes) and align them."""

from __future__ import annotations

import dataclasses
import difflib
import glob
import os
import re
from typing import Sequence

DEFAULT_MANTRA_ROOT = (
  "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/vaikhAnasaH/mantra-saMhitA"
)
DEFAULT_TE1945_DIR = os.path.join(DEFAULT_MANTRA_ROOT, "mUlam/private/te-1945")
DEFAULT_RESNICK_DIR = os.path.join(DEFAULT_MANTRA_ROOT, "mUlam/resnick")
DEFAULT_SARVA_DIR = os.path.join(DEFAULT_MANTRA_ROOT, "sarva-prastutiH")
DEFAULT_RESNICK_PDF = (
  "/media/vvasuki/vData/text/granthasangrahaH/vedAH/vaikhAnasa/done/vaikhAnasa-mantra-prashna_05-08.pdf"
)
DEFAULT_TE1945_PDF = (
  "/media/vvasuki/vData/text/granthasangrahaH/vedAH/taittirIyam/vaikhAnasa-mantra-prashna-shatakam.pdf"
)

_DEVA_DIGITS = str.maketrans("०१२३४५६७८९", "0123456789")
_TO_DEVA_DIGITS = str.maketrans("0123456789", "०१२३४५६७८९")

_PAGE_RE = re.compile(r"\[\[P(\d+)\]\]")
_FN_MARKER_RE = re.compile(r"\[\^([^\]]+)\]")
_ACC_STRIP_RE = re.compile(r"[\u0951-\u0957\u1cd0-\u1cff\u0300-\u036f]")
_NON_DEVA_RE = re.compile(r"[^अ-हऀ-ःा-्ऽ]+")

# Korvai lines end with a count word + च + ॥ <anuvāka_num> ॥ (e.g. `सप्त च ॥ ४ ॥`, `द्वे च ॥ १ ॥`,
# `एकञ्च ॥ १ ॥`, `त्रीणि च ॥ ३ ॥`, `चत्वारि च ॥ ५ ॥`, `पञ्च च ॥ ६ ॥`, `षट् च ॥ ७ ॥`, `अष्टौ च ॥ ८ ॥`, `नव च ॥ ९ ॥`,
# or shortened/OCR variants like `द्वेच`, `ष्टौच`, `ष्टाच`, `नवच`, `पञ्च ॥ २३ ॥`, `षोच`, `नुवच`).
_KORVAI_TAIL_RE = re.compile(
  r"(?:(?:(?:ए|[ेै])[\u0951\u0952\s]*क[\u0951\u0952\s]*(?:ं|ञ्|न्|ङ्)?|द्वे|वे|त्वे|त्री[\u0951\u0952]*णि|च[\u0951\u0952]*त्वा[\u0951\u0952]*रि|प[\u0951\u0952]*ञ्च|ष[\u0951\u0952]*ट्|षो|ष्टट्|स[\u0951\u0952]*प्त|अ?[\u0951\u0952]*ष्टौ|अ?[\u0951\u0952]*ष्टा|न[\u0951\u0952]*व|नु[\u0951\u0952]*व)"
  r"[\u0951\u0952\s]*च[\u0951\u0952ः]*|(?:च[\u0951\u0952]*त्वा[\u0951\u0952]*रि|प[\u0951\u0952]*ञ्च|न[\u0951\u0952]*व|द्वि[\u0951\u0952]*च[\u0951\u0952]*त्वा[\u0951\u0952\s]*रि[\u0951\u0952]*ग्ंशत्)[\u0951\u0952]*)\s*॥\s*([०-९0-9]+)\s*॥\s*$"
)
# Pāramātmikopaniṣad korvais end with `स्वाहा ॥ <1..10> ॥` (short 2-clause summary ending in anuvāka num 1..10)
_PARAMATMIKA_KORVAI_RE = re.compile(r"स्वा[\u0951\u0952]*हा[\u0951\u0952]*\s*॥\s*([०-९0-9]+)\s*॥\s*$")


def deva_int(s: str) -> int:
  return int(s.translate(_DEVA_DIGITS))


def to_deva_num(n: int, width: int = 2) -> str:
  return f"{n:0{width}d}".translate(_TO_DEVA_DIGITS)


def normalize_for_match(text: str) -> str:
  """Aggressive consonant/vowel Devanagari normalization for cross-edition alignment."""
  s = _PAGE_RE.sub("", text)
  s = _FN_MARKER_RE.sub("", s)
  s = _ACC_STRIP_RE.sub("", s)
  # Normalize Telugu/Taittirīya orthography for matching
  s = s.replace("ᳶ", "ः").replace("ᳵ", "ः").replace("ळ", "ल")
  s = re.sub(r"ग्ग्?ं", "ं", s)
  s = s.replace("ꣳ", "ं")
  # Strip leading mantra numbers like 5.1.1.1 [1.1]
  s = re.sub(r"^[०-९0-9]+(?:\.[०-९0-9]+)+\s*(?:\[[^\]]+\])?\s*", "", s)
  s = _NON_DEVA_RE.sub("", s)
  # Collapse double consonants for fuzzy comparison (e.g. स्स -> स)
  s = re.sub(r"([क-ह])्\1", r"\1", s)
  return s


def strip_frontmatter(text: str) -> tuple[str, str]:
  m = re.match(r"^(\+\+\+.*?\+\+\+\s*)", text, re.S)
  if m:
    return m.group(1), text[m.end() :]
  return "", text


def parse_resnick_pdf_footnotes(pdf_path: str = DEFAULT_RESNICK_PDF) -> dict[int, str]:
  """Extract clean English footnotes `[*N]` from Resnick's PDF (lazy pypdf import)."""
  if not pdf_path or not os.path.exists(pdf_path):
    return {}
  import pypdf

  reader = pypdf.PdfReader(pdf_path)
  fn_map: dict[int, str] = {}
  cur_num: int | None = None
  cur_buf: list[str] = []

  def _flush() -> None:
    nonlocal cur_num, cur_buf
    if cur_num is not None:
      val = " ".join(cur_buf).strip()
      # Strip Resnick PDF running footer & timestamp lines
      val = re.sub(
        r"\s*Vaikhānasa-mantra-praśna\s*\(c\)\s*H\.J\.\s*Resnick.*?Page\s+\d+\s+of\s+\d+\s*",
        " ",
        val,
      ).strip()
      val = re.sub(
        r"\s*\d{1,2}/\d{1,2}/\d{2},\s*\d+\s*:\d+\s*[AP]M\s*Page\s+\d+\s+of\s+\d+\s*",
        " ",
        val,
      ).strip()
      val = re.sub(r"\s{2,}", " ", val)
      fn_map[cur_num] = val
    cur_num = None
    cur_buf = []

  for page in reader.pages:
    txt = page.extract_text() or ""
    for line in txt.splitlines():
      s = line.strip()
      if not s:
        continue
      if "Vaikhānasa-mantra-praśna (c) H.J. Resnick" in s:
        continue
      m = re.match(r"^\[\*(\d+)\]\s*(.*)$", s)
      if m:
        _flush()
        cur_num = int(m.group(1))
        cur_buf = [m.group(2)]
      elif cur_num is not None:
        if (
          re.match(r"^[5678]\.\d+\.", s)
          or re.match(r"^(?:Śrī|Pañcama|Ṣaṣṭha|Saptama|Aṣṭama|Bhagavac|Śrī-|Mahī-)", s)
          or re.fullmatch(r"\d+", s)
        ):
          _flush()
        else:
          cur_buf.append(s)
  _flush()
  return fn_map


@dataclasses.dataclass
class ResnickMantra:
  ref_id: str  # e.g. "5.1.1.1"
  sub_tag: str  # e.g. "1.1" for 7/1, 7/2
  text: str  # clean Devanagari text (without ref_id prefix, without garbled [^N])
  raw_text: str  # Devanagari text with [^N] preserved
  footnotes: list[tuple[int, str]]  # (fn_num, clean_english_text)
  is_korvai: bool = False
  extra_commentaries: list[tuple[str, str]] = dataclasses.field(default_factory=list)  # e.g. रामकृष्णदीक्षितः (En)


@dataclasses.dataclass
class ResnickKhanda:
  part_rel: str  # e.g. "5/1", "6/1", "7/1", "8/2"
  khanda_num: int
  file_path: str
  mantras: list[ResnickMantra]
  korvais: list[ResnickMantra]


def parse_resnick_part(
  part_rel: str,
  resnick_dir: str = DEFAULT_RESNICK_DIR,
  fn_map: dict[int, str] | None = None,
) -> list[ResnickKhanda]:
  """Parse all Resnick khanda files under `resnick/<part_rel>/`."""
  part_dir = os.path.join(resnick_dir, part_rel)
  files = sorted(
    f for f in glob.glob(os.path.join(part_dir, "*.md")) if not os.path.basename(f).startswith("_")
  )
  fn_map = fn_map or {}
  khandas: list[ResnickKhanda] = []

  for fp in files:
    stem = os.path.splitext(os.path.basename(fp))[0]
    km_num = re.match(r"^(\d+)", stem)
    if not km_num:
      continue
    k_num = int(km_num.group(1))
    _, body = strip_frontmatter(open(fp, encoding="utf-8").read())

    # Special case: structured `<details>` Resnick file (e.g. `5/1/120_AtmasUktam.md` with `रामकृष्णदीक्षितः (En)`)
    if "<details" in body:
      from doc_curation.md.content_processor.details import common as details_common

      mantras = []
      korvais = []
      top_blks = details_common.parse_details(body, skip_js_includes=True, recursive=False, require_summary=True)
      bi = 0
      while bi < len(top_blks):
        blk = top_blks[bi]
        if blk.title == "सर्वाष् टीकाः":
          inners = details_common.parse_details(blk.body, skip_js_includes=True, recursive=False, require_summary=True)
          mula_raw = ""
          comms: list[tuple[str, str]] = []
          for ib in inners:
            if ib.title.startswith("मूलम्"):
              mula_raw = ib.body.strip()
            else:
              comms.append((ib.title, ib.body.strip()))
          if mula_raw:
            mm = re.match(
              r"^([५६७८]\.[०-९]+(?:\.[०-९]+)+)(?:\[\^([०-९0-9]+)\])?\s*(?:\[([^\]]+)\])?\s*(.*)$",
              mula_raw,
              re.S,
            )
            if mm:
              ref_ascii = mm.group(1).translate(_DEVA_DIGITS)
              sub_tag = (mm.group(3) or "").translate(_DEVA_DIGITS)
              rest = mm.group(4).strip()
            else:
              ref_ascii = f"{part_rel.replace('/', '.')}.{k_num}.{len(mantras) + 1}"
              sub_tag = ""
              rest = mula_raw
            clean = _FN_MARKER_RE.sub("", rest).strip()
            parts = ref_ascii.split(".")
            is_korvai = len(parts) >= 3 and "0" in parts[1:-1]
            rm = ResnickMantra(
              ref_id=ref_ascii,
              sub_tag=sub_tag,
              text=clean,
              raw_text=rest,
              footnotes=[],
              is_korvai=is_korvai,
              extra_commentaries=comms,
            )
            if is_korvai:
              korvais.append(rm)
            else:
              mantras.append(rm)
        bi += 1
      khandas.append(
        ResnickKhanda(
          part_rel=part_rel,
          khanda_num=k_num,
          file_path=fp,
          mantras=mantras,
          korvais=korvais,
        )
      )
      continue

    # Separate body lines from footnote definitions (`[^...]: ...`)
    local_fns: dict[int, str] = {}
    content_lines: list[str] = []
    for ln in body.splitlines():
      fm = re.match(r"^\[\^([०-९0-9]+)\]:\s*(.*)$", ln.strip())
      if fm:
        local_fns[deva_int(fm.group(1))] = fm.group(2).strip()
      else:
        content_lines.append(ln)

    # Group lines by Resnick mantra ID (`^[५६७८]\.[०-९]+\.[०-९]+(?:\.[०-९]+)?`)
    mantra_re = re.compile(
      r"^([५६७८]\.[०-९]+(?:\.[०-९]+)+)(?:\[\^([०-९0-9]+)\])?\s*(?:\[([^\]]+)\])?\s*(.*)$"
    )
    entries: list[tuple[str, str, list[str], list[int]]] = []
    for ln in content_lines:
      s = ln.strip()
      if not s or s.startswith("#"):
        continue
      m = mantra_re.match(s)
      if m:
        ref_deva = m.group(1)
        ref_ascii = ref_deva.translate(_DEVA_DIGITS)
        lead_fn = [deva_int(m.group(2))] if m.group(2) else []
        sub_tag = (m.group(3) or "").translate(_DEVA_DIGITS)
        rest = m.group(4).strip()
        entries.append((ref_ascii, sub_tag, [rest] if rest else [], lead_fn))
      elif entries:
        entries[-1][2].append(s)

    mantras: list[ResnickMantra] = []
    korvais: list[ResnickMantra] = []
    for ref_ascii, sub_tag, lines_buf, lead_fns in entries:
      raw = "\n".join(lines_buf).strip()
      fn_nums = list(lead_fns)
      for fm in _FN_MARKER_RE.finditer(raw):
        try:
          n = deva_int(fm.group(1))
          if n not in fn_nums:
            fn_nums.append(n)
        except ValueError:
          pass
      clean = _FN_MARKER_RE.sub("", raw)
      clean = re.sub(r"[ \t]+", " ", clean)
      clean = re.sub(r" *\n *", "\n", clean).strip()
      fns = [(n, fn_map.get(n, local_fns.get(n, ""))) for n in fn_nums if fn_map.get(n) or local_fns.get(n)]
      # In Resnick, korvais have `.0.` in their ref_id (e.g. `5.1.0.1`, `5.1.0.41.1`, `7.1.0.1`, `8.0.37`)
      parts = ref_ascii.split(".")
      is_korvai = len(parts) >= 3 and "0" in parts[1:-1]
      rm = ResnickMantra(
        ref_id=ref_ascii,
        sub_tag=sub_tag,
        text=clean,
        raw_text=raw,
        footnotes=fns,
        is_korvai=is_korvai,
      )
      if is_korvai:
        korvais.append(rm)
      else:
        mantras.append(rm)

    khandas.append(
      ResnickKhanda(
        part_rel=part_rel,
        khanda_num=k_num,
        file_path=fp,
        mantras=mantras,
        korvais=korvais,
      )
    )
  return khandas


@dataclasses.dataclass
class TeKhanda:
  text: str  # verbatim 1945 text (page markers stripped, trailing ॥ N ॥ preserved)
  khanda_num_str: str  # printed number inside ॥ N ॥, or ""
  page_num: int  # 1945 printed page number from [[P...]]
  is_korvai: bool = False
  anuvaka_hint: int | None = None


@dataclasses.dataclass
class TeAnuvaka:
  anuvaka_num: int
  heading_hint: str
  khandas: list[TeKhanda]
  korvai: TeKhanda | None = None


def _strip_intro_header(text: str) -> tuple[str, str]:
  """Split off leading non-mantra Telugu/Sanskrit book/section headers (e.g. 'श्रीनिवासाय नमः... प्रारम्भः.')."""
  s = text.strip()
  patterns = (
    # Praśna 7 Śrīnivāsa recension header: `पारमात्मिकोपनिषत् श्री श्रीनिवास दीक्षितीय भाष्यानुसारी हरिःओम्।`
    r"^(पारमात्मिकोपनिषत्.*?भाष्यानुसारी[.\s।॥]*(?:हरिः\s*ओम्[।॥\s]*)?)\s*(.+)$",
    # Praśna 2 spaced title header: `श्रीनिवास परब्रह्मणेनमः. श्री वै खा न स ... २६ २७ २८ हरिःओम्॥`
    r"^(श्री[\u0951\u0952\s]*.*?प्र\s*श्ना\s*ष्ट\s*के[\u0951\u0952\s०-९0-9]*हरिः\s*ओम्[।॥\s]*)\s*(.+)$",
    # Praśna 5/2 opening rubric: `आवरणसप्तकेषूक्त मूर्तिहोमः`
    r"^(आवरणसप्तकेषूक्त\s+मूर्तिहोमः[.\s।॥]*)\s*(.+)$",
    # Praśna 8/2, 8/3, 8/4 śatāṣṭaka titles: `भगवच्छताष्टकम्.`, `श्रीशताष्टकम्.`, `महीशताष्टकम्॥`
    r"^((?:भगवच्छता|श्रीशता|महीशता)[\u0951\u0952]*ष्टक[\u0951\u0952]*म्[.\s।॥]*)\s*(.+)$",
    # General `श्री ... प्रारम्भः/प्रश्नः/मन्त्राः` book headers
    r"^((?:श्री[\u0951\u0952\s]*.*?|निबन्धन.*?मन्त्राः[\u0951\u0952]*)"
    r"(?:प्रारम्भः[\u0951\u0952]*|प्रश्नः[\u0951\u0952]*|मन्त्राः[\u0951\u0952]*)\.?[\u0951\u0952\s]*?(?:\[\^[^\]]+\])?[.\s।॥]*(?:हरिः\s*ओम्[।॥\s]*)?)\s*(.+)$",
  )
  hdrs: list[str] = []
  cur = s
  changed = True
  while changed:
    changed = False
    for pat in patterns:
      m = re.match(pat, cur, re.S)
      if m and m.group(2).strip():
        hdrs.append(m.group(1).strip())
        cur = m.group(2).strip()
        changed = True
        break
  return " ".join(hdrs), cur


def parse_te1945_file(
  te_rel: str,
  te_dir: str = DEFAULT_TE1945_DIR,
  *,
  is_paramatmika: bool = False,
) -> tuple[str, list[TeAnuvaka]]:
  """Parse a `te-1945` Markdown file into ordered `TeAnuvaka` -> `TeKhanda` structures.

  Preserves 100% of Devanagari mantra text verbatim (only stripping inline `[[P...]]` page tags
  while tracking the active page number for PDF lookups).
  """
  fp = os.path.join(te_dir, te_rel)
  _, body = strip_frontmatter(open(fp, encoding="utf-8").read())

  # Strip callout note blocks (`> [!note]\n> ...`)
  lines_clean: list[str] = []
  in_callout = False
  for ln in body.splitlines():
    if ln.startswith("> [!"):
      in_callout = True
      continue
    if in_callout:
      if ln.startswith(">"):
        continue
      in_callout = False
    # Skip editorial footnote defs like [^fn_317]: ... or [^err_53]: ...
    if re.match(r"^\[\^(?:fn|err)_\d+\]:", ln.strip()):
      continue
    lines_clean.append(ln)
  body = "\n".join(lines_clean)

  # Walk paragraph by paragraph, merging paragraphs broken across [[P...]] without a closing ॥ N ॥
  cur_page = 0
  cur_heading = ""
  raw_blocks: list[tuple[str, int, str]] = []  # (text, page_num, heading_hint)
  pending_parts: list[str] = []
  pending_page = 0
  pending_heading = ""

  def _flush_pending() -> None:
    nonlocal pending_parts, pending_page, pending_heading
    if pending_parts:
      joined = " ".join(p.strip() for p in pending_parts if p.strip())
      joined = re.sub(r"\s{2,}", " ", joined).strip()
      if joined:
        raw_blocks.append((joined, pending_page, pending_heading))
    pending_parts = []
    pending_heading = ""

  for para in re.split(r"\n\s*\n", body):
    s = para.strip()
    if not s:
      continue
    # Track standalone page markers
    pm_only = re.fullmatch(r"\[\[P(\d+)\]\]", s)
    if pm_only:
      cur_page = int(pm_only.group(1))
      continue
    # Track inline page markers
    pms = _PAGE_RE.findall(s)
    if pms:
      if not pending_parts:
        pending_page = int(pms[0])
      cur_page = int(pms[-1])
      s = _PAGE_RE.sub("", s).strip()
    if not s:
      continue
    if s.startswith("## "):
      _flush_pending()
      cur_heading = s[3:].strip()
      continue
    # Standalone header line like "श्री श्री निवास पर ब्रह्मणेनमः. श्री वैखानस मन्त्रप्रश्नाष्टके प्रथमः प्रश्नः."
    if not pending_parts and re.match(r"^श्री[\u0951\u0952\s]*.*?(?:प्रश्नः|मन्त्राः|प्रारम्भः)[.\s।॥]*$", s):
      raw_blocks.append(("__HEADER__:" + s, cur_page, cur_heading))
      continue

    if not pending_parts:
      pending_page = cur_page
      pending_heading = cur_heading
      cur_heading = ""
    pending_parts.append(s)
    # Flush if ends with ॥ <num> ॥ or ॥ (complete khanda/korvai)
    if re.search(r"॥\s*[०-९0-9]+\s*॥\s*$", s):
      _flush_pending()

  _flush_pending()

  header_lines: list[str] = []
  # Split any block that contains multiple `॥ <num> ॥` khandas OR a khanda followed by a korvai
  khanda_units: list[TeKhanda] = []
  for text, pg, hhint in raw_blocks:
    if text.startswith("__HEADER__:"):
      header_lines.append(text[len("__HEADER__:") :])
      continue
    hdr, text = _strip_intro_header(text)
    if hdr:
      header_lines.append(hdr)
    # Remove inline footnote markers like [^fn_317] / [^err_53]
    text = re.sub(r"\[\^(?:fn|err)_\d+\]", "", text).strip()
    if not text:
      continue

    # Check if block ends with a korvai appended directly after a `॥ N ॥`
    # Split on `॥ <num> ॥` boundaries while keeping each delimiter attached to its chunk
    pieces = re.split(r"(॥\s*[०-९0-9]+\s*॥)", text)
    sub_chunks: list[str] = []
    i = 0
    while i < len(pieces):
      chunk = pieces[i].strip()
      if i + 1 < len(pieces):
        delim = pieces[i + 1].strip()
        full = f"{chunk} {delim}".strip() if chunk else delim
        # Avoid splitting if chunk is tiny non-mantra (e.g. closing paren only)
        if full:
          sub_chunks.append(full)
        i += 2
      else:
        if chunk:
          sub_chunks.append(chunk)
        i += 1

    for sc in sub_chunks:
      sc = re.sub(r"\s{2,}", " ", sc).strip()
      if not sc:
        continue
      m_end = re.search(r"॥\s*([०-९0-9]+)\s*॥\s*$", sc)
      knum = m_end.group(1) if m_end else ""
      is_korvai = False
      anuvaka_hint: int | None = None

      if is_paramatmika:
        # In Pāramātmikopaniṣad, korvai is a short (<100 char) chunk ending in `स्वाहा ॥ N ॥` or `च ॥ 10 ॥`
        if len(sc) < 120 and (_KORVAI_TAIL_RE.search(sc) or _PARAMATMIKA_KORVAI_RE.search(sc)):
          is_korvai = True
          if knum:
            anuvaka_hint = deva_int(knum)
      else:
        km = _KORVAI_TAIL_RE.search(sc)
        if km and len(sc) < 260:
          # Make sure it's not a regular mantra ending in `च ॥ N ॥` (like `अमृतं मर्त्यं च ॥ ३४ ॥`):
          # Regular mantras have `।` separating sentences AND no count-word before `च` except `नव/सप्त/पञ्च/द्वे/एकं/त्रीणि/चत्वारि/षट्/अष्टौ`.
          # _KORVAI_TAIL_RE ALREADY requires a Sanskrit numeral before `च`!
          is_korvai = True
          anuvaka_hint = deva_int(km.group(1))

      khanda_units.append(
        TeKhanda(
          text=sc,
          khanda_num_str=knum,
          page_num=pg,
          is_korvai=is_korvai,
          anuvaka_hint=anuvaka_hint,
        )
      )

  # Group TeKhandas into TeAnuvakas using korvais as anuvāka terminators
  anuvakas: list[TeAnuvaka] = []
  cur_khandas: list[TeKhanda] = []
  an_idx = 0

  for ku in khanda_units:
    if ku.is_korvai:
      an_idx += 1
      anuvakas.append(
        TeAnuvaka(
          anuvaka_num=an_idx,
          heading_hint=str(ku.anuvaka_hint or an_idx),
          khandas=cur_khandas,
          korvai=ku,
        )
      )
      cur_khandas = []
    else:
      cur_khandas.append(ku)

  if cur_khandas:
    an_idx += 1
    anuvakas.append(
      TeAnuvaka(
        anuvaka_num=an_idx,
        heading_hint=str(an_idx),
        khandas=cur_khandas,
        korvai=None,
      )
    )

  return "\n".join(header_lines), anuvakas


def split_khanda_into_clauses(khanda_text: str) -> list[str]:
  """Split a single te-1945 khanda into `।`/`॥`-delimited sentence/clause pieces (preserving accents)."""
  # Strip trailing khanda number `॥ N ॥` temporarily, keep it on the last piece
  m_tail = re.search(r"(\s*॥\s*[०-९0-9]+\s*॥)\s*$", khanda_text)
  tail = m_tail.group(1).strip() if m_tail else ""
  core = khanda_text[: m_tail.start()].strip() if m_tail else khanda_text.strip()
  if not core:
    return [khanda_text.strip()] if khanda_text.strip() else []

  # Split after `।` or `॥`
  parts = re.split(r"([।॥]+)", core)
  clauses: list[str] = []
  i = 0
  while i < len(parts):
    seg = parts[i].strip()
    punct = parts[i + 1].strip() if i + 1 < len(parts) else ""
    if seg:
      piece = f"{seg} {punct}".strip() if punct else seg
      # Never emit stray non-letter chunks (e.g. `) ४७ ॥` or `२४ ॥`) as standalone clauses!
      if clauses and not re.search(r"[\u0905-\u0939]", seg):
        clauses[-1] = f"{clauses[-1]} {piece}".strip()
      else:
        clauses.append(piece)
    i += 2

  if tail and clauses:
    # Attach khanda number cleanly to last clause
    last = re.sub(r"[।॥]+\s*$", "", clauses[-1]).strip()
    clauses[-1] = f"{last} {tail}"
  elif tail:
    clauses.append(tail)
  return clauses


def is_litany_khanda(clauses: Sequence[str]) -> bool:
  """Return True if a khanda consists mainly of short repetitive oblations (`स्वाहा`, `नमः`, `तर्पयामि`, `प्रीणातु`, `आवाहयामि`)."""
  if len(clauses) < 4:
    return False
  litany_re = re.compile(
    r"(?:स्वा[\u0951\u0952]*हा|न[\u0951\u0952]*मः|त[\u0951\u0952]*र्प[\u0951\u0952]*या[\u0951\u0952]*मि|प्री[\u0951\u0952]*णा[\u0951\u0952]*तु|आ[\u0951\u0952]*वा[\u0951\u0952]*ह[\u0951\u0952]*या[\u0951\u0952]*मि)[\u0951\u0952\s।॥०-९0-9]*$"
  )
  hits = sum(1 for c in clauses if litany_re.search(c) and len(c) < 75)
  return hits >= max(3, int(0.6 * len(clauses)))


def align_resnick_to_te_khandas(
  te_khandas: Sequence[TeKhanda],
  res_khandas: Sequence[ResnickKhanda],
) -> list[tuple[TeKhanda, list[ResnickKhanda], float]]:
  """Monotone content alignment of `ResnickKhanda`s onto `TeKhanda`s (handles merged/split khandas)."""
  if not te_khandas:
    return []
  if not res_khandas:
    return [(tk, [], 0.0) for tk in te_khandas]

  te_norms = [normalize_for_match(tk.text) for tk in te_khandas]
  res_norms = [
    normalize_for_match(" ".join(m.text for m in rk.mantras)) for rk in res_khandas
  ]

  # For each ResnickKhanda, find its best matching TeKhanda monotonically within a generous window
  n_te = len(te_khandas)
  n_res = len(res_khandas)
  assigned: list[list[ResnickKhanda]] = [[] for _ in range(n_te)]
  best_scores: list[list[float]] = [[] for _ in range(n_te)]

  cur_te = 0
  for ri, rk in enumerate(res_khandas):
    rn = res_norms[ri]
    if not rn:
      continue
    # Expected position by proportional ratio, with ±12 window
    exp = int(ri * n_te / max(1, n_res))
    lo = max(0, min(cur_te, exp) - 8)
    hi = min(n_te, max(cur_te, exp) + 15)

    best_i = -1
    best_sc = -1.0
    # Use prefix + full containment score so a Resnick khanda inside a merged te-1945 khanda still gets >0.85!
    for ti in range(lo, hi):
      tn = te_norms[ti]
      if not tn:
        continue
      # Fast substring / overlap check
      if len(rn) <= len(tn) and rn[: min(24, len(rn))] in tn:
        sc = 0.95
      elif len(tn) <= len(rn) and tn[: min(24, len(tn))] in rn:
        sc = 0.92
      else:
        # Use SequenceMatcher on bounded slices (fast & accurate)
        sm = difflib.SequenceMatcher(None, rn[:350], tn[:450], autojunk=False)
        # If rn is a sub-chunk of a merged tn, measure matched chars / len(rn)
        matched = sum(b.size for b in sm.get_matching_blocks())
        sc = matched / max(1, min(len(rn[:350]), len(tn[:450])))
      # Mild monotone bias
      if ti < cur_te:
        sc -= 0.12
      if sc > best_sc:
        best_sc = sc
        best_i = ti

    if best_i >= 0 and best_sc >= 0.42:
      assigned[best_i].append(rk)
      best_scores[best_i].append(best_sc)
      if best_i >= cur_te:
        cur_te = best_i

  out: list[tuple[TeKhanda, list[ResnickKhanda], float]] = []
  for ti, tk in enumerate(te_khandas):
    avg_sc = sum(best_scores[ti]) / len(best_scores[ti]) if best_scores[ti] else 0.0
    out.append((tk, assigned[ti], avg_sc))
  return out


def align_te_stream_to_mantra_targets(
  te_full_text: str,
  target_texts: Sequence[str],
) -> list[tuple[str, float]]:
  """Slice a continuous `te-1945` stream (e.g. Praśna 7 `7/1` or `7/2`) onto ordered target mantras.

  Splits `te_full_text` on `स्वाहा` / `।` / `॥` clause units and greedily assigns contiguous slices
  maximizing normalized similarity with each target mantra.
  """
  # Split te_full_text cleanly at mantra-ending `स्वाहा` + optional punctuation/digits OR `॥ N ॥`
  # First remove [[P...]] and footnote markers
  clean = _PAGE_RE.sub("", te_full_text)
  clean = re.sub(r"\[\^fn_\d+\]", "", clean)
  # Split after `स्वाहा` (allowing OCR space `स्वा हा`) + optional accents + optional `द्वे च` + punctuation/digits
  unit_re = re.compile(
    r"(.*?स्वा[\u0951\u0952\s]*हा[\u0951\u0952]*(?:\s*द्वे[\u0951\u0952\s]*च[\u0951\u0952]*)?(?:\s*[।॥]+\s*(?:[०-९0-9]+\s*॥)?|\s*॥\s*[०-९0-9]+\s*॥|\s+|$))",
    re.S,
  )
  raw_units: list[str] = []
  pos = 0
  for m in unit_re.finditer(clean):
    if m.start() > pos:
      leftover = clean[pos : m.start()].strip()
      if leftover:
        raw_units.append(leftover)
    u = m.group(1).strip()
    if u:
      raw_units.append(u)
    pos = m.end()
  if pos < len(clean):
    tail = clean[pos:].strip()
    if tail:
      raw_units.append(tail)

  unit_norms = [normalize_for_match(u) for u in raw_units]
  tgt_norms = [normalize_for_match(t) for t in target_texts]

  results: list[tuple[str, float]] = []
  u_idx = 0
  n_u = len(raw_units)

  for ti, tn in enumerate(tgt_norms):
    if not tn or u_idx >= n_u:
      results.append(("", 0.0))
      continue
    # Try combining 1..4 consecutive units starting at u_idx (or skipping up to 2 unmatched units)
    best_span: tuple[int, int] | None = None
    best_sc = -1.0
    for skip in range(0, min(4, n_u - u_idx)):
      s_i = u_idx + skip
      acc_norm = ""
      for take in range(1, min(5, n_u - s_i + 1)):
        acc_norm += unit_norms[s_i + take - 1]
        sc = difflib.SequenceMatcher(None, acc_norm, tn, autojunk=False).ratio()
        # Penalize skipping units slightly
        adj_sc = sc - 0.08 * skip
        if adj_sc > best_sc:
          best_sc = adj_sc
          best_span = (s_i, s_i + take)
        # Stop growing if already way longer than target
        if len(acc_norm) > len(tn) * 1.45 + 15:
          break
    if best_span is not None and best_sc >= 0.45:
      s_i, e_i = best_span
      matched_text = " ".join(raw_units[s_i:e_i]).strip()
      matched_text = re.sub(r"\s{2,}", " ", matched_text)
      # Recompute unpenalized similarity
      raw_sc = difflib.SequenceMatcher(
        None, normalize_for_match(matched_text), tn, autojunk=False
      ).ratio()
      results.append((matched_text, raw_sc))
      u_idx = e_i
    else:
      results.append(("", 0.0))

  return results

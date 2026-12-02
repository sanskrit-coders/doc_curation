"""Format and audit Tantrāloka (with Jayaratha's Viveka) into ``sarva-prastutiH`` details clusters."""

from __future__ import annotations

import argparse
import os
import time

import regex

from doc_curation.md.content_processor.commentary import mixed_verse_splitter
from doc_curation.md.content_processor.details import common as details_common

BASE_DIR = (
  "/home/vvasuki/gitland/vishvAsa/AgamaH_shaivaH/content/sampradAyaH/kaulaH_shAktaH/"
  "sampradAyaH/pUrvAmnAyaH_trikam/tattvam/abhinava-gupta-mUlam/tantrAlokaH/sarva-prastutiH"
)
M92_PATH = (
  "/home/vvasuki/gitland/vishvAsa/AgamaH_shaivaH/content/sampradAyaH/kaulaH_shAktaH/"
  "sampradAyaH/pUrvAmnAyaH_trikam/mukta-bodha-mUlam/abhinavagupta_jayaratha/"
  "tantrAloka_Chapters_1_thru_14_with_viveka__M00092.md"
)
M93_PATH = (
  "/home/vvasuki/gitland/vishvAsa/AgamaH_shaivaH/content/sampradAyaH/kaulaH_shAktaH/"
  "sampradAyaH/pUrvAmnAyaH_trikam/mukta-bodha-mUlam/abhinavagupta_jayaratha/"
  "tantrAloka_Chapters_15_thru_38_with_viveka__M00093.md"
)
_FRONTMATTER_RE = regex.compile(r"\A(?:\+\+\+.*?^\+\+\+|---.*?^---)[ \t]*\n*", flags=regex.DOTALL | regex.MULTILINE)


def fix_known_tantraloka_curated_bugs(ch_num: int, content: str) -> str:
  """Repair known pre-existing structural glitches in curated Tantrāloka files (15, 29)."""
  if ch_num == 29 and "प्रसरेच्छक्तिरुच्छूना सोल्लासो भैरवः पुनः ।" in content:
    for b in details_common.parse_details(content, recursive=True):
      if "विस्तारः" in b.title and "प्रसरेच्छक्तिरुच्छूना" in b.body:
        split_pt = b.body.index("प्रसरेच्छक्तिरुच्छूना")
        b48_body = b.body[:split_pt].rstrip()
        extracted = b.body[split_pt:].strip()
        after_b = content[b.end :]
        after_blks = details_common.parse_details(after_b, recursive=False)
        if after_blks and after_blks[0].title.startswith("हिन्दी"):
          hi_blk = after_blks[0]
          hi_end_abs = b.end + hi_blk.end
          new_b = f"<details><summary>{b.title}</summary>\n\n{b48_body}\n</details>"
          hi_raw = after_b[hi_blk.start : hi_blk.end]
          content = (
            content[: b.start]
            + new_b
            + after_b[: hi_blk.start]
            + hi_raw
            + "\n\n"
            + extracted
            + "\n\n"
            + content[hi_end_abs:].lstrip()
          )
        break
  elif ch_num == 15 and "मुनिना मोक्षधर्मादाव् एतच् च प्रविवेचितम्" in content:
    blks = details_common.parse_details(content, recursive=True)
    for idx, b in enumerate(blks):
      if b.title == "विश्वास-प्रस्तुतिः" and "मुनिना मोक्षधर्मादाव्" in b.body:
        if idx + 1 < len(blks) and blks[idx + 1].title == "मूलम्" and "मुकुटादिषु" in blks[idx + 1].body:
          m_blk = blks[idx + 1]
          content = (
            content[: m_blk.start]
            + "<details><summary>मूलम्</summary>\n\nमुनिना मोक्षधर्मादावेतच्च प्रविवेचितम् ।\n</details>"
            + content[m_blk.end :]
          )
        break
  return content


def format_tantraloka_chapter(
  ch_num: int,
  content: str,
  verse_lookup: dict[tuple[int, int], str] | None = None,
  *,
  do_hyphene: bool = True,
) -> str:
  """Format a single Tantrāloka chapter file into structured ``sarva-prastutiH`` clusters."""
  return mixed_verse_splitter.format_interleaved_verse_commentary(
    content,
    chapter_num=ch_num,
    verse_lookup=verse_lookup,
    do_hyphene=do_hyphene,
    pre_cleaner=lambda body: fix_known_tantraloka_curated_bugs(ch_num, body),
  )


def main() -> None:
  parser = argparse.ArgumentParser()
  parser.add_argument("--write", action="store_true")
  parser.add_argument("--chapters", type=str, default="")
  args = parser.parse_args()

  m00 = mixed_verse_splitter.load_chapter_verse_lookup((M92_PATH, M93_PATH))
  chs = [int(x) for x in args.chapters.split(",")] if args.chapters else list(range(1, 38))
  for ch in chs:
    fn = f"{ch:02d}.md"
    fp = os.path.join(BASE_DIR, fn)
    with open(fp, encoding="utf-8") as fh:
      raw = fh.read()
    t0 = time.time()
    out = format_tantraloka_chapter(ch, raw, m00, do_hyphene=args.write)
    assert details_common.has_balanced_details(out), f"Unbalanced <details> in {fn}"
    if args.write:
      with open(fp, "w", encoding="utf-8") as fh:
        fh.write(out)
    fm_end = _FRONTMATTER_RE.match(out).end() if _FRONTMATTER_RE.match(out) else 0
    items = details_common.split_details_and_gaps(out[fm_end:])
    gaps = [t.strip() for b, t in items if b is None and t.strip()]
    blks = details_common.parse_details(out, recursive=True)
    vp_cnt = sum(1 for b in blks if b.title.startswith("विश्वास-प्रस्तुतिः"))
    mu_cnt = sum(1 for b in blks if b.title == "मूलम्")
    st_cnt = sum(1 for b in blks if b.title == "सर्वाष् टीकाः")
    assert vp_cnt == mu_cnt == st_cnt, f"Mismatch in {fn}: {vp_cnt} {mu_cnt} {st_cnt}"
    assert len(gaps) <= 1, f"Extra bare gaps in {fn}: {gaps}"
    mode = "WROTE" if args.write else "AUDIT"
    print(f"{mode} {fn}: {time.time() - t0:.2f}s clusters={vp_cnt} gaps={gaps}", flush=True)


if __name__ == "__main__":
  main()

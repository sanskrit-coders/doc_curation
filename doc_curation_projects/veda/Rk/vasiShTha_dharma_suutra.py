import argparse
import os
import shutil
from pathlib import Path

import regex
from bs4 import BeautifulSoup

from doc_curation.md.content_processor.commentary import sutra_aligner
from doc_curation.md.library import arrangement
from doc_curation.scraping.html_scraper import souper
from doc_curation.scraping.wisdom_lib import para_translation
from indic_transliteration import sanscript


CONTENT_ROOT = Path("/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content")
SOURCE_FILE = CONTENT_ROOT / "vasiShTha-dharma-sUtram.md"
TARGET_BASE = CONTENT_ROOT / "sUtram" / "vasiShTha-dharma-sUtram"
SARVA_PRASTUTI_DIR = TARGET_BASE / "sarva-prastutiH"
STATIC_BASE = Path("/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static/sUtram/vasiShTha-dharma-sUtram")
BUHLER_DIR = STATIC_BASE / "buhler"
BUHLER_ATTRIBUTION = (
  "<details><summary>Bühler - विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\n"
  "George Bühler, *The Sacred Laws of the Āryas as taught in the Schools of Āpastamba, "
  "Gautama, Vāsiṣṭha, and Baudhāyana*, Part II: *Vāsiṣṭha and Baudhāyana* "
  "(Sacred Books of the East, Vol. 14, 1882).\n"
  "</details>"
)


def english_dest_path_maker(url, base_dir):
  html = souper.get_html(url=url)
  soup = BeautifulSoup(html, "html.parser")
  title = souper.title_from_element(soup, title_css_selector="h1")

  def deromanize(match):
    import roman
    return str(roman.fromRoman(match.group(1)))

  title = title.replace("Chapter ", "")
  title = regex.sub("([IVX]+)", deromanize, title)
  subpath = "%02d" % int(title)
  return os.path.join(base_dir, subpath + ".md")


def dump_buhler():
  para_translation.dump_serially(
    start_url="https://www.wisdomlib.org/hinduism/book/vasistha-dharmasutra/d/doc116363.html",
    base_dir=str(BUHLER_DIR),
    dest_path_maker=english_dest_path_maker,
  )
  para_translation.split(base_dir=str(BUHLER_DIR))


def integrate_buhler(*, dry_run: bool = False, delete_obsolete: bool = False) -> dict:
  """Split Vasiṣṭha Dharmasūtra into ``sUtram/vasiShTha-dharma-sUtram/sarva-prastutiH/`` with Bühler."""
  raw_text = SOURCE_FILE.read_text(encoding="utf-8")
  credits_block, chapters = sutra_aligner.parse_vasistha_chapters(raw_text)

  total_buhler_used = 0
  rendered_chapters: dict[str, str] = {}
  for ch_info in chapters:
    ch = ch_info["chapter"]
    key = f"{ch:02d}"
    b_units = sutra_aligner.load_buhler_chapter_units(BUHLER_DIR / key, ch)
    out_md, steps = sutra_aligner.render_vasistha_chapter(ch_info, b_units)
    total_buhler_used += len({lbl for s in steps for lbl in s.buhler_labels})
    rendered_chapters[key] = out_md

  sutram_idx = (
    '+++\n'
    'title = "+सूत्रम्"\n'
    'unicode_script = "devanagari"\n'
    '+++\n'
  )
  vas_idx = (
    '+++\n'
    'title = "+वसिष्ठ-धर्मसूत्रम्"\n'
    'unicode_script = "devanagari"\n'
    'aliases = ["/vasiShTha-dharma-sUtram/"]\n'
    '+++\n'
  )
  sp_idx_parts = [
    '+++\n'
    'title = "+सर्व-प्रस्तुतिः"\n'
    'unicode_script = "devanagari"\n'
    '+++'
  ]
  if credits_block:
    sp_idx_parts.append(credits_block)
  sp_idx_parts.append(BUHLER_ATTRIBUTION)
  sp_idx = "\n\n".join(sp_idx_parts) + "\n"

  if not dry_run:
    SARVA_PRASTUTI_DIR.mkdir(parents=True, exist_ok=True)
    sutram_idx_path = CONTENT_ROOT / "sUtram" / "_index.md"
    if not sutram_idx_path.exists():
      sutram_idx_path.write_text(sutram_idx, encoding="utf-8")
    (TARGET_BASE / "_index.md").write_text(vas_idx, encoding="utf-8")
    (SARVA_PRASTUTI_DIR / "_index.md").write_text(sp_idx, encoding="utf-8")
    for key, text in rendered_chapters.items():
      (SARVA_PRASTUTI_DIR / f"{key}.md").write_text(text, encoding="utf-8")
    arrangement.fix_index_files(dir_path=str(TARGET_BASE), transliteration_target=sanscript.DEVANAGARI, dry_run=False)
    # Restore aliases on TARGET_BASE/_index.md if fix_index_files rewrote frontmatter
    cur_vas_idx = (TARGET_BASE / "_index.md").read_text(encoding="utf-8")
    if 'aliases = ["/vasiShTha-dharma-sUtram/"]' not in cur_vas_idx:
      (TARGET_BASE / "_index.md").write_text(vas_idx, encoding="utf-8")
    if delete_obsolete:
      if SOURCE_FILE.exists():
        SOURCE_FILE.unlink()
      if BUHLER_DIR.exists():
        shutil.rmtree(BUHLER_DIR)
      if STATIC_BASE.exists() and not any(STATIC_BASE.iterdir()):
        STATIC_BASE.rmdir()

  return {
    "chapters": len(rendered_chapters),
    "buhler_used": total_buhler_used,
  }


if __name__ == "__main__":
  parser = argparse.ArgumentParser(description="Integrate Bühler into Vasiṣṭha Dharmasūtra.")
  parser.add_argument("--dry-run", action="store_true")
  parser.add_argument("--delete-obsolete", action="store_true")
  args = parser.parse_args()
  print(integrate_buhler(dry_run=args.dry_run, delete_obsolete=args.delete_obsolete))

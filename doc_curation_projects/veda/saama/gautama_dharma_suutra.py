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


CONTENT_BASE = Path("/home/vvasuki/gitland/vishvAsa/vedAH_sAma/content/sUtram/gautama-dharma-sUtram")
STATIC_BASE = Path("/home/vvasuki/gitland/vishvAsa/vedAH_sAma/static/sUtram/gautama-dharma-sUtram")
SARVA_PRASTUTI_DIR = CONTENT_BASE / "sarva-prastutiH"
BUHLER_DIR = STATIC_BASE / "buhler"
BUHLER_ATTRIBUTION = (
  "<details><summary>Bühler - विस्तारः (द्रष्टुं नोद्यम्)</summary>\n\n"
  "George Bühler, *The Sacred Laws of the Āryas as taught in the Schools of Āpastamba, "
  "Gautama, Vāsiṣṭha, and Baudhāyana*, Part I: *Āpastamba and Gautama* "
  "(Sacred Books of the East, Vol. 2, 1879).\n"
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
    start_url="https://www.wisdomlib.org/hinduism/book/gautama-dharmas%C5%ABtra/d/doc116301.html",
    base_dir=str(BUHLER_DIR),
    dest_path_maker=english_dest_path_maker,
  )
  para_translation.split(base_dir=str(BUHLER_DIR))


def integrate_buhler(*, dry_run: bool = False, delete_obsolete: bool = False) -> dict:
  """Repair ``sarva-prastutiH``, rescue missing Maskari, interleave Bühler, and wrap टीकाः/अवतारिकाः."""
  repaired = {
    f"{ch:02d}": sutra_aligner.repair_gautama_chapter(
      (SARVA_PRASTUTI_DIR / f"{ch:02d}.md").read_text(encoding="utf-8"),
      chapter_num=ch,
    )
    for ch in range(1, 29)
  }

  maskari_path = CONTENT_BASE / "maskarI.md"
  mask_attr = ""
  rescue_stats = {}
  if maskari_path.exists():
    mask_raw = maskari_path.read_text(encoding="utf-8")
    repaired, mask_attr, rescue_stats = sutra_aligner.rescue_missing_maskari(repaired, mask_raw)

  total_buhler_used = 0
  updated_chapters = {}
  for ch in range(1, 29):
    key = f"{ch:02d}"
    b_units = sutra_aligner.load_buhler_chapter_units(BUHLER_DIR / key, ch)
    out_md, steps = sutra_aligner.integrate_buhler_into_gautama_chapter(
      repaired[key],
      b_units,
      chapter_num=ch,
    )
    total_buhler_used += len({lbl for s in steps for lbl in s.buhler_labels})
    updated_chapters[key] = out_md

  idx_path = SARVA_PRASTUTI_DIR / "_index.md"
  idx_text = idx_path.read_text(encoding="utf-8")
  for extra_blk, marker in [
    (mask_attr, "<summary>मस्करी - विस्तारः"),
    (BUHLER_ATTRIBUTION, "<summary>Bühler - विस्तारः"),
  ]:
    if extra_blk and marker not in idx_text:
      idx_text = idx_text.rstrip() + "\n\n" + extra_blk + "\n"

  if not dry_run:
    idx_path.write_text(idx_text, encoding="utf-8")
    for key, text in updated_chapters.items():
      (SARVA_PRASTUTI_DIR / f"{key}.md").write_text(text, encoding="utf-8")
    arrangement.fix_index_files(dir_path=str(CONTENT_BASE), transliteration_target=sanscript.DEVANAGARI, dry_run=False)
    if delete_obsolete:
      for p in (CONTENT_BASE / "maskarI.md", CONTENT_BASE / "mUlam.md"):
        if p.exists():
          p.unlink()
      if BUHLER_DIR.exists():
        shutil.rmtree(BUHLER_DIR)
      if STATIC_BASE.exists() and not any(STATIC_BASE.iterdir()):
        STATIC_BASE.rmdir()

  return {
    "chapters": len(updated_chapters),
    "buhler_used": total_buhler_used,
    "maskari_rescue": rescue_stats,
  }


if __name__ == "__main__":
  parser = argparse.ArgumentParser(description="Integrate Bühler into Gautama Dharmasūtra.")
  parser.add_argument("--dry-run", action="store_true")
  parser.add_argument("--delete-obsolete", action="store_true")
  args = parser.parse_args()
  print(integrate_buhler(dry_run=args.dry_run, delete_obsolete=args.delete_obsolete))

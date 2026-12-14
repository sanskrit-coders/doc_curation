"""Scraping & Rust-backed parsing/import helpers for TITUS texts (`titus.uni-frankfurt.de`)."""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import logging
import os
from pathlib import Path
import time
import urllib.request

import regex

from doc_curation._core import (
  titus_align_prose_hymn as _align_prose_hymn,
  titus_import_shaunaka_mulam_from_html_dir as _import_shaunaka_mulam_from_html_dir,
  titus_parse_av_hymn_html as _parse_av_hymn_html,
  titus_replace_shaunaka_mulam_block as _replace_shaunaka_mulam_block,
  titus_split_by_double_danda as _split_by_double_danda,
  titus_to_devanagari as _titus_to_devanagari,
)

DEFAULT_AVS_BASE_URL = "https://titus.uni-frankfurt.de/texte/etcs/ind/aind/ved/av/avs/"
DEFAULT_SHAUNAKA_SUMMARY = "मूलम् - शौनकम् (Roth & Whitney; Orlandi, Petr & Vavroušek)"


def navigate_to_part(base_page_url, level_3_id, level_4_id=None, level_3_frame="etaindex"):
  from selenium.webdriver.common.by import By
  from selenium.webdriver.support.select import Select
  from doc_curation.scraping.html_scraper import selenium as selenium_scraper

  browser = selenium_scraper.get_browser()
  browser.get(base_page_url)

  browser.switch_to.frame("vadd")
  browser.switch_to.frame(level_3_frame)
  Select(browser.find_element(By.NAME, "TT3")).select_by_visible_text(str(level_3_id))
  browser.switch_to.default_content()

  if level_4_id is not None:
    browser.switch_to.frame("vadd")
    browser.switch_to.frame("etaindexb")
    Select(browser.find_element(By.NAME, "TT4")).select_by_visible_text(str(level_4_id))
    browser.switch_to.default_content()

  browser.switch_to.frame("vadd")
  browser.switch_to.frame("etaindexb")
  browser.find_element(By.NAME, "TTForm").submit()
  browser.switch_to.default_content()


def get_text(text_css="span#iovpla16, span#iovmla16", part_css="span#h5, span#h6"):
  from doc_curation.scraping.html_scraper import selenium as selenium_scraper

  browser = selenium_scraper.get_browser()
  browser.switch_to.default_content()
  browser.switch_to.frame("etatext")
  soup = selenium_scraper.get_soup(browser=browser)

  text_elements = soup.select(f"{text_css}, {part_css}")
  assert len(text_elements) > 0
  lines = []
  for element in text_elements:
    if element.attrs["id"] == "h4":
      text = regex.sub(".+: ", "# ", element.text)
    elif element.attrs["id"] == "h5":
      text = regex.sub(".+: ", "## ", element.text)
    elif element.attrs["id"] == "h6":
      text = regex.sub(".+: ", "### ", element.text)
    else:
      text = element.text + "॥"
    lines.append(text.strip())
  return lines


def titus_to_devanagari(raw: str) -> str:
  """Convert a TITUS Roman line to Devanagari with US accent notation (`᳓` / `᳙`)."""
  return _titus_to_devanagari(raw)


def parse_av_hymn_html(html: str) -> tuple[int, int, list[list[str]]] | None:
  """Parse a TITUS `avsNNN.htm` HTML page into `(book, hymn, verses_by_h5)`."""
  res = _parse_av_hymn_html(html)
  if res is None:
    return None
  return (int(res[0]), int(res[1]), list(res[2]))


def split_by_double_danda(verses_h5: list[list[str]]) -> list[list[str]]:
  """Split TITUS verses along `//N//` (or `//N`) markers."""
  return _split_by_double_danda(verses_h5)


def align_prose_hymn(book: int, hymn: int, local_mulas: list[str], titus_lines_dev: list[str]) -> list[str]:
  """Word-align a TITUS prose hymn to existing local verse segments."""
  return _align_prose_hymn(book, hymn, local_mulas, titus_lines_dev)


def replace_shaunaka_mulam_block(
  content: str,
  new_body: str,
  summary: str = DEFAULT_SHAUNAKA_SUMMARY,
) -> str | None:
  """Replace `<details><summary>मूलम् - शौनकम्...</summary>...</details>` safely."""
  return _replace_shaunaka_mulam_block(content, new_body, summary)


def fetch_avs_pages(
  dest_dir: str | os.PathLike[str],
  *,
  start_part: int = 1,
  end_part: int = 731,
  base_url: str = DEFAULT_AVS_BASE_URL,
  max_workers: int = 8,
  force: bool = False,
) -> list[Path]:
  """Download TITUS `avsNNN.htm` pages (`start_part..=end_part`) into `dest_dir`."""
  out_dir = Path(dest_dir)
  out_dir.mkdir(parents=True, exist_ok=True)

  def _fetch_one(n: int) -> Path:
    fn = f"avs{n:03d}.htm"
    target = out_dir / fn
    if not force and target.exists() and target.stat().st_size > 500:
      return target
    url = f"{base_url.rstrip('/')}/{fn}"
    last_err: Exception | None = None
    for attempt in range(3):
      try:
        with urllib.request.urlopen(url, timeout=20) as resp:
          data = resp.read()
        target.write_bytes(data)
        return target
      except Exception as exc:
        last_err = exc
        time.sleep(1 + attempt)
    raise RuntimeError(f"Failed fetching {url}: {last_err}")

  fetched: list[Path] = []
  with ThreadPoolExecutor(max_workers=max_workers) as pool:
    futs = [pool.submit(_fetch_one, n) for n in range(start_part, end_part + 1)]
    for fut in as_completed(futs):
      fetched.append(fut.result())
  return sorted(fetched)


def import_shaunaka_mulam(
  titus_dir: str | os.PathLike[str],
  *,
  sp_base: str = "/home/vvasuki/gitland/vishvAsa/vedAH/content/atharva/shaunakam/rUDha-saMhitA/sarva-prastutiH",
  vedah_static: str = "/home/vvasuki/gitland/vishvAsa/vedAH/static",
  vedah_rk_static: str = "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static",
  summary: str = DEFAULT_SHAUNAKA_SUMMARY,
  prefill_roots: list[str] | None = None,
  hugo_base_dir: str = "/home/vvasuki/gitland/vishvAsa",
  dry_run: bool = False,
) -> tuple[list[str], set[str]]:
  """Parse cached TITUS HTML pages via Rust, update Śaunaka mūla blocks, and refresh prefills."""
  changed_files = _import_shaunaka_mulam_from_html_dir(
    str(titus_dir),
    sp_base,
    vedah_static,
    vedah_rk_static,
    summary=summary,
    dry_run=dry_run,
  )
  refreshed: set[str] = set()
  if prefill_roots and changed_files and not dry_run:
    from md_curation.content_processor.include.transformer import surgical_prefill_transitive

    existing_roots = [r for r in prefill_roots if os.path.exists(r)]
    if existing_roots:
      refreshed = surgical_prefill_transitive(
        existing_roots,
        changed_files,
        hugo_base_dir=hugo_base_dir,
        only_if_prefilled=True,
        require_balanced_tags=True,
      )
  return changed_files, refreshed


def main(argv: list[str] | None = None) -> int:
  ap = argparse.ArgumentParser(description="Fetch & import TITUS Atharvaveda Śaunaka mūla blocks.")
  ap.add_argument("--titus-dir", default="/tmp/opencode/titus_avs", help="Cache directory for avsNNN.htm files.")
  ap.add_argument("--fetch", action="store_true", help="Download missing avs001..731.htm files from TITUS.")
  ap.add_argument("--dry-run", action="store_true", help="Report changes without writing files.")
  ap.add_argument("--prefill", action="store_true", help="Run surgical_prefill_transitive after updating.")
  args = ap.parse_args(argv)

  if args.fetch:
    fetch_avs_pages(args.titus_dir)
  roots = (
    [
      "/home/vvasuki/gitland/vishvAsa/vedAH/content",
      "/home/vvasuki/gitland/vishvAsa/vedAH/static",
      "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content",
      "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/static",
      "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content",
      "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/static",
      "/home/vvasuki/gitland/vishvAsa/devaH/content",
      "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content",
      "/home/vvasuki/gitland/vishvAsa/vedAH_sAma/content",
      "/home/vvasuki/gitland/vishvAsa/vedAH_sAma/static",
    ]
    if args.prefill
    else None
  )
  changed, refreshed = import_shaunaka_mulam(args.titus_dir, prefill_roots=roots, dry_run=args.dry_run)
  logging.info("Updated %d static files, refreshed %d prefilled hosts (dry_run=%s).", len(changed), len(refreshed), args.dry_run)
  return 0


if __name__ == "__main__":
  raise SystemExit(main())

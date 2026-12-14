"""Build, upgrade, and verify the Mahābhāṣya ``sarva-prastutiH`` tree under vishvAsa/sanskrit.

Thin Python orchestration shell over the compiled Rust core
(``doc_curation.sanskrit.mahabhashya`` / ``src/sanskrit/mahabhashya.rs``).
Python handles only network cache fetches (Pramāṇa/indike JSON) and optional
ONNX hyphenation map regeneration when the cache file is absent.
"""

from __future__ import annotations

import argparse
import json
import logging
import re
from pathlib import Path

from doc_curation.sanskrit import mahabhashya as mb_core
from doc_curation.scraping.misc_sites import indike

logging.basicConfig(level=logging.INFO, format="%(levelname)s:%(name)s:%(message)s")
logger = logging.getLogger(__name__)

MB_ROOT = Path(
  "/home/vvasuki/gitland/vishvAsa/sanskrit/content/vyAkaraNam/pANinIyam/mUlAni/mahA-bhAShyam"
)
SARVA_DIR = MB_ROOT / "sarva-prastutiH"
BACKUP_DIR = Path("/tmp/opencode/mahA-bhAShyam_sarva-prastutiH_backup")
CHARUDEV_PATH = MB_ROOT / "Ahnika_1-9_Charudev Shastri.pdf.txt"
SUBRAHMANYA_DIR = MB_ROOT / "subrahmaNya-shAstrI"
ASHTADHYAYI_DATA_DIR = Path(
  "/home/vvasuki/gitland/sanskrit/raw_etexts/vyAkaraNam/aShTAdhyAyI-com-data"
)
HYPHEN_CACHE_PATH = Path("/tmp/opencode/mahabhashya_hyphen_map.json")

INDIKE_SA_REF = "in.vedanga.vyakarana.astadhyayi-school.astadhyayi!mahabhasya"
INDIKE_EN_REF = "in.vedanga.vyakarana.astadhyayi-school.astadhyayi!mahabhasya~en-mt"


def _ensure_indike_cache() -> tuple[Path, Path, str]:
  sa_doc = indike.fetch_doc_json(INDIKE_SA_REF)
  en_doc = indike.fetch_doc_json(INDIKE_EN_REF)
  _ = sa_doc  # ensures cache is populated
  cache_json_dir = Path(indike.DEFAULT_CACHE_DIR) / "json"
  sa_path = cache_json_dir / f"{INDIKE_SA_REF.replace('/', '_')}.json"
  en_path = cache_json_dir / f"{INDIKE_EN_REF.replace('/', '_')}.json"
  attr_block = indike.format_attribution_details(
    en_doc, summary_prefix=indike.GEMINI_SUMMARY_TITLE
  )
  return sa_path, en_path, attr_block


def _ensure_hyphen_map(min_len: int = 10) -> Path:
  if HYPHEN_CACHE_PATH.is_file():
    return HYPHEN_CACHE_PATH
  from doc_curation.sanskrit import hyphenator
  from indic_transliteration import sanscript

  bhashya = json.loads(
    (ASHTADHYAYI_DATA_DIR / "sutraani/bhashya.txt").read_text(encoding="utf-8")
  )
  raw_texts = [
    mb_core.clean_bhashya_mula(v) for v in bhashya.values() if v and v.strip()
  ]
  prat_raw = (BACKUP_DIR / "02_pratyAhArAhnikam/_index.md").read_text(encoding="utf-8")
  raw_texts.append(prat_raw)

  dev_tok_re = re.compile(r"[\u0900-\u0963\u0966-\u097F]{%d,}" % min_len)
  uniq = sorted({m.group(0) for t in raw_texts for m in dev_tok_re.finditer(t)})
  logger.info("Building ONNX hyphenation map for %d unique tokens...", len(uniq))
  slp_in = [sanscript.transliterate(w, sanscript.DEVANAGARI, sanscript.SLP1) for w in uniq]
  slp_out = hyphenator.hyphenate_slp1_tokens(slp_in)
  hmap: dict[str, str] = {}
  for w, s_in, s_out in zip(uniq, slp_in, slp_out):
    if s_out and s_out != s_in:
      hmap[w] = sanscript.transliterate(s_out, sanscript.SLP1, sanscript.DEVANAGARI)
  HYPHEN_CACHE_PATH.parent.mkdir(parents=True, exist_ok=True)
  HYPHEN_CACHE_PATH.write_text(
    json.dumps(hmap, ensure_ascii=False, indent=1), encoding="utf-8"
  )
  return HYPHEN_CACHE_PATH


def main() -> None:
  parser = argparse.ArgumentParser(description="Build Mahābhāṣya sarva-prastutiH (Rust core)")
  parser.add_argument(
    "--part",
    choices=["all", "paspasa", "pratyahara", "sutras", "index", "verify"],
    default="all",
  )
  parser.add_argument(
    "--upgrade-vol1",
    metavar="JSONL",
    default=None,
    help="Upgrade subrahmaNya-shAstrI/1.md body from a Chitrapathak-2 JSONL file before building.",
  )
  parser.add_argument(
    "--printed-offset",
    type=int,
    default=73,
    help="PDF page minus printed page offset for LecturesMahabhasya.pdf (default: 73).",
  )
  parser.add_argument(
    "--no-hyphen",
    action="store_true",
    help="Skip applying cached hyphenation map.",
  )
  args = parser.parse_args()

  if args.upgrade_vol1:
    rep_up = mb_core.upgrade_vol1_from_chitrapathak(
      SUBRAHMANYA_DIR / "1.md",
      args.upgrade_vol1,
      SUBRAHMANYA_DIR / "1.md",
      printed_offset=args.printed_offset,
    )
    logger.info("Upgraded Vol. 1: %s", json.dumps(rep_up, ensure_ascii=False))

  if args.part == "verify":
    rep = mb_core.verify_sarva_prastuti(SARVA_DIR)
    logger.info("=== VERIFICATION SUMMARY ===")
    for k, v in sorted(rep["stats"].items()):
      logger.info("  %-30s: %d", k, v)
    if not rep["ok"]:
      logger.error("FOUND %d ERRORS (showing first 30):", len(rep["errors"]))
      for e in rep["errors"][:30]:
        logger.error("  %s", e)
      raise SystemExit(1)
    logger.info("ALL CHECKS PASSED WITH ZERO ERRORS!")
    raise SystemExit(0)

  sa_path, en_path, attr_block = _ensure_indike_cache()
  hyphen_path = None if args.no_hyphen else _ensure_hyphen_map()

  rep = mb_core.build_sarva_prastuti(
    sarva_dir=SARVA_DIR,
    backup_dir=BACKUP_DIR,
    subrahmanya_dir=SUBRAHMANYA_DIR,
    charudev_path=CHARUDEV_PATH,
    ashtadhyayi_data_dir=ASHTADHYAYI_DATA_DIR,
    indike_sa_json=sa_path,
    indike_en_json=en_path,
    gemini_attribution_block=attr_block,
    hyphen_map_json=hyphen_path,
    part=args.part,
  )
  logger.info(
    "Rust build complete: subrahmanya=%d/%d, charudev=%d/%d, sutras=%d, clusters=%d",
    rep["subrahmanya_matched"],
    rep["subrahmanya_expected"],
    rep["charudev_matched"],
    rep["charudev_expected"],
    rep["total_sutras"],
    rep["total_clusters"],
  )
  for k, v in sorted(rep["stats"].items()):
    logger.info("  %-30s: %d", k, v)
  if not rep["ok"]:
    logger.error("FOUND %d ERRORS (showing first 30):", len(rep["errors"]))
    for e in rep["errors"][:30]:
      logger.error("  %s", e)
    raise SystemExit(1)
  logger.info("ALL CHECKS PASSED WITH ZERO ERRORS!")


if __name__ == "__main__":
  main()

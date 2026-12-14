"""Thin Python shell & CLI over the Rust ``doc_curation::sanskrit::mahabhashya`` core.

All heavy text cleaning, dynamic anchor detection, monotonic DP alignment,
cluster rendering, Vol. 1 & Charudev Chitrapathak-2 upgrade merging, and tree
verification run in compiled Rust (``doc_curation._core``).

CLI usage::

  python -m doc_curation.sanskrit.mahabhashya --part all
  python -m doc_curation.sanskrit.mahabhashya --upgrade-vol1 out.jsonl --part all
  python -m doc_curation.sanskrit.mahabhashya --upgrade-charudev b1.jsonl b2.jsonl --part all
"""

from __future__ import annotations

import argparse
import json
import logging
import re
from pathlib import Path
from typing import Any, Sequence

from doc_curation import _core

CHARUDEV_SUMMARY_TITLE = "चारुदेव-शास्त्री (हिन्दी)"
GEMINI_SUMMARY_TITLE = "Gemini 3.8 Flash"

DEFAULT_MB_ROOT = Path(
  "/home/vvasuki/gitland/vishvAsa/sanskrit/content/vyAkaraNam/pANinIyam/mUlAni/mahA-bhAShyam"
)
DEFAULT_SARVA_DIR = DEFAULT_MB_ROOT / "sarva-prastutiH"
DEFAULT_BACKUP_DIR = Path("/tmp/opencode/mahA-bhAShyam_sarva-prastutiH_backup")
DEFAULT_CHARUDEV_PATH = DEFAULT_MB_ROOT / "Ahnika_1-9_Charudev Shastri.pdf.txt"
DEFAULT_SUBRAHMANYA_DIR = DEFAULT_MB_ROOT / "subrahmaNya-shAstrI"
DEFAULT_ASHTADHYAYI_DATA_DIR = Path(
  "/home/vvasuki/gitland/sanskrit/raw_etexts/vyAkaraNam/aShTAdhyAyI-com-data"
)
DEFAULT_HYPHEN_CACHE_PATH = Path("/tmp/opencode/mahabhashya_hyphen_map.json")

INDIKE_SA_REF = "in.vedanga.vyakarana.astadhyayi-school.astadhyayi!mahabhasya"
INDIKE_EN_REF = "in.vedanga.vyakarana.astadhyayi-school.astadhyayi!mahabhasya~en-mt"


def clean_devanagari_encoding(text: str) -> str:
  return _core.mahabhashya_clean_devanagari_encoding(text)


def clean_commentary_chunk(text: str) -> str:
  return _core.mahabhashya_clean_commentary_chunk(text)


def clean_bhashya_mula(text: str) -> str:
  return _core.mahabhashya_clean_bhashya_mula(text)


def format_bhashya_vp(text: str, hyphen_map: dict[str, str] | None = None) -> str:
  return _core.mahabhashya_format_bhashya_vp(text, hyphen_map or {})


def clean_subrahmanya_lines(lines: list[str]) -> str:
  return _core.mahabhashya_clean_subrahmanya_lines(lines)


def split_subrahmanya_overview(cleaned_text: str) -> tuple[str, str]:
  return _core.mahabhashya_split_subrahmanya_overview(cleaned_text)


def clean_charudev_lines(lines: list[str]) -> str:
  return _core.mahabhashya_clean_charudev_lines(lines)


def split_sanskrit_sentences(text: str) -> list[str]:
  return _core.mahabhashya_split_sanskrit_sentences(text)


def split_bhashya_to_indike_sections(
  bhashya_text: str, indike_sa_sections: list[str]
) -> list[str]:
  return _core.mahabhashya_split_bhashya_to_indike_sections(
    bhashya_text, indike_sa_sections
  )


def split_subrahmanya_to_sections(
  sub_body: str, dev_sections: list[str]
) -> list[str]:
  return _core.mahabhashya_split_subrahmanya_to_sections(sub_body, dev_sections)


def verify_sarva_prastuti(sarva_dir: str | Path) -> dict[str, Any]:
  return json.loads(_core.mahabhashya_verify_sarva_prastuti_json(str(sarva_dir)))


def upgrade_vol1_from_chitrapathak(
  orig_md_path: str | Path,
  jsonl_path: str | Path,
  out_md_path: str | Path | None = None,
  *,
  printed_offset: int = 73,
) -> dict[str, Any]:
  dest = Path(out_md_path) if out_md_path is not None else Path(orig_md_path)
  return json.loads(
    _core.mahabhashya_upgrade_vol1_from_chitrapathak_json(
      str(orig_md_path), str(jsonl_path), str(dest), int(printed_offset)
    )
  )


def upgrade_charudev_from_chitrapathak(
  orig_path: str | Path,
  jsonl_paths: Sequence[str | Path],
  out_path: str | Path | None = None,
) -> dict[str, Any]:
  dest = Path(out_path) if out_path is not None else Path(orig_path)
  return json.loads(
    _core.mahabhashya_upgrade_charudev_from_chitrapathak_json(
      str(orig_path), [str(p) for p in jsonl_paths], str(dest)
    )
  )


def build_sarva_prastuti(
  *,
  sarva_dir: str | Path,
  backup_dir: str | Path,
  subrahmanya_dir: str | Path,
  charudev_path: str | Path,
  ashtadhyayi_data_dir: str | Path,
  indike_sa_json: str | Path,
  indike_en_json: str | Path,
  gemini_attribution_block: str,
  hyphen_map_json: str | Path | None = None,
  part: str = "all",
) -> dict[str, Any]:
  cfg = {
    "sarva_dir": str(sarva_dir),
    "backup_dir": str(backup_dir),
    "subrahmanya_dir": str(subrahmanya_dir),
    "charudev_path": str(charudev_path),
    "ashtadhyayi_data_dir": str(ashtadhyayi_data_dir),
    "indike_sa_json": str(indike_sa_json),
    "indike_en_json": str(indike_en_json),
    "gemini_attribution_block": gemini_attribution_block,
    "hyphen_map_json": str(hyphen_map_json) if hyphen_map_json is not None else None,
    "part": part,
  }
  return json.loads(_core.mahabhashya_build_sarva_prastuti_json(json.dumps(cfg)))


def _ensure_indike_cache() -> tuple[Path, Path, str]:
  from doc_curation.scraping.misc_sites import indike

  indike.fetch_doc_json(INDIKE_SA_REF)
  en_doc = indike.fetch_doc_json(INDIKE_EN_REF)
  cache_json_dir = Path(indike.DEFAULT_CACHE_DIR) / "json"
  sa_path = cache_json_dir / f"{INDIKE_SA_REF.replace('/', '_')}.json"
  en_path = cache_json_dir / f"{INDIKE_EN_REF.replace('/', '_')}.json"
  attr_block = indike.format_attribution_details(
    en_doc, summary_prefix=indike.GEMINI_SUMMARY_TITLE
  )
  return sa_path, en_path, attr_block


def _ensure_hyphen_map(
  *,
  cache_path: Path = DEFAULT_HYPHEN_CACHE_PATH,
  ashtadhyayi_data_dir: Path = DEFAULT_ASHTADHYAYI_DATA_DIR,
  backup_dir: Path = DEFAULT_BACKUP_DIR,
  min_len: int = 10,
) -> Path:
  if cache_path.is_file():
    return cache_path
  from doc_curation.sanskrit import hyphenator
  from indic_transliteration import sanscript

  bhashya = json.loads(
    (ashtadhyayi_data_dir / "sutraani/bhashya.txt").read_text(encoding="utf-8")
  )
  raw_texts = [clean_bhashya_mula(v) for v in bhashya.values() if v and v.strip()]
  prat_raw = (backup_dir / "02_pratyAhArAhnikam/_index.md").read_text(encoding="utf-8")
  raw_texts.append(prat_raw)

  dev_tok_re = re.compile(r"[\u0900-\u0963\u0966-\u097F]{%d,}" % min_len)
  uniq = sorted({m.group(0) for t in raw_texts for m in dev_tok_re.finditer(t)})
  slp_in = [sanscript.transliterate(w, sanscript.DEVANAGARI, sanscript.SLP1) for w in uniq]
  slp_out = hyphenator.hyphenate_slp1_tokens(slp_in)
  hmap: dict[str, str] = {}
  for w, s_in, s_out in zip(uniq, slp_in, slp_out):
    if s_out and s_out != s_in:
      hmap[w] = sanscript.transliterate(s_out, sanscript.SLP1, sanscript.DEVANAGARI)
  cache_path.parent.mkdir(parents=True, exist_ok=True)
  cache_path.write_text(json.dumps(hmap, ensure_ascii=False, indent=1), encoding="utf-8")
  return cache_path


def main(argv: Sequence[str] | None = None) -> int:
  logging.basicConfig(level=logging.INFO, format="%(levelname)s:%(name)s:%(message)s")
  logger = logging.getLogger(__name__)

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
    "--upgrade-charudev",
    metavar="JSONL",
    nargs="+",
    default=None,
    help="Upgrade Ahnika_1-9_Charudev Shastri.pdf.txt from 1+ Chitrapathak-2 JSONL files before building.",
  )
  parser.add_argument(
    "--printed-offset",
    type=int,
    default=73,
    help="PDF page minus printed page offset for LecturesMahabhasya.pdf (default: 73).",
  )
  parser.add_argument("--no-hyphen", action="store_true", help="Skip cached hyphenation map.")
  args = parser.parse_args(argv)

  if args.upgrade_vol1:
    rep_up = upgrade_vol1_from_chitrapathak(
      DEFAULT_SUBRAHMANYA_DIR / "1.md",
      args.upgrade_vol1,
      DEFAULT_SUBRAHMANYA_DIR / "1.md",
      printed_offset=args.printed_offset,
    )
    logger.info("Upgraded Vol. 1: %s", json.dumps(rep_up, ensure_ascii=False))

  if args.upgrade_charudev:
    rep_ch = upgrade_charudev_from_chitrapathak(
      DEFAULT_CHARUDEV_PATH,
      args.upgrade_charudev,
      DEFAULT_CHARUDEV_PATH,
    )
    logger.info("Upgraded Charudev: %s", json.dumps(rep_ch, ensure_ascii=False))

  if args.part == "verify":
    rep = verify_sarva_prastuti(DEFAULT_SARVA_DIR)
    for k, v in sorted(rep["stats"].items()):
      logger.info("  %-30s: %d", k, v)
    if not rep["ok"]:
      for e in rep["errors"][:30]:
        logger.error("  %s", e)
      return 1
    logger.info("ALL CHECKS PASSED WITH ZERO ERRORS!")
    return 0

  sa_path, en_path, attr_block = _ensure_indike_cache()
  hyphen_path = None if args.no_hyphen else _ensure_hyphen_map()

  rep = build_sarva_prastuti(
    sarva_dir=DEFAULT_SARVA_DIR,
    backup_dir=DEFAULT_BACKUP_DIR,
    subrahmanya_dir=DEFAULT_SUBRAHMANYA_DIR,
    charudev_path=DEFAULT_CHARUDEV_PATH,
    ashtadhyayi_data_dir=DEFAULT_ASHTADHYAYI_DATA_DIR,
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
    for e in rep["errors"][:30]:
      logger.error("  %s", e)
    return 1
  logger.info("ALL CHECKS PASSED WITH ZERO ERRORS!")
  return 0


if __name__ == "__main__":
  raise SystemExit(main())

"""Thin Python shell over the Rust ``doc_curation::sanskrit::mahabhashya`` core.

All heavy text cleaning, dynamic anchor detection, monotonic DP alignment,
cluster rendering, Vol. 1 Chitrapathak-2 upgrade merging, and tree verification
run in compiled Rust (``doc_curation._core``).
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from doc_curation import _core

CHARUDEV_SUMMARY_TITLE = "चारुदेव-शास्त्री (हिन्दी)"
GEMINI_SUMMARY_TITLE = "Gemini 3.8 Flash"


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

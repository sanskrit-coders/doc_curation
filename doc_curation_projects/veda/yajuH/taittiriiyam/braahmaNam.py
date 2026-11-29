import difflib
import os
import re
import unicodedata
import regex

from doc_curation.md import library
from doc_curation.md.content_processor import include as include_helper
from doc_curation.md.content_processor.details import common as details_common
from doc_curation.md.file import MdFile
from doc_curation_projects.veda.yajuH import taittiriiyam

def migrate_and_include_mantras(dir_path, title_pattern="विश्वास-प्रस्तुतिः - ऋक्", mantra_dir="Rk"):
  library.apply_function(fn=taittiriiyam.migrate_and_include_mantra_details, dir_path=dir_path, dry_run=False, title_pattern=title_pattern, mantra_dir=mantra_dir)
  include_helper.prefill_includes(dir_path=dir_path)

def fix_includes(dir_path):
  library.apply_function(fn=MdFile.transform, dir_path=dir_path, content_transformer=lambda x, y: include_helper.transform_includes_with_soup(x, y,transformer=include_helper.old_include_remover, url_to_exclude=".+vishvAsa.+"))
  def include_fixer(x, current_file_path, *args):
    return include_helper.alt_include_adder(x, current_file_path, source_dir="vishvAsa-prastutiH", alt_dirs=["mUlam","sarvASh_TIkAH"])

  library.apply_function(fn=MdFile.transform, dir_path=dir_path, content_transformer=lambda x, y: include_helper.transform_includes_with_soup(x, y,transformer=include_fixer))
  include_helper.prefill_includes(dir_path=dir_path)


def _normalize_for_anchor(text):
    text = "".join(ch for ch in text if unicodedata.category(ch) != "Mn")
    text = re.sub(r"[^\u0900-\u097F]+", "", text)
    return text


def insert_sayaNa(content):
    """Insert ``content["text"]`` as a सायणटीका block in ``content["target_file"]`` after the line matching ``content["anchor"]``."""
    target_file = content["target_file"]
    text = content["text"]
    anchor = content.get("anchor")
    md_file = MdFile(file_path=target_file)
    metadata, body = md_file.read()
    block = ["<details><summary>सायणटीका</summary>", "", text.strip(), "</details>", ""]
    block_text = "\n".join(block)
    if anchor:
        anchor_norm = _normalize_for_anchor(anchor)
        mulam_blocks = details_common.parse_details(
            body,
            title_pattern=r"मूलम्",
            skip_js_includes=False,
            recursive=True,
            require_summary=True,
        )
        matched_block = None
        for blk in mulam_blocks:
            blk_lines = blk.body_raw.splitlines()
            for start in range(len(blk_lines)):
                window = ""
                for end in range(start, min(len(blk_lines), start + 10)):
                    window += _normalize_for_anchor(blk_lines[end])
                    if anchor_norm in window:
                        matched_block = blk
                    if len(window) > len(anchor_norm) + 200:
                        break
        if matched_block is None:
            best_ratio = 0.0
            for blk in mulam_blocks:
                blk_lines = blk.body_raw.splitlines()
                for start in range(len(blk_lines)):
                    for end in range(start, min(len(blk_lines), start + 10)):
                        window = "".join(_normalize_for_anchor(line) for line in blk_lines[start:end + 1])
                        ratio = difflib.SequenceMatcher(None, anchor_norm, window).ratio()
                        if ratio > best_ratio:
                            best_ratio = ratio
                            matched_block = blk
            if best_ratio < 0.6:
                matched_block = None
        if matched_block is None:
            return
        new_body = f"{body[:matched_block.end]}\n{block_text}{body[matched_block.end:]}"
    else:
        lines = body.split("\n")
        lines.extend(block)
        new_body = "\n".join(lines)
    md_file.replace_content_metadata(new_content=new_body)


if __name__ == '__main__':
  # fix_includes(dir_path="/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/brAhmaNam/sarva-prastutiH/1/5/08_atharva-shira-iShTakAH_indro_dadhIcho.md")
  migrate_and_include_mantras(dir_path="/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/AraNyakam/sarva-prastutiH/07_pravargyAdi/84_agne_vratapate.md", title_pattern="विश्वास-प्रस्तुतिः.*", mantra_dir="yajuH")
  # migrate_and_include_mantras(dir_path="/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/brAhmaNam/sarva-prastutiH/2/8_kAmya-pashavaH/1_vAyavyAdi-pashu-sUktAni/02_prajApatiH.md", title_pattern="विश्वास-प्रस्तुतिः - ऋक्", mantra_dir="Rk")

  # include_helper.prefill_includes(dir_path="/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/AraNyakam/sarva-prastutiH/03_chAturhotra-chayanAdi/39-40_adbhyas_sambhUtaH.md")
  pass

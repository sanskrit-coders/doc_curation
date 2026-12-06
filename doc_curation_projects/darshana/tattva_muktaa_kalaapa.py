import logging
import os.path

from indic_transliteration import sanscript

from doc_curation.md import library, content_processor
from doc_curation.md.content_processor.footnote import helper as footnote_helper
from doc_curation.md.content_processor.commentary import helper as commentary_helper
from doc_curation.md.content_processor import details as details_helper
from doc_curation.md.file import MdFile
from doc_curation.md.library import metadata_helper

from doc_curation_projects.darshana.tattva_muktaa_kalaapa_ocr import (
    interleave_mysore_1,
    interleave_mysore_2_to_4,
    interleave_raghavacharya_1900,
    interleave_sarvarthasiddhi_subcommentaries,
    interleave_subodhini_kn_245,
    interleave_tamil_commentaries,
    proofread_sarvash_tikah,
)


STATIC_DIR_BASE = "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/static/tattvam/venkaTa-nAtha-shAkhA/venkaTanAthaH/tattva-muktA-kalApaH/sarvASh_TIkAH"

CONTENT_DIR_BASE = "/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/venkaTanAthaH/tattva-muktA-kalApaH/"


def raw_comment_to_details(source_dir, detail_title):
  library.apply_function(fn=content_processor.replace_texts, dir_path=source_dir, patterns=["(?<=^|[।॥][ ०-९]+[।॥])\s*(\S[\S\s]+?[।॥] *([०-९]+) *[।॥])"], replacement=f"\n\n<details><summary>{detail_title} - \\2</summary>\n\n\\1\n</details>\n\n")


def number_comments(source_dir):
  pass
  # library.apply_function(fn=MdFile.transform, dir_path=TIKA_SOURCE, content_transformer=lambda x, y: commentary_helper.transliterate_init_ids(x), dry_run=False)
  library.apply_function(fn=MdFile.transform, dir_path=source_dir, content_transformer=lambda x, y: details_helper.autonumber_details(x, number_pattern=r"[॥।]? *([०-९]+) *[॥।]?\s*"), dry_run=False)
  # library.apply_function(fn=content_processor.replace_texts, dir_path=source_dir, patterns=["(?<=^|॥[ ०-९]+॥)\s*(\S[\S\s]+?॥ *([०-९]+) *॥)"], replacement="\n\n<details><summary>सर्वाङ्कषा - \\2</summary>\n\n\\1\n</details>\n\n")
  

def match_muula_commentary(source_dir, dest_title_pattern=".*", subdirs=None, overwrite_pattern=None):
  pass
  # number_comments(source_dir=source_dir)

  source_title_id_pattern = r"[^<]+? *- *([०-९]+)"
  ## Interleave from file
  # for dir in ["1_jaDa-dravya-saraH"]:
  if subdirs is None:
    subdirs = sorted(os.listdir(STATIC_DIR_BASE))
  for dir in subdirs:
    if dir.startswith("_") or "_" not in dir:
      continue
    sara_id = int(dir.split("_")[0])
    source_file = [x for x in os.listdir(source_dir) if not x.startswith("_") and "_" in x and int(x.split("_")[0]) == sara_id]
    if len(source_file) != 1:
      logging.warning(f"{source_file}")
      continue
    source_file = source_file[0]
    source_file = os.path.join(source_dir, source_file)
    commentary_helper.move_detail_to_matching_file(dest_dir=os.path.join(STATIC_DIR_BASE, dir), source_file=source_file, source_title_id_pattern=source_title_id_pattern, dest_title_pattern=dest_title_pattern, dest_body_pattern=None, overwrite_pattern=overwrite_pattern, overwrite_mode="overwrite", dry_run=False)


if __name__ == '__main__':
  pass
  # interleave_raghavacharya_1900(dry_run=True)
  # interleave_mysore_1(dry_run=True)
  # interleave_mysore_2_to_4(dry_run=True)
  # interleave_subodhini_kn_245(dry_run=True)
  # interleave_tamil_commentaries(dry_run=True)
  # proofread_sarvash_tikah(dry_run=True)
  # raw_comment_to_details(source_dir=os.path.join(CONTENT_DIR_BASE, "kottamangala-varadaH/subodhinI_kn/3_nAyakasara.md"), detail_title="ಕನ್ನಡ")
  # library.apply_function(fn=MdFile.transform, content_transformer=details_helper.rearrange_details,  titles=["मूलम्", "पाठाः (द्रष्टुं नोद्यम्)", "वरदार्य-सर्वाङ्कषा", "वरदार्य-सर्वाङ्कषा-पाठान्तरम्", "वरदार्य-सुबोधिनी (कन्नड)", "सर्वार्थसिद्धिः", "नरसिंह-देवः आनन्ददायिनी", "उत्तमूरु-वीरराघवः अलभ्यलाभः", "वाधूल-श्रीनिवासः गूढार्थ-विवृतिः", "सौम्य-वरद-रामानुज-गूढार्थ-प्रकाशः", "अभिनव-रङ्गनाथः भाव-प्रकाशः"], dir_path=STATIC_DIR_BASE)
  # match_muula_commentary(source_dir=os.path.join(CONTENT_DIR_BASE, "kottamangala-varadaH/subodhinI_kn"), subdirs=["3_nAyaka-saraH"], dest_title_pattern=".*")
  # number_comments(source_dir=os.path.join(CONTENT_DIR_BASE, "sarvArtha-siddhiH"))

  # match_muula_commentary(source_dir=os.path.join(CONTENT_DIR_BASE, "kottamangala-varadaH/sarvAnkaShA"), dest_title_pattern="सर्वाङ्कषा.*")

  # match_muula_commentary(source_dir=os.path.join(CONTENT_DIR_BASE, "uttaMUru-vIrarAghavaH_alabhya-lAbhaH"), dest_title_pattern="सर्वाङ्कषा.*")

  # match_muula_commentary(source_dir=os.path.join(CONTENT_DIR_BASE, "sarvArtha-siddhiH/saumya-varada-rAmAnuja_gUDhArtha-prakAshaH"), dest_title_pattern="सर्वार्थसिद्धिः.*")
  # match_muula_commentary(source_dir=os.path.join(CONTENT_DIR_BASE, "sarvArtha-siddhiH/vAdhUla-shrInivAsaH_gUDhArtha-vivRtiH"), dest_title_pattern="सर्वार्थसिद्धिः.*")
  # match_muula_commentary(source_dir=os.path.join(CONTENT_DIR_BASE, "sarvArtha-siddhiH/saumya-varada-rAmAnuja_gUDhArtha-prakAshaH"), dest_title_pattern="सर्वार्थसिद्धिः.*")

  # match_muula_commentary(source_dir=os.path.join(CONTENT_DIR_BASE, "abhinava-ranganAthaH_bhAva-prakAshaH"), dest_title_pattern="सर्वार्थसिद्धिः.*")
  # match_muula_commentary(source_dir=os.path.join(CONTENT_DIR_BASE, "narasiMha-devaH_AnandadAyinI"), dest_title_pattern="सर्वार्थसिद्धिः.*")

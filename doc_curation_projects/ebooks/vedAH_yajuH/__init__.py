import os

from doc_curation import ebook
from doc_curation_projects.ebooks import CSS_PATH, OUT_PATH_BASE, appendix_dg
from doc_curation_projects.ebooks.vedAH_yajuH import ApastambaH


def vedAH_yajuH_shukla():
  out_path = os.path.join(OUT_PATH_BASE, "vedAH_yajuH", "mAdhyandinam")
  ebook.make_all(
    "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/sarva-prastutiH",
    file_split_level=2,
    detail_pattern_to_remove=r"मूलम् - वि.*|वि.*|Egge.*|श्रीम.*|साय.*",
    out_path=os.path.join(out_path, "shatapatha-brAhmaNam_mUlam"),
    css_path=CSS_PATH,
    appendix=appendix_dg,
    overwrite="min_md",
  )


def vedAH_yajuH():
  ApastambaH.make_all()


if __name__ == '__main__':
  vedAH_yajuH()
  # vedAH_yajuH_shukla()

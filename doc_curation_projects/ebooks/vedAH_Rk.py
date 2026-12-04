import os

from doc_curation import ebook
from doc_curation_projects.ebooks import CSS_PATH, OUT_PATH_BASE, appendix_dg


def vedAH_Rk():
  out_path = os.path.join(OUT_PATH_BASE, "vedAH_Rk", "AshvalAyanaH/gRhyam")
  ebook.make_all(
    "/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content/shAkalam/sUtram/AshvalAyanaH/gRhyam/sarva-prastutiH",
    metadata={"author": "आश्वलायनः, Oldenberg"},
    file_split_level=1,
    detail_pattern_to_remove=r"मूलम्.*",
    out_path=out_path,
    css_path=CSS_PATH,
    appendix=appendix_dg,
    overwrite="pdf",
  )


if __name__ == '__main__':
  vedAH_Rk()

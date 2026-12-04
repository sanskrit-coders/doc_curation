import os

from indic_transliteration import sanscript
from doc_curation import ebook
from doc_curation_projects.ebooks import (
  CSS_PATH,
  OUT_PATH_BASE,
  add_dependent_svaras_linewise,
  appendix_dg,
)
from doc_curation_projects.ebooks.vedAH_yajuH.ApastambaH import ekAgnikANDa

APASTAMBA_OUT_PATH = os.path.join(OUT_PATH_BASE, "vedAH_yajuH", "ApastambaH")
APASTAMBA_SRC_BASE = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH"


def make_dharma_sUtram(overwrite="missing"):
  ebook.make_all(
    f"{APASTAMBA_SRC_BASE}/dharma-sUtram/sarva-prastutiH",
    metadata={"author": "ApastambaH", "title": "आपस्तम्ब-धर्म-सूत्राणि"},
    file_split_level=1,
    detail_pattern_to_remove=r"मूलम्.*",
    md_filter=add_dependent_svaras_linewise,
    out_path=os.path.join(APASTAMBA_OUT_PATH, "dharma-sUtram"),
    css_path=CSS_PATH,
    appendix=appendix_dg,
    overwrite=overwrite,
  )
  ebook.make_all(
    f"{APASTAMBA_SRC_BASE}/dharma-sUtram/sarva-prastutiH",
    metadata={"author": "ApastambaH", "title": "आपस्तम्ब-धर्म-सूत्राणि (En)"},
    file_split_level=1,
    detail_pattern_to_extract=".*सर्वाष् .*",
    detail_pattern_to_remove=r"(मूलम्|हर|शङ्क).*",
    details_pattern_to_prefix=r".*",
    md_filter=add_dependent_svaras_linewise,
    out_path=os.path.join(APASTAMBA_OUT_PATH, "dharma-sUtram-en"),
    css_path=CSS_PATH,
    appendix=appendix_dg,
    overwrite=overwrite,
    scripts=[sanscript.ISO],
    booklets=["a4"],
  )
  ebook.make_all(
    f"{APASTAMBA_SRC_BASE}/dharma-sUtram/viShaya-vibhAgaH",
    metadata={"author": "ApastambaH", "title": "आपस्तम्ब-धर्म-सूत्राणि - विषय-विभागः"},
    file_split_level=1,
    details_pattern_to_prefix=r".*",
    md_filter=add_dependent_svaras_linewise,
    out_path=os.path.join(APASTAMBA_OUT_PATH, "dharma-sUtra-viShaya-vibhAgaH"),
    css_path=CSS_PATH,
    appendix=appendix_dg,
    overwrite=overwrite,
    booklets=["a4"],
  )


def make_gRhyam(overwrite="missing"):
  ebook.make_all(
    f"{APASTAMBA_SRC_BASE}/gRhyam/sarva-prastutiH",
    metadata={"author": "ApastambaH", "title": "आपस्तम्ब-गृह्य-सूत्राणि"},
    file_split_level=1,
    detail_pattern_to_remove=r"मूलम्.*",
    md_filter=add_dependent_svaras_linewise,
    out_path=os.path.join(APASTAMBA_OUT_PATH, "gRhyam"),
    css_path=CSS_PATH,
    appendix=appendix_dg,
    overwrite=overwrite,
  )
  ebook.make_all(
    f"{APASTAMBA_SRC_BASE}/gRhyam/karmANi",
    metadata={"author": "ApastambaH", "title": "आपस्तम्ब-गृह्य-सूत्राणि - कर्म-सङ्ग्रहः"},
    file_split_level=1,
    detail_pattern_to_remove=r"मूलम्.*",
    md_filter=add_dependent_svaras_linewise,
    out_path=os.path.join(APASTAMBA_OUT_PATH, "gRhyam_karma-sangrahaH"),
    css_path=CSS_PATH,
    appendix=appendix_dg,
    overwrite=overwrite,
  )
  ebook.make_all(
    f"{APASTAMBA_SRC_BASE}/gRhyam/sarva-prastutiH",
    metadata={"author": "ApastambaH", "title": "आपस्तम्ब-गृह्य-सूत्राणि (En)"},
    file_split_level=1,
    detail_pattern_to_remove=r"(मूलम्|हर|सुद).*",
    md_filter=add_dependent_svaras_linewise,
    out_path=os.path.join(APASTAMBA_OUT_PATH, "gRhyam-en"),
    css_path=CSS_PATH,
    appendix=appendix_dg,
    overwrite=overwrite,
  )


def make_all():
  # make_dharma_sUtram()
  # make_gRhyam()
  ekAgnikANDa.make_ekAgnikANDam()
  # ebook.make_all(f"{APASTAMBA_SRC_BASE}/shrautam/sarva-prastutiH", metadata={"author": "ApastambaH", "title": "आपस्तम्ब-श्रौत-सूत्राणि"}, file_split_level=1, detail_pattern_to_remove=r"मूलम्.*", out_path=os.path.join(APASTAMBA_OUT_PATH, "shrautam"), css_path=CSS_PATH, appendix=appendix_dg)
  # ebook.make_all(f"{APASTAMBA_SRC_BASE}/gRhyam/paddhatiH/shrIvaiShNavaH/DenkaNi-koTTai-shrInivAsaH", metadata={"author": "DenkaNi-koTTai-shrInivAsaH", "title": "डॆङ्कणि-कोट्टै-श्रीनिवास-पद्धतिः"}, file_split_level=1, detail_pattern_to_remove=r"मूलम्.*", out_path=APASTAMBA_OUT_PATH, css_path=CSS_PATH, appendix=appendix_dg)
  # ebook.make_all(f"{APASTAMBA_SRC_BASE}/gRhyam/paddhatiH/shrIvaiShNavaH/gopAla-deshika-shrAddha-prayogaH", metadata={"author": "gopAla-deshikaH"}, file_split_level=1, detail_pattern_to_remove=r"मूलम्.*", out_path=APASTAMBA_OUT_PATH, css_path=CSS_PATH, appendix=appendix_dg)


if __name__ == '__main__':
  make_all()

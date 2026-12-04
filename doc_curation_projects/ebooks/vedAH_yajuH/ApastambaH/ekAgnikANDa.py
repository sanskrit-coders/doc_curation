import os
import regex
from bs4 import BeautifulSoup, NavigableString
from indic_transliteration import sanscript

from doc_curation import ebook
from doc_curation_projects.ebooks import (
  CSS_PATH,
  OUT_PATH_BASE,
  add_dependent_svaras_linewise,
  appendix_dg,
)

EK_EN_TRANSLATIONS = (
  r"(?:C R Swaminathan|Eggeling|Gemini 3\.8 Flash|Griffith|Jamison Brereton(?! Notes)|Keith|Macdonell|Oldenberg|Whitney|Wilson)"
  r"(?:\s*\(.*\))?"
)
EK_KEEP_DETAILS_BASE = r"वि॰प्र॰.*|विश्वास-प्रस्तुतिः.*|.*सर्वाष् .*|पद-पाठः.*"
EK_DETAIL_REMOVE_NO_TR = rf"(?s)(?!(?:{EK_KEEP_DETAILS_BASE})$).*"
EK_DETAIL_REMOVE_EN = rf"(?s)(?!(?:{EK_KEEP_DETAILS_BASE}|{EK_EN_TRANSLATIONS})$).*"
EK_SA_SUTRA_REMOVE_NO_TR = rf"(?:मूलम्.*|छन्द-आदि.*|{EK_EN_TRANSLATIONS})"
EK_SA_SUTRA_REMOVE_EN = r"(?:मूलम्.*|छन्द-आदि.*)"


def filter_ekAgnikANDam(content: str) -> str:
  """Keep only → lines in padapATha, add --- before top-level वि॰प्र॰ blocks, and add dependent svaras."""
  soup = BeautifulSoup(content, "html.parser")
  for tag in list(soup.find_all("details")):
    summary = tag.find("summary", recursive=False)
    if summary is None:
      continue
    title = summary.get_text(" ", strip=True)
    if regex.match(r"^पद-पाठः", title):
      body_text = "".join(str(x) for x in summary.next_siblings)
      corr_lines = [line.strip() for line in body_text.splitlines() if "→" in line]
      if not corr_lines:
        tag.decompose()
        continue
      for node in list(summary.next_siblings):
        node.extract()
      tag.append(NavigableString("\n\n" + "\n".join(corr_lines) + "\n"))
    elif tag.find_parent("details") is None and title.startswith(("वि॰प्र॰", "विश्वास-प्रस्तुतिः")):
      tag.insert_before(NavigableString("\n\n---\n\n"))
  return add_dependent_svaras_linewise(str(soup))


def make_ekAgnikANDam(overwrite="missing", use_sa_sutra=True):
  out_path = os.path.join(OUT_PATH_BASE, "vedAH_yajuH", "ApastambaH")
  if use_sa_sutra:
    ek_src = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/gRhyam/ekAgnikANDam/sa-sUtra-prastutiH"
    rem_en, rem_no_tr = EK_SA_SUTRA_REMOVE_EN, EK_SA_SUTRA_REMOVE_NO_TR
  else:
    ek_src = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/gRhyam/ekAgnikANDam/sarva-prastutiH"
    rem_en, rem_no_tr = EK_DETAIL_REMOVE_EN, EK_DETAIL_REMOVE_NO_TR
  ek_omit = r".*1_02_hiraNyavarNAsh.*"
  ebook.make_all(
    ek_src,
    omit_pattern=ek_omit,
    metadata={"author": "ApastambaH", "title": "एकाग्निकाण्डम् (En)"},
    file_split_level=1,
    detail_pattern_to_extract=".*सर्वाष् .*",
    detail_pattern_to_remove=rem_en,
    details_pattern_to_prefix=r".*",
    md_filter=filter_ekAgnikANDam,
    out_path=os.path.join(out_path, "ekAgnikANDam-en"),
    css_path=CSS_PATH,
    appendix=appendix_dg,
    scripts=[sanscript.ISO],
    booklets=["a4"],
    overwrite=overwrite,
    chapter_page_breaks=False,
  )
  ebook.make_all(
    ek_src,
    omit_pattern=ek_omit,
    metadata={"author": "ApastambaH", "title": "एकाग्निकाण्डम्"},
    file_split_level=1,
    detail_pattern_to_extract=".*सर्वाष् .*",
    detail_pattern_to_remove=rem_no_tr,
    details_pattern_to_prefix=r".*",
    md_filter=filter_ekAgnikANDam,
    out_path=os.path.join(out_path, "ekAgnikANDam"),
    css_path=CSS_PATH,
    appendix=appendix_dg,
    scripts=[sanscript.ISO],
    booklets=["a4"],
    overwrite=overwrite,
    chapter_page_breaks=False,
  )


if __name__ == '__main__':
  make_ekAgnikANDam()

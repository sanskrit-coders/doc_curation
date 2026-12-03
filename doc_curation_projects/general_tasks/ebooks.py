import os
import regex

from bs4 import BeautifulSoup, NavigableString
from doc_curation.ebook.pdf_book import booklet_maker
from indic_transliteration import sanscript
from indic_transliteration.sanscript.schemes.brahmic import accent
from doc_curation import ebook
from doc_curation.ebook import pdf_book


EN_TRANSLATION_TITLE_RE = regex.compile(
  r"^(?:C R Swaminathan|Eggeling|Gemini 3\.8 Flash|Griffith|Jamison Brereton(?! Notes)|Keith|Macdonell|Oldenberg|Whitney|Wilson)(?:\s*\(.*\))?$"
)


def add_dependent_svaras_linewise(text: str) -> str:
  """Add dependent svaras (default ॒ / ᳜) alongside existing US accents (᳓ / ᳙) line-by-line."""
  out_lines = []
  for line in text.splitlines(keepends=True):
    if "᳓" in line or "᳙" in line:
      parts = regex.split(r"(\+\+\+\(.+?\)\+\+\+|[→|\[\]])", line)
      new_parts = []
      for part in parts:
        if part in ("→", "|", "[", "]"):
          new_parts.append(part)
        elif part.startswith("+++(") and part.endswith(")+++"):
          new_parts.append(part)
        else:
          new_parts.append(accent.add_dependent_accents(part, pauses=r"[।॥\n,;]+"))
      line = "".join(new_parts)
    out_lines.append(line)
  return "".join(out_lines)


def filter_ekAgnikANDam(content: str, keep_en_translations: bool = True) -> str:
  """Keep mantra text (as वि॰प्र॰ with preceding hr), optional English translations, and corrected (→) lines of padapATha."""
  soup = BeautifulSoup(content, "html.parser")
  for sarva_tag in list(soup.find_all("details")):
    summary = sarva_tag.find("summary", recursive=False)
    if summary is None or "सर्वाष् टीकाः" not in summary.get_text(" ", strip=True):
      continue
    for child in list(sarva_tag.find_all("details", recursive=False)):
      c_summary = child.find("summary", recursive=False)
      title = c_summary.get_text(" ", strip=True) if c_summary else ""
      if keep_en_translations and EN_TRANSLATION_TITLE_RE.fullmatch(title):
        continue
      if regex.match(r"^पद-?पाठः", title):
        body_text = "".join(str(x) for x in c_summary.next_siblings)
        corr_lines = [line.strip() for line in body_text.splitlines() if "→" in line]
        if not corr_lines:
          child.decompose()
          continue
        for node in list(c_summary.next_siblings):
          node.extract()
        child.append(NavigableString("\n\n" + "\n".join(corr_lines) + "\n"))
        continue
      child.decompose()

    if not sarva_tag.find("details", recursive=False):
      sarva_tag.decompose()

  # Unwrap section-level outer <details> wrappers (e.g. 1_02_hiraNyavarNAsh inside 1_02),
  # drop standalone हरदत्तः blocks (e.g. from _index.md),
  # and normalize leaf mantra <details> summaries to वि॰प्र॰ preceded by a horizontal rule.
  for tag in list(soup.find_all("details")):
    if tag.find_parent("details") is not None:
      continue
    summary = tag.find("summary", recursive=False)
    if summary is None:
      continue
    title = summary.get_text(" ", strip=True)
    if "सर्वाष् टीकाः" in title:
      continue
    if title == "हरदत्तः":
      tag.decompose()
      continue
    for sub in list(tag.find_all("details")):
      sub_sum = sub.find("summary", recursive=False)
      if sub_sum is not None and sub_sum.get_text(" ", strip=True) == "हरदत्तः":
        sub.decompose()
    if tag.find("details"):
      summary.decompose()
      tag.unwrap()
      continue
    body_text = "".join(
      x.get_text(" ", strip=True) if hasattr(x, "get_text") else str(x)
      for x in summary.next_siblings
    ).strip()
    if not body_text:
      tag.decompose()
      continue
    summary.clear()
    summary.append("वि॰प्र॰")
    tag.insert_before(NavigableString("\n\n---\n\n"))

  return add_dependent_svaras_linewise(str(soup))


def filter_ekAgnikANDam_en(content: str) -> str:
  return filter_ekAgnikANDam(content, keep_en_translations=True)


def filter_ekAgnikANDam_no_tr(content: str) -> str:
  return filter_ekAgnikANDam(content, keep_en_translations=False)


CSS_PATH = "/home/vvasuki/gitland/sanskrit-coders/doc_curation/doc_curation/ebook/epub_style.css"
OUT_PATH_BASE = f"/home/vvasuki/gitland/sanskrit/raw_etexts/mixed/vv_ebook_pub/"
appendix_dg = "/home/vvasuki/gitland/sanskrit/sanskrit.github.io/content/groups/dyuganga/_index.md"


def rAmAnujIyam():
  pass
  out_path = os.path.join(OUT_PATH_BASE, "rAmAnujIyam")
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/venkaTanAthaH/rahasya-traya-sAraH/sarva-prastutiH", metadata={"author": "वेङ्कटनाथः"}, out_path=os.path.join(out_path, "venkaTanAthaH/rahasya-traya-sAraH"), css_path=CSS_PATH, appendix=appendix_dg,)

  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/rAmAnujaH/shrI-bhAShyam/sarva-prastutiH", out_path=os.path.join(out_path, "rAmAnujaH/shrI-bhAShyam"), css_path=CSS_PATH, metadata={"author": "रामानुजः"}, appendix=appendix_dg, file_split_level=2, overwrite=".*")

  ebook.make_all("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/yAmunaH/Agama-prAmANyam/sarva-prastutiH", out_path=os.path.join(out_path, "yAmunaH/Agama-prAmANyam"), css_path=CSS_PATH, metadata={"author": "यामुनः"}, appendix=appendix_dg, file_split_level=2, booklets=[{"page_size": "a4", "split_locus": ["+०२ उत्तर-पक्षः ①"]}], overwrite="pdf")

  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/venkaTanAthaH/rahasya-traya-sAraH/kumAra-varadaH/artha-sangrahaH", file_split_level=1,  out_path=os.path.join(out_path, "kumAra-varadaH/artha-sangrahaH"), metadata={"author": "कुमार-वरदः"}, css_path=CSS_PATH, appendix=appendix_dg, booklets=["a4"], details_pattern_to_prefix="NONE")

  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/kRShNamAchAryoktA_mata-prakriyA", metadata={"author": "कृष्णमाचार्यः"}, file_split_level=1, css_path=CSS_PATH, appendix=appendix_dg, out_path=os.path.join(out_path, "kRShNamAchAryaH"), booklets=["a4"])
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/bukka-paTTana-venkaTaH/vedAnta-kArikAvalI/sarva-prastutiH", metadata={"author": "वेङ्कटार्यः"}, out_path=os.path.join(out_path, "venkaTAryaH/vedAnta-kArikAvalI"), file_split_level=1, detail_pattern_to_remove=r"मूलम्.*|.*\(सं\).*", css_path=CSS_PATH, appendix=appendix_dg, booklets=["a4"])

  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/prati-mAdhvaH/parakAla-shAkhA/vijayIndra-parAjayaH", metadata={"author": "परकाल-यतिः"}, out_path=os.path.join(out_path, "parakAla-yatiH/vijayIndra-parAjayaH"), file_split_level=1, css_path=CSS_PATH, appendix=appendix_dg, booklets=["a4"])
  # 
  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kriyA/venkaTa-nAtha-shAkhA/koLHiyAla-ranga-rAmAnujaH/heyopAdeyadarpaNaH", file_split_level=1, omit_pattern=".*_ta", out_path=os.path.join(out_path, "koLHiyAla-ranga-rAmAnujaH/heyopAdeyadarpaNaH"), metadata={"author": "कोऴियाल-रङ्गरामानुजः"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  # 
  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kriyA/venkaTa-nAtha-shAkhA/koLHiyAla-ranga-rAmAnujaH/laghvAhnikam", file_split_level=1, omit_pattern=".*_ta", out_path=os.path.join(out_path, "koLHiyAla-ranga-rAmAnujaH/laghvAhnikam"), metadata={"author": "कोऴियाल-रङ्गरामानुजः"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  # 
  # ebook.make_all(source_dir="/home/vvasuki/gitland/sanskrit/raw_etexts/mixed/vv_ebook_pub/rAmAnujIyam/tirumalai-tAtAryaH/sampradAya-pradIpaH/tirumalai-tAtAryaH_sampradAya-pradIpaH.md", file_split_level=1, omit_pattern=".*/00", out_path=os.path.join(out_path, "shrI-nivAsa-tAtAryaH/pancha-kAla-kriyA-dIpaH"), metadata={"author": "श्रीनिवास-तातार्यः"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  # 
  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kriyA/venkaTa-nAtha-shAkhA/tirumalai-tAtAryaH_sampradAya-pradIpaH", file_split_level=1, omit_pattern=".*/00", out_path=os.path.join(out_path, "tirumalai-tAtAryaH_sampradAya-pradIpaH"), metadata={"author": "तिरुमलै-तातार्यः"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  # # 
  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kriyA/venkaTa-nAtha-shAkhA/gopAla-deshika-shAkhA/uttamUru-vIrarAghavArya-prayoga-mAlA", file_split_level=1, omit_pattern=".*/00", out_path=os.path.join(out_path, "uttamUru-vIrarAghavAryaH/prayoga-mAlA"), metadata={"author": "उत्तमूरु-वीरराघवः", "title": "प्रयोगमाला (पाञ्चरात्र-भागः)"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  # # 
  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kriyA/venkaTa-nAtha-shAkhA/vaikuNTha-dIxita-prapanna-dharma-sAra-samuchchayaH", file_split_level=1, omit_pattern=".*/00", out_path=os.path.join(out_path, "vaikuNTha-dIxitaH/prapanna-dharma-sAra-samuchchayaH"), metadata={"author": "वैकुण्ठ-दीक्षितः"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/mahAbhAratam/content/vyAsaH/goraxapura-pAThaH/hindy-anuvAdaH/12_shAntiparva/03_moxadharmaparva/335-351_nArAyaNIyam/347_hayashira-upAkhyAnam_abhinava-ranganAtha-TIkA", file_split_level=1, omit_pattern=".*/00", out_path=os.path.join(out_path, "abhinava-ranganAthaH/hayashira-upAkhyAnam_abhinava-ranganAtha-TIkA"), metadata={"author": "अभिनव-रङ्गनाथः"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/uttamUru-vIrarAghavaH/vaikhAnasa-vijayaH", file_split_level=1,  out_path=os.path.join(out_path, "uttamUru-vIrarAghavaH/vaikhAnasa-vijayaH"), metadata={"author": "विश्वासः"}, css_path=CSS_PATH, appendix=appendix_dg, booklets=["a4"], detail_pattern_to_remove="", overwrite=".*epub.*")

  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/prAyashchitta-prapatty-arhatA", file_split_level=1,  out_path=os.path.join(out_path, "vishvAsaH/prAyashchitta-prapatty-arhatA"), metadata={"author": "विश्वासः"}, css_path=CSS_PATH, appendix=appendix_dg, booklets=["a4"], details_pattern_to_prefix="NONE", overwrite="epub")


def vedAH_yajuH():
  pass
  out_path = os.path.join(OUT_PATH_BASE, "vedAH_yajuH", "ApastambaH")
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/dharma-sUtram/sarva-prastutiH", metadata={"author": "ApastambaH", "title": "आपस्तम्ब-धर्म-सूत्राणि"}, file_split_level=1, detail_pattern_to_remove=r"मूलम्.*", out_path=os.path.join(out_path, "dharma-sUtram"), css_path=CSS_PATH, appendix=appendix_dg, )
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/dharma-sUtram/sarva-prastutiH", metadata={"author": "ApastambaH", "title": "आपस्तम्ब-धर्म-सूत्राणि (En)"}, file_split_level=1, detail_pattern_to_extract=".*सर्वाष् .*", detail_pattern_to_remove=r"(मूलम्|हर|शङ्क).*", details_pattern_to_prefix=r".*", out_path=os.path.join(out_path, "dharma-sUtram-en"), css_path=CSS_PATH, appendix=appendix_dg, overwrite="epub", scripts=[sanscript.ISO], booklets=["a4"])
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/dharma-sUtram/viShaya-vibhAgaH", metadata={"author": "ApastambaH", "title": "आपस्तम्ब-धर्म-सूत्राणि - विषय-विभागः"}, file_split_level=1, details_pattern_to_prefix=r".*", out_path=os.path.join(out_path, "dharma-sUtra-viShaya-vibhAgaH"), css_path=CSS_PATH, appendix=appendix_dg, overwrite=".*", booklets=["a4"])
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/gRhyam/sarva-prastutiH", metadata={"author": "ApastambaH", "title": "आपस्तम्ब-गृह्य-सूत्राणि"}, file_split_level=1, detail_pattern_to_remove=r"मूलम्.*", out_path=os.path.join(out_path, "gRhyam"), css_path=CSS_PATH, appendix=appendix_dg, )
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/gRhyam/karmANi", metadata={"author": "ApastambaH", "title": "आपस्तम्ब-गृह्य-सूत्राणि - कर्म-सङ्ग्रहः"}, file_split_level=1, detail_pattern_to_remove=r"मूलम्.*", out_path=os.path.join(out_path, "gRhyam_karma-sangrahaH"), css_path=CSS_PATH, appendix=appendix_dg, )
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/gRhyam/sarva-prastutiH", metadata={"author": "ApastambaH", "title": "आपस्तम्ब-गृह्य-सूत्राणि"}, file_split_level=1, detail_pattern_to_remove=r"(मूलम्|हर|सुद).*", out_path=os.path.join(out_path, "gRhyam-en"), css_path=CSS_PATH, appendix=appendix_dg, )
  ek_src = "/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/gRhyam/ekAgnikANDam/sarva-prastutiH"
  ek_omit = r".*1_02_hiraNyavarNAsh.*"
  ebook.make_all(
    ek_src,
    omit_pattern=ek_omit,
    metadata={"author": "ApastambaH", "title": "एकाग्निकाण्डम् (En)"},
    file_split_level=1,
    detail_pattern_to_extract=".*सर्वाष् .*",
    detail_pattern_to_remove=None,
    details_pattern_to_prefix=r".*",
    md_filter=filter_ekAgnikANDam_en,
    out_path=os.path.join(out_path, "ekAgnikANDam-en"),
    css_path=CSS_PATH,
    appendix=appendix_dg,
    scripts=[sanscript.ISO],
    booklets=["a4"],
    overwrite="missing",
    chapter_page_breaks=False,
  )
  ebook.make_all(
    ek_src,
    omit_pattern=ek_omit,
    metadata={"author": "ApastambaH", "title": "एकाग्निकाण्डम्"},
    file_split_level=1,
    detail_pattern_to_extract=".*सर्वाष् .*",
    detail_pattern_to_remove=None,
    details_pattern_to_prefix=r".*",
    md_filter=filter_ekAgnikANDam_no_tr,
    out_path=os.path.join(out_path, "ekAgnikANDam"),
    css_path=CSS_PATH,
    appendix=appendix_dg,
    scripts=[sanscript.ISO],
    booklets=["a4"],
    overwrite="missing",
    chapter_page_breaks=False,
  )
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/shrautam/sarva-prastutiH", metadata={"author": "ApastambaH", "title": "आपस्तम्ब-श्रौत-सूत्राणि"}, file_split_level=1, detail_pattern_to_remove=r"मूलम्.*", out_path=os.path.join(out_path, "shrautam"), css_path=CSS_PATH, appendix=appendix_dg, )
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/gRhyam/paddhatiH/shrIvaiShNavaH/DenkaNi-koTTai-shrInivAsaH", metadata={"author": "DenkaNi-koTTai-shrInivAsaH", "title": "डॆङ्कणि-कोट्टै-श्रीनिवास-पद्धतिः"}, file_split_level=1, detail_pattern_to_remove=r"मूलम्.*", out_path=out_path, css_path=CSS_PATH, appendix=appendix_dg, )
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/taittirIyam/sUtram/ApastambaH/gRhyam/paddhatiH/shrIvaiShNavaH/gopAla-deshika-shrAddha-prayogaH", metadata={"author": "gopAla-deshikaH"}, file_split_level=1, detail_pattern_to_remove=r"मूलम्.*", out_path=out_path, css_path=CSS_PATH, appendix=appendix_dg, )


def vedAH_yajuH_shukla():
  out_path = os.path.join(OUT_PATH_BASE, "vedAH_yajuH", "mAdhyandinam")
  ebook.make_all("/home/vvasuki/gitland/vishvAsa/vedAH_yajuH/content/vAjasaneyam/mAdhyandinam/shatapatha-brAhmaNam/sarva-prastutiH", file_split_level=2, detail_pattern_to_remove=r"मूलम् - वि.*|वि.*|Egge.*|श्रीम.*|साय.*", out_path=os.path.join(out_path, "shatapatha-brAhmaNam_mUlam"), css_path=CSS_PATH, appendix=appendix_dg, overwrite="min_md")



def vedAH_Rk():
  out_path = os.path.join(OUT_PATH_BASE, "vedAH_Rk", "AshvalAyanaH/gRhyam")
  pass
  ebook.make_all("/home/vvasuki/gitland/vishvAsa/vedAH_Rk/content/shAkalam/sUtram/AshvalAyanaH/gRhyam/sarva-prastutiH", metadata={"author": "आश्वलायनः, Oldenberg"}, file_split_level=1, detail_pattern_to_remove=r"मूलम्.*", out_path=out_path, css_path=CSS_PATH, appendix=appendix_dg, overwrite="pdf")


if __name__ == '__main__':
  # rAmAnujIyam()
  vedAH_yajuH()
  # vedAH_yajuH_shukla()
  # vedAH_Rk()
  # pdf_book.save_grid_a3_pdf(text="/home/vvasuki/gitland/sanskrit/raw_etexts/mixed/vv_ebook_pub/covers/stitch_print.md", dest_file="/home/vvasuki/gitland/sanskrit/raw_etexts/mixed/vv_ebook_pub/covers/stitch_print_landscape.pdf", num_rows=4)

  # a5_path = "/home/vvasuki/gitland/sanskrit/raw_etexts/mixed/vv_ebook_pub/vedAH_yajuH/ApastambaH/dharma-sUtram-en/dharma-sUtram-en_a5.pdf"
  # booklet.duplicated_booklet(input_pdf_path=a5_path, output_pdf_path=a5_path.replace(".pdf", "_dup_booklet.pdf"))
  # booklet_maker.two_column_page_booklet(input_pdf_path=a5_path)
  
  
  # pdf.sample_pdf_margins(a5_path, page_size="a5", page_type="all")
  # pdf.sample_pdf_margins(a5_path, page_size="a5", page_type="odd")
  # pdf.sample_pdf_margins(a5_path, page_size="a5", page_type="even")

  pass
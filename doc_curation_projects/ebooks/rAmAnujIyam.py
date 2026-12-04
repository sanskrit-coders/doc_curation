import os

from doc_curation import ebook
from doc_curation_projects.ebooks import CSS_PATH, OUT_PATH_BASE, appendix_dg


def rAmAnujIyam():
  out_path = os.path.join(OUT_PATH_BASE, "rAmAnujIyam")
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/venkaTanAthaH/rahasya-traya-sAraH/sarva-prastutiH", metadata={"author": "वेङ्कटनाथः"}, out_path=os.path.join(out_path, "venkaTanAthaH/rahasya-traya-sAraH"), css_path=CSS_PATH, appendix=appendix_dg,)

  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/rAmAnujaH/shrI-bhAShyam/sarva-prastutiH", out_path=os.path.join(out_path, "rAmAnujaH/shrI-bhAShyam"), css_path=CSS_PATH, metadata={"author": "रामानुजः"}, appendix=appendix_dg, file_split_level=2, overwrite=".*")

  ebook.make_all("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/yAmunaH/Agama-prAmANyam/sarva-prastutiH", out_path=os.path.join(out_path, "yAmunaH/Agama-prAmANyam"), css_path=CSS_PATH, metadata={"author": "यामुनः"}, appendix=appendix_dg, file_split_level=2, booklets=[{"page_size": "a4", "split_locus": ["+०२ उत्तर-पक्षः ①"]}], overwrite="pdf")

  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/venkaTanAthaH/rahasya-traya-sAraH/kumAra-varadaH/artha-sangrahaH", file_split_level=1, out_path=os.path.join(out_path, "kumAra-varadaH/artha-sangrahaH"), metadata={"author": "कुमार-वरदः"}, css_path=CSS_PATH, appendix=appendix_dg, booklets=["a4"], details_pattern_to_prefix="NONE")

  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/kRShNamAchAryoktA_mata-prakriyA", metadata={"author": "कृष्णमाचार्यः"}, file_split_level=1, css_path=CSS_PATH, appendix=appendix_dg, out_path=os.path.join(out_path, "kRShNamAchAryaH"), booklets=["a4"])
  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/bukka-paTTana-venkaTaH/vedAnta-kArikAvalI/sarva-prastutiH", metadata={"author": "वेङ्कटार्यः"}, out_path=os.path.join(out_path, "venkaTAryaH/vedAnta-kArikAvalI"), file_split_level=1, detail_pattern_to_remove=r"मूलम्.*|.*\(सं\).*", css_path=CSS_PATH, appendix=appendix_dg, booklets=["a4"])

  # ebook.make_all("/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/prati-mAdhvaH/parakAla-shAkhA/vijayIndra-parAjayaH", metadata={"author": "परकाल-यतिः"}, out_path=os.path.join(out_path, "parakAla-yatiH/vijayIndra-parAjayaH"), file_split_level=1, css_path=CSS_PATH, appendix=appendix_dg, booklets=["a4"])
  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kriyA/venkaTa-nAtha-shAkhA/koLHiyAla-ranga-rAmAnujaH/heyopAdeyadarpaNaH", file_split_level=1, omit_pattern=".*_ta", out_path=os.path.join(out_path, "koLHiyAla-ranga-rAmAnujaH/heyopAdeyadarpaNaH"), metadata={"author": "कोऴियाल-रङ्गरामानुजः"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kriyA/venkaTa-nAtha-shAkhA/koLHiyAla-ranga-rAmAnujaH/laghvAhnikam", file_split_level=1, omit_pattern=".*_ta", out_path=os.path.join(out_path, "koLHiyAla-ranga-rAmAnujaH/laghvAhnikam"), metadata={"author": "कोऴियाल-रङ्गरामानुजः"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  # ebook.make_all(source_dir="/home/vvasuki/gitland/sanskrit/raw_etexts/mixed/vv_ebook_pub/rAmAnujIyam/tirumalai-tAtAryaH/sampradAya-pradIpaH/tirumalai-tAtAryaH_sampradAya-pradIpaH.md", file_split_level=1, omit_pattern=".*/00", out_path=os.path.join(out_path, "shrI-nivAsa-tAtAryaH/pancha-kAla-kriyA-dIpaH"), metadata={"author": "श्रीनिवास-तातार्यः"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kriyA/venkaTa-nAtha-shAkhA/tirumalai-tAtAryaH_sampradAya-pradIpaH", file_split_level=1, omit_pattern=".*/00", out_path=os.path.join(out_path, "tirumalai-tAtAryaH_sampradAya-pradIpaH"), metadata={"author": "तिरुमलै-तातार्यः"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kriyA/venkaTa-nAtha-shAkhA/gopAla-deshika-shAkhA/uttamUru-vIrarAghavArya-prayoga-mAlA", file_split_level=1, omit_pattern=".*/00", out_path=os.path.join(out_path, "uttamUru-vIrarAghavAryaH/prayoga-mAlA"), metadata={"author": "उत्तमूरु-वीरराघवः", "title": "प्रयोगमाला (पाञ्चरात्र-भागः)"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/kriyA/venkaTa-nAtha-shAkhA/vaikuNTha-dIxita-prapanna-dharma-sAra-samuchchayaH", file_split_level=1, omit_pattern=".*/00", out_path=os.path.join(out_path, "vaikuNTha-dIxitaH/prapanna-dharma-sAra-samuchchayaH"), metadata={"author": "वैकुण्ठ-दीक्षितः"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/mahAbhAratam/content/vyAsaH/goraxapura-pAThaH/hindy-anuvAdaH/12_shAntiparva/03_moxadharmaparva/335-351_nArAyaNIyam/347_hayashira-upAkhyAnam_abhinava-ranganAtha-TIkA", file_split_level=1, omit_pattern=".*/00", out_path=os.path.join(out_path, "abhinava-ranganAthaH/hayashira-upAkhyAnam_abhinava-ranganAtha-TIkA"), metadata={"author": "अभिनव-रङ्गनाथः"}, css_path=CSS_PATH, appendix=appendix_dg, detail_pattern_to_remove=r"मूलम्.*|.*परिष्कार्यम्.*", booklets=["a4"])
  ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/tattvam/venkaTa-nAtha-shAkhA/uttamUru-vIrarAghavaH/vaikhAnasa-vijayaH", file_split_level=1, out_path=os.path.join(out_path, "uttamUru-vIrarAghavaH/vaikhAnasa-vijayaH"), metadata={"author": "विश्वासः"}, css_path=CSS_PATH, appendix=appendix_dg, booklets=["a4"], detail_pattern_to_remove="", overwrite=".*epub.*")

  # ebook.make_all(source_dir="/home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content/prAyashchitta-prapatty-arhatA", file_split_level=1, out_path=os.path.join(out_path, "vishvAsaH/prAyashchitta-prapatty-arhatA"), metadata={"author": "विश्वासः"}, css_path=CSS_PATH, appendix=appendix_dg, booklets=["a4"], details_pattern_to_prefix="NONE", overwrite="epub")


if __name__ == '__main__':
  rAmAnujIyam()

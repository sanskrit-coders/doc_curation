"""Unit and integration tests for doc_curation.pdf.font_decoder."""

import os

import pytest

from doc_curation.pdf.font_decoder import (
  ExtractedLine,
  ExtractedSpan,
  PdfContentStreamExtractor,
  PdfFontExtractor,
  _REPH_SENTINEL,
  _VATTU_SENTINEL,
  build_opentype_devanagari_pua_map,
  decode_balaram_iast,
  decode_deva_supplemental,
  decode_devanagari_visual,
  decode_egrantamil,
  decode_latha_glyph_name,
  decode_tam_tamil,
  decode_transindic_combining,
  dedupe_overlapping_spans,
  detect_hidden_space_glyphs,
  find_system_font,
  fold_overprinted_latin_diacritics,
  merge_orphan_superscript_lines,
  merge_same_y_lines,
  normalize_font_family,
  reattach_walkman_chanakya_overprints,
  reorder_tamil_visual,
  strip_subset_prefix,
  unwrap_two_up_lines,
)

SANSKRIT2003_PATH = "/usr/share/fonts/sanskrit-fonts/ttf-devanagari/Sanskrit2003.ttf"
SAMPLE_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/pAncharAtram/bRhad-brahma-saMhitA.pdf"
LAKSHMI_PDF = "/media/vvasuki/vData/text/granthasangrahaH/kAvyam/shrIvaiShNavakRtam/done/Lakshmikavyam_Thesis_Merged.pdf"
VIJAYOLLASA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/mahAchAryaH/vijayollAsaH.pdf"
ADVAITA_VIDYA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/mahAchAryaH/advaita-vidyA-vijayaH.pdf"
AVATARA_2_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/vallabhAdi/puruShottamaH_avatAra-vAdAvalI/2.pdf"
GITA_SOPANA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/brAhmaH/sachchidAnandendraH/sa/gItA-shAstropadesha-sopAna-panktiH.pdf"
SAMPAT_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/ss-sampat-kumAraH_shrI-nAthamuniH-aShTAxara-mantrash-cha.pdf"
BHARGAVA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/rAmAnandinaH/rAmabhadraH/bhArgava-rAghavIyam.pdf"


def test_font_name_normalization():
  assert strip_subset_prefix("BCLJQA+Sanskrit2003") == "Sanskrit2003"
  assert strip_subset_prefix("Sanskrit2003") == "Sanskrit2003"
  assert normalize_font_family("BCLJQW+Sanskrit2003,Bold") == "Sanskrit2003"
  assert normalize_font_family("BCLJRD+Sanskrit2003,BoldItalic") == "Sanskrit2003"
  assert normalize_font_family("BCLJQS+SaiIndira,Bold") == "SaiIndira"


def test_decode_devanagari_visual_reordering():
  pua_map = {
    "\ue397": "श्र",
    "\ue0aa": "ञ्च",
    "\ue389": "त्र",
    "\ue303": _REPH_SENTINEL,
    "\ue301": _REPH_SENTINEL + "ं",
    "\ue45a": "े" + _REPH_SENTINEL,
    "\ue46c": "े" + _REPH_SENTINEL + "ं",
    "\ue2fb": _REPH_SENTINEL,
    "\ue2fc": _REPH_SENTINEL + "ं",
    "\ue302": _VATTU_SENTINEL,
    "\ue14a": "द्ब्र",
    "\ue289": "ह्म",
    "\ue24e": "ष्ट",
    "\ue122": "त्स",
    "\ue38b": "द्र",
    "\ue44c": "दू",
  }
  assert decode_devanagari_visual("\ue397ीपा\ue0aaरा\ue389े", pua_map) == "श्रीपाञ्चरात्रे"
  assert decode_devanagari_visual("बृह\ue14a\ue289संिहता", pua_map) == "बृहद्ब्रह्मसंहिता"
  assert decode_devanagari_visual("धम\ue301 धम\ue303िवदां", pua_map) == "धर्मं धर्मविदां"
  # Combined i-matra + post-cluster repha (Uniscribe style)
  assert decode_devanagari_visual("किह\ue2fbिचत्", pua_map) == "कर्हिचित्"
  assert decode_devanagari_visual("या\ue122ाि\ue24e\ue2fc", pua_map) == "यात्सार्ष्टिं"
  # Combined vowel + repha + anusvara
  assert decode_devanagari_visual("सव\ue46cि\ue38bय", pua_map) == "सर्वेंद्रिय"
  assert decode_devanagari_visual("मूत\ue45aः", pua_map) == "मूर्तेः"
  assert decode_devanagari_visual("मुिनशा\ue44c\ue303ल", pua_map) == "मुनिशार्दूल"
  # Combined pre-base i-matra + repha (HarfBuzz rzi style) and consecutive i-matras
  assert decode_devanagari_visual(f"अ\u093f{_REPH_SENTINEL}पत", None) == "अर्पित"
  assert decode_devanagari_visual(f"ि{_REPH_SENTINEL}ंषत", None) == "र्षिंत"
  assert decode_devanagari_visual("िविवधं", None) == "विविधं"
  assert decode_devanagari_visual("िविहतािन", None) == "विहितानि"
  # Standalone vattu
  assert decode_devanagari_visual("ट\ue302", pua_map) == "ट्र"


def test_decode_tam_tamil():
  assert decode_tam_tamil("‚ À¡ïºÃ¡òÃ ¬¸Á") == "ஸ்ரீ பாஞ்சராத்ர ஆகம"
  assert decode_tam_tamil("‚Á§¾Ã¡Á¡Ûƒ¡Â ¿Á:") == "ஸ்ரீமதேராமானுஜாய நம:"
  assert decode_tam_tamil("ÓýÛ¨Ã") == "முன்னுரை"
  assert decode_tam_tamil("«ÕÇ¢î ¦ºö¾ÀÊ") == "அருளிச் செய்தபடி"
  # Special TAM ா+ி -> ரி and ா+ீ -> ரீ, plus circumfix ொ/ோ/ௌ and 0xFE இ
  assert decode_tam_tamil("À¡¢ÁÇõ") == "பரிமளம்"
  assert decode_tam_tamil("Àò¡£¿¡Ã¡Â½") == "பத்ரீநாராயண"
  assert decode_tam_tamil("¦¸ª„£¾¸¢") == "கௌஷீதகி"
  assert decode_tam_tamil("þÕìÌõ") == "இருக்கும்"
  assert decode_tam_tamil("®§Ã¡Î") == "ஈரோடு"
  assert decode_tam_tamil("§¾ÃÆóà÷") == "தேரழந்தூர்"


def test_reorder_tamil_visual_and_egrantamil():
  assert reorder_tamil_visual("ேதா") == "தோ"
  assert reorder_tamil_visual("ைவ") == "வை"
  assert reorder_tamil_visual("ெகா") == "கொ"
  assert reorder_tamil_visual("ெகௗ") == "கௌ"
  emap = {"\ue16c": "ஷி", "\ue0e4": "ர்", "\ue131": "பு", "\ue0ea": "ஶ்", "\ue0de": "ப்"}
  assert decode_egrantamil("\ue16c\ue0e4\ue131வாசக\ue0eaஶ\ue0deேதா", emap) == "ஷிர்புவாசகஶ்ஶப்தோ"


def test_merge_same_y_lines():
  s1 = ExtractedSpan("F", 12.0, 0, "श्रीः", (72.0, 100.0, 95.0, 112.0))
  s2 = ExtractedSpan("F", 12.0, 0, "नमः", (110.0, 100.5, 140.0, 112.5))
  s3 = ExtractedSpan("F", 12.0, 0, "द्वितीयम्", (72.0, 130.0, 120.0, 142.0))
  l1 = ExtractedLine("श्रीः", s1.bbox, [s1])
  l2 = ExtractedLine("नमः", s2.bbox, [s2])
  l3 = ExtractedLine("द्वितीयम्", s3.bbox, [s3])
  merged = merge_same_y_lines([l2, l3, l1], y_tolerance=3.0)
  assert [m.text for m in merged] == ["श्रीः नमः", "द्वितीयम्"]


def test_unwrap_two_up_lines():
  s_left_1 = ExtractedSpan("F", 14.0, 0, "वाम-पृष्ठम्", (50.0, 40.0, 150.0, 54.0))
  s_left_2 = ExtractedSpan("F", 12.0, 0, "205", (180.0, 560.0, 200.0, 572.0))
  s_right_1 = ExtractedSpan("F", 14.0, 0, "दक्षिण-पृष्ठम्", (470.0, 40.0, 600.0, 54.0))
  s_right_2 = ExtractedSpan("F", 12.0, 0, "206", (610.0, 560.0, 630.0, 572.0))
  # Even when a single input line spans both halves, spans split cleanly across split_x
  mixed = ExtractedLine(
    "वाम-पृष्ठम्दक्षिण-पृष्ठम्",
    (50.0, 40.0, 600.0, 54.0),
    [s_left_1, s_right_1],
  )
  l_bot = ExtractedLine("205", s_left_2.bbox, [s_left_2])
  r_bot = ExtractedLine("206", s_right_2.bbox, [s_right_2])
  left, right = unwrap_two_up_lines([r_bot, mixed, l_bot], split_x=421.0, y_tolerance=4.0)
  assert [ln.text for ln in left] == ["वाम-पृष्ठम्", "205"]
  assert [ln.text for ln in right] == ["दक्षिण-पृष्ठम्", "206"]
  assert right[0].bbox[0] == pytest.approx(470.0 - 421.0)


def test_balaram_dedupe_orphan_superscript_and_new_decoders():
  assert decode_balaram_iast("Caëòamäruta Mahäcärya Viçiñöädvaita") == "Caṇḍamāruta Mahācārya Viśiṣṭādvaita"

  sp1 = ExtractedSpan("Times", 14.0, 0, "Critically Edited by", (100.0, 80.0, 220.0, 94.0))
  sp2 = ExtractedSpan("Times", 14.0, 0, "Critically Edited by", (101.0, 80.5, 221.0, 94.5))
  deduped = dedupe_overlapping_spans([ExtractedLine(sp1.text + sp2.text, sp1.bbox, [sp1, sp2])])
  assert [ln.text for ln in deduped] == ["Critically Edited by"]

  sup = ExtractedSpan("DV", 11.5, 0, "4", (150.0, 537.0, 156.0, 548.0))
  body_a = ExtractedSpan("DV", 18.0, 0, "किञ्चैवं ", (108.0, 540.5, 148.0, 558.5))
  body_b = ExtractedSpan("DV", 18.0, 0, "आत्मादेशः", (158.0, 540.5, 240.0, 558.5))
  merged = merge_orphan_superscript_lines([
    ExtractedLine("4", sup.bbox, [sup]),
    ExtractedLine("किञ्चैवं आत्मादेशः", (108.0, 540.5, 240.0, 558.5), [body_a, body_b]),
  ])
  assert len(merged) == 1
  assert [s.text for s in merged[0].spans] == ["किञ्चैवं ", "4", "आत्मादेशः"]

  ext = PdfFontExtractor("dummy.pdf")
  assert ext.decode_span_text(1, "EOZSTF+APS-DV-Stardust", "~~ vecees jeIeJeeÙe ~~") == "॥ नमो राघवाय ॥"
  assert ext.decode_span_text(1, "ZLDUMZ+Walkman-Chanakya905Normal", "iwQyksa osQ fy,") == "फूलों के लिए"
  assert ext.decode_span_text(1, "ABCDEF+Tamal", "Çré Rämänuja") == "Śrī Rāmānuja"
  assert ext.decode_span_text(1, "SD-TTSurekh", "B¹É ªÉnÊMÉíõ& GÖòrÎºiÉ¢öiªÉä´ÉÆ iÉÉo¶É") == "एष यदग्निः क्रुद्धस्तिष्ठत्येवं तादृश"
  assert ext.decode_span_text(1, "SD-TTSurekh-Normal", "o") == "द्ध"
  assert decode_transindic_combining(
    "Subhās¤itanīvī Anipun◊a Śārnƒgadhara Ham≈sa Vedārthasan≈graha vimƒśatyabde Āl˜vārs Āccān‰\x06 ōron‰\x06r\x06u gno¥Ôme¥"
  ) == "Subhāṣitanīvī Anipuṇa Śārṅgadhara Haṃsa Vedārthasaṅgraha viṃśatyabde Āḻvārs Āccāṉ ōroṉṟu gnōmē"
  assert decode_deva_supplemental("Y") == "ङ्म"
  assert decode_deva_supplemental("{") == "द्ग"
  assert decode_deva_supplemental("½") == "ह्ल"
  assert decode_deva_supplemental("Uú") == "ङ्क्ष"


@pytest.mark.skipif(not os.path.exists(SANSKRIT2003_PATH), reason="Sanskrit2003.ttf not installed")
def test_build_opentype_devanagari_pua_map_sanskrit2003():
  pytest.importorskip("fontTools")
  assert find_system_font("BCLJQA+Sanskrit2003") == SANSKRIT2003_PATH
  pmap = build_opentype_devanagari_pua_map(SANSKRIT2003_PATH)
  assert len(pmap) > 1000
  assert pmap["\ue397"] == "श्र"
  assert pmap["\ue0aa"] == "ञ्च"
  assert pmap["\ue389"] == "त्र"
  assert pmap["\ue303"] == _REPH_SENTINEL
  assert pmap["\ue301"] == _REPH_SENTINEL + "ं"
  assert decode_devanagari_visual("\ue397ीपा\ue0aaरा\ue389े", pmap) == "श्रीपाञ्चरात्रे"


@pytest.mark.skipif(
  not (os.path.exists(SANSKRIT2003_PATH) and os.path.exists(SAMPLE_PDF)),
  reason="Local Sanskrit2003.ttf or sample bRhad-brahma-saMhitA.pdf unavailable",
)
def test_extract_bRhad_brahma_saMhitA_sample_pages():
  pytest.importorskip("pymupdf")
  pytest.importorskip("pikepdf")
  ext = PdfFontExtractor(SAMPLE_PDF, merge_same_y_tolerance=3.0)
  p5 = ext.extract_text(start_page=5, end_page=5)
  assert "முன்னுரை" in p5
  assert "ஸ்ரீபாஞ்சராத்ர" in p5
  p15 = ext.extract_text(start_page=15, end_page=15)
  assert "प्रथमोऽध्यायः" in p15
  assert "ज्ञानानन्दस्वरूपाय कल्याणगुणराशये।" in p15
  p20 = ext.extract_text(start_page=20, end_page=20)
  assert "भविष्यसि कर्हिचित्।" in p20
  assert "धर्मं धर्मविदांश्रेष्ठ" in p20
  # Verify zero PUA leftovers on body pages 15..20
  body_sample = ext.extract_text(start_page=15, end_page=20)
  assert not any(0xE000 <= ord(c) <= 0xF8FF for c in body_sample)
  # Verify hidden space glyph detection catches Mangal / Latha
  hidden = detect_hidden_space_glyphs(SAMPLE_PDF)
  assert any("Mangal" in h.base_font for h in hidden)


@pytest.mark.skipif(
  not (os.path.exists(SANSKRIT2003_PATH) and os.path.exists(LAKSHMI_PDF)),
  reason="Local Sanskrit2003.ttf or Lakshmikavyam_Thesis_Merged.pdf unavailable",
)
def test_content_stream_extractor_lakshmikavyam():
  pytest.importorskip("pymupdf")
  pytest.importorskip("pikepdf")
  ext = PdfContentStreamExtractor(LAKSHMI_PDF)
  p15 = "\n".join(ln.text for _, lns in ext.extract_pages(15, 15) for ln in lns)
  assert "நுண்ஆய்வுத்தொகுப்பு" in p15
  assert "லக்ஷ்மீ" in p15
  p16_pages = ext.extract_pages(16, 16, format_superscript=lambda s: f"[^{s}]")
  p16 = "\n".join(ln.text for _, lns in p16_pages for ln in lns)
  assert "अथ" in p16 and "प्रथमस्सर्गः" in p16
  assert "अथअथ" not in p16  # fake-bold overprinting deduplicated
  assert "रङ्गेशयादर्शसुपर्णदारान् रुद्रां सुकीर्तिं च[^1] विभावयामः||" in p16
  assert "[^1]सुकीर्तिञ्च" in p16 or "[^1] सुकीर्तिञ्च" in p16
  p42 = "\n".join(ln.text for _, lns in ext.extract_pages(42, 42) for ln in lns)
  assert "चतुर्थस्सर्गः" in p42 and "चचचतुर्थ" not in p42
  p154 = "\n".join(ln.text for _, lns in ext.extract_pages(154, 154) for ln in lns)
  assert "सप्तदशस्सर्गः" in p154 and "सप्तसप्तदश" not in p154
  p251 = "\n".join(ln.text for _, lns in ext.extract_pages(251, 251) for ln in lns)
  assert "काञ्चीपुरीशः कमलप्रसूतेरुल्लासवानुत्तरवेदिमध्यात्|" in p251
  assert "பண்டரிபுரியில்" in p251


@pytest.mark.skipif(
  not (os.path.exists(VIJAYOLLASA_PDF) and os.path.exists(ADVAITA_VIDYA_PDF)),
  reason="Local DV-TTSurekh sample PDFs unavailable",
)
def test_extract_dv_tt_and_sd_tt_pdfs():
  pytest.importorskip("pymupdf")
  v_ext = PdfFontExtractor(VIJAYOLLASA_PDF)
  p11 = v_ext.extract_text(start_page=11, end_page=11)
  assert "श्रीपाञ्चरात्रागमस्य" in p11
  assert "श्रीपाराशर्यबादरायणवेदव्यासेन" in p11
  p60 = v_ext.extract_text(start_page=60, end_page=60)
  assert "अवतीर्णोंशभागेन" in p60

  # Verify cross-span DV-TTSurekh + SD-TTSurekh conjuncts on advaita-vidyA-vijayaH p. 45
  a_ext = PdfFontExtractor(ADVAITA_VIDYA_PDF)
  p45 = a_ext.extract_text(start_page=45, end_page=45)
  assert "कथञ्चित्" in p45
  assert "विशिष्ट" in p45
  assert "सुषुप्त्युत्क्रान्त्यो" in p45
  assert "परिष्वञ्जकः" in p45
  assert "राद्धान्तस्तु" in p45


@pytest.mark.skipif(
  not (os.path.exists(AVATARA_2_PDF) and os.path.exists(GITA_SOPANA_PDF)),
  reason="Local SHREE-DEV7 sample PDFs unavailable",
)
def test_extract_shree_dev7_pdfs():
  pytest.importorskip("pymupdf")
  a_ext = PdfFontExtractor(AVATARA_2_PDF)
  p1 = a_ext.extract_text(start_page=1, end_page=1)
  assert "गोस्वामि-श्रीपुरुषोत्तम-ग्रन्थमालायां" in p1
  g_ext = PdfFontExtractor(GITA_SOPANA_PDF)
  p1_g = g_ext.extract_text(start_page=1, end_page=1)
  assert "गीताशास्त्रोपदेशसोपानपङ्क्तिः" in p1_g
  p6_g = g_ext.extract_text(start_page=6, end_page=6)
  assert "यत्किञ्चित्" in p6_g
  p119_g = g_ext.extract_text(start_page=119, end_page=119)
  assert "तेजोंऽशसंभवम्" in p119_g


@pytest.mark.skipif(
  not os.path.exists(SAMPAT_PDF),
  reason="Local Nirmala UI Type0 sample PDF unavailable",
)
def test_content_stream_extractor_type0_nirmala_gsub():
  pytest.importorskip("pymupdf")
  pytest.importorskip("pikepdf")
  pytest.importorskip("fontTools")
  ext = PdfContentStreamExtractor(SAMPAT_PDF, dedup_fake_bold=False)
  p2 = "\n".join(ln.text for _, lns in ext.extract_pages(2, 2) for ln in lns)
  assert "अष्टाक्षरस्वरूपेण मुखेषु परिवर्तते ॥ इति" in p2
  assert "देवदानवगन्धर्व सिद्धविद्याधरादयः" in p2
  assert "प्रणमन्ति महात्मानं अष्टाक्षरविदं नरम्" in p2
  assert "किञ्चित्" in p2
  p3 = "\n".join(ln.text for _, lns in ext.extract_pages(3, 3) for ln in lns)
  assert "केवलं कर्म-ज्ञानम् भक्तिर्वा अवैदान्तिकानां अप्यस्ति" in p3


@pytest.mark.skipif(
  not (os.path.exists(SANSKRIT2003_PATH) and os.path.exists(BHARGAVA_PDF)),
  reason="Local Sanskrit2003.ttf or bhArgava-rAghavIyam.pdf unavailable",
)
def test_extract_bhargava_raghaviyam_min_char_gap_space():
  pytest.importorskip("pymupdf")
  ext = PdfFontExtractor(BHARGAVA_PDF, merge_same_y_tolerance=3.0, min_char_gap_space=2.0)
  p10 = ext.extract_text(start_page=10, end_page=10)
  assert "सीतारामयशोमञ्जुमुक्तामोदमुदं मुदे" in p10
  assert "रामौ गायन् स्मरन् रामौ रामभद्राह्वयो मुदा" in p10
  assert not any(0xE000 <= ord(c) <= 0xF8FF for c in p10)
  p189 = ext.extract_text(start_page=189, end_page=189)
  assert "कविसार्वभौमानां विद्वत्कुलचक्रवर्तिनां" in p189
  assert "जगद्गुरुश्रीरामभद्राचार्याणां चित्रकूटस्थ" in p189


@pytest.mark.skipif(
  not os.path.exists(AVATARA_2_PDF),
  reason="Local rotated/2-up Avatara-Vadavali Vol. 2 PDF unavailable",
)
def test_extract_rotated_and_two_up_avatara_pdf():
  pytest.importorskip("pymupdf")
  ext = PdfFontExtractor(AVATARA_2_PDF, merge_same_y_tolerance=4.0)
  lp2 = ext.extract_logical_pages(2, 2)
  assert len(lp2) == 1
  texts2 = [ln.text for ln in lp2[0][2]]
  assert texts2[0].strip() == "॥श्रीकृष्णाय नमः॥"
  assert any("सम्पादकीय" in t for t in texts2[:4])
  # Wide 842pt 2-up spread on p. 268 unwraps into printed pages 205 and 206
  lp268 = ext.extract_logical_pages(268, 268)
  assert len(lp268) == 2
  assert lp268[0][1] == 0 and lp268[1][1] == 1
  assert any("205" in ln.text for ln in lp268[0][2])
  assert any("प्रतिबिम्बवादः" in ln.text for ln in lp268[1][2])
  assert any("206" in ln.text for ln in lp268[1][2])


def test_content_stream_extractor_q_Q_restores_font_state(tmp_path):
  """Verify PDF ``q``/``Q`` saves and restores active font and size (ISO 32000-1)."""
  pikepdf = pytest.importorskip("pikepdf")
  pytest.importorskip("pymupdf")
  pdf_path = tmp_path / "q_Q_font_state.pdf"
  pdf = pikepdf.Pdf.new()
  f1 = pdf.make_indirect(pikepdf.Dictionary(Type=pikepdf.Name.Font, Subtype=pikepdf.Name.Type1, BaseFont=pikepdf.Name.Helvetica))
  f2 = pdf.make_indirect(pikepdf.Dictionary(Type=pikepdf.Name.Font, Subtype=pikepdf.Name.Type1, BaseFont=pikepdf.Name.Courier))
  stream = pikepdf.Stream(
    pdf,
    (
      b"BT\n"
      b"/F1 14 Tf\n"
      b"1 0 0 1 72 700 Tm\n"
      b"(Hello) Tj\n"
      b"q\n"
      b"/F2 8 Tf\n"
      b"1 0 0 1 110 704 Tm\n"
      b"(1) Tj\n"
      b"Q\n"
      b"1 0 0 1 120 700 Tm\n"
      b"(World) Tj\n"
      b"ET\n"
    ),
  )
  page = pikepdf.Dictionary(
    Type=pikepdf.Name.Page,
    MediaBox=pikepdf.Array([0, 0, 612, 792]),
    Resources=pikepdf.Dictionary(Font=pikepdf.Dictionary(F1=f1, F2=f2)),
    Contents=stream,
  )
  pdf.pages.append(pikepdf.Page(page))
  pdf.save(str(pdf_path))

  ext = PdfContentStreamExtractor(str(pdf_path))
  pages = ext.extract_pages(1, 1, format_superscript=lambda t: f"[^{t}]")
  assert len(pages) == 1
  _, lines = pages[0]
  assert len(lines) == 1
  spans = lines[0].spans
  assert [s.text for s in spans] == ["Hello", "1", "World"]
  assert spans[0].font_name == "Helvetica" and spans[0].size == 14.0
  assert spans[1].font_name == "Courier" and spans[1].size == 8.0 and spans[1].is_superscript
  assert spans[2].font_name == "Helvetica" and spans[2].size == 14.0
  assert "[^1]" in lines[0].text


def test_content_stream_extractor_median_baseline_superscripts(tmp_path):
  """Verify line-initial (9pt vs 14pt) and tight-dy (+2.2pt) raised digits are marked superscript."""
  pikepdf = pytest.importorskip("pikepdf")
  pytest.importorskip("pymupdf")
  pdf_path = tmp_path / "median_sup.pdf"
  pdf = pikepdf.Pdf.new()
  f1 = pdf.make_indirect(pikepdf.Dictionary(Type=pikepdf.Name.Font, Subtype=pikepdf.Name.Type1, BaseFont=pikepdf.Name.Helvetica))
  stream = pikepdf.Stream(
    pdf,
    (
      b"BT\n"
      b"/F1 9 Tf 1 0 0 1 72 703.4 Tm (1) Tj\n"
      b"/F1 14 Tf 1 0 0 1 80 700 Tm (Alpha ) Tj\n"
      b"/F1 9 Tf 1 0 0 1 130 702.2 Tm (2) Tj\n"
      b"/F1 14 Tf 1 0 0 1 138 700 Tm (Beta) Tj\n"
      b"ET\n"
    ),
  )
  page = pikepdf.Dictionary(
    Type=pikepdf.Name.Page,
    MediaBox=pikepdf.Array([0, 0, 612, 792]),
    Resources=pikepdf.Dictionary(Font=pikepdf.Dictionary(F1=f1)),
    Contents=stream,
  )
  pdf.pages.append(pikepdf.Page(page))
  pdf.save(str(pdf_path))

  ext = PdfContentStreamExtractor(str(pdf_path))
  _, lines = ext.extract_pages(1, 1, format_superscript=lambda t: f"[^{t}]")[0]
  assert len(lines) == 1
  assert "[^1]" in lines[0].text and "[^2]" in lines[0].text


YATIRAJA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/venkaTanAthaH/yatirAja-saptatiH_en_sadagopan.pdf"
SHATADUSHANI_NAMA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/venkaTanAthaH/shatadUShaNI/shata-dUShaNI-nAmAm.pdf"


@pytest.mark.skipif(
  not (os.path.exists(YATIRAJA_PDF) and os.path.exists(SHATADUSHANI_NAMA_PDF)),
  reason="Local Sanskrit98/Sanskrit99 sample PDFs unavailable",
)
def test_extract_sanskrit98_and_sanskrit99_pdfs():
  pytest.importorskip("pymupdf")
  y_ext = PdfFontExtractor(YATIRAJA_PDF)
  p29 = y_ext.extract_text(start_page=29, end_page=29)
  # Cross-span Sanskrit98 + Sanskrit99 merge on verse 70
  assert "कौमारिलोक्तिर्जगति गुरुमतं गौरवाद्दूरवान्तं" in p29
  assert "यतिराजसप्ततिर्नः" in p29

  s_ext = PdfFontExtractor(SHATADUSHANI_NAMA_PDF)
  p14 = s_ext.extract_text(start_page=14, end_page=14)
  assert "ओं शतदूषण्यपक्रान्तमायिदुर्वादिगर्वकाय नमः" in p14


def test_inai_and_mylai_sri_span_decoder():
  ext = PdfFontExtractor("dummy.pdf")
  assert ext.decode_span_text(1, "MDPOAO+InaiKathir", "£b»bµ\x97iß", flags=0) == "நாராயணனே"
  assert ext.decode_span_text(1, "MDPOAP+InaiKathir", "m", flags=4) == "ம்"
  assert ext.decode_span_text(1, "MDPOAO+InaiKathir", "m", flags=0) == "ஆ"
  assert ext.decode_span_text(1, "MEADGB+Mylai-Sri", "'", flags=4) == "எ"
  assert ext.decode_span_text(1, "MEADGB+Mylai-Sri", "ki", flags=4) == "கி"
  assert ext.decode_span_text(1, "MEADGB+Mylai-Sri", "cI", flags=4) == "சீ"
  assert ext.decode_span_text(1, "ABCDEE+Mylai-Sri-Regular", "!mEt ramaNjay nm@") == "ஸ்ரீமதே ராமாநுஜாய நம:"
  assert ext.decode_span_text(1, "MEADGB+Mylai-Sri", "'[f{mf") == "என்னும்"
  assert ext.decode_span_text(1, "MJCIAN+Adhawin-Tamil-Regular", "õÛ\u0308§Ôì½èÅ ©Óìª²Ý*") == "இந்திரனோடு பிரமன்*"
  assert ext.decode_span_text(1, "BNBBEO+Shusha", "EaI: SlaoYayamakcaËvait-") == "श्रीः श्लेषयमकचक्रवर्ति"
  assert ext.decode_span_text(1, "BNILED+SanskritNew4", "krIz pZyem prZzt< sma>") == "करीश पश्येम परश्शतं समाः"


@pytest.mark.skipif(
  not os.path.exists(YATIRAJA_PDF),
  reason="Local Yatiraja-saptati InaiKathir/InaiMathi sample PDF unavailable",
)
def test_extract_inai_tamil_from_yatiraja_pdf():
  pytest.importorskip("pymupdf")
  y_ext = PdfFontExtractor(YATIRAJA_PDF, merge_same_y_tolerance=3.5)
  p13 = y_ext.extract_text(start_page=13, end_page=13)
  assert "வாழி வ்யாக்யாமுத்திரக் கை" in p13
  p34 = y_ext.extract_text(start_page=34, end_page=34)
  assert "நாராயணனே பரதத்வம்" in p34
  assert "பெரியநம்பி திருவடிகளையே ஆச்ரயிப்பது" in p34
  p35 = y_ext.extract_text(start_page=35, end_page=35)
  assert "(எம்பெருமானாரோ?)" in p35
  p48 = y_ext.extract_text(start_page=48, end_page=48)
  assert "எத்தை தின்று எங்கே கிடக்கும்?" in p48
  p242 = y_ext.extract_text(start_page=242, end_page=242)
  assert "காரேய் கருணை" in p242
  assert "நேரே உறைவிடம் நான். வந்து நீ என்னை உய்த்தபின் உன்" in p242


NYASAVIDYA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/rAmAnujAchArya-shAstrI_nyAsavidyA_hi.pdf"
BNK_TEN_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/mAdhvaH/bnk-sharmA/ten-research-papers.pdf"


def test_chanakya_and_natraj_span_decoder():
  ext = PdfFontExtractor("dummy.pdf")
  assert ext.decode_span_text(1, "BAACMK+Chanakya", "SﬂÃ—Á‚h— üÊË◊ÊŸÁ◊ÃªÈáÊ÷Í◊Ê ∑§L§áÊÿÊ") == "स्वतःसिद्धः श्रीमानमितगुणभूमा करुणया"
  assert ext.decode_span_text(1, "NatrajMedium", "Ä‹\uf8ff‡Ê— »§‹\uf8ffŸ Á„U ¬ÈŸŸ¸ﬂÃÊ¢ ÁﬂœûÊ\uf8ff–") == "क्लेशः फलेन हि पुनर्नवतां विधत्ते।"
  # Ensure Walkman-Chanakya still routes to Walkman-Chanakya (not Summit Indica Chanakya)
  assert ext.decode_span_text(1, "ZLDUMZ+Walkman-Chanakya905Normal", "iwQyksa osQ fy,") == "फूलों के लिए"


def test_anu_telugu_span_decoder():
  fc = pytest.importorskip("indic_transliteration.font_converter")
  if not hasattr(fc, "decode_anu_telugu"):
    pytest.skip("requires indic_transliteration>=2.3.116")
  ext = PdfFontExtractor("dummy.pdf")
  assert ext._is_anu_telugu_font("CBNEOD+Priyaanka")
  assert ext._is_anu_telugu_font("NHONQK+PriyaankaBold")
  assert ext._is_anu_telugu_font("JYOXPF+AnupamaMedium")
  assert ext._is_anu_telugu_font("DBNWFK+Pudukottai")
  assert ext._is_anu_telugu_font("AGPEJK+GowthamiThin")
  assert ext._is_anu_telugu_font("MRROXD+AnupamaExtraBold")
  assert not ext._is_anu_telugu_font("CBNEOD+Helvetica")
  # Running head, sri-ligature + visarga, preposed ra-vattu conjunct.
  assert ext.decode_span_text(1, "CBNEOD+Priyaanka", "y˚<ës¡údü+Á>∑Vü≤eTT") == "వేదార్థసంగ్రహము"
  assert ext.decode_span_text(1, "NHONQK+PriyaankaBold", "l'") == "శ్రీః"
  assert ext.decode_span_text(1, "JYOXPF+AnupamaMedium", "Á>∑") == "గ్ర"
  # Post-vattu ai-stroke, triple-ra prefix, Pudukottai sorts glyphs.
  assert ext.decode_span_text(1, "CBNEOD+Priyaanka", "<Ó«Ì‘·") == "ద్వైత"
  assert ext.decode_span_text(1, "CBNEOD+Priyaanka", "Å<ëí") == "ద్ణ్రా"
  assert ext.decode_span_text(1, "DBNWFK+Pudukottai", "c") == "ఽ"
  assert ext.decode_span_text(1, "DBNWFK+Pudukottai", "w") == "ఴ"
  assert ext.decode_span_text(1, "AGPEJK+GowthamiThin", "düàè") == "స్మృ"


@pytest.mark.skipif(
  not (os.path.exists(NYASAVIDYA_PDF) and os.path.exists(BNK_TEN_PDF)),
  reason="Local Chanakya/Natraj sample PDFs unavailable",
)
def test_extract_chanakya_and_natraj_pdfs():
  pytest.importorskip("pymupdf")
  n_ext = PdfFontExtractor(NYASAVIDYA_PDF)
  p1 = n_ext.extract_text(start_page=1, end_page=1)
  assert "स्वतःसिद्धः श्रीमानमितगुणभूमा करुणया" in p1
  assert "तस्माद्ब्रह्मणो" in p1
  b_ext = PdfFontExtractor(BNK_TEN_PDF)
  p6 = b_ext.extract_text(start_page=6, end_page=6)
  assert "क्लेशः फलेन हि पुनर्नवतां विधत्ते।" in p6
  p7 = b_ext.extract_text(start_page=7, end_page=7)
  assert "जयतीर्थ" in p7 and "मध्वाचार्य" in p7


AZHAGAR_PDF = "/media/vvasuki/vData/text/granthasangrahaH/kAvyam/shrIvaiShNavakRtam/drAviDam/divya-kaviH/4000-divya-prabandham/shaThakopa/Azhagar Andhadhi.pdf"


@pytest.mark.skipif(
  not os.path.exists(AZHAGAR_PDF),
  reason="Local ArialUnicodeMS Tamil sample PDF unavailable",
)
def test_extract_arial_unicode_tamil_pdf():
  pytest.importorskip("pymupdf")
  ext = PdfFontExtractor(AZHAGAR_PDF, merge_same_y_tolerance=3.0)
  p15 = ext.extract_text(start_page=15, end_page=15)
  assert "சிறப்புப்பாயிரம்" in p15
  assert "முருகவிழ் தென்திரு மாலிருஞ் சோலை மலை முகுந்தற்கு" in p15
  assert "ஒருகவி கற்கினும் ஞானமும் வீடும் உதவிடுமே." in p15


def test_tscu_latha_pdf_and_overprinted_latin_diacritics():
  ext = PdfFontExtractor("dummy.pdf")
  assert ext.decode_span_text(1, "EZUGLF+TSCu_Paranar", "«Ãí¸Á¡¿¸ÃÁ÷ó¾¡§É.") == "அரங்கமாநகரமர்ந்தானே."
  assert ext.decode_span_text(1, "ABCDEF+Latha-Bold", "சிறப்© பாயிரம் எம்ெப¯மானார் ¢தி") == "சிறப்பு பாயிரம் எம்பெருமானார் துதி"

  # Geometric overprinted IAST diacritics (raised '-', raised '´', lowered '.') vs real period/hyphen
  chars = [
    ("S", (10.0, 20.0, 17.0, 32.0)),
    ("´", (11.0, 17.5, 15.0, 29.5)),
    ("a", (17.0, 20.0, 23.0, 32.0)),
    ("-", (18.0, 15.5, 22.0, 27.5)),
    ("s", (23.0, 20.0, 28.0, 32.0)),
    (".", (24.5, 22.0, 27.0, 34.0)),
    ("t", (28.0, 20.0, 32.0, 32.0)),
    ("a", (32.0, 20.0, 38.0, 32.0)),
    ("-", (39.0, 20.0, 43.0, 32.0)),  # normal hyphen (no x-overlap, dy=0)
    ("M", (43.0, 20.0, 51.0, 32.0)),
    (".", (52.0, 20.0, 55.0, 32.0)),  # normal period (no x-overlap, dy=0)
  ]
  assert fold_overprinted_latin_diacritics(chars) == "Śāṣta-M."
  # Arial Unicode MS Devanagari GIDs + space-normalized "Arial Unicode MS" + Kannada combining mark check
  assert ext.decode_span_text(1, "ABCDEF+Arial Unicode MS", "नमस्ते पᲱकालज्ञ िस\u1ccdैस्समाकीणर्ं") == "नमस्ते पञ्चकालज्ञ सिद्धैस्समाकीणर्ं"
  assert ext.decode_span_text(1, "ABCDEF+Arial Unicode MS", "பூᾏலை ெசய்ᾐ") == "பூணூலை செய்து"
  assert ext._is_combining_or_reph("\u0ccd", None) is True
  assert ext._is_combining_or_reph("\u0ccb", None) is True


def test_reattach_latex_floating_accents_vowel_macron_always_above():
  """LaTeX CMR macron ``¯`` over lowercase vowels must become U+0304 (ā), never U+0331 (a̱)."""
  from doc_curation.pdf.font_decoder import reattach_latex_floating_accents
  raw_dict = {
    "blocks": [
      {
        "type": 0,
        "lines": [
          {
            "spans": [
              {
                "font": "MPNCHA+CMR10",
                "size": 10.0,
                "chars": [
                  {"c": "M", "bbox": [10.0, 10.0, 18.0, 20.0], "origin": [10.0, 18.0]},
                  {"c": "a", "bbox": [18.0, 10.0, 24.0, 20.0], "origin": [18.0, 18.0]},
                  # Lowered ¯ (dy = 3.0 > 0.25 * 10.0) over lowercase vowel 'a' must still yield 'ā'
                  {"c": "¯", "bbox": [19.0, 13.0, 23.0, 16.0], "origin": [19.0, 18.0]},
                  {"c": "d", "bbox": [24.0, 10.0, 30.0, 20.0], "origin": [24.0, 18.0]},
                  {"c": "n", "bbox": [30.0, 10.0, 36.0, 20.0], "origin": [30.0, 18.0]},
                  # Underbar ¯ (dy = 3.0 > 0.25 * 10.0) on consonant 'n' still yields 'ṉ'
                  {"c": "¯", "bbox": [31.0, 13.0, 35.0, 16.0], "origin": [31.0, 18.0]},
                ],
              }
            ]
          }
        ],
      }
    ]
  }
  assert reattach_latex_floating_accents(raw_dict) == 2
  text = "".join(c["c"] for c in raw_dict["blocks"][0]["lines"][0]["spans"][0]["chars"])
  assert text == "Mādṉ"


def test_reattach_latex_floating_accents_ring_under_r_and_small_underdot():
  """Floating ring ``˚`` under ``r``/``R`` and 8pt baseline-shifted ``.`` under ``h`` fold cleanly."""
  from doc_curation.pdf.font_decoder import reattach_latex_floating_accents
  raw_dict = {
    "blocks": [
      {
        "type": 0,
        "lines": [
          {
            "spans": [
              {
                "font": "HGCEJM+TimesNRMT",
                "size": 7.98,
                "chars": [
                  {"c": "S", "bbox": [10.0, 10.0, 15.0, 18.0], "origin": [10.0, 16.0]},
                  {"c": "m", "bbox": [15.0, 10.0, 22.0, 18.0], "origin": [15.0, 16.0]},
                  {"c": "r", "bbox": [22.0, 10.0, 25.5, 18.0], "origin": [22.0, 16.0]},
                  {"c": "˚", "bbox": [22.0, 16.0, 25.0, 19.0], "origin": [22.0, 17.5]},
                  {"c": "t", "bbox": [25.5, 10.0, 28.0, 18.0], "origin": [25.5, 16.0]},
                  {"c": "i", "bbox": [28.0, 10.0, 30.0, 18.0], "origin": [28.0, 16.0]},
                  {"c": "h", "bbox": [34.0, 10.0, 39.0, 18.0], "origin": [34.0, 16.0]},
                  {"c": ".", "bbox": [35.3, 11.0, 37.5, 19.0], "origin": [35.3, 17.0]},
                ],
              }
            ]
          }
        ],
      }
    ]
  }
  assert reattach_latex_floating_accents(raw_dict) == 2
  text = "".join(c["c"] for c in raw_dict["blocks"][0]["lines"][0]["spans"][0]["chars"])
  assert text == "Smṛtiḥ"


def test_reattach_latex_floating_accents_italic_ring_prefers_r_over_v():
  """In italic ``vṛ``, slant can shift ``˚`` closer to ``v`` than ``r``; prefer ``r/R/l/L``."""
  from doc_curation.pdf.font_decoder import reattach_latex_floating_accents
  raw_dict = {
    "blocks": [
      {
        "type": 0,
        "lines": [
          {
            "spans": [
              {
                "font": "HGCEJN+TimesNRMT-Italic",
                "size": 10.2,
                "chars": [
                  {"c": "v", "bbox": [10.0, 10.0, 15.0, 20.0], "origin": [10.0, 18.0]},
                  {"c": "r", "bbox": [15.0, 10.0, 19.0, 20.0], "origin": [15.0, 18.0]},
                  {"c": "˚", "bbox": [12.5, 17.5, 15.5, 20.5], "origin": [12.5, 19.0]},
                  {"c": "t", "bbox": [19.0, 10.0, 22.0, 20.0], "origin": [19.0, 18.0]},
                  {"c": "t", "bbox": [22.0, 10.0, 25.0, 20.0], "origin": [22.0, 18.0]},
                  {"c": "i", "bbox": [25.0, 10.0, 28.0, 20.0], "origin": [25.0, 18.0]},
                ],
              }
            ]
          }
        ],
      }
    ]
  }
  assert reattach_latex_floating_accents(raw_dict) == 1
  text = "".join(c["c"] for c in raw_dict["blocks"][0]["lines"][0]["spans"][0]["chars"])
  assert text == "vṛtti"


def test_reattach_walkman_chanakya_overprints():
  raw = {
    "blocks": [
      {
        "type": 0,
        "lines": [
          {
            "spans": [
              {
                "font": "WalkmanChanakya901Bold",
                "bbox": (150.0, 130.9, 250.0, 145.9),
                "chars": [
                  {"c": "l", "bbox": (150.0, 130.9, 158.0, 145.9)},
                  {"c": "Ä", "bbox": (158.0, 130.9, 174.0, 145.9)},
                  {"c": "Y", "bbox": (174.0, 130.9, 182.0, 145.9)},
                  {"c": "i", "bbox": (182.0, 130.9, 190.0, 145.9)},
                ],
              }
            ]
          },
          {
            "spans": [
              {
                "font": "WalkmanChanakya901Bold",
                "bbox": (168.1, 132.4, 168.2, 147.4),
                "chars": [{"c": "ï", "bbox": (168.1, 132.4, 168.2, 147.4)}],
              }
            ]
          },
        ],
      }
    ]
  }
  assert reattach_walkman_chanakya_overprints(raw) == 1
  reattached = "".join(c["c"] for c in raw["blocks"][0]["lines"][0]["spans"][0]["chars"])
  assert reattached == "lÄïYi"
  assert raw["blocks"][0]["lines"][1]["spans"] == []
  ext = PdfFontExtractor("dummy.pdf")
  assert ext.decode_span_text(1, "WalkmanChanakya901Bold", reattached) == "सङ्कल्प"


ASHTAVAKRA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/rAmAnandinaH/rAmabhadraH/aShTAvakra-bhAShyam.pdf"


@pytest.mark.skipif(
  not os.path.exists(ASHTAVAKRA_PDF),
  reason="Local WalkmanChanakya901 sample PDF unavailable",
)
def test_extract_walkman_chanakya_overprints_pdf():
  pytest.importorskip("pymupdf")
  ext = PdfFontExtractor(ASHTAVAKRA_PDF, merge_same_y_tolerance=3.0)
  p129 = ext.extract_text(start_page=129, end_page=129)
  assert "सङ्कल्प सर्जना का बल है" in p129
  assert "ड्ढ" not in p129


def test_filter_diagonal_watermark_lines_preserves_midpoint_body_line():
  from doc_curation.pdf.font_decoder import (
    ExtractedLine,
    ExtractedSpan,
    filter_diagonal_watermark_lines,
    merge_same_y_lines,
  )

  # Diagonal watermark bbox spanning y=120..650 (midpoint y=385) overlapping a body line at y=378..392.
  wm_span = ExtractedSpan(
    font="Helvetica", size=24.0, flags=0,
    text="© Copyright 2011 Shri Tulsi Peeth",
    bbox=(80.0, 120.0, 500.0, 650.0),
  )
  body_span = ExtractedSpan(
    font="APS-DV-Stardust", size=18.0, flags=16,
    text="नमो राघवाय",
    bbox=(100.0, 378.0, 260.0, 392.0),
  )
  lines = [
    ExtractedLine(text=wm_span.text, bbox=wm_span.bbox, spans=[wm_span]),
    ExtractedLine(text=body_span.text, bbox=body_span.bbox, spans=[body_span]),
  ]
  filtered = filter_diagonal_watermark_lines(
    lines, max_line_height=80.0, watermark_substrings=("Copyright",)
  )
  merged = merge_same_y_lines(filtered, y_tolerance=3.5)
  assert [ln.text for ln in merged] == ["नमो राघवाय"]


def test_advtt_not_matched_as_dvtt_and_springer_overprint_dots():
  from doc_curation.pdf.font_decoder import fold_overprinted_latin_diacritics

  assert not PdfFontExtractor._is_dv_tt_font("XVDQWH+AdvTTc6ee16d2.I")
  assert PdfFontExtractor._is_dv_tt_font("ABCDEF+DV-TTSurekh-Normal")
  # Springer AdvTimes_new uses U+02D9 lowered (+5..+7pt) for underdot and unshifted for overdot ṅ.
  chars = [
    ("R", (10.0, 100.0, 16.0, 108.0)),
    ("a", (16.0, 100.0, 20.0, 108.0)),
    ("n", (20.0, 100.0, 25.0, 108.0)),
    ("˙", (21.5, 99.8, 23.5, 107.8)),
    ("g", (25.0, 100.0, 30.0, 108.0)),
    (" ", (30.0, 100.0, 33.0, 108.0)),
    ("V", (33.0, 100.0, 39.0, 108.0)),
    ("i", (39.0, 100.0, 41.0, 108.0)),
    ("s", (41.0, 100.0, 45.0, 108.0)),
    ("˙", (42.0, 106.0, 44.0, 114.0)),
    ("n", (45.0, 100.0, 50.0, 108.0)),
    ("˙", (46.5, 106.0, 48.5, 114.0)),
    ("u", (50.0, 100.0, 55.0, 108.0)),
  ]
  assert fold_overprinted_latin_diacritics(chars) == "Raṅg Viṣṇu"


def test_extract_rawdict_with_gap_spaces():
  from doc_curation.pdf.font_decoder import extract_rawdict_with_gap_spaces

  # Justified EB Garamond line with tight inter-word gaps (2.0pt > 0.14 * 10pt) and tight kerning (0.2pt)
  raw_dict = {
    "blocks": [
      {
        "type": 0,
        "lines": [
          {
            "spans": [
              {
                "font": "FGWOZZ+EBGaramond-Medium",
                "size": 10.0,
                "chars": [
                  {"c": "I", "bbox": (10.0, 20.0, 13.0, 30.0)},
                  {"c": "t", "bbox": (13.2, 20.0, 16.0, 30.0)},
                  # 2.0pt gap -> should insert space ("It is")
                  {"c": "i", "bbox": (18.0, 20.0, 20.5, 30.0)},
                  {"c": "s", "bbox": (20.7, 20.0, 24.5, 30.0)},
                  # 2.2pt gap -> should insert space ("It is wide")
                  {"c": "w", "bbox": (26.7, 20.0, 33.0, 30.0)},
                  {"c": "i", "bbox": (33.1, 20.0, 35.5, 30.0)},
                  {"c": "d", "bbox": (35.7, 20.0, 40.5, 30.0)},
                  {"c": "e", "bbox": (40.6, 20.0, 45.0, 30.0)},
                ],
              }
            ]
          }
        ],
      }
    ]
  }
  assert extract_rawdict_with_gap_spaces(raw_dict) == "It is wide"


def test_reattach_latex_floating_accents_springer_advp4c4e51_underdot():
  from doc_curation.pdf.font_decoder import reattach_latex_floating_accents

  # Springer AdvP4C4E51 ':' underdot on n/d + AdvPSMP1 'Æ' bullet vs real English colon in AdvPSTIM10-R
  raw_dict = {
    "blocks": [
      {
        "type": 0,
        "lines": [
          {
            "spans": [
              {
                "font": "AdvPSTIM10-R",
                "size": 10.0,
                "chars": [
                  {"c": "K", "bbox": (10.0, 20.0, 17.0, 30.0), "origin": (10.0, 28.0)},
                  {"c": "e", "bbox": (17.0, 20.0, 22.0, 30.0), "origin": (17.0, 28.0)},
                  {"c": "y", "bbox": (22.0, 20.0, 27.0, 30.0), "origin": (22.0, 28.0)},
                  {"c": ":", "bbox": (27.0, 20.0, 30.0, 30.0), "origin": (27.0, 28.0)},
                  {"c": " ", "bbox": (30.0, 20.0, 33.0, 30.0), "origin": (30.0, 28.0)},
                  {"c": "M", "bbox": (33.0, 20.0, 41.0, 30.0), "origin": (33.0, 28.0)},
                  {"c": "a", "bbox": (41.0, 20.0, 46.0, 30.0), "origin": (41.0, 28.0)},
                  {"c": "n", "bbox": (46.0, 20.0, 51.0, 30.0), "origin": (46.0, 28.0)},
                ],
              },
              {
                "font": "AdvP4C4E51",
                "size": 10.0,
                "chars": [{"c": ":", "bbox": (47.5, 22.0, 49.5, 32.0), "origin": (47.5, 30.0)}],
              },
              {
                "font": "AdvPSTIM10-R",
                "size": 10.0,
                "chars": [{"c": "d", "bbox": (51.0, 20.0, 56.0, 30.0), "origin": (51.0, 28.0)}],
              },
              {
                "font": "AdvP4C4E51",
                "size": 10.0,
                "chars": [{"c": ":", "bbox": (52.5, 22.0, 54.5, 32.0), "origin": (52.5, 30.0)}],
              },
              {
                "font": "AdvPSTIM10-R",
                "size": 10.0,
                "chars": [
                  {"c": "a", "bbox": (56.0, 20.0, 61.0, 30.0), "origin": (56.0, 28.0)},
                  {"c": "l", "bbox": (61.0, 20.0, 64.0, 30.0), "origin": (61.0, 28.0)},
                  {"c": "a", "bbox": (64.0, 20.0, 69.0, 30.0), "origin": (64.0, 28.0)},
                  {"c": " ", "bbox": (69.0, 20.0, 72.0, 30.0), "origin": (69.0, 28.0)},
                ],
              },
              {
                "font": "AdvPSMP1",
                "size": 10.0,
                "chars": [{"c": "Æ", "bbox": (72.0, 20.0, 76.0, 30.0), "origin": (72.0, 28.0)}],
              },
            ]
          }
        ],
      }
    ]
  }
  assert reattach_latex_floating_accents(raw_dict) == 2
  out = "".join(c["c"] for sp in raw_dict["blocks"][0]["lines"][0]["spans"] for c in sp["chars"])
  assert out == "Key: Maṇḍala ·"


def test_decode_indology_pua_diacritics():
  from doc_curation.pdf.font_decoder import decode_indology_pua_diacritics

  # Benke (TimesExtRoman / TimesNewRoman PUA combining underdots \uf01f..\uf02c)
  assert decode_indology_pua_diacritics("THE ŚŪDRĀCĀRAŚIROMAN\uf028I OF KR\uf028S\uf028N\uf028A ŚES\uf024A") == (
    "THE ŚŪDRĀCĀRAŚIROMAṆI OF KṚṢṆA ŚEṢA"
  )
  assert decode_indology_pua_diacritics("Anusvāra m\uf01f, Bhat\uf02ct\uf02ca, bhās\uf02cyas") == (
    "Anusvāra ṃ, Bhaṭṭa, bhāṣyas"
  )
  # Sarma (GandhariUnicode PUA vocalics + \uf020 space + \uf02a underdot)
  assert decode_indology_pua_diacritics("k\ue835\uf020k\ue807 Samrāt\uf02a Aflah\uf02a") == (
    "kṛ kḷ Samrāṭ Aflaḥ"
  )


def test_decode_neo_devanagari_and_extractor():
  from doc_curation.pdf.font_decoder import decode_neo_devanagari

  # Symbol-PUA 0xF020..0xF0FF (NeoNatraj / NeoYogesh)
  raw_pua = "".join(chr(0xF000 + b) for b in (
    0x4E, 0xFE, 0xE7, 0xC5, 0xAE, 0x9C, 0x72, 0xE7, 0x8C, 0x4E, 0xFE, 0xE7, 0x6C, 0x67, 0x3A
  ))
  assert decode_neo_devanagari(raw_pua) == "काश्यपज्ञानकाण्डः"
  # Short-i reordering, repha, and compound vowel/conjunct handling:
  # "तप का फल सिद्ध हुआ।"
  raw_hi = "".join(chr(0xF000 + b) for b in (
    0x6F, 0x9C, 0x20, 0x4E, 0xFE, 0xE7, 0x20, 0xA2, 0xFE, 0xC2, 0x20, 0x75, 0xCC, 0xF2, 0x20, 0xD2, 0xEC, 0x45, 0xE7, 0x40
  ))
  assert decode_neo_devanagari(raw_hi) == "तप का फल सिद्ध हुआ।"
  ext = PdfFontExtractor("dummy.pdf")
  assert ext.decode_span_text(1, "GAAAAA+NeoNatrajBold", raw_pua) == "काश्यपज्ञानकाण्डः"
  assert ext.decode_span_text(1, "FNTSBS+NeoYogeshMedium", raw_hi) == "तप का फल सिद्ध हुआ।"


KASHYAPA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/vaikhAnasaH/AgamaH/kAshyapaH_jNAnakANDaH.pdf"


@pytest.mark.skipif(
  not os.path.exists(KASHYAPA_PDF),
  reason="Local NeoNatraj sample PDF unavailable",
)
def test_extract_neo_natraj_kashyapa_pdf():
  pytest.importorskip("pymupdf")
  ext = PdfFontExtractor(KASHYAPA_PDF)
  p40 = ext.extract_text(start_page=40, end_page=40)
  assert "षडुत्तरशततमोऽध्यायः" in p40
  assert "अष्टाक्षरमहामन्त्रकल्पः" in p40
  assert not any(0xF020 <= ord(ch) <= 0xF0FF for ch in p40)


def test_decode_adobe_uni_glyph_name_and_type1_differences():
  from doc_curation.pdf.font_decoder import (
    _REPH_SENTINEL,
    _decode_adobe_uni_glyph_name,
    decode_devanagari_visual,
  )

  assert _decode_adobe_uni_glyph_name("uni0917094D0927") == "ग्ध"
  assert _decode_adobe_uni_glyph_name("uni0935094D.alt") == "व्"
  assert _decode_adobe_uni_glyph_name("uni093F.710") == "ि"
  assert _decode_adobe_uni_glyph_name("uni0930094D") == _REPH_SENTINEL
  assert _decode_adobe_uni_glyph_name("uni093F0930094D.950") == "ि" + _REPH_SENTINEL
  assert decode_devanagari_visual("द" + _decode_adobe_uni_glyph_name("uni093F0930094D.950")) == "र्दि"
  assert decode_devanagari_visual("त" + _decode_adobe_uni_glyph_name("uni0930094D") + "ु") == "र्तु"


PARAMUKHA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/vyAkaraNam/kRShNa-tAtAchAryaH_paramukha-chapeTikA_Natva-chandrikA.pdf"


@pytest.mark.skipif(
  not os.path.exists(PARAMUKHA_PDF),
  reason="Local AdobeDevanagari Type1 sample PDF unavailable",
)
def test_extract_adobe_devanagari_type1_paramukha_pdf():
  pytest.importorskip("pymupdf")
  pytest.importorskip("pikepdf")
  from doc_curation.pdf.font_decoder import PdfContentStreamExtractor

  ext = PdfContentStreamExtractor(PARAMUKHA_PDF)
  pages = ext.extract_pages(start_page=1, end_page=1)
  p1 = "\n".join(ln.text for _, lines in pages for ln in lines)
  assert "सन्तानमाश्रये" in p1
  assert "करग्राह्यम्" in p1
  assert "अतितुङ्गादपि यस्मात्" in p1


def test_decode_south_asia_roman_and_extractor():
  from doc_curation.pdf.font_decoder import decode_south_asia_roman

  raw = "Marå†hå Bråhma~a pa~\x01itas Çivåj\uf0da dh¨¬apå†\uf0da \uf0fdi¬ak Alaμkåra ¸g Veda Ga\x02gådhar"
  assert decode_south_asia_roman(raw) == (
    "Marāṭhā Brāhmaṇa paṇḍitas Śivājī dhūḷapāṭī Ṭiḷak Alaṃkāra Ṛg Veda Gaṅgādhar"
  )
  ext = PdfFontExtractor("dummy.pdf")
  assert ext.decode_span_text(1, "CrsqqqQfkdrdQmfngwSouthAsiaRoman-Plain", raw) == (
    "Marāṭhā Brāhmaṇa paṇḍitas Śivājī dhūḷapāṭī Ṭiḷak Alaṃkāra Ṛg Veda Gaṅgādhar"
  )


def test_normalize_cup_oup_diacritics_and_floating_macron():
  from doc_curation.pdf.font_decoder import (
    normalize_cup_oup_diacritics,
    reattach_latex_floating_accents,
  )

  raw_txt = "Banzan (\uf731\uf736\uf731\uf739–\uf731\uf736\uf739\uf731) Ro¯nin To¯ju Chıˉn Maˉs S´ raˉddha"
  assert normalize_cup_oup_diacritics(raw_txt) == (
    "Banzan (1619–1691) Rōnin Tōju Chīn Mās Śrāddha"
  )
  raw_dict = {
    "blocks": [
      {
        "type": 0,
        "lines": [
          {
            "spans": [
              {
                "font": "TimesNewRomanPS-ItalicMT",
                "size": 10.0,
                "chars": [
                  {"c": "C", "bbox": (10.0, 20.0, 17.0, 30.0), "origin": (10.0, 28.0)},
                  {"c": "h", "bbox": (17.0, 20.0, 22.0, 30.0), "origin": (17.0, 28.0)},
                  {"c": "ı", "bbox": (22.0, 20.0, 25.0, 30.0), "origin": (22.0, 28.0)},
                  {"c": "ˉ", "bbox": (22.2, 18.0, 25.2, 20.0), "origin": (22.2, 20.0)},
                  {"c": "n", "bbox": (25.0, 20.0, 30.0, 30.0), "origin": (25.0, 28.0)},
                ],
              }
            ]
          }
        ],
      }
    ]
  }
  assert reattach_latex_floating_accents(raw_dict) == 1
  out = "".join(c["c"] for c in raw_dict["blocks"][0]["lines"][0]["spans"][0]["chars"])
  assert out == "Chīn"


def test_xelatex_zero_width_reph_reordering_preserves_real_final_r():
  ext = PdfFontExtractor("dummy.pdf", min_char_gap_space=1.5)
  # Simulated XeLaTeX Sanskrit2003 span: 'वत' + zero-width 'र्' + 'येत्' ('वर्तयेत्')
  # followed by word-final full-width 'र्' in 'उभयोर्'.
  span_reph = {
    "chars": [
      {"c": "व", "bbox": (10.0, 0.0, 17.0, 12.0)},
      {"c": "त", "bbox": (17.0, 0.0, 24.0, 12.0)},
      {"c": "र", "bbox": (25.0, 0.0, 25.0, 12.0)},
      {"c": "्", "bbox": (25.0, 0.0, 25.0, 12.0)},
      {"c": "य", "bbox": (24.1, 0.0, 32.0, 12.0)},
      {"c": "े", "bbox": (32.0, 0.0, 32.0, 12.0)},
      {"c": "त", "bbox": (32.1, 0.0, 39.0, 12.0)},
      {"c": "्", "bbox": (39.0, 0.0, 39.0, 12.0)},
    ]
  }
  raw = ext._extract_span_raw_text(span_reph, "Sanskrit2003")
  assert ext.decode_span_text(1, "Sanskrit2003", raw) == "वर्तयेत्"

  span_final_r = {
    "chars": [
      {"c": "य", "bbox": (10.0, 0.0, 16.0, 12.0)},
      {"c": "ो", "bbox": (16.0, 0.0, 18.5, 12.0)},
      {"c": "र", "bbox": (18.6, 0.0, 22.8, 12.0)},
      {"c": "्", "bbox": (22.8, 0.0, 22.8, 12.0)},
    ]
  }
  raw2 = ext._extract_span_raw_text(span_final_r, "Sanskrit2003")
  assert ext.decode_span_text(1, "Sanskrit2003", raw2) == "योर्"


DEVARAJA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/theses/devarAja-siddhAnta-chandrikA_sunIlaH.pdf"


@pytest.mark.skipif(
  not os.path.exists(DEVARAJA_PDF),
  reason="Local CIDFont+F3 Sanskrit2003 sample PDF unavailable",
)
def test_pdf_font_extractor_cidfont_embedded_sanskrit2003_pua():
  pytest.importorskip("pymupdf")
  pytest.importorskip("fontTools")
  from doc_curation.pdf.font_decoder import extract_pdf_text

  p31 = extract_pdf_text(DEVARAJA_PDF, start_page=31, end_page=31)
  assert "स्मृत्यादुपबृंहणेनैव" in p31
  assert "वेदाथ" in p31 or "वेदार्थज्ञानं" in p31
  assert not any(0xE000 <= ord(ch) <= 0xF8FF for ch in p31)


SHIVADHARMAMRTA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/shaivaH/sivadharma-project/02_shivadharmAmRta_essays.pdf"


@pytest.mark.skipif(
  not os.path.exists(SHIVADHARMAMRTA_PDF),
  reason="Local Sivadharmamrta essays PDF unavailable",
)
def test_build_missing_tounicode_glyf_maps_recovers_ebgaramond():
  pytest.importorskip("pikepdf")
  pytest.importorskip("fontTools")
  from doc_curation.pdf.font_decoder import build_missing_tounicode_glyf_maps

  maps = build_missing_tounicode_glyf_maps(SHIVADHARMAMRTA_PDF)
  assert "EBGaramond-Regular" in maps and "EBGaramond-Italic" in maps
  assert maps["EBGaramond-Regular"].get("\u09f9") == " "
  assert maps["EBGaramond-Italic"].get("\u0949") == " "
  assert maps["EBGaramond-Regular"].get("b") == "T"
  assert maps["EBGaramond-Regular"].get("\\") == "Ś"
  assert maps["EBGaramond-Regular"].get("\u0320") == "ṣ"


SAIVA_UTOPIA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/shaivaH/sivadharma-project/11_saiva-utopia.pdf"


@pytest.mark.skipif(
  not os.path.exists(SAIVA_UTOPIA_PDF),
  reason="Local Saiva Utopia Velthuis-dvng PDF unavailable",
)
def test_content_stream_extractor_velthuis_dvng_pdf():
  pytest.importorskip("pymupdf")
  pytest.importorskip("pikepdf")
  from doc_curation.pdf.font_decoder import PdfContentStreamExtractor

  cse = PdfContentStreamExtractor(SAIVA_UTOPIA_PDF)
  pages = cse.extract_pages(start_page=80, end_page=80)
  text = "\n".join(ln.text for ln in pages[0][1])
  assert "एकादशोऽध्यायः" in text
  assert "त्रिसन्ध्यमर्चयेदीशमग्निकार्यं" in text
  assert "पूजयेच्छक्तितः" in text
  assert "असम्पूज्य शिवं" in text
  # Page 154 has a Form XObject that reuses /T1_0 with a different /Differences table;
  # page-level /Resources/Font must take precedence so commentary decodes cleanly.
  p154 = "\n".join(ln.text for ln in cse.extract_pages(start_page=154, end_page=154)[0][1])
  assert "]]" not in p154
  assert any(0x0900 <= ord(ch) <= 0x097F for ch in p154)


def test_dedupe_fake_bold_lines():
  from doc_curation.pdf.font_decoder import ExtractedLine, ExtractedSpan, dedupe_fake_bold_lines

  sp1 = ExtractedSpan("ArialUnicodeMS", 18.0, 0, "अवतारिका", (100.0, 312.0, 180.0, 330.0))
  sp2 = ExtractedSpan("ArialUnicodeMS", 18.0, 0, "अवतारिका", (100.4, 312.0, 180.4, 330.0))
  lines = [
    ExtractedLine(text="अवतारिका", bbox=sp1.bbox, spans=[sp1]),
    ExtractedLine(text="अवतारिका", bbox=sp2.bbox, spans=[sp2]),
  ]
  deduped = dedupe_fake_bold_lines(lines)
  assert [ln.text for ln in deduped] == ["अवतारिका"]


WITZEL_LOCALISATION_PDF = "/media/vvasuki/vData/text/granthasangrahaH/vedAH/witzel/localisation-of-vedic-texts-and-schools.pdf"


@pytest.mark.skipif(
  not os.path.exists(WITZEL_LOCALISATION_PDF),
  reason="Local Witzel MinionIndologist PDF unavailable",
)
def test_content_stream_extractor_minion_indologist_pdf():
  pytest.importorskip("pymupdf")
  pytest.importorskip("pikepdf")
  from doc_curation.pdf.font_decoder import PdfContentStreamExtractor

  cse = PdfContentStreamExtractor(WITZEL_LOCALISATION_PDF)
  pages = cse.extract_pages(start_page=1, end_page=3)
  txt = "\n".join(ln.text for _, lns in pages for ln in lns)
  assert "Śākhās" in txt
  assert "Gaṅgā" in txt
  assert "Himālaya" in txt


BHAISHMI_PDF = "/media/vvasuki/vData/text/granthasangrahaH/kAvyam/vallabhAdi/bhaiShmI-pariNaya-champUH.pdf"


@pytest.mark.skipif(
  not os.path.exists(BHAISHMI_PDF),
  reason="Local MacRoman SHREE-DEV-0701 PDF unavailable",
)
def test_pdf_font_extractor_macroman_shree_dev7():
  pytest.importorskip("pymupdf")
  pytest.importorskip("pikepdf")
  from doc_curation.pdf.font_decoder import PdfFontExtractor

  ext = PdfFontExtractor(BHAISHMI_PDF, merge_same_y_tolerance=3.0)
  p2 = ext.extract_text(start_page=2, end_page=2)
  p6 = ext.extract_text(start_page=6, end_page=6)
  p35 = ext.extract_text(start_page=35, end_page=35)
  assert "श्रीद्वारकानाथः" in p2
  assert "मण्डलम्" in p2
  assert "शृङ्खलान्तर्गता" in p2
  assert "भैष्मीपरिणयचम्पूः" in p6
  assert "रत्नखेटकृतिना" in p6
  assert "अस्माकं संस्कृत-प्रकाशनानि" in p35


PANINIYA_PRAVESHA_PDF = "/media/vvasuki/vData/text/granthasangrahaH/vyAkaraNam/ajita-sangrahaH/TEMOLAT/paniniya_pravesha_proofread_06b.pdf"
DUQUETTE_OUP_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/shaivaH/appayya-dIkShitaH_shaiva-sarvasvam.pdf"


@pytest.mark.skipif(
  not os.path.exists(PANINIYA_PRAVESHA_PDF),
  reason="Local ArialUnicodeMS rotated/cropped booklet PDF unavailable",
)
def test_content_stream_extractor_arial_unicode_rotated_cropped():
  pytest.importorskip("pymupdf")
  pytest.importorskip("pikepdf")
  from doc_curation.pdf.font_decoder import PdfContentStreamExtractor

  cse = PdfContentStreamExtractor(PANINIYA_PRAVESHA_PDF)
  pages = dict(cse.extract_pages(start_page=1, end_page=2))
  p1 = "\n".join(ln.text for ln in pages[1])
  p2 = "\n".join(ln.text for ln in pages[2])
  assert "पाणिनीयप्रवेशः" in p1
  assert "वागर्थाविव" not in p1
  assert "वागर्थाविव" in p2
  assert "व्याकरणं प्रोक्तं" in p2


@pytest.mark.skipif(
  not os.path.exists(DUQUETTE_OUP_PDF),
  reason="Local OUP TeXCMMaths overprint PDF unavailable",
)
def test_pdf_font_extractor_oup_tex_overprint_diacritics():
  pytest.importorskip("pymupdf")
  from doc_curation.pdf.font_decoder import PdfFontExtractor

  ext = PdfFontExtractor(DUQUETTE_OUP_PDF, merge_same_y_tolerance=3.5)
  p4 = ext.extract_text(start_page=4, end_page=4)
  p8 = ext.extract_text(start_page=8, end_page=8)
  p12 = ext.extract_text(start_page=12, end_page=12)
  p16 = ext.extract_text(start_page=16, end_page=16)
  assert "Appaya Dīkṣita" in p4
  assert "Śrīkaṇṭha" in p8
  assert "Śivakarṇāmṛta" in p8
  assert "Brahmamīmāṃsābhāṣya" in p8
  assert "Raṅgarājamakhin" in p12
  assert "Vaiṣṇava" in p16
  assert "Virūpākṣa" in p16


SANDERSON_SAIVA_AGE_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/shaivaH/sanderson/saiva-age.pdf"


@pytest.mark.skipif(
  not os.path.exists(SANDERSON_SAIVA_AGE_PDF),
  reason="Local Sanderson CenturySchL LaTeX PDF unavailable",
)
def test_pdf_font_extractor_latex_floating_accents():
  pytest.importorskip("pymupdf")
  from doc_curation.pdf.font_decoder import PdfFontExtractor

  ext = PdfFontExtractor(SANDERSON_SAIVA_AGE_PDF, merge_same_y_tolerance=3.0)
  p11 = ext.extract_text(start_page=11, end_page=11)
  p13 = ext.extract_text(start_page=13, end_page=13)
  assert "THE DOMINANCE OF ŚAIVISM" in p11
  assert "Vākāṭaka" in p11
  assert "Mālinīvijayavārtika" in p13


MAHOTSAVAVIDHI_OUP_PDF = "/media/vvasuki/vData/text/granthasangrahaH/kalpaH/shaivaH/done/aghorashivaH_mahotsava-vidhiH.pdf"


@pytest.mark.skipif(
  not os.path.exists(MAHOTSAVAVIDHI_OUP_PDF),
  reason="Local OUP AdvP Mahotsavavidhi PDF unavailable",
)
def test_pdf_font_extractor_oup_advp_floating_diacritics():
  pytest.importorskip("pymupdf")
  from doc_curation.pdf.font_decoder import PdfFontExtractor

  ext = PdfFontExtractor(MAHOTSAVAVIDHI_OUP_PDF, merge_same_y_tolerance=3.0)
  p7 = ext.extract_text(start_page=7, end_page=7)
  p74 = ext.extract_text(start_page=74, end_page=74)
  assert "Aghoraśiva" in p7
  assert "balidāna" in p7
  assert "Śaiva" in p7
  assert "Nakṣatras" in p74








def test_content_stream_extractor_winansi_latin1_fallback(tmp_path):
  """Verify single-byte fonts without ToUnicode fall back to Latin-1 (160..255) as well as WinAnsi/ASCII."""
  pikepdf = pytest.importorskip("pikepdf")
  pytest.importorskip("pymupdf")
  pdf_path = tmp_path / "winansi_latin1.pdf"
  pdf = pikepdf.Pdf.new()
  f1 = pdf.make_indirect(pikepdf.Dictionary(
    Type=pikepdf.Name.Font,
    Subtype=pikepdf.Name.Type1,
    BaseFont=pikepdf.Name.Helvetica,
    Encoding=pikepdf.Name.WinAnsiEncoding,
  ))
  stream = pikepdf.Stream(
    pdf,
    b"BT /F1 12 Tf 1 0 0 1 72 700 Tm (Vy\xe2kara\xf1a \x93test\x94 \xfc) Tj ET\n",
  )
  page = pikepdf.Dictionary(
    Type=pikepdf.Name.Page,
    MediaBox=pikepdf.Array([0, 0, 612, 792]),
    Resources=pikepdf.Dictionary(Font=pikepdf.Dictionary(F1=f1)),
    Contents=stream,
  )
  pdf.pages.append(pikepdf.Page(page))
  pdf.save(str(pdf_path))

  ext = PdfContentStreamExtractor(str(pdf_path))
  _, lines = ext.extract_pages(1, 1)[0]
  assert len(lines) == 1
  assert lines[0].text == "Vyâkaraña “test” ü"


MUNSI_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/nyAyaH/munsi_jayanta-on-sentence-meaning.pdf"


@pytest.mark.skipif(
  not (os.path.exists(MUNSI_PDF) and os.path.exists("/tmp/opencode/kokila.ttf")),
  reason="Local Munsi thesis PDF or Kokila reference font unavailable",
)
def test_content_stream_extractor_type0_deva_outline_without_gsub():
  pytest.importorskip("pymupdf")
  ext = PdfContentStreamExtractor(
    MUNSI_PDF,
    devanagari_reference_fonts=("/tmp/opencode/kokila.ttf", "/tmp/opencode/kokilab.ttf", "/tmp/opencode/kokilai.ttf"),
  )
  _, lines = ext.extract_pages(359, 359)[0]
  joined = "\n".join(l.text for l in lines)
  assert "वाक्यार्थचिन्ता" in joined
  assert "एवं पदार्थे निर्णीते वाक्यार्थश्चिन्त्यतेऽधुना।" in joined
  assert "तत्र विप्रतिपत्तिश्च बहुरूपा विपश्चिताम्॥" in joined
  _, bib_lines = ext.extract_pages(457, 457)[0]
  assert any("Vyâkaraṇa-Mahābhāshya" in l.text for l in bib_lines)


def test_tm_tt_bamini_vanavil_suntommy_and_anonymous_ps_detection():
  from doc_curation.pdf.font_decoder import detect_anonymous_legacy_font, is_anonymous_ps_font

  ext = PdfFontExtractor("dummy.pdf")
  assert ext.decode_span_text(1, "ABCDEF+TM-TTValluvarNormal", "c B[YkRô¬u") == "ஸ்ரீ ஆளவந்தாரின்"
  assert ext.decode_span_text(1, "Akarathi-Plain", "fy;g ]_j;uk; MFk;.") == "கல்ப ஸூத்ரம் ஆகும்."
  assert ext.decode_span_text(1, "divya", "bghUslf;fk;") == "பொருளடக்கம்"
  assert ext.decode_span_text(1, "LT-TM-Semparuthi", "$Ãâ ÞthÄ mUË¢ brŒj") == "ஸ்ரீநிதி ஸ்வாமி அருளிச் செய்த"
  assert ext.decode_span_text(1, "SunTommy", "ðô¡èÀ‹ âOò ðKè£óƒèÀ‹") == "பலன்களும் எளிய பரிகாரங்களும்"
  assert ext.decode_span_text(1, "TSCMylai", "Å¢§Ã¡¾¢»¡ÉòÐìÌõ") == "விரோதிஞானத்துக்கும்"
  assert ext.decode_span_text(1, "ABCDEE+SHREE-TAM-0802", "ö£õ¸ÍhUP® Az¯õ¯®") == "பொருளடக்கம் அத்யாயம்"

  # Anonymous PostScript TT* font auto-detection (positive + plain-English negative)
  assert is_anonymous_ps_font("TTE1328A90t00")
  assert is_anonymous_ps_font("ABCDEF+TT295t00")
  assert not is_anonymous_ps_font("TimesNewRomanPSMT")
  assert detect_anonymous_legacy_font("ïImte ramanujyay nm>.") == "sanskrit99"
  assert detect_anonymous_legacy_font("! tiRmziAcpira[f`Rqicfecyft") == "mylai_sri"
  assert detect_anonymous_legacy_font("Å¢§Ã¡¾¢»¡ÉòÐìÌõ, ôÃ¡÷ò¾¨ÉìÌõ, ÀÃÁ À¡¸Å¾") == "tscii"
  assert detect_anonymous_legacy_font("ðô¡èÀ‹ âOò ðKè£óƒèÀ‹ èEˆ¶ ðô¡õöƒAòõ˜") == "suntommy"
  assert detect_anonymous_legacy_font("Table of Contents: Introduction to Sri Lakshmi Sahasram") is None

  # Standalone decode_span_text auto-decodes anonymous TT* spans and leaves English untouched
  assert ext.decode_span_text(1, "TTE1328A90t00", "ïImte ramanujyay nm>.") == "श्रीमते रामानुजयाय नमः॥"
  assert ext.decode_span_text(1, "TTE12A6400t00", "Table of Contents: Introduction to Sri Lakshmi Sahasram") == (
    "Table of Contents: Introduction to Sri Lakshmi Sahasram"
  )


HAYAGRIVA_VIMSATI_PDF = "/media/vvasuki/vData/text/granthasangrahaH/kAvyam/shrIvaiShNavakRtam/varadAchAri-shaThakopaH/villur-nadadur-karunakarachar-swamy_hayagriva-vimsati_ta.pdf"
CHATUSLOKI_NS_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/sadagopan_org/nelvoy-svAmI_chatusloki-ns_ta.pdf"
NAKSHATRAS_PDF = "/media/vvasuki/vData/text/granthasangrahaH/itihAsaH/india/vaiShNava/shrIvaiShNavam/sadagopan_org/nvra-raja_significance-of-nakshatras.pdf"
AM017_PDF = "/media/vvasuki/vData/text/granthasangrahaH/kAvyam/shrIvaiShNavakRtam/venkaTAdhvarI/laxmI-sahasram_sadagopan/17_nama-vaibhava-stabakam.pdf"


@pytest.mark.skipif(
  not all(os.path.exists(p) for p in (HAYAGRIVA_VIMSATI_PDF, CHATUSLOKI_NS_PDF, NAKSHATRAS_PDF, AM017_PDF)),
  reason="Local Sadagopan.org legacy Tamil/PostScript sample PDFs unavailable",
)
def test_extract_promoted_tamil_and_anonymous_ps_pdfs():
  pytest.importorskip("pymupdf")
  hv = PdfFontExtractor(HAYAGRIVA_VIMSATI_PDF).extract_text(start_page=3, end_page=6)
  assert "ஸ்ரீநிதி ஸ்வாமி அருளிச் செய்த" in hv
  assert "கருணாகராசார்யனுடைய விளக்கவுரையுடன்" in hv

  cs = PdfFontExtractor(CHATUSLOKI_NS_PDF).extract_text(start_page=3, end_page=3)
  assert "ஸ்ரீ ஆளவந்தாரின்" in cs
  assert "அதைத் தழுவிய தமிழ் விளக்கமும்" in cs

  nk = PdfFontExtractor(NAKSHATRAS_PDF).extract_text(start_page=53, end_page=53)
  assert "விக்ருதி" in nk
  assert "வருஷ பலன்" in nk
  assert "பலன்களும் எளிய பரிகாரங்களும்" in nk

  am = PdfFontExtractor(AM017_PDF).extract_text(start_page=4, end_page=5)
  assert "श्रीमते" in am
  assert "यष्टुं तुष्टिर्न ग्रहांस्तानतस्त्वां" in am
  assert "Oh PadhmAsani!" in am


SHARANAGATI_218_PDF = "/media/vvasuki/vData/text/granthasangrahaH/AgamaH/vaiShNavaH/shrIvaiShNavaH/sharaNAgati-mImAMsA_22_hi.pdf"
PARIJATA_698_PDF = "/media/vvasuki/vData/text/granthasangrahaH/kAvyam/shrIvaiShNavakRtam/kumAra-tAtAchAryaH_pArijAta-nATakam_study_en.pdf"


@pytest.mark.skipif(
  not all(os.path.exists(p) for p in (SHARANAGATI_218_PDF, PARIJATA_698_PDF)),
  reason="Local Granthamala sample PDFs unavailable",
)
def test_shree_dev7_218_and_arial_unicode_shree_tam_698():
  pytest.importorskip("pymupdf")
  from doc_curation.pdf.font_decoder import PdfContentStreamExtractor

  s218_p13 = PdfFontExtractor(SHARANAGATI_218_PDF).extract_text(start_page=13, end_page=13)
  assert "गड्ढे" in s218_p13
  s218_p27 = PdfFontExtractor(SHARANAGATI_218_PDF).extract_text(start_page=27, end_page=27)
  assert "कर्म," in s218_p27
  assert "बड़ा" in s218_p27
  assert "सुनने" in s218_p27
  assert "देता हूँ" in s218_p27
  s218_p36 = PdfFontExtractor(SHARANAGATI_218_PDF).extract_text(start_page=36, end_page=36)
  assert "लड्डू" in s218_p36
  s218_p253 = PdfFontExtractor(SHARANAGATI_218_PDF).extract_text(start_page=253, end_page=253)
  assert "इन्फ्लेञ्जा" in s218_p253
  s218_p388 = PdfFontExtractor(SHARANAGATI_218_PDF).extract_text(start_page=388, end_page=388)
  assert "ह्रस्व" in s218_p388

  cext = PdfContentStreamExtractor(PARIJATA_698_PDF)
  pages = {pno: "\n".join(r.text for r in rows) for pno, rows in cext.extract_pages(start_page=3, end_page=4)}
  assert "நன்றியுரை" in pages[3]
  assert "பெரிதும்" in pages[3]
  assert "பொருளடக்கம்" in pages[4]
  p13 = "\n".join(r.text for _, rows in cext.extract_pages(start_page=13, end_page=13) for r in rows)
  assert "அஶ்வகோஷரால்" in p13
  p104 = "\n".join(r.text for _, rows in cext.extract_pages(start_page=104, end_page=104) for r in rows)
  assert "(ஶிஶுபாலன்)" in p104


DIVYA_DESHAM_964_PDF = "/media/vvasuki/vData/text/granthasangrahaH/itihAsaH/india/vaiShNava/shrIvaiShNavam/divya-desham.pdf"


@pytest.mark.skipif(not os.path.exists(DIVYA_DESHAM_964_PDF), reason="Local divya-desham.pdf unavailable")
def test_divya_desham_964_no_latex_diacritic_mangling():
  pytest.importorskip("pymupdf")
  txt = PdfFontExtractor(DIVYA_DESHAM_964_PDF).extract_text(start_page=1, end_page=10)
  assert "திவ்ய தேஸங்களின்" in txt
  assert not any(c in txt for c in ("\u0308", "\u0304", "\u0301", "Ǽ", "ȭ", "ṏ", "ố"))


















"""Unit tests for ``doc_curation.md.content_processor.commentary.cross_verse_dedup``."""

from doc_curation.md.content_processor.commentary import cross_verse_dedup as cvd


def test_parse_details_spans_stack_based_nested():
  text = (
    "+++\ntitle = \"v1\"\n+++\n\n"
    "<details open><summary>विश्वास-प्रस्तुतिः</summary>\n\n"
    "श्लोकः १ ॥\n"
    "</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>शङ्करः</summary>\n\n"
    "भाष्यम् अत्र।\n"
    "<details><summary>आनन्दगिरिः</summary>\n\n"
    "टीका अत्र।\n"
    "</details>\n"
    "</details>\n"
    "</details>\n"
  )
  spans = cvd.parse_details_spans(text)
  assert [(d, title) for d, title, _, _ in spans] == [
    (0, "विश्वास-प्रस्तुतिः"),
    (0, "सर्वाष् टीकाः"),
    (1, "शङ्करः"),
    (2, "आनन्दगिरिः"),
  ]
  for _, _, s, e in spans:
    assert text[s:e].startswith("<details")
    assert text[s:e].endswith("</details>")


def test_is_no_commentary_stub_positive_and_negative():
  positives = [
    "No commentary.",
    "*no commentary*",
    "Sri Anandagiri did not comment on this sloka.",
    "1.2 Sri Jayatirtha did not comment.",
    "No such translation is available.",
    "There is no such translation.",
    "No translation.",
    "MISSING",
    "**Sanskrit Commentary By Sri Madhvacharya**\n\n2.4 No commentary.",
    "Translation starts from verse 11.",
    "नोथिन्ग् ॥१४॥",
    "नोने।",
    "नो चोम्मेन्त्",
    "॥9.21॥***व्याख्या--***",
  ]
  for body in positives:
    assert cvd.is_no_commentary_stub(body), f"Expected stub: {body!r}"

  negatives = [
    "",
    "Here the verb is supplied when the noun is missing from the clause.",
    "Although there is no commentary on this word in the older gloss, the meaning is explained below.",
    "No commentary is needed here because the literal meaning of the verse is completely clear.",
    "अत्र कर्मयोगस्य महिमा विस्तरेण प्रतिपादितः अस्ति।",
  ]
  for body in negatives:
    assert not cvd.is_no_commentary_stub(body), f"False stub match: {body!r}"


def test_format_and_parse_verse_redirect():
  assert cvd.format_verse_redirect(19) == "[[१९-तमस्य व्याख्या दृश्या।]]"
  assert cvd.parse_verse_redirect("[[१९-तमस्य व्याख्या दृश्या।]]") == 19
  assert cvd.parse_verse_redirect("See Comment under 2.15") == 15
  assert cvd.parse_verse_redirect("See Coment under 1.4") == 4
  assert cvd.parse_verse_redirect("१९-तमस्य टीका दृश्या।") == 19
  assert cvd.parse_verse_redirect("१.७ इत्यत्र दृश्यताम्") == 7
  assert cvd.parse_verse_redirect("अन्तिमश्लोकव्याख्या दृश्या।", max_verse=42) == 42
  assert cvd.parse_verse_redirect("अन्तिमश्लोकव्याख्या दृश्या।") == -1
  assert cvd.parse_verse_redirect("This verse explains karma yoga in detail.") is None


def test_strip_no_commentary_stubs_preserves_prose_and_collapses_empty_wrappers():
  text = (
    "+++\ntitle = \"v1\"\n+++\n\n"
    "<details><summary>विश्वास-टिप्पनी</summary>\n\n"
    "MISSING\n"
    "</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>AuthorStubA</summary>\n\n"
    "No commentary.\n"
    "</details>\n\n"
    "<details><summary>AuthorStubB</summary>\n\n"
    "नोथिन्ग् ॥१२॥\n"
    "</details>\n"
    "</details>\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    "<details><summary>RealAuthor</summary>\n\n"
    "The verb is understood even when the noun is missing in Sanskrit syntax; there is no commentary problem here.\n"
    "</details>\n\n"
    "<details><summary>AnotherStub</summary>\n\n"
    "Sri Madhusudana did not comment on this sloka.\n"
    "</details>\n"
    "</details>\n"
  )
  cleaned, removed = cvd.strip_no_commentary_stubs(text)
  assert removed == 3
  assert cleaned.startswith("+++\ntitle = \"v1\"\n+++\n")
  # Excluded विश्वास-टिप्पनी is untouched
  assert "<summary>विश्वास-टिप्पनी</summary>" in cleaned
  # First सर्वाष् टीकाः became empty and collapsed cleanly
  assert cleaned.count("<summary>सर्वाष् टीकाः</summary>") == 1
  # Real prose containing "missing" and "no commentary" was preserved
  assert "when the noun is missing" in cleaned
  assert "<summary>RealAuthor</summary>" in cleaned
  assert "AuthorStubA" not in cleaned
  assert "AuthorStubB" not in cleaned
  assert "AnotherStub" not in cleaned
  assert cvd.parse_details_spans(cleaned)

  # Idempotent second pass
  cleaned2, removed2 = cvd.strip_no_commentary_stubs(cleaned)
  assert removed2 == 0
  assert cleaned2 == cleaned


def test_deduplicate_chapter_commentaries_and_idempotency():
  long_gloss_a = (
    "अत्र भगवान् कर्म-योगस्य स्वरूपं सम्यग् वर्णयति यतो हि कर्म-त्यागः केवलं बाह्य-चेष्टया न सिध्यति।"
  )
  long_gloss_b = (
    "Here the Lord explains that mere abstention from action does not lead to perfection without inner detachment."
  )
  sub_gloss = (
    "अयं वेदान्तदेशिक-कृत-तात्पर्यचन्द्रिका-ग्रन्थः श्लोक-तात्पर्यं विशदयति सर्वथा।"
  )
  composite_block = (
    "<details><summary>रामानुजः</summary>\n\n"
    "रामानुज-भाष्यस्य मुख्य-वाक्यम् अत्र प्रदर्श्यते दीर्घम् एव।\n\n"
    "<details><summary>सर्वाष् टीकाः</summary>\n\n"
    f"<details><summary>वेदान्तदेशिकः</summary>\n\n{sub_gloss}\n</details>\n"
    "</details>\n"
    "</details>"
  )
  chapter = {
    1: (
      "+++\ntitle = \"01\"\n+++\n\n"
      "<details><summary>विश्वास-टिप्पनी</summary>\n\n"
      "Same long editor note across verses that must never be deduplicated by cross-verse dedup.\n"
      "</details>\n\n"
      f"<details><summary>शङ्करः</summary>\n\n॥१.१॥ {long_gloss_a}\n</details>\n\n"
      f"<details><summary>गम्भीरानन्दः (En)</summary>\n\n{long_gloss_b}\n</details>\n\n"
      f"{composite_block}\n"
    ),
    2: (
      "+++\ntitle = \"02\"\n+++\n\n"
      "<details><summary>विश्वास-टिप्पनी</summary>\n\n"
      "Same long editor note across verses that must never be deduplicated by cross-verse dedup.\n"
      "</details>\n\n"
      f"<details><summary>शङ्करः</summary>\n\n॥१.२॥ {long_gloss_a}\n</details>\n\n"
      f"<details><summary>गम्भीरानन्दः (En)</summary>\n\n{long_gloss_b}\n</details>\n\n"
      f"<details><summary>वेदान्तदेशिकः</summary>\n\n{sub_gloss}\n</details>\n"
    ),
    3: (
      "+++\ntitle = \"03\"\n+++\n\n"
      "<details><summary>शङ्करः</summary>\n\n[[२-तमस्य व्याख्या दृश्या।]]\n</details>\n"
    ),
  }

  deduped, stats = cvd.deduplicate_chapter_commentaries(
    chapter,
    exclude_titles=("विश्वास-टिप्पनी",),
    non_top_level_titles=("वेदान्तदेशिकः",),
    canonical_strategy="first",
  )

  # Original dict not mutated
  assert "[[१-तमस्य व्याख्या दृश्या।]]" not in chapter[2]
  assert stats["duplicates_redirected"] == 2
  assert stats["non_top_level_removed"] == 1
  assert stats["chained_redirects_fixed"] == 1

  # Verse 1 retains canonical commentaries and composite nested block
  assert long_gloss_a in deduped[1]
  assert long_gloss_b in deduped[1]
  assert "<summary>रामानुजः</summary>" in deduped[1]
  assert "<summary>वेदान्तदेशिकः</summary>" in deduped[1]

  # Verse 2 duplicates replaced with canonical redirects; non-top-level removed without redirect
  assert "<details><summary>शङ्करः</summary>\n\n[[१-तमस्य व्याख्या दृश्या।]]\n</details>" in deduped[2]
  assert "<details><summary>गम्भीरानन्दः (En)</summary>\n\n[[१-तमस्य व्याख्या दृश्या।]]\n</details>" in deduped[2]
  assert "वेदान्तदेशिकः" not in deduped[2]
  # Excluded विश्वास-टिप्पनी preserved untouched on both verses
  assert "Same long editor note" in deduped[1]
  assert "Same long editor note" in deduped[2]

  # Chained redirect on verse 3 (3 -> 2 -> 1) resolved directly to verse 1
  assert "<details><summary>शङ्करः</summary>\n\n[[१-तमस्य व्याख्या दृश्या।]]\n</details>" in deduped[3]

  # Verification passes cleanly on deduplicated output
  ver = cvd.verify_chapter_commentaries(deduped)
  assert ver["ok"], ver

  # Idempotency on second run
  deduped2, stats2 = cvd.deduplicate_chapter_commentaries(
    deduped,
    exclude_titles=("विश्वास-टिप्पनी",),
    non_top_level_titles=("वेदान्तदेशिकः",),
    canonical_strategy="first",
  )
  assert deduped2 == deduped
  assert stats2["files_modified"] == 0
  assert stats2["duplicates_redirected"] == 0
  assert stats2["non_top_level_removed"] == 0
  assert stats2["chained_redirects_fixed"] == 0


def test_deduplicate_canonical_strategies_and_sarva_wrapper():
  short_text = (
    "अत्र श्लोके कर्मयोगः संक्षेपेण प्रतिपादितः वर्तते न तु विस्तरेण प्रतिपाद्यते "
    "यतो हि अनासक्तः कर्म कुर्वन् पुरुषः परं श्रेयः आप्नोति।"
  )
  rich_text = (
    short_text
    + " तथापि ज्ञान-निष्ठया सह समन्वयः अपि दर्शितः अस्ति विस्तरेण सर्वत्र भाष्यकारैः।"
  )
  # Note: prefix relationship makes (1, 2, 3) cluster together
  chapter_wrap = {
    1: (
      "<details><summary>सर्वाष् टीकाः</summary>\n\n"
      f"<details><summary>टीकाकारः</summary>\n\n{short_text}\n</details>\n"
      "</details>\n"
    ),
    2: (
      "<details><summary>सर्वाष् टीकाः</summary>\n\n"
      f"<details><summary>टीकाकारः</summary>\n\n{rich_text}\n</details>\n"
      "</details>\n"
    ),
    3: (
      "<details><summary>सर्वाष् टीकाः</summary>\n\n"
      f"<details><summary>टीकाकारः</summary>\n\n{short_text}\n</details>\n"
      "</details>\n"
    ),
    4: (
      "<details><summary>सर्वाष् टीकाः</summary>\n\n"
      "<details><summary>टीकाकारः</summary>\n\nSee Comment under 1.3\n</details>\n"
      "</details>\n"
    ),
  }

  # Strategy: last -> verse 3 canonical, verse 4 unchained to 3
  res_last, _ = cvd.deduplicate_chapter_commentaries(chapter_wrap, canonical_strategy="last")
  assert short_text in res_last[3]
  assert "[[३-तमस्य व्याख्या दृश्या।]]" in res_last[1]
  assert "[[३-तमस्य व्याख्या दृश्या।]]" in res_last[2]
  assert cvd.verify_chapter_commentaries(res_last)["ok"]

  # Strategy: richest -> verse 2 canonical
  res_rich, _ = cvd.deduplicate_chapter_commentaries(chapter_wrap, canonical_strategy="richest")
  assert rich_text in res_rich[2]
  assert "[[२-तमस्य व्याख्या दृश्या।]]" in res_rich[1]
  assert "[[२-तमस्य व्याख्या दृश्या।]]" in res_rich[3]
  assert "[[२-तमस्य व्याख्या दृश्या।]]" in res_rich[4]
  assert cvd.verify_chapter_commentaries(res_rich)["ok"]

  # Strategy: verse_hint -> verse 3 is pointed to by verse 4's redirect!
  res_hint, _ = cvd.deduplicate_chapter_commentaries(chapter_wrap, canonical_strategy="verse_hint")
  assert short_text in res_hint[3]
  assert "[[३-तमस्य व्याख्या दृश्या।]]" in res_hint[1]
  assert "[[३-तमस्य व्याख्या दृश्या।]]" in res_hint[2]
  assert cvd.verify_chapter_commentaries(res_hint)["ok"]


def test_verify_chapter_commentaries_detects_all_failure_modes():
  dup_body = "This is a repeated commentary block exceeding forty characters in length."
  bad_chapter = {
    1: (
      "<details><summary>AuthorA</summary>\n\n"
      f"{dup_body}\n"
      "</details>\n\n"
      "<details><summary>AuthorStub</summary>\n\n"
      "No commentary.\n"
      "</details>\n"
    ),
    2: (
      "<details><summary>AuthorA</summary>\n\n"
      f"{dup_body}\n"
      "</details>\n\n"
      "<details><summary>Unclosed</summary>\n\nMissing close tag.\n"
    ),
    3: (
      # Broken: points to verse 99 (does not exist)
      "<details><summary>AuthorA</summary>\n\n[[९९-तमस्य व्याख्या दृश्या।]]\n</details>\n\n"
      # Broken: self-pointing redirect
      "<details><summary>AuthorSelf</summary>\n\n[[३-तमस्य व्याख्या दृश्या।]]\n</details>\n\n"
      # Broken: points to verse 1 where AuthorStub only had a stub
      "<details><summary>AuthorStub</summary>\n\n[[१-तमस्य व्याख्या दृश्या।]]\n</details>\n"
    ),
  }

  ver = cvd.verify_chapter_commentaries(bad_chapter)
  assert not ver["ok"]
  assert ver["unbalanced"] == [2]
  assert len(ver["stubs"]) == 1
  assert ver["stubs"][0]["verse"] == 1
  assert ver["stubs"][0]["author"] == "AuthorStub"
  assert len(ver["duplicates"]) == 1
  assert ver["duplicates"][0]["author"] == "AuthorA"
  assert ver["duplicates"][0]["verses"] == [1, 2]

  reasons = {(b["verse"], b["author"]): b["reason"] for b in ver["broken_redirects"]}
  assert reasons[(3, "AuthorA")] == "missing_target_verse"
  assert reasons[(3, "AuthorSelf")] == "self_redirect"
  assert reasons[(3, "AuthorStub")] == "no_real_author_commentary"


def test_verify_chapter_commentaries_enforces_intra_detail_headings():
  from doc_curation.md.content_processor.details.transformer import bold_detail_headings

  bad = {
    1: (
      '+++\ntitle = "01"\n+++\n\n'
      "<details><summary>शङ्करः</summary>\n\n"
      "### मङ्गलम्\n\n"
      "नारायणः परोऽव्यक्तात्।\n"
      "</details>\n"
    ),
  }
  ver = cvd.verify_chapter_commentaries(bad)
  assert not ver["ok"]
  assert len(ver["intra_detail_headings"]) == 1
  assert ver["intra_detail_headings"][0]["heading"] == "### मङ्गलम्"

  fixed = {1: bold_detail_headings(bad[1], suffix="", recursive=True)}
  ver_fixed = cvd.verify_chapter_commentaries(fixed)
  assert ver_fixed["ok"]
  assert ver_fixed["intra_detail_headings"] == []
  assert "**मङ्गलम्**" in fixed[1]

---
name: md-processing
description: Processes Markdown (md) files — bulk transforms, details blocks, footnotes, commentary, include directives, and file splitting — using md_curation toolkit. Use when Markdown files need structured content edits beyond simple text replacement.
---
Where appropriate, process Markdown with the `md_curation` toolkit (venv: `~/gitland/python_venv`; Rust core in `~/gitland/sanskrit-coders/md_curation/src`, Python package is a thin shell over `_core`).

**Fix toolkit shortcomings; don't work around them** (the general rule is in `AGENTS.md`).

- When a toolkit function mishandles the case at hand (wrong output, dropped content, mangled formatting), fix the function in `md_curation` source.
- Add a regression test in `tests/` (in `~/gitland/sanskrit-coders/md_curation`) and run the suite.
- Never paper over it with a one-off bypass script while leaving the bug for the next user.

## Editing content

### Handling `js_include` directives (`<div class="js_include" ...>`)

Parameters (`detailsPattern`, `newLevelForH1`, `includeTitle`, etc.), Hugo path resolution (`include.resolve_include_file_path`), refreshing prefills (`surgical_prefill_transitive` / `prefill_includes`) and `include.deinclude` are documented in the `website` skill.

#### Never hand-parse `js_include` directives

- **Never parse, strip, extract, serialize or validate `js_include` directives with ad-hoc code; reuse the `include` package.**
- Forbidden: `<div[^>]*js_include[^>]*>.*?</div>` and `<div\b` regexes.
- Forbidden: `.count("<div") == .count("</div>")` comparisons.
- Forbidden: hand-rolled `<div>`/`</div>` depth loops.
- Why: ad-hoc regexes truncate at inner `</div>` tags of nested prefilled `js_include` snapshots or nested plain `<div>`s.
- Why: they fail on multi-class attributes (`class="collapsed js_include"`), case, and attribute ordering.
- Why: count comparisons miss tag underflow (`</div><div>`).
- Always use `md_curation.content_processor.include` (and `details.common.get_js_include_spans`); the primitives are listed below.
- If a needed `include` primitive is missing or mishandles an edge case, see "Extending the `include` package" below.

#### `include` package primitives

- **Parsing, spans & attributes:**
  - `include.JsIncludeBlock`, `include.parse_js_includes(..., recursive=..., url_pattern=..., title_pattern=..., require_url=...)`, `include.get_js_include_spans`, `include.innermost_js_include`,
  - `include.is_js_include_open_tag`, `include.extract_include_url`, `include.parse_open_tag_attrs`, `include.format_open_tag`,
  - `include.get_tag_attr`, `include.set_tag_attr`, `include.set_collapsed_class`, `include.attrs_to_dict`,
  - `include.resolve_include_file_path`, `include.resolve_hugo_include_file_path`, `include.audit_includes`.
- **Tag balance** (replaces every `<div` vs `</div>` string/regex count): `include.has_balanced_divs`, `include.has_balanced_tags`, `include.check_tag_balance`.
- **Creating & serializing:** `include.Include(..., collapsed=..., unfilled=..., include_title=..., body=...).to_html_str()`, `include.vishvAsa_include_maker`, `include.static_include_path_maker`.
- **Transforming & stripping:**
  - `include.replace_js_includes`, `include.strip_js_includes`, `include.transform_include_lines`, `include.surgical_prefill_content`,
  - `include.surgical_prefill_includes`, `include.surgical_prefill_transitive`, `include.deinclude_content`, `include.deinclude`,
  - `include.fix_include_titles`, `include.audit_include_heading_levels`, `include.fix_include_heading_levels`, `details.common.transform_outside_spans`.

#### Extending the `include` package

- Extend the Rust core (`md_curation/src/content_processor/include/`) and its PyO3 bindings (`md_curation/python/src/lib.rs`).
- Add regression tests in `tests/include_test.py` (in `md_curation`).
- Do not write a one-off regex or loop.

#### `js_include` divs are atomic boundaries

- Never let a host-file `<details>` or heading scanner reach inside a `js_include` wrapper (use `skip_js_includes=True` in `details.common` / `section_helper`).
- Why: inner `<details><summary>मूलम्</summary>` / `###` headings inside prefilled `सर्वाष् टीकाः` includes would be misparsed or split across `</div>` tags.
- Exception: intentionally syncing an inline prose include (`includetitle="false"`).

#### Nested `js_include` inside `<details>`

- A top-level `<details>` (e.g. `भट्टभास्कर-टीका`, `विश्वास-प्रस्तुतिः`, or a recension-variant section like `आन्ध्रपाठे ऽधिकाः`) may itself contain inline `<div class="js_include">` quotes.
- Use `details.common.get_js_include_spans(content)` with `details.common.get_top_level_detail_spans(content, skip_js_includes=True)`, or `details.common.transform_outside_spans`.
- Keep top-level spans strictly disjoint, so emitting both never duplicates an include or unbalances `</details>`.

For cross-recension reuse, two-part static layout (`vishvAsa-prastutiH/` + `sarvASh_TIkAH/`), and deduplication rules, see the `commentary-translation` skill (and the `vedic` skill for cross-śākhā Vedic specifics).

### Details blocks

`md_curation.content_processor.details` has several nifty utilities; see its `common`, `model`, `maker`, `transformer`, `seeker` modules.

- Wrapping bare Sanskrit text into `विश्वास-प्रस्तुतिः` / `मूलम्` details blocks, or splitting coarse blocks into fine sense-unit blocks: `text-to-blocks` skill.
- Cluster anatomy, commentary/translation interleaving, and wrapping non-`विश्वास-प्रस्तुतिः` clusters into `सर्वा अवतारिकाः` / `सर्वाष् टीकाः`: `commentary-translation` skill.
#### Never hand-parse `<details>` blocks

- **Never parse, extract, count, wrap or transform `<details>` blocks with ad-hoc code; reuse the `details` package.**
- Forbidden: ad-hoc regexes such as `<details[^>]*>.*?</details>` or `re.finditer(r"<details...", ...)`.
- Forbidden: hand-rolled line/depth-tracking loops.
- Why: ad-hoc scanners fail on nested `<details>`, tag attributes, and prefilled `js_include` snapshots.
- Always use `md_curation.content_processor.details`; the primitives are listed below.
- If an existing `details` helper mishandles a case, see "Extending the `details` package" below.

#### `details` package primitives

- **Scanning, parsing & in-place transforms:**
  - `details.common.DetailBlock`, `details.common.DetailTitleCapture`, `details.common.parse_details(..., recursive=..., leaves_only=..., title_pattern=..., skip_js_includes=..., require_summary=...)`, `details.common.split_details_and_gaps(...)`,
  - `details.common.replace_detail_blocks(...)`, `details.common.remove_details(...)`, `details.common.has_balanced_details(...)`, `details.common.count_details_tags(...)`,
  - `details.common.check_details_balanced(...)`, `details.common.normalize_details_spacing(...)`, `details.common.find_detail_captures_by_title_id(...)`, `details.common.get_detail_int_map(...)`,
  - `details.common.get_js_include_spans`, `details.common.get_top_level_detail_spans(..., skip_js_includes=True)`, `details.common.parse_top_level_details(..., skip_js_includes=True)`, `details.common.transform_top_level_details(...)`,
  - `details.common.transform_outside_spans(...)`, `details.transformer.transform_details_with_soup`, `details.transformer.transform_detail_tags_with_soup`, `details.transformer.bold_detail_headings`,
  - `details.transformer.transliterate_details`.
- **Creating, interleaving & wrapping:**
  - `details.maker.interleave_from_file(..., dest_title_id_pattern=..., source_title_id_pattern=...)`, `commentary.helper.move_detail_to_matching_file(..., source_title_id_pattern=..., dest_title_pattern=..., dest_body_pattern=...)`, `details.maker.paragraphs_to_details`, `details.maker.pattern_to_details`,
  - `details.maker.wrap_into_detail`, `details.maker.non_detail_parts_to_detail`, `details.model.Detail`, `details.transformer.merge_successive`.
- **Querying:** `details.seeker.*`.

#### Extending the `details` package

- Applies when a helper mishandles a case (such as skipping `js_include`s/existing details or supporting recursion).
- Fix or extend the helper in the Rust core (`md_curation/src/content_processor/details/`, bindings in `md_curation/python/src/lib.rs`).
- Add a regression test in `tests/` (in `md_curation`).
- Do not write a bespoke parser.

#### Preserving `<details>` block structure & invariants

- **Frontmatter vs. horizontal rules:**
  - Anchor frontmatter regexes to the start of the file: `\A(?:\+\+\+.*?^\+\+\+|---.*?^---)`.
  - Why: an unanchored `^---.*?^---` with `MULTILINE`/`DOTALL` swallows content between mid-file `---` horizontal rules.
  - Preserve mid-file separators (`_____`) and headings in place; replace standalone `-+` / `---` mid-file separators with `_____` per `proofreader-hyphenator` so they are never parsed as Setext H2 faux headings.
- **Verify invariants before writing** (for any block splitting, merging, or commentary/avatārikā separation), assert that:
  1. The whitespace-stripped character stream of each layer (`विश्वास-प्रस्तुतिः`, translations, `मूलम्`, `*टीका`, `*अवतारिका`/`*विनियोगः`) is unchanged before and after (except where text is intentionally moved between layers).
  2. `<details>` / `</details>` and `<div` / `</div>` tag counts are balanced (`details.common.has_balanced_details` / `details.common.count_details_tags`).
- **Nested-`<details>` hazard:**
  - Inner `<details>` blocks (commentaries, translations, `मूलम्`, `पद-पाठः`) may live inside outer wrapper blocks (`सर्वाष् टीकाः`, `सर्वा अवतारिकाः` — see the `commentary-translation` skill).
  - Why: shallow regexes swallow the first inner child `</details>` into the outer block.
  - Always parse and transform hierarchically, using `details.common.parse_details`, `details.common.split_details_and_gaps`, `details.common.replace_detail_blocks`, `details.common.parse_top_level_details`, `details.common.transform_top_level_details`, or `details.transformer.transform_detail_tags_with_soup` (never custom `<details>` regexes).

### Footnotes

`md_curation.content_processor.footnote` has useful code (`from md_curation.content_processor.footnote import helper as footnote_helper`).

- `footnote_helper.define_footnotes_near_use` is the usual entry point.
- Other fixers: `fix_plain_footnotes`, `fix_sup_footnotes`, `add_page_id_to_ref_ids`, `comments_to_footnotes`.
- Usage examples: `doc_curation_projects/general_tasks/content/footnote_fix.py` (in the `doc_curation` repo).

### Sections and headings
`md_curation.content_processor.section_helper` reuse is mandatory to the maximum extent.

- **Never** duplicate ad-hoc `re.split(r"(?m)(?=^## )", ...)`, `^#{1,6}\s+` heading matchers, manual heading-level shifts, or `#`-stripping regexes across files.

- **Span-safe scanning & raw-preserving section splitting:** `section_helper.HeadingMatch`, `section_helper.RawSection`, `section_helper.find_headings(..., min_level=..., max_level=..., skip_details=..., skip_js_includes=..., skip_frontmatter=True, skip_fenced_code=True)`, `section_helper.split_raw_sections(...)`, `section_helper.split_preamble_and_raw_sections(...)`.
- **Stripping & converting headings:**
  - `section_helper.strip_headings(..., title_pattern=..., skip_details=..., skip_js_includes=..., remove_prefix_only=...)`, `section_helper.fix_headers(content, h1_level)`, `section_helper.headings_to_bold`, `section_helper.bold_to_headings`,
  - `details.transformer.bold_detail_headings`, `section_helper.convert_heading_style`, `section_helper.reduce_section_depth`.
- **Structured sections, numbering & outlines:**
  - `section_helper.Section`, `section_helper.get_sections`, `section_helper.split_to_sections`, `section_helper.autonumber`,
  - `section_helper.denumerify_section_titles`, `section_helper.drop_sections`, `section_helper.deromanize_section_numbers`, `section_helper.audit_headings`,
  - `section_helper.apply_heading_outline`. Examples: `doc_curation_projects/general_tasks/content/section_fix.py`.
- If a section/heading capability is missing (such as a new protected-span filter or raw-preserving operation):
  - Extend the Rust `section_helper` (`md_curation/src/content_processor/section_helper.rs`).
  - Add unit tests in `tests/section_test.py` (in `md_curation`).
  - Do not hand-roll heading regexes at callsites.

## Editing Metadata

Files should have proper TOML metadata (preferred over YAML). Useful functions in `md_curation.library.metadata_helper`:

- `set_title_from_filename` — title from the file name.
- `set_filename_from_title` — file name from the title.
- Others: `transliterate_title`, `set_index_from_filename`, `ensure_ordinal_in_title`, `prepend_file_index_to_title`.

See `doc_curation_projects/general_tasks/metadata_fix.py` for usage.

## Bulk transforms

`md_curation.library.apply_function` runs a transform over every Markdown file under a path:

```python
from md_curation import library
from md_curation.file import MdFile

library.apply_function(fn=MdFile.transform, dir_path=dir_path,
                       content_transformer=my_transformer, dry_run=False)
```

Signature: `apply_function(fn, dir_path, file_pattern="**/*.md", file_name_filter=None, start_file=None, end_file=None, silent_iteration=True, *args, **kwargs)`.

Gotchas —

- **`dry_run` is not an `apply_function` parameter** — it is forwarded through `**kwargs` to the callback, so the callback must accept it. `MdFile.transform` does; a bare `lambda c: ...` will raise `TypeError`.
- **`content_transformer` is called as `content_transformer(content, metadata=metadata, **kwargs)`.** Use `lambda c, *args, **kwargs: ...` or a named function; `metadata` also carries a `_file_path` key. Returning `None` skips the file.
- Scope large trees with `file_pattern`, `file_name_filter`, `start_file`, `end_file` rather than pointing at a whole `content` directory. `file_name_filter` receives a `pathlib.Path`, so use `lambda p: str(p).endswith(".md")`.

Workflow: run with `dry_run=True`, inspect `git diff --stat`, then run for real and re-check the diff.


## Splitting and placing Markdown files

```python
from indic_transliteration import sanscript

library.apply_function(fn=MdFile.split_to_bits, dir_path=path_to_md,
                       source_script=sanscript.DEVANAGARI, start_index=None,
                       target_frontmantter_type=MdFile.TOML, dry_run=False)
```

`MdFile.split_to_bits` writes one file per section into a sibling directory named after the source file (in place for `_index.md`).

- Parameters (`source_script`, `mixed_languages_in_titles`, `bits_dir_url`, `maybe_use_dravidian_variant`, `target_frontmantter_type`, `add_short_title`, `deromanize`, `start_index`, `dry_run`, `max_length`, `max_depth`, `split_sections_filter`): see its signature/docstring.
- Worked invocations for Devanagari, Kannada and IAST sources: `doc_curation_projects/general_tasks/splitter.py` (in the `doc_curation` repo).

Whenever you create markdown files in a directory within a `vishvAsa/*/content` path, fix the index files there:

```python
from md_curation.library import arrangement
arrangement.fix_index_files(dir_path=dir_path, transliteration_target=sanscript.DEVANAGARI, dry_run=False)
```

## Conversion to epub/pdf

Use `doc_curation::ebook::make_all`:

```rust
doc_curation::ebook::make_all(
    source_dir, out_dir, &metadata,
    Some(css_path), Some(appendix_md), 1,
    Some(r"मूलम्.*"), &["a4"],
)
```

`doc_curation_projects/ebooks/` holds the CSS path and worked examples (split by corpus, e.g. `vedAH_yajuH/ApastambaH/ekAgnikANDa`, `rAmAnujIyam`), including booklet page sizes and `split_locus`.

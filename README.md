[![Rust CI](https://github.com/sanskrit-coders/doc_curation/workflows/Rust%20CI/badge.svg)](https://github.com/sanskrit-coders/doc_curation/actions)

## doc_curation

A pure-Rust crate and CLI suite for curating Sanskrit and Indic document collections (`src/` + `src/bin/`). Prominent features:

- Vedic accent auditing, validation, reconciliation, and corpus backfill (`doc-curation accent`).
- Local ONNX/FST Sanskrit hyphenation (`doc-curation hyphenate`) and proofreading checks (`doc-curation proofread-check`).
- PDF splitting, downsizing, font/content-stream decoding, Google Drive OCR, and Kaggle/Colab VLM OCR staging (`doc-curation pdf`, `doc-curation ocr`).
- Convert `.docx` documents with tables and embedded photos/diagrams into Markdown + deduplicated JPEG galleries (`doc-curation docx-to-md`).
- Hugo site catalog, sidebar, and URL-move management (`hugo-site`).
- Coding-agent harness configuration sync & symlink management (`llm-configurer`, `doc-curation llm-config`).
- Scrape texts from sites (Wikisource, Sacred-Texts, WisdomLib, Pramāṇa/Indike, Telegram channels, mail streams) and build EPUB/LaTeX/PDF books.

## Installation or upgrade

```bash
cargo install --path . --bins
```

Binaries built: `doc-curation`, `hugo-site`, `llm-configurer`, `antigravity-quota`, `verify-clean-ci`.

## Usage

### OCR-ing with LLM help - simple recipe

Want to OCR some Sanskrit text? Here's a simple recipe (from [email thread "ocr-ing with llm help - simple recipe", Dec 2026](https://groups.google.com/g/sanskrit-programmers)):

1. Install some harness like [opencode.ai](https://opencode.ai) (has a GUI). Then ask it to set up <https://github.com/sanskrit-coders/doc_curation> (you can likely use the free `opencode iceman` model).
2. Then ask it to set up global instructions and skills from <https://github.com/sanskrit-coders/doc_curation/tree/master/doc_curation/llm/configurer/data/opencode> (or - just replace your open code skills folder with a symlink to that; and you're all set.)
3. Then whatever pdf you have, you ask it to OCR using the drive API.

Prompts - say something like:

```text
use the text-extraction-ocr skill to get me drive ocr for xyz.pdf.
```

Also do this -

```text
use the text-extraction-ocr skill to give me vision ocr for xyz.pdf
```

See the [text-extraction-ocr skill](doc_curation/llm/configurer/data/opencode/skills/text-extraction-ocr/SKILL.md) for details (Drive OCR by default, Kaggle VLM OCR for hard pages).

Note on web OCR alternatives (eg. <https://dharmamitra.org/ocr>, <https://sanskritai.org/>): per the thread, they sometimes fail, have size limits, and get less attention than this flow.

### Google Drive API wrapper
- Enable Google Drive API and download a service account / OAuth key file with Google Drive API access (`src/pdf/drive_ocr.rs`).

```bash
doc-curation pdf drive-ocr /home/file.pdf --google-key /home/key.json --small-pdf-pages 5
```

### Usage for Google Vision PDF OCR
- Set `GOOGLE_APPLICATION_CREDENTIALS="/home/user/Downloads/service-account-file.json"` and call `doc_curation::pdf::google_vision::ocr_pdf` (see `src/pdf/google_vision.rs`).

## For contributors

### Contact

Have a problem or question? Please head to [github](https://github.com/sanskrit-coders/doc_curation).

### Testing & CI verification

```bash
cargo test --lib --bins
cargo run --bin verify-clean-ci
```

### Build documentation
```bash
cargo doc --no-deps
```

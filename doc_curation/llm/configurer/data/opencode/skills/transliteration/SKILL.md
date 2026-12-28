---
name: transliteration
description: "Transliterates Sanskrit and phonetic Tamil across scripts with the sanscript Rust crate (wrapped in Python by indic_transliteration and in JS by sanscript.js); covers Keyman/m17n input methods. Use when text must be converted between scripts or typed with an Indic IME. For Vedic accent marks, use the accenting skill."
---

Transliterate Sanskrit and Tamil with the **`sanscript` Rust crate** (`~/gitland/indic-transliteration/sanscript.rust`, crates.io `sanscript >= 0.3.6`).

- It compiles all **89 `common_maps` schemes** directly from vendored TOMLs (`common_maps/`).
- It also owns `tamil` (phonetic Tamil → Devanagari/Indic and `manipravaalify`), `phonetic` (`normalize_indic_token`, `consonant_skeleton`, `fold_latin_diacritics`, `damerau_levenshtein_max`), `dedup`, `roman_numerals`, `sacred_texts_scheme`, and `tamil_tools` (`extras`).
- Legacy PDF/text font decoders, pure-Rust OpenType `GSUB` inversion, and multi-font RTF decoding live in the standalone **`font_converter` Rust crate** (`~/gitland/indic-transliteration/font_converter/`, `data/*.toml`, crates.io `font_converter >= 0.2.0`).
- Wrappers over these crates: the Python package `indic_transliteration` (PyO3 `_core`, venv `~/gitland/python_venv`) and the JS package `@indic-transliteration/sanscript` (WASM).

### Phonetic Tamil → Devanagari / Indic

- **Rust:** `sanscript::tamil::transliterate_tamil(text, "devanagari")` (+ `sanscript::tamil::manipravaalify(&text)` for Maṇipravāḷa repair; `transliterate_tamil_with_options` for `TamilTranscribeMode` / `preserve_alveolar_na_ra`).
- **Python wrapper:** `indic_transliteration.aksharamukha_helper.{transliterate_tamil,manipravaalify}` (thin PyO3 shell over `sanscript::tamil`; falls back to `aksharamukha` only in `convert_file` for non-Tamil custom `pre_options`/`post_options`).

### General scripts (all 89 `common_maps` schemes)

- **Rust:** `sanscript::transliterate(text, Scheme::Devanagari, Scheme::Slp1)` or `sanscript::transliterate_named(text, "devanagari", "bengali")`.
- **Python wrapper:**

  ```python
  from indic_transliteration import sanscript

  slp1 = sanscript.transliterate(devanagari_text, sanscript.DEVANAGARI, sanscript.SLP1)
  ```

Always specify source and target schemes explicitly (`sanscript.DEVANAGARI`, `sanscript.SLP1`, `sanscript.IAST`, etc.).

### Phonetic / fuzzy Indic normalization

- **Rust:** `sanscript::normalize_indic_token` (folds Brahmic scripts, IAST/ISO diacritics, Optitrans/HK markers like `prakRti`→`prakriti` and `harIsha`→`haris`, aspirates, long vowels, and final schwa), `sanscript::consonant_skeleton`, and `sanscript::damerau_levenshtein_max`.
- **Consumers:** `genealogy_core` / `genealogy_wasm` (wrapped by `vishvAsa.github.io/static/js/genealogy-lookup.js`).

Do not add or drop accent marks here — see the `accenting` skill.

## IME (input methods)

### keyman

- Sources: `~/gitland/indic-transliteration/keyman-keyboards/release/optitrans/` — five OPTITRANS keyboards: `optitrans_devanagari_sanskrit_pre_vedic`, `optitrans_iso15919_sanskrit`, `optitrans_kannada_sanskrit`, `optitrans_tamil_subscripted_sanskrit`, `optitrans_telugu_sanskrit`.
  - Each has `source/*.kmn` (+ `help/*.php`, `welcome/welcome.htm`, `HISTORY.md`).
  - Sibling keyboards are the convention reference for shared rules (dandas, vedic accents, dashes).
- Edit workflow:
  1. Edit the `.kmn`.
  2. Bump `&KEYBOARDVERSION`.
  3. Update help/welcome/`HISTORY.md`.
  4. Run `kmc build .` in the keyboard directory; confirm zero errors/warnings.
  - Never commit the stray `keymanweb.js` engine copy from `build/`.
- Sideload:
  - Copy each keyboard's `build/` outputs (`*.js`, `*.kmp`, `*.kmx`, `*.kvk` — not `keymanweb.js`/`test.html`) into `~/gitland/vishvAsa/notes/content/computing/os/input/keyman_indic/`.
  - That directory is a git submodule: check status inside `content/`.
  - Its `test.md` loads the `.js` files via KeymanWeb for browser testing; `_index.md` documents install (double-click the `.kmp`) and build.
- `test.html` in the build directory lets the human test the keyboard — serve & launch it as needed.

### m17n

- Sources: `~/gitland/indic-transliteration/m17n-db-indic/` — `.mim` input methods (`sa-vedic-itrans`, `sa-itrans`, `hi-optitransv2`, `kn-optitransv2`, `sa-iast-vedic`, brahmi/grantha/sharada/modi variants, etc.). Deployed on Arch via the `m17n-db-indic` AUR package. The `.mim` description header documents each method's key sequences and is the closest reference when adding matching Keyman rules.
- Linting & live keystroke tests (zero-dependency Rust crate in `m17n-db-indic`):
  - Run `cargo test -j2` and `cargo run -j2 --bin mim-check` inside `~/gitland/indic-transliteration/m17n-db-indic/` (`src/lib.rs`, `tests/mim_tests.rs`).
  - Checks S-expression validity, unquoted map symbols, Doxygen `description` width (`<= 76` cols), missing `starter` entries, duplicate keys, and live keystroke evaluation via system `libm17n.so.0` (`M17NDIR` overlay; note `sa-itrans` must be opened before `hi-itrans` in the same process due to `(include (hi itrans) map)`).
- Local deploy on this machine: copy updated `*.mim` files into `/usr/share/m17n/` and run `ibus restart` (active IME is `ibus-daemon` / `ibus-engine-m17n`).

## JS transliteration (sanscript.js)

- Repo: `~/gitland/indic-transliteration/sanscript.js` (`npm i @indic-transliteration/sanscript`; Vikram Iyer's separate `sanscript` package is a different variant).
- Thin JS wrapper around the Rust `sanscript` WASM module:
  - Source in `rust-wasm/`, built into a self-contained UMD `sanscript.js` via `npm run dist` (requires Rust target `wasm32-unknown-unknown`).
- Use for browser/node transliteration: `Sanscript.t(input, from, to)` with scheme names from [common_maps](https://github.com/indic-transliteration/common_maps) (`hk`, `iast`, `itrans`, `slp1`, `devanagari`, …).
- `##` toggles transliteration off/on inline.

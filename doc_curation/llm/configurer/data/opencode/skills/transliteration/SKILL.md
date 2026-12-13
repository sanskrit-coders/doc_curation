---
name: transliteration
description: Transliterates Sanskrit across scripts with the sanscript Rust crate (Python: indic_transliteration; aksharamukha_helper for Tamil); covers Keyman/m17n input methods and sanscript.js. Use when text must be converted between scripts or typed with an Indic IME. For Vedic accent marks, use the accenting skill.
---

Transliterate Sanskrit with the `sanscript` Rust crate (`~/gitland/indic-transliteration/sanscript.rust`, published as crate `sanscript`) or its Python wrapper `indic_transliteration` (venv: `~/gitland/python_venv`). Python APIs below are unchanged; schemes the Rust crate does not cover yet (e.g. Tamil via aksharamukha, SLP1/ITRANS-family fallbacks via vidyut-lipi) still go through Python `indic_transliteration`.

- Tamil: `aksharamukha_helper.transliterate_tamil` (Python)
- Everything else: `sanscript.transliterate` (Rust crate `sanscript` / Python `indic_transliteration.sanscript`)

```python
from indic_transliteration import sanscript

slp1 = sanscript.transliterate(devanagari_text, sanscript.DEVANAGARI, sanscript.SLP1)
```

Always specify source and target schemes explicitly (`sanscript.DEVANAGARI`, `sanscript.SLP1`, `sanscript.IAST`, etc.).

Do not add or drop accent marks here — see the `accenting` skill.

## IME (input methods)

### keyman

- Sources: `~/gitland/indic-transliteration/keyman-keyboards/release/optitrans/` — five OPTITRANS keyboards (`optitrans_devanagari_sanskrit_pre_vedic`, `optitrans_iso15919_sanskrit`, `optitrans_kannada_sanskrit`, `optitrans_tamil_subscripted_sanskrit`, `optitrans_telugu_sanskrit`). Each has `source/*.kmn` (+ `help/*.php`, `welcome/welcome.htm`, `HISTORY.md`); sibling keyboards are the convention reference for shared rules (dandas, vedic accents, dashes).
- Edit workflow: edit the `.kmn`, bump `&KEYBOARDVERSION`, update help/welcome/`HISTORY.md`, then `kmc build .` in the keyboard directory and confirm zero errors/warnings. Never commit the stray `keymanweb.js` engine copy from `build/`.
- Sideload: copy each keyboard's `build/` outputs (`*.js`, `*.kmp`, `*.kmx`, `*.kvk` — not `keymanweb.js`/`test.html`) into `~/gitland/vishvAsa/notes/content/computing/os/input/keyman_indic/` (a git submodule: check status inside `content/`). That page's `test.md` loads the `.js` files via KeymanWeb for browser testing; `_index.md` documents install (double-click the `.kmp`) and build.
- test.html in the build directory allows the human to test the keyboard - serve & launch it as needed.

### m17n

- Sources: `~/gitland/indic-transliteration/m17n-db-indic/` — `.mim` input methods (`sa-vedic-itrans`, `sa-itrans`, `hi-optitransv2`, `kn-optitransv2`, `sa-iast-vedic`, brahmi/grantha/sharada/modi variants, etc.). Deployed on Arch via the `m17n-db-indic` AUR package. The `.mim` description header documents each method's key sequences and is the closest reference when adding matching Keyman rules.

## JS transliteration (sanscript.js)

- Repo: `~/gitland/indic-transliteration/sanscript.js` (`npm i @indic-transliteration/sanscript`; note Vikram Iyer's separate `sanscript` package is a different variant). Use for browser/node transliteration: `Sanscript.t(input, from, to)` with scheme names from [common_maps](https://github.com/indic-transliteration/common_maps) (`hk`, `iast`, `itrans`, `slp1`, `devanagari`, …). `##` toggles transliteration off/on inline.

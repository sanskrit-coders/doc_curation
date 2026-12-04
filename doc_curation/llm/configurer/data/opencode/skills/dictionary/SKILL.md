---
name: dictionary
description: Manages Indic and Sanskrit Babylon/StarDict dictionaries — updates local StarDict installations via dict_curation.stardict.cli (dict-tools), locates code and mirror repositories for dictionary generation and maintenance, and documents automatic .babylon_final and tarball builds.
---

# Indic & Sanskrit Dictionaries (`indic-dict`)

## 1. Updating locally installed StarDict dictionaries

Local StarDict dictionaries are installed under `/media/vvasuki/vData/dicts/stardict/` (specifically `/media/vvasuki/vData/dicts/stardict/indic-dict/`).

Run `dict_curation.stardict.cli install` (also exposed as `~/gitland/python_venv/bin/dict-tools`) to download and extract the latest dictionary tarballs from the release index:

```bash
~/gitland/python_venv/bin/python -m dict_curation.stardict.cli install \
  --destinationPath /media/vvasuki/vData/dicts/stardict/ \
  --dictRepoIndexUrl https://github.com/indic-dict/stardict-index/releases/download/current/dictionaryIndices.md \
  --overwrite true
```

Notes from `dict_curation/stardict/cli.py` and `installer.py`:
- `~/gitland/python_venv/bin/dict-tools install ...` works equivalently.
- Optional `--dictPattern "<regex>"` filters which dictionary names get installed (defaults to `".*"`).
- Use `--overwrite false` to skip dictionaries whose local `.ifo` modification time is already newer than the tarball timestamp; use `--overwrite true` to force re-download and extraction.
- Always use the `releases/download/current/dictionaryIndices.md` URL rather than `raw.githubusercontent.com/.../master/dictionaryIndices.md` so download metrics are tracked (see `stardict-index/README.md`).
- Desktop StarDict viewer available locally: `goldendict`.

## 2. Locations of dictionary code and repositories

### Dictionary generation, packaging, CLI & curation (Python)
Repository: `~/gitland/indic-dict/dict-curation/` (run with `~/gitland/python_venv/bin/python` / `~/gitland/python_venv/bin/pytest`):
- `dict_curation/babylon/` — Core `.babylon` read, dump, clean, transliterate, headword, and language utilities (`__init__.py`, `cleaner.py`, `definitions_helper.py`, `exporter.py`, `header_helper.py`, `headwords_helper.py`, `language.py`, `lipi.py`).
- `dict_curation/stardict/` — StarDict CLI, installer, headword expansion, build pipeline, GitHub Releases client, and atomic tarball utilities (ported from legacy Scala `dict-tools`):
  - `cli.py` — CLI entrypoint (`install`, `makeIndicStardictTar`, `addStandardHeadwords`, `makeTars`, `makeStardict`, `makePerHeadwordMdFiles`, `writeTarsList`, `compressAllDicts`).
  - `headwords.py` — Fast batched streaming `add_standard_headwords` (non-anusvāra variants, Devanāgarī from other Indic scripts, OPTITRANS, and IAST & ISO for `sa-head`, `sanskrit-kAvya`, `sanskrit-vyAkaraNa`).
  - `builder.py` — End-to-end build pipeline (`DictionaryFolder`, `make_indic_stardict_tar`, `make_per_headword_md_files`, batch builders).
  - `installer.py` — Concurrent installer (`dictionaryIndices.md` → `tars.MD` → atomic extraction).
  - `github_repo.py` — Stdlib GitHub Releases/Commits API client (`current` release asset management + streaming uploads).
  - `tar_utils.py` — Atomic ZipSlip-safe extraction (`extract_tar_atomically`), tarball creation, and `tars.MD` generation (`write_release_files_list_md` / `write_files_list_md`).
  - `downloader.py`, `pushtoandroid.sh` — Legacy downloader & Android push script.
- `dict_curation_projects/conversion/babylon/dict_specific/` — Source-specific Babylon dictionary builders (e.g., `apte_sa.py`, `kalpadruma.py`, `vAchaspatyam.py`, `hi_shabdasAgar.py`, `datuk2babylon.py`, etc.).
- `dict_curation_projects/conversion/babylon/dict_specific/veda/` — Vedic padapāṭha svara and prakṛti-svara generators in US notation (`᳓` / `᳙`):
  - `padasvara_common.py` — shared Babylon writer, read-only mirror guard (`assert_writable_dict_dest`), & classical→US accent normalizers
  - `taittiriya.py` (`kyv-ts-padasvara`), `taittiriya_brahmana.py` (`kyv-tb-pada-svara` for `*TB*`, `kyv-tk-pada-svara` for `*TK*`), `krishna_yajur_ks_ms.py` (`kyv-ms-pada-svara` for `*MS*`, `kyv-ks-pada-svara` for accented `*KS*` chapters), `rgveda.py` (`rv-padasvara-dev`), `atharva.py` (`av-padasvara`), `madhyandina.py` (`syv-vs-m-padasvara` for `*VS-M*`, `syv-vs-k-padasvara` for `*VS-K*`), `shatapatha.py` (`syv-sb-m-pada-svara` for `*SB-M*`, `syv-sb-k-pada-svara` for `*SB-K*`), `dhatupatha_svara.py` (`dhAtupAThaH_sasvaraH`)
  - `prakrti_svara.py` (`kyv-ts-prakRti-svara`, `kyv-tb-prakRti-svara`, `kyv-tk-prakRti-svara`, `kyv-ms-prakRti-svara`, `kyv-ks-prakRti-svara`, `rv-prakRti-svara-dev`, `av-prakRti-svara`, `syv-vs-m-prakRti-svara`, `syv-vs-k-prakRti-svara`, `syv-sb-m-prakRti-svara`)
- `dict_curation_projects/dump/` — Scrapers and Vidyut/vyākaraṇa generators (`vidyut_dicts.py`, `vidyut-calls.sh`, `bhagavad-go-maNDala.py`, `scrape_rkencp.py`, `shabda_kasustubha.py`, etc.; run heavy dumps on Kaggle/Colab, not locally).

### Shell wrappers & migration helpers (`dict-tools`)
Repository: `~/gitland/indic-dict/dict-tools/`:
- `bin/bash/` — Thin shell wrappers (`_run_dict_curation.sh`, `full_build.sh`, `babylon_add_optitrans.sh`, `make_tarballs.sh`, `tsv_to_stardict.sh`, `update_tars_md.sh`, `tar_all_dicts.sh`) invoking `dict_curation.stardict.cli`, plus standalone utilities (`tsv_to_babylon.sh`, `decompile_all.sh`, `sync_all_repos.sh`, `fix_timestamps.py`).
- `bin/python/migrate_gh_pages_tars_to_releases.py` — One-shot helper to migrate any `gh-pages` `.tar.gz` tarballs into `current` GitHub Releases and rewrite `tars.MD`.

### Dictionary data repositories & local mirrors
- `~/gitland/indic-dict/dicts/` — Local clones of `indic-dict/stardict-*` repositories (`stardict-sanskrit`, `stardict-sanskrit-kAvya`, `stardict-sanskrit-vyAkaraNa`, `stardict-index`, etc.). `doc_curation` reads dictionary data from these repos (e.g. `stardict-sanskrit-kAvya/`, `stardict-sanskrit/`, `stardict-sanskrit-vyAkaraNa/`; see `shatapatha_solver.py`, `provenance.py`).
- `~/gitland/indic-dict/stardict/` — Secondary local clone mirror of `stardict-*` repositories.
- `~/gitland/sanskrit/raw_etexts/koshaH/indic-dict/` — **Read-only** legacy path containing submodules `kAvya/`, `sanskrit/`, `vyAkaraNa/`. Do not write here; prefer `~/gitland/indic-dict/dicts/`.
- `~/gitland/indic-dict/dicts/stardict-index/dictionaryIndices.md` — Master list of `tars.MD` feeds across all `indic-dict` repos.

## 3. Build & maintenance rules

- **Do NOT generate or commit `.babylon_final` or `.tar.gz` files manually**: `.gitignore` in `stardict-*` repos ignores `*.babylon_final` (along with `*.ifo`, `*.idx`, `*.syn`, `*.dict.dz`), and built `.tar.gz` tarballs belong in GitHub Releases (`current` tag), never in git/`gh-pages` or Git LFS. Generators should write only `<dict>.babylon` (and `README.md`).
- **Automatic `.babylon_final` & release generation**: Each `stardict-*` repo's `makefile` + `.github/workflows/build.yml` runs `full_build.sh` (`makeIndicStardictTar`), which runs `dict_curation.stardict.headwords.add_standard_headwords` to produce `.babylon_final`, compiles StarDict files, packages `.tar.gz`, uploads updated tarballs directly to the repo's `current` GitHub Release (deleting local `.tar.gz` before deploying), and pushes `tars.MD` (pointing to `releases/download/current/...`) to `gh-pages`. Workflows must grant `contents: write` in `permissions:` so `GITHUB_TOKEN` can upload release assets.
- **Write only to the main clone**: Generators in `dict_curation_projects/.../veda/` should write `.babylon` outputs only to the main `stardict-*` clone under `~/gitland/indic-dict/dicts/` (e.g. `stardict-sanskrit-kAvya/`), then commit and push from there to trigger CI builds. Keep secondary/local mirrors in sync by pulling from remote origin (e.g. `~/gitland/indic-dict/stardict/...`); the legacy mirror `~/gitland/sanskrit/raw_etexts/koshaH/indic-dict/` (`kAvya/`, `sanskrit/`, `vyAkaraNa/`) is **read-only** and must not be written to.

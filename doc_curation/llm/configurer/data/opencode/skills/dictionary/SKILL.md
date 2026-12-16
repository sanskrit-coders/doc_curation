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

Notes from `dict_curation/stardict/cli` and `installer`:
- `~/gitland/python_venv/bin/dict-tools install ...` works equivalently.
- Optional `--dictPattern "<regex>"` filters which dictionary names get installed (defaults to `".*"`).
- Use `--overwrite false` to skip dictionaries whose local `.ifo` modification time is already newer than the tarball timestamp; use `--overwrite true` to force re-download and extraction.
- Always use the `releases/download/current/dictionaryIndices.md` URL rather than `raw.githubusercontent.com/.../master/dictionaryIndices.md` so download metrics are tracked (see `stardict-index/README.md`).
- Desktop StarDict viewer available locally: `goldendict`.

## 2. Locations of dictionary code and repositories

### Dictionary generation, packaging, CLI & curation (Python)
Repository: `~/gitland/indic-dict/dict-curation/` (run with `~/gitland/python_venv/bin/python` / `~/gitland/python_venv/bin/pytest`):
- `dict_curation/babylon/` — Core `.babylon` read, dump, clean, transliterate, headword, and language utilities (`__init__`, `cleaner`, `definitions_helper`, `exporter`, `header_helper`, `headwords_helper`, `language`, `lipi`).
- `dict_curation/stardict/` — StarDict CLI, installer, headword expansion, build pipeline, GitHub Releases client, and atomic tarball utilities (ported from legacy Scala `dict-tools`):
  - `cli` — CLI entrypoint (`install`, `makeIndicStardictTar`, `addStandardHeadwords`, `makeTars`, `makeStardict`, `makePerHeadwordMdFiles`, `writeTarsList`, `compressAllDicts`).
  - `headwords` — Fast batched streaming `add_standard_headwords` (non-anusvāra variants, Devanāgarī from other Indic scripts, OPTITRANS, and IAST & ISO for `sa-head`, `sanskrit-kAvya`, `sanskrit-vyAkaraNa`).
  - `builder` — End-to-end build pipeline (`DictionaryFolder`, `make_indic_stardict_tar`, `make_per_headword_md_files`, batch builders).
  - `installer` — Concurrent installer (`dictionaryIndices.md` → `tars.MD` → atomic extraction).
  - `github_repo` — Stdlib GitHub Releases/Commits API client (`current` release asset management + streaming uploads).
  - `tar_utils` — Atomic ZipSlip-safe extraction (`extract_tar_atomically`), tarball creation, and `tars.MD` generation (`write_release_files_list_md` / `write_files_list_md`).
  - `downloader`, `pushtoandroid.sh` — Legacy downloader & Android push script.
- `dict_curation_projects/conversion/babylon/dict_specific/` — Source-specific Babylon dictionary builders (e.g., `apte_sa`, `kalpadruma`, `vAchaspatyam`, `hi_shabdasAgar`, `datuk2babylon`, etc.).
- `dict_curation_projects/conversion/babylon/dict_specific/veda/` — Vedic padapāṭha svara and prakṛti-svara generators; see "Vedic svara generators" below.
- `dict_curation_projects/dump/` — Scrapers and Vidyut/vyākaraṇa generators (`vidyut_dicts`, `vidyut-calls.sh`, `bhagavad-go-maNDala`, `scrape_rkencp`, `shabda_kasustubha`, etc.; run heavy dumps remotely per the `remote-execution` skill, not locally).

### Vedic svara generators

Package `dict_curation_projects/conversion/babylon/dict_specific/veda/` (in `~/gitland/indic-dict/dict-curation/`) writes padapāṭha svara and prakṛti-svara dictionaries in US notation (`᳓` / `᳙`).

- `padasvara_common` — shared Babylon writer, read-only mirror guard (`assert_writable_dict_dest`), & classical→US accent normalizers.
- `prakrti_svara` — outputs `kyv-ts-prakRti-svara`, `kyv-tb-prakRti-svara`, `kyv-tk-prakRti-svara`, `kyv-ms-prakRti-svara`, `kyv-ks-prakRti-svara`, `rv-prakRti-svara-dev`, `av-prakRti-svara`, `syv-vs-m-prakRti-svara`, `syv-vs-k-prakRti-svara`, `syv-sb-m-prakRti-svara`.

Padasvara generators → output dict:

- `taittiriya` → `kyv-ts-padasvara`
- `taittiriya_brahmana` → `kyv-tb-pada-svara` (for `*TB*`), `kyv-tk-pada-svara` (for `*TK*`)
- `krishna_yajur_ks_ms` → `kyv-ms-pada-svara` (for `*MS*`), `kyv-ks-pada-svara` (for accented `*KS*` chapters)
- `rgveda` → `rv-padasvara-dev`
- `atharva` → `av-padasvara`
- `madhyandina` → `syv-vs-m-padasvara` (for `*VS-M*`), `syv-vs-k-padasvara` (for `*VS-K*`)
- `shatapatha` → `syv-sb-m-pada-svara` (for `*SB-M*`), `syv-sb-k-pada-svara` (for `*SB-K*`)
- `dhatupatha_svara` → `dhAtupAThaH_sasvaraH`

### Shell wrappers & migration helpers (`dict-tools`)
Repository: `~/gitland/indic-dict/dict-tools/`:
- `bin/bash/` — Thin shell wrappers (`_run_dict_curation.sh`, `full_build.sh`, `babylon_add_optitrans.sh`, `make_tarballs.sh`, `tsv_to_stardict.sh`, `update_tars_md.sh`, `tar_all_dicts.sh`) invoking `dict_curation.stardict.cli`, plus standalone utilities (`tsv_to_babylon.sh`, `decompile_all.sh`, `sync_all_repos.sh`, `fix_timestamps`).
- `bin/python/migrate_gh_pages_tars_to_releases` — One-shot helper to migrate any `gh-pages` `.tar.gz` tarballs into `current` GitHub Releases and rewrite `tars.MD`.

### Dictionary data repositories & local mirrors
- `~/gitland/indic-dict/dicts/` — Local clones of `indic-dict/stardict-*` repositories (`stardict-sanskrit`, `stardict-sanskrit-kAvya`, `stardict-sanskrit-vyAkaraNa`, `stardict-index`, etc.). `doc_curation` reads dictionary data from these repos (e.g. `stardict-sanskrit-kAvya/`, `stardict-sanskrit/`, `stardict-sanskrit-vyAkaraNa/`; see `shatapatha_solver`, `provenance`).
- `~/gitland/indic-dict/stardict/` — Secondary local clone mirror of `stardict-*` repositories.
- `~/gitland/sanskrit/raw_etexts/koshaH/indic-dict/` — **Read-only** legacy path containing submodules `kAvya/`, `sanskrit/`, `vyAkaraNa/`. Do not write here; prefer `~/gitland/indic-dict/dicts/`.
- `~/gitland/indic-dict/dicts/stardict-index/dictionaryIndices.md` — Master list of `tars.MD` feeds across all `indic-dict` repos.

## 3. Build & maintenance rules

- **Do NOT generate or commit `.babylon_final` or `.tar.gz` files manually.**
  - `.gitignore` in `stardict-*` repos ignores `*.babylon_final` (along with `*.ifo`, `*.idx`, `*.syn`, `*.dict.dz`).
  - Built `.tar.gz` tarballs belong in GitHub Releases (`current` tag), never in git/`gh-pages` or Git LFS.
  - Generators should write only `<dict>.babylon` (and `README.md`).
- **Automatic `.babylon_final` & release generation:** each `stardict-*` repo's `makefile` + `.github/workflows/build.yml` runs `full_build.sh` (`makeIndicStardictTar`), which:
  1. runs `dict_curation.stardict.headwords.add_standard_headwords` to produce `.babylon_final`;
  2. compiles StarDict files and packages `.tar.gz`;
  3. uploads updated tarballs directly to the repo's `current` GitHub Release (deleting local `.tar.gz` before deploying);
  4. pushes `tars.MD` (pointing to `releases/download/current/...`) to `gh-pages`.
  - Workflows must grant `contents: write` in `permissions:` so `GITHUB_TOKEN` can upload release assets.
- **Write only to the main clone:**
  - Generators in `dict_curation_projects/.../veda/` write `.babylon` outputs only to the main `stardict-*` clone under `~/gitland/indic-dict/dicts/` (e.g. `stardict-sanskrit-kAvya/`), then commit and push from there to trigger CI builds.
  - Keep secondary/local mirrors in sync by pulling from remote origin (e.g. `~/gitland/indic-dict/stardict/...`).
  - The legacy mirror `~/gitland/sanskrit/raw_etexts/koshaH/indic-dict/` (`kAvya/`, `sanskrit/`, `vyAkaraNa/`) is **read-only**: never write to it.

---
description: Manages Indic and Sanskrit dictionaries — updates local StarDict dicts via dict_curation.stardict.cli (dict-tools), locates dictionary code/repos, or maintains .babylon sources.
---
Load the `dictionary` skill and handle this dictionary request:

$ARGUMENTS

Key references:
- Update local StarDict dictionaries under `/media/vvasuki/vData/dicts/stardict/` with:
  ```bash
  ~/gitland/python_venv/bin/python -m dict_curation.stardict.cli install \
    --destinationPath /media/vvasuki/vData/dicts/stardict/ \
    --dictRepoIndexUrl https://github.com/indic-dict/stardict-index/releases/download/current/dictionaryIndices.md \
    --overwrite true
  ```
- Code & data repos: `~/gitland/indic-dict/dict-curation/`, `~/gitland/indic-dict/dict-tools/`, `~/gitland/indic-dict/dicts/`, and `~/gitland/indic-dict/stardict/`.
- Write only `.babylon` source files (never commit or leave generated `.babylon_final` files unless explicitly testing local builds).

If no task or command is specified in `$ARGUMENTS`, ask what dictionary action is needed (e.g., updating local StarDict dicts, regenerating a `.babylon` file, or inspecting a dictionary repo).

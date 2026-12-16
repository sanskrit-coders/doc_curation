---
description: Show live quota/usage for the requested LLM provider, model or remote platform (see remote-execution skill, "Quota check" and "LLM providers").
---
Show quota/usage for the provider/model/platform requested in `$ARGUMENTS` (default: Antigravity if unspecified).
For Kaggle/Colab follow the **"Quota check"** section, and for LLM providers the **"LLM providers" → "Quota checkers"** subsection, in the `remote-execution` skill (`doc_curation/llm/configurer/data/opencode/skills/remote-execution/SKILL.md`) — the canonical checker commands and reporting rules for every scope.

Summarize the result for the requested scope (per-account/resource windows, remaining/used, reset/refresh times, threshold warnings). Pass through relevant flags from the request (e.g. `--json`, `--account`).

Never display refresh tokens, access tokens, or other secrets.

$ARGUMENTS

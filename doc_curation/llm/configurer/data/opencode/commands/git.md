---
description: Inspects, commits, pushes, and pulls git repos (website + curation/code repos) via the git skill and the github_helper tool.
---
Load the git skill and carry out the requested git task:

$ARGUMENTS

When asked to inspect, push, or pull repositories using the `github_helper` tool in `/home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/` (see git skill for full workflows):
- For `status websites`: use the `status-websites` subcommand (dry-run status across `website_repos` and `~/gitland/vishvAsa/*` with `static/` → `content/` → parent ordering).
- For `status all`: use the `status-all` subcommand (dry-run status across both `website_repos` and `reg_repos`, including `doc_curation`, `curation_utils`, etc.).
- For `push website/ all` or `push websites`: use the `push-websites` subcommand.
- For `push all`: use the `push-all` subcommand.
- For `pull all`: use the `pull-all` subcommand (runs `git pull --recurse-submodules` in submodule-bearing checkouts; scope with repeatable `--sub-dir`).
1. Run with `--dry-run` first (or with `--repo` / `--group` if scoped) to inspect pending changes, warnings, and conflicts (pull-all has no dry-run — ensure trees are clean first).
2. Then run without `--dry-run` to commit and push, reporting any skipped junk, conflicts, or errors clearly.

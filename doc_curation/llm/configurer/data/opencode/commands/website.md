---
description: Maintains, commits, and pushes Hugo websites under ~/gitland/vishvAsa/ and sibling orgs (and optionally all curation repos) using the website and git skills and the github_helper tool.
---
Load the website and git skills and carry out the requested task:

$ARGUMENTS

When asked to push or pull repositories using the `github_helper` tool in `/home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/` (see git skill for full workflows):
- For `push website/ all` or `push websites`: use the `push-websites` subcommand (covers `website_repos` and `~/gitland/vishvAsa/*` with `static/` → `content/` → parent `master` ordering).
- For `push all`: use the `push-all` subcommand (covers both `website_repos` and `reg_repos`, including `doc_curation`, `curation_utils`, etc.).
- For `pull all`: use the `pull-all` subcommand (runs `git pull --recurse-submodules` in submodule-bearing checkouts; scope with repeatable `--sub-dir`).
1. Run with `--dry-run` first (or with `--repo` / `--group` if scoped) to inspect pending changes, warnings, and conflicts (pull-all has no dry-run — ensure trees are clean first).
2. Then run without `--dry-run` to commit and push, reporting any skipped junk, conflicts, or errors clearly.

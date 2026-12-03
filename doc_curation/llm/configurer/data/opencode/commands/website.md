---
description: Maintains, commits, and pushes Hugo websites under ~/gitland/vishvAsa/ and sibling orgs (and optionally all curation repos) using the website skill and github_helper.py.
---
Load the website skill and carry out the requested task:

$ARGUMENTS

When asked to push repositories using `/home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py`:
- For `push website/ all` or `push websites`: use the `push-websites` subcommand (covers `website_repos` and `~/gitland/vishvAsa/*` with `static/` → `content/` → parent `master` ordering).
- For `push all`: use the `push-all` subcommand (covers both `website_repos` and `reg_repos`, including `doc_curation`, `curation_utils`, etc.).
1. Run with `--dry-run` first (or with `--repo` / `--group` if scoped) to inspect pending changes, warnings, and conflicts.
2. Then run without `--dry-run` to commit and push, reporting any skipped junk, conflicts, or errors clearly.

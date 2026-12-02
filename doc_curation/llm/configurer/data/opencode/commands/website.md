---
description: Maintains, commits, and pushes Hugo websites under ~/gitland/vishvAsa/ and sibling orgs using the website skill and github_helper.py.
---
Load the website skill and carry out the requested website task:

$ARGUMENTS

When asked to push websites (e.g., `push website/ all` or `push websites`), use `/home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py`:
1. Run `~/gitland/python_venv/bin/python /home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py push-websites --dry-run` (or with `--repo` / `--group` if scoped) to inspect pending changes, warnings, and conflicts first.
2. Then run `push-websites` without `--dry-run` to commit and push `static/`, `content/`, and parent site repos in order, reporting any skipped junk, conflicts, or errors clearly.

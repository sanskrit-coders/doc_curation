---
name: git
description: Safely commits, pushes, pulls, and inspects git repos — single-repo rules plus bulk github_helper.py workflows (status/push/pull-all, submodule ordering). Use when committing, pushing, pulling, or checking status across one or many repos.
---

# Git

Use `github_helper.py` for any multi-repo status/commit/push/pull work.
Use scoped manual `git` only for single-repo edits.

## Single-repo safety rules

- Check `git status` before every commit; never sweep someone else's staged work into your commit message.
- Commit only your own paths: `git commit --only <paths> -m "..."` (e.g. `local-diff-san` `Ctrl+A` scoped commit works this way).
- **Never run `git pull --rebase --autostash` unconditionally before `git push`:** when a repo has an `AD` entry (staged in `.git/index`, deleted on disk), `--autostash` re-materializes that stale blob back onto disk. Instead: `git commit --only` your paths, try `git push` directly (or `git fetch` first), and only rebase when `git rev-list --count HEAD..@{u} > 0` — checking `git status --porcelain` for `AD` or unrelated dirty entries first (or rebasing in a temporary `git worktree` instead of `--autostash`).
- **Keep `.git/index` in sync on moves/deletes:** when relocating or deleting tracked/staged files via scripts or shell, use `git mv` / `git rm` (or `git rm --cached` on the old path) so `.git/index` never retains an `AD` ghost of the old path.
- Refuse detached HEADs and unmerged conflicts — inspect and resolve first, never commit/push over them.
- Verify with `gh run list --repo <org>/<repo>` after pushes and `curl` the live URL where applicable.

## Bulk helper (`github_helper.py`)

Script: `/home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py`
(run with `~/gitland/python_venv/bin/python`, **not** the default `python3`).
Handles website repos (`website_repos` + `~/gitland/vishvAsa/*` scan) and regular/code repos (`reg_repos`, incl. `doc_curation`, `curation_utils`) plus their initialized `static/` and `content/` submodules in safe dependency order (`static` → `content` → parent).

```bash
# Dry-run status across website repos (+ submodules) or all repos:
~/gitland/python_venv/bin/python /home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py status-websites
~/gitland/python_venv/bin/python /home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py status-all

# Preview (no mutations) what push-websites or push-all would commit/rebase/push:
~/gitland/python_venv/bin/python /home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py push-websites --dry-run
~/gitland/python_venv/bin/python /home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py push-all --dry-run

# Commit and push all websites, or all repos (website_repos + reg_repos):
~/gitland/python_venv/bin/python /home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py push-websites
~/gitland/python_venv/bin/python /home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py push-all
~/gitland/python_venv/bin/python /home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py push-websites --repo vedAH_yajuH --repo rAmAnujIyam -m "Update texts"

# Push huge commit backlogs one commit at a time:
~/gitland/python_venv/bin/python /home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py push-one-by-one /home/vvasuki/gitland/vishvAsa/rAmAnujIyam/content --no-confirm

# Pull latest in every submodule-bearing checkout (with submodules):
~/gitland/python_venv/bin/python /home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py pull-all
~/gitland/python_venv/bin/python /home/vvasuki/gitland/sanskrit-coders/curation_utils/scripts/github_helper.py pull-all --sub-dir rAmAnujIyam --sub-dir vedAH_yajuH
```

- **Filtering/scoping**: `push-websites` / `push-all` / `status-*` accept `--group` and `--repo` (repeatable; `--repo` takes a repo name, `group/repo`, or path) plus `--git-base`; `-m/--message` sets the commit message (default is contextual: `Update static files` / `Update content` / `Update <repo>`).
- **Push flags**: `--dry-run` (preview only), `--no-fetch` (skip pre-fetch), `--no-rebase` (do not rebase when diverged), `--one-by-one` (push pending commits individually), `--skip-untracked` (do not stage untracked files), `--include-themes` (also commit/push `themes/sanskrit-documentation-theme-hugo` if dirty — otherwise the theme gitlink is left untouched and blocks the parent gitlink if out of sync).
- **Pull-all**: runs `git pull --recurse-submodules` in every checkout under the git base that has a `.gitmodules` (i.e. all website checkouts with `static/`/`content/` submodules). Use it to refresh local checkouts before bulk work. Scope with repeatable `--sub-dir <repo-dir-name>` (e.g. `--sub-dir rAmAnujIyam`); no `--dry-run` — it mutates working trees, so ensure they are clean first.
- **Other subcommands**: `force-rebuild` (empty `Force rebuild of site` commits across website repos to retrigger CI), `audit-workflows` / `upgrade-workflows` (GitHub Actions maintenance).
- **Safety behavior**: skips cache/bytecode junk (`__pycache__/`, `*.pyc`, `.pytest_cache/`), skips oversized files (>99 MB), refuses detached HEADs and unmerged conflicts, never uses `git pull --rebase --autostash` (fast-forwards when behind-only, rebases cleanly only on a clean working tree and aborts on conflict), and only stages parent submodule gitlinks whose submodule is clean and pushed.

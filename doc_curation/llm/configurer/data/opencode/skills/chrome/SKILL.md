---
name: chrome
description: Manages local Chrome customization via Tampermonkey userscripts — larger fonts for GitHub (PRs/issues/discussions), X Devanagari, WhatsApp/Telegram, install and edit workflows.
---

# Chrome

Use when editing, installing, or debugging local Chrome Tampermonkey userscripts and font/CSS overrides.

This is distinct from the `browser` skill (in-app OpenCode desktop browser automation via `tools.browser.*`). This skill covers the user's own Chrome profile.

## Tampermonkey scripts source of truth

Canonical location (in `vishvAsa/notes`):

`~/gitland/vishvAsa/notes/content/computing/programming/programming_languages/general_purpose/js/tampermonkey/`

- `github_PR.user.js` — GitHub CSS override: PRs, issues, discussions, commits, compare views. `@match https://github.com/*`, 25px `textarea, code, tt, pre, .markdown-body, .comment-body, .blob-code-inner, .blob-code, .react-issue-comment, .timeline-comment-group`, `line-height: 1.5`.
- `x.user.js` — X.com Devanagari enlarger: tweet text (`div[lang="mr|hi|sa|ne"]`) plus compose/reply/DM boxes — bare `textarea` covers every composer surface post-Nov-2026 redesign (which removed `tweetTextarea_*` testids; aria-labels vary by surface/locale), old contenteditable/Draft.js shapes kept as fallback, 25px, `line-height: 1.6`, `Noto Sans Devanagari, Tiro Devanagari`.
- Multi-profile note: the user drives X from the `kashcit` profile (`Profile 1` — verify via `chrome://version` profile path). Always inspect/stage Tampermonkey storage and open the dashboard under `--profile-directory="Profile 1"`, not `Default`.
- Overlay lesson (X composer, Dec 2026): the visible typed text is a mirror overlay div (`aria-hidden`, `group/overlay`, `pointer-events-none`) stacked with a `text-transparent!` textarea in one grid cell — style the shared parent (`div:has(> textarea[aria-label])`) so the overlay inherits via `font-inherit/leading-inherit`. Sizing the textarea alone is invisible. Diagnose with `copy(parentElement.innerHTML)` when computed styles say 25px but nothing looks different.
- `whatsapp_telegram.user.js` — Web Telegram/WhatsApp message enlarger (`.message, .copyable-text`, 25px, `line-height: 1.5`, plain `<style>` injection, `@grant none`).

## Workflows

### Edit a script

1. Edit the file in the notes repo above.
2. Open Tampermonkey Dashboard in Chrome → click the script → paste updated content → Save (or enable file sync if configured).
3. Bump `// @version` on every functional change (`1.0` → `1.1`, date versions like `2026-04-15` also accepted).
4. Reload the target site and verify with DevTools (`Ctrl+Shift+J`, Inspect element to confirm selectors still match after site redesigns).
5. Commit the notes file (`git commit --only <file>` in `vishvAsa/notes`).

### Agent-assisted install into the user's live Chrome

The agent cannot write into Tampermonkey's running LevelDB store directly. Instead:

1. Verify the CSS first in the in-app browser (`browser` skill): open a target page, record `getComputedStyle` before, inject the script's CSS via `evaluate`, re-measure (expect `25px` / `37.5px`), screenshot.
2. Stage the install: `xclip -selection clipboard <script.user.js>` (verified via `xclip -o | head`), then `setsid -f google-chrome --new-tab "chrome-extension://dhdgffkkebhmkfjojejmpbldmpobfkfo/options.html"` (Tampermonkey dashboard opens in the existing session).
3. User finishes with one Paste + Save (`Ctrl+V`, `Ctrl+S`) in the already-open dashboard tab — Tampermonkey requires this click by design. Never blind-automate keystrokes into the live Chrome.

### Add a new override

1. Create `<site>.user.js` in the same directory following the existing header pattern (`// ==UserScript==`, `@name`, `@namespace http://tampermonkey.net/`, `@version`, `@description`, `@match`, `@grant`).
2. Prefer `GM_addStyle` for `@grant GM_addStyle` scripts, plain `<style>` injection for `@grant none` scripts (see `whatsapp_telegram.user.js` precedent).
3. Keep the house font convention: `font-size: 25px !important; line-height: 1.5 !important;` (1.6 for Devanagari prose).
4. Use broad `@match` where the user wants site-wide coverage (e.g. `https://github.com/*` covers PRs, issues, discussions, commits) rather than one `@match` per path.
5. Install via Tampermonkey Dashboard → `+` new script → paste → Save, then commit.

## Conventions

- Font size is 25px everywhere unless the user asks otherwise.
- `!important` on all override rules (sites use highly specific CSS).
- Keep selectors minimal but cover new GitHub markup variants (`.markdown-body` is the main comment body; add `.comment-body`, `.timeline-comment-group`, `.react-issue-comment`, `.blob-code*` when comments/code regress).
- Fixed the legacy typo `var(--fontStack-)` → `var(--fontStack-monospace, monospace)`.

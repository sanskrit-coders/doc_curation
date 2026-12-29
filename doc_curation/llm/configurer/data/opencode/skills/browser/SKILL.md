---
name: browser
description: All browser work — in-app OpenCode desktop browser (tools.browser.*), agent-driven Chrome via the dedicated chrome-agent CDP profile + Playwright (logged-in sites), and the user's own Chrome Tampermonkey customization. Use for web browsing, logged-in browser automation, Kaggle/Colab/Drive web-UI control, statement downloads, or editing/installing Tampermonkey userscripts and font/CSS overrides.
---

# Browser

Three surfaces, picked by login needs:

1. **In-app browser** (`tools.browser.*` in OpenCode desktop): unauthenticated/separate profile for public pages, screenshots, console/network inspection, and local UIs (like `diff_san`).
   - Load the harness browser skill before first use and pass `focus: false` to `tools.browser.tabs.open` so tabs stay in the background without stealing focus (unless explicitly showing an artifact).
   - Always close any tab opened by the agent after use (`tools.browser.tabs.close({ tabID })` in a `try`/`finally`).
2. **Agent-driven Chrome** (`chrome-agent` CDP + Playwright, below): the logged-in surface for sites needing the user's session (Kaggle, Colab, Drive OAuth, MF Central, Ally, Goodreads, GitHub UI edits…) with **no API** available.
   - Runs **headless by default (`--headless=new`)** so it never opens a window or steals focus; switch to `--headed` only when interactive user sign-in/2FA is needed, then switch back to `--headless`.
   - Close any tab opened by the agent (`page.close()`) once finished unless parked for interactive user sign-in.
3. **User's own Chrome + Tampermonkey**: customization of the user's main profile (below) — agent stages, user pastes/saves.

## Agent-driven Chrome — chrome-agent + Playwright (canonical mechanics)

- **Never steal window focus:**
  - Launch (idempotent; enforces headless unless `--headed` or `CHROME_AGENT_HEADED=1` is passed): `~/.local/bin/chrome-agent` — runs **`--headless=new`** (`--user-data-dir=~/.config/google-chrome-agent`, `--remote-debugging-port=9222`, `--remote-debugging-address=127.0.0.1`; log: `/tmp/opencode/chrome-agent.log`), mapping no X11 window.
  - Passes `--window-size=1360,900`, `--disable-blink-features=AutomationControlled`, and a standard desktop `--user-agent` (omitting `HeadlessChrome`), so both `studio.youtube.com` and `x.com` work headlessly without stealing focus — **do not** use `--headed` for YouTube Studio or `x.com` automation.
  - Invoke `~/.local/bin/chrome-agent` at the start of unattended Playwright scripts (it automatically restarts any leftover `--headed` instance back to `--headless`). Verify with `curl -s http://127.0.0.1:9222/json/version`; it is pre-seeded with Google/Kaggle session state from `Default`.
  - **Never** call `page.bring_to_front()`, `/json/activate`, or `Page.bringToFront` during headless or background automation.
  - Only pass `--headed` (`~/.local/bin/chrome-agent --headed`) when interactive human login/2FA/captcha is required; once login completes, immediately return it to headless (`~/.local/bin/chrome-agent --headless` or plain `~/.local/bin/chrome-agent`).
- Connect from `~/gitland/python_venv/bin/python`:
  ```python
  from playwright.sync_api import sync_playwright
  with sync_playwright() as pw:
      b = pw.chromium.connect_over_cdp("http://127.0.0.1:9222")
      ctx = b.contexts[0] if b.contexts else b.new_context()
      page = ctx.new_page()
      page.goto(url, timeout=60000)
  ```
  Reuse existing pages by URL match before opening new ones, and **always close tabs opened by the agent (`page.close()`) after use** once the task/verification completes.
- **Never** pass `--remote-debugging-port` against `~/.config/google-chrome` (the user's main profile) or interrupt their main browsing windows. Never scrape cookies/passwords from other profiles.
- Login pattern: if unauthenticated, restart `chrome-agent --headed`, open the login page (`bring_to_front()`), and tell the user to sign in + complete 2FA/OTP/captcha *in that window* (never relay OTPs/passwords through chat).
  - Poll `page.url`/content until login completes, verify logged-in state visibly (avatar/username, dashboard URL), then restart `~/.local/bin/chrome-agent --headless` so focus is not stolen later.
  - Dismiss session-timeout popups (“Okay”) when they block the form.
- Downloads: set/observe the browser download dir (`~/Downloads` by default), then file the artifact into its vault location with the consuming skill's naming convention (e.g. money skill: MF Central exports → `trade/mfcentral/`, Ally statements → `trade/ally/YYYY_MM_statement.pdf`).
- Screenshots: `page.screenshot(path="/tmp/opencode/<name>.png")`, then `read()` it (mind the 1-in-5 vision budget from AGENTS.md). Some sites (PayPal/Xoom) hang >170 s under automation (bot-checks) — fall back to the user's own browser + `--sort-downloads` filing scripts.
- Publishing actions done through this browser still need the consuming skill's approval gates (exact action/text shown, explicit approval, verify result on page).

### Multi-account profiles (`chrome-agent --account`)

Run `~/.local/bin/chrome-agent --list-accounts` for the full registry. Each alias maps to an isolated `--user-data-dir`, dedicated localhost CDP port, and log `/tmp/opencode/chrome-agent[-<alias>].log`, detached via `setsid` so accounts run concurrently without port or process clashes:

| Alias | Main Chrome profile | CDP port | Google account | Agent profile dir |
|---|---|---:|---|---|
| `default` (`vishvas`) | `Default` | `9222` | `vishvas.vasuki@gmail.com` | `~/.config/google-chrome-agent` |
| `kashcid` (`kas`, `kashcit`) | `Profile 1` | `9223` | `kashcidv@gmail.com` | `~/.config/google-chrome-agent-kashcid` |
| `sb` (`samskritabharati`) | `Profile 2` | `9224` | `samskritabharatisf@gmail.com` | `~/.config/google-chrome-agent-sb` |
| `shruthi` | `Profile 3` | `9225` | `shruthi.viswanath@gmail.com` | `~/.config/google-chrome-agent-shruthi` |

- All four profiles are signed into Google/Colab. Launch headlessly with `~/.local/bin/chrome-agent --account <alias>` (or `CHROME_AGENT_ACCOUNT=<alias>`).
- Re-authentication (if a session expires): launch `~/.local/bin/chrome-agent --account <alias> --headed https://colab.research.google.com/`, let the user complete sign-in/2FA in that window, verify logged-in state, then switch back with `--headless`.
- Headless downloads: send CDP `Browser.setDownloadBehavior` (`behavior: "allow"`, `downloadPath: "~/Downloads"`) to `http://127.0.0.1:<port>/json/version`'s `webSocketDebuggerUrl` before triggering downloads (such as Colab `files.download`).
- Never copy cookies or databases from `~/.config/google-chrome/Profile *` into agent profile dirs; always sign in interactively once per account.

Consuming skills keep only their own workflows and point here for mechanics: `remote-execution` (Kaggle/Colab web UI), `comm` (Google Groups / YouTube Studio), `logging` (Goodreads / Letterboxd), `review` (GitHub pending-review UI edits), `money` (MF Central/Ally login + statement downloads).

## User's own Chrome — Tampermonkey customization

Use when editing, installing, or debugging local Chrome Tampermonkey userscripts and font/CSS overrides.

### Tampermonkey scripts source of truth

Canonical location (in `vishvAsa/notes`):

`~/gitland/vishvAsa/notes/content/computing/programming/programming_languages/general_purpose/js/tampermonkey/`

- `github_PR.user.js` — GitHub CSS override: PRs, issues, discussions, commits, compare views. `@match https://github.com/*`, 25px `textarea, code, tt, pre, .markdown-body, .comment-body, .blob-code-inner, .blob-code, .react-issue-comment, .timeline-comment-group`, `line-height: 1.5`.
- `x.user.js` — X.com Devanagari enlarger: tweet text (`div[lang="mr|hi|sa|ne"]`) plus compose/reply/DM boxes — bare `textarea` covers every composer surface post-Nov-2026 redesign (which removed `tweetTextarea_*` testids; aria-labels vary by surface/locale), old contenteditable/Draft.js shapes kept as fallback, 25px, `line-height: 1.6`, `Noto Sans Devanagari, Tiro Devanagari`.
- Multi-profile note: the user drives X from the `kashcit` profile (`Profile 1` — verify via `chrome://version` profile path). Always inspect/stage Tampermonkey storage and open the dashboard under `--profile-directory="Profile 1"`, not `Default`.
- Overlay lesson (X composer):
  - The visible typed text is a mirror overlay div (`aria-hidden`, `group/overlay`, `pointer-events-none`) stacked with a `text-transparent!` textarea in one grid cell.
  - Style the shared parent (`div:has(> textarea[aria-label])`) so the overlay inherits via `font-inherit/leading-inherit`; sizing the textarea alone is invisible.
  - Diagnose with `copy(parentElement.innerHTML)` when computed styles say 25px but nothing looks different.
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

1. Verify the CSS first in the in-app browser (surface 1 above): open a target page, record `getComputedStyle` before, inject the script's CSS via `evaluate`, re-measure (expect `25px` / `37.5px`), screenshot.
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

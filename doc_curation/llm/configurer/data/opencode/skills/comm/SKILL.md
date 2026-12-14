---
name: comm
description: Handles external communication — Gmail API OAuth 2.0 (curation_utils.google.gmail), Telegram MTProto chats/channels/PDFs (curation_utils.social.telegram), LinkedIn Posts API (curation_utils.social.linkedin), X API v2 (curation_utils.social.x_post), Instagram Login Publishing API (curation_utils.social.instagram), YouTube Studio comment moderation/replies & saved YT conversations, drafts/statuses for WhatsApp and Telegram Stories, home-school education-log updates for Supr/Vajr, ghaTanAH family event-log entries, and book/video-log lookups (Goodreads / Letterboxd). Use when looking up a mailing-list thread, reading Telegram messages or downloading channel PDFs (e.g. Granthamala), checking/moderating YouTube comments awaiting approval or saving YT conversations, authenticating social/email OAuth/MTProto, drafting/posting announcements, logging an education/class change for Supr or Vajr, logging a ghaTanAH family/personal event, or checking whether a book/film/TV show has been read/watched/logged.
---

Inspect and publish external communications cleanly in `~/gitland/python_venv`.

## Channel Support Matrix

| Channel | Tooling | Credentials / Notes |
|---|---|---|
| **Gmail** | `curation_utils.google.gmail` | OAuth client `~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json`, token `gmail_tokens.json` |
| **LinkedIn** | `curation_utils.social.linkedin` | `[linkedin]` (`client_id`, `client_secret`/`gen`, `redirect_uri="http://localhost:18765/callback"`) in `tokens.toml`, token `kunchikA/social/linkedin_tokens.json` |
| **X (`x.com`)** | Draft-only by default (`curation_utils.social.x_post`) | **X API posting requires payment** — draft to fit X's 280-char limit (doubles as WhatsApp Status). Only use `[x]` OAuth (`http://localhost:18766/callback`, `kunchikA/social/x_tokens.json`) if paid API credits are confirmed |
| **Instagram** | `curation_utils.social.instagram` | `[instagram]` (`app_id`, `app_secret`, `redirect_uri`) in `tokens.toml`, token `kunchikA/social/instagram_tokens.json`; Business/Creator account + public `https://` media URL required |
| **Telegram (Messages & Channels)** | `curation_utils.social.telegram` (Telethon MTProto) | `[telegram]` (`api_id`, `api_hash` from `my.telegram.org`) in `tokens.toml`, session `kunchikA/social/telegram.session` (`0o600`); reads personal chats & public/private subscribed channels and downloads PDFs up to 2 GB (`botfather_http` / `jyotir_bot` is Bot-API-only and cannot read user chats or channel history) |
| **YouTube** (comments, moderation, mentions) | Rust `video_curation` CLI (`~/gitland/sanskrit-coders/video_curation`, `google-youtube3`); `chrome-agent` + Playwright for Viewer posts & Mentions | Channel `@vishvasv` (`UCaW_zLS-hoBprSNfSnbkJ1w`); OAuth client `proofing/ocr_app_oauth.json`, token `proofing/youtube_tokens.json` (`youtube.force-ssl` scope; legacy `kashcit/yt_access_token.json` has a deleted OAuth client). Read-only checks freely; get approval before moderating/replying; save YT conversations under `vishvAsa.github.io/content/conversations/YT/` |
| **WhatsApp / Telegram Status** | Draft-only | Personal WhatsApp Status and Telegram User Stories lack a supported personal-account posting API here — prepare concise status text/links (`<= 280`-char X drafts double cleanly as WA Status) |
| **GitHub** (issues, PRs, comments) | `gh` CLI | Prepend the same `Sent by <LLM name> on behest of vishvAsa's prompt - {<PROMPT>}` attribution line as emails and other non-short posts |
| **Goodreads** (book log) | Public web — no `curation_utils` tooling/API; logged-in actions via dedicated chrome-agent + Playwright (see below) | Profile `72455655-vishvas`; read-only lookup by default — shelving/rating/Librarians posts only via the chrome-agent session, with approval |
| **Letterboxd** (video log) | Public web — no `curation_utils` tooling/API; logged-in actions via dedicated chrome-agent + Playwright (see below) | Username `vishvas`; read-only lookup by default — logging only via the chrome-agent session, with approval |

Never print, log, or commit `tokens.toml` values or cached OAuth token JSON contents.

## Workflows (invoke with `~/gitland/python_venv/bin/python`)

### Gmail (`curation_utils.google.gmail`)

1. Authorize: `python -m curation_utils.google.gmail auth`
2. Inspect latest thread: `python -m curation_utils.google.gmail latest --q "to:sanskrit-programmers@googlegroups.com OR list:sanskrit-programmers.googlegroups.com" --limit 5`
3. Preview draft: `python -m curation_utils.google.gmail send --to ... --reply-query ... --body-file /path/to/msg.md --llm-name "<ACTUAL LLM NAME>" --prompt "<PROMPT>" --dry-run`
4. Send (only after user approval): drop `--dry-run`.
5. **HTML formatting (default for Gmail):** Gmail does **not** render raw Markdown in plain-text emails. `gmail.send_email`, `gmail.send_manifest`, and the `send` / `send-manifest` CLIs therefore render Markdown (`**bold**`, `*italic*`, lists, blockquotes, tables) to Gmail-compatible **HTML with `font-size: large`** (`multipart/alternative` with a plain-text fallback) by default (`gmail.markdown_to_gmail_html`; override with `--font-size` or `--plain-only` only when explicitly requested).
6. Batch reply manifests (reconciled from archived mail streams via `doc_curation.mail_stream.reconciler`):
   - Dry-run validate: `python -m curation_utils.google.gmail send-manifest send_manifest.json --recipient-mode list-only|preserve-groups|self-only`
   - Live send (resumable via `sent_log.json`, rate-limited with 403/429 backoff; only after user approval): add `--execute --delay 6.0` (add `--only D01,D02` / `--skip ...` as needed). `bvparishat` is excluded by default.

### Telegram (`curation_utils.social.telegram`, Telethon MTProto)

> **Why MTProto instead of `botfather_http` (`jyotir_bot`):** Bot API tokens cannot read personal chats, private/subscribed channel histories (such as **Granthamala**), or files >20 MB. `curation_utils.social.telegram` uses Telethon MTProto with a personal user session (`telethon` in `~/gitland/python_venv`).

1. **One-time API credentials:** Create an app at `https://my.telegram.org` (**API development tools**) and add `api_id` / `bhaTa_api_id` (integer) and `api_hash` / `bhaTa_api_hash` (string) under `[telegram]` in `~/gitland/vvasuki-git/sysconf/kunchikA/tokens.toml` (optional: `phone = "+91..."`).
2. **One-time login** (caches `~/gitland/vvasuki-git/sysconf/kunchikA/social/telegram.session` with `0o600`):
   - Phone + OTP (+ optional 2FA password): `python -m curation_utils.social.telegram auth`
   - Or QR code scan (Telegram app -> Settings -> Devices -> Link Desktop Device): `python -m curation_utils.social.telegram auth --qr`
   - Verify: `python -m curation_utils.social.telegram whoami`
3. **Find channels / chats (e.g. Granthamala):**
   `python -m curation_utils.social.telegram dialogs --query Granthamala`
4. **Read / search messages & list PDFs:**
   - Recent messages: `python -m curation_utils.social.telegram messages --chat Granthamala --limit 30`
   - PDFs only (supports `--search`, `--after YYYY-MM-DD`, `--before YYYY-MM-DD`, `--json`):
     `python -m curation_utils.social.telegram messages --chat Granthamala --pdfs-only --limit 50`
5. **Download channel PDFs (e.g. Granthamala) with incremental sync checkpoint:**
   - Dry-run preview: `python -m curation_utils.social.telegram download --chat Granthamala --out-dir ~/Downloads/granthamala --pdfs-only --state-file ~/gitland/vishvAsa/vishvAsa.github.io/content/interests/private/pdf-lib/telegram_sync_state.json --dry-run`
   - Download only messages newer than the saved `last_message_id` / `last_message_date` (writes `<out-dir>/manifest.json` and advances `--state-file` atomically on completion; skips identical existing files and disambiguates name collisions with `__<msg_id>`):
     `python -m curation_utils.social.telegram download --chat Granthamala --out-dir ~/Downloads/granthamala --pdfs-only --state-file ~/gitland/vishvAsa/vishvAsa.github.io/content/interests/private/pdf-lib/telegram_sync_state.json`
   - You can also pass `--state-file ...` to `messages` to list only fresh posts since the last checkpoint (override anytime with `--min-id` or `--after YYYY-MM-DD`).
   - Transfers are guarded by a stall watchdog (`--stall-timeout`, default 120s) and per-file `--retries`; a half-open connection can no longer hang a run forever.
5b. **Backfill an entire channel (dedupe + resume, e.g. Granthamala archive):**
   `python -m doc_curation.scraping.telegram.channel_pdfs --chat Granthamala --out-dir ~/Downloads/granthamala --dedupe-dir /media/vvasuki/vData/text/granthasangrahaH --unique-by-size --index-file <msgs.json>`
   - `--dedupe-dir` skips any file whose exact byte size already exists in the local library; `--unique-by-size` keeps only the newest message id when the channel re-posts the same PDF; `--log-file` (`download_log.jsonl`) makes runs resumable; failed ids go to `<out-dir>/failed_ids.jsonl`.
6. **Send a message (only after `--dry-run` + user approval):**
   `python -m curation_utils.social.telegram send --chat ... --body-file msg.md --llm-name "<ACTUAL LLM NAME>" --prompt "<PROMPT>" --dry-run`

### LinkedIn (`curation_utils.social.linkedin`)

1. Enable **Share on LinkedIn** (`w_member_social`) and **Sign In with LinkedIn using OpenID Connect** (`openid`, `profile`) and register `http://localhost:18765/callback` in the app's **Auth** tab. Ensure `[linkedin]` in `tokens.toml` has both `client_id` and `client_secret` (or `gen`).
2. Authorize: `python -m curation_utils.social.linkedin auth` (or `exchange --code <CODE_OR_URL>`)
3. Preview: `python -m curation_utils.social.linkedin post --body-file msg.txt --llm-name ... --prompt ... --dry-run`
4. Post (after user approval): drop `--dry-run`.

### X (`x.com`, draft-only unless paid API credits exist)

> **X API posting requires payment:** By default, do **not** run live `x_post post` — prepare a draft fitting `x.com`'s **280-character** limit (which also doubles as a WhatsApp Status; skip the `Sent by ...` attribution header on short messages, or preview via `--dry-run` without `--llm-name`/`--prompt`). Only run steps 1–3 below if the user explicitly confirms paid X API credits:

1. In X Developer Portal (**User authentication settings**), enable **Read and write** and register callback `http://localhost:18766/callback`; set `[x].client_id` in `tokens.toml` (or pass `--oauth1-json` with fresh OAuth 1.0a keys).
2. Authorize: `python -m curation_utils.social.x_post auth`
3. Preview & post: `python -m curation_utils.social.x_post post --body-file msg.txt --dry-run` (omit `--llm-name`/`--prompt` for short posts; drop `--dry-run` after user approval).

### Instagram (`curation_utils.social.instagram`)

1. Use a Business/Creator Instagram account with a Meta app (**Instagram API with Instagram Login**, scopes `instagram_business_basic,instagram_business_content_publish`) and set `[instagram].app_id` + `[instagram].app_secret` in `tokens.toml`.
2. Authorize: `python -m curation_utils.social.instagram auth` (or `exchange --code <CODE>` if Meta uses an HTTPS callback).
3. Preview & post (requires public `https://` image URL): `python -m curation_utils.social.instagram post --image-url https://... --body-file caption.txt --dry-run`

### YouTube (Rust `video_curation` CLI + `chrome-agent` for Viewer posts/Mentions)

- **Primary channel:** `Vishvas Vasuki (विश्वासः)` (`@vishvasv`, channel ID `UCaW_zLS-hoBprSNfSnbkJ1w`). (Secondary channels on the same Google account include `@sampige-shrinivasa7104` and `@samskritabharatisf`; avoid switching channels permanently or switch back to `UCaW_zLS-hoBprSNfSnbkJ1w`.)
- **Saved YT conversations archive:** `/home/vvasuki/gitland/vishvAsa/vishvAsa.github.io/content/conversations/YT/_index.md` and topic subdirectories (`AchAraH/`, `gauDIyAH/`, `jyotiSham/`, `kaulam/`, `mAdhvam/`, `ramAnujIyam/`, `shAnkaras/`, `ten-vaDa-kalais/`, `misc/`).
  - Files follow the site convention: `<div class="videoEmbed" caption="Video" src="https://youtu.be/<id>"></div>` / `Source: [TW](https://youtu.be/<id>)`, optional timestamped `<details><summary>विस्तारः (द्रष्टुं नोद्यम्)</summary>` outline, and Q&A sections quoting viewer comments (`> ... - @handle`) followed by Vishvas's response.
  - Check for an existing topic/video file (e.g. `rg <VIDEO_ID> ~/gitland/vishvAsa/vishvAsa.github.io/content/conversations/YT`) before creating a new file or replying.
- **YouTube Data API v3 (pure Rust `video_curation` binary at `~/gitland/sanskrit-coders/video_curation/target/release/video_curation`):**
  - Default OAuth client `~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json`, token cache `~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/youtube_tokens.json` (scope `youtube.force-ssl`; legacy `kashcit/yt_access_token.json` has a deleted client).
  1. Authorize (one-time browser consent): `video_curation auth` (and verify with `video_curation whoami`).
  2. List held comments awaiting approval: `video_curation comments list --moderation-status heldForReview --limit 50` (also supports `published` / `likelySpam`, `--video-id ...`, `--json`, `--markdown`).
  3. Preview moderation / reply (`--dry-run` first, wait for user approval):
     - Moderate: `video_curation comments moderate --id <COMMENT_ID> --status published|rejected|heldForReview [--ban-author] --dry-run`
     - Reply: `video_curation comments reply --parent-id <COMMENT_ID> --body-file reply.md --llm-name "<ACTUAL LLM NAME>" --prompt "<PROMPT>" --dry-run`
  - **Daily held-comments notifier (`aut_275184da9001TRQjjPyXlZl2Gp`):** Cron `15 8 * * *` (`Asia/Kolkata`) runs `video_curation comments list --moderation-status heldForReview --limit 50 --markdown` and emails self (`curation_utils.google.gmail send --to self --mark-unread`) only when non-empty.
- **YouTube Studio (`chrome-agent` + Playwright, for Viewer posts & Mentions not in Data API v3, or fallback if OAuth isn't authorized yet):**
  1. **Held comments:** `https://studio.youtube.com/channel/UCaW_zLS-hoBprSNfSnbkJ1w/comments/moderate` (expand visible `#more` inside `ytcp-comment-thread`, read `#content-text`, extract `<VIDEO_ID>` from `i.ytimg.com/vi*/<VIDEO_ID>/default.webp`).
  2. **Unresponded published comments:** `https://studio.youtube.com/channel/UCaW_zLS-hoBprSNfSnbkJ1w/comments/inbox`
  3. **Viewer posts (published & held):** `https://studio.youtube.com/channel/UCaW_zLS-hoBprSNfSnbkJ1w/activity/viewer-posts/published` -> click `ytcp-chip#chip-0` -> `Held` -> `Apply` (`.../activity/viewer-posts/moderate?...`).
  4. **Mentions:** `https://studio.youtube.com/channel/UCaW_zLS-hoBprSNfSnbkJ1w/activity/mentions`
- **Moderation & replies:** Follow the **Safety & Attribution Rules** below before moderating (`Approve` / `Remove` / `Report` / `Hide user`) or posting any reply.

## Education log

Home-school education logs (local notes — not external communications; edit locally, do not send/post):

- **Supr:** `/home/vvasuki/gitland/vishvAsa/notes/content/skills/education/home_school/india/case-snapshots/Supr.md`
- **Vajr:** `/home/vvasuki/gitland/vishvAsa/notes/content/skills/education/home_school/india/case-snapshots/Vajr.md`

When the user reports an education/class change for Supr or Vajr (starting/stopping/switching a class or teacher, frequency changes, self-study, sibling taking over a slot, etc.), log it in the relevant file(s) in the format already used there:

1. Add/extend a `## YYYY-MM` section (current month) at the top of the dated log — newest first, directly after `## Routine` — with concise `-` bullets in the existing fragment style.
2. Mirror the change in `## Current classes`: add new classes (including `(self)`), remove stopped ones.
3. Mirror stopped classes in `## Past`, preserving the subject/teacher formatting used in `## Current classes`.
4. Cross-reference siblings where applicable (e.g. “Started violin classes in Supr's place” in Vajr's file when he takes over Supr's slot).

## Ghaṭanāḥ event log

Family event log (घटनाः; local notes — not external communications; edit locally, do not send/post):

- **Root:** `/home/vvasuki/gitland/vishvAsa/rahaShTippanyaH/content/ghaTanAH` (Hugo section `_index.md`, title `+घटनाः`, `order: reverseDate`; `saMskArAH.md` at the root is the summary saṃskāra checklist per person).

When the user reports a significant family/personal event to log (rather than a Supr/Vajr class change, which goes in the Education log above), create one file per event in the closest existing topical/person subdirectory (e.g. `supratyayaH/`, `vajrayudhmaH/`, `bAlyam/`, `bhRtyatA/`, `vidyA-gRham/`, `svAsthyam/`, `lokAntaram/`, `pitR-parivAraH/`; a new subdirectory needs an `_index.md` with `+++ title = "+<name>" +++` frontmatter):

1. **Filename:** `YYYY-MM-DD_<transliterated-slug>.md` (event date; slug as in neighbouring files, e.g. `2024-03-03_pUjA-naTanam.md`).
2. **Frontmatter** (copy the shape of neighbouring files in that subdirectory):
   ```yaml
   ---
   lastmod: 'YYYY-MM-DD'
   cast:
   - <Devanagari name>
   date: 'YYYY-MM-DD'
   rasyataa: 5
   title: <Devanagari title>
   topics:
   - <Devanagari topic>
   ---
   ```
3. **Body:** Sanskrit narrative prose (often `##` subheadings, hard line-breaks) recording only the facts the user reported — do not invent dialogue, dates, or details; mark approximate dates as such, mirroring existing files.
4. For saṃskāra-type events (birth, upanayana, marriage, etc.), also add the nested date/details bullet under the person's `##` heading in `saMskArAH.md`.

## Book log

Personal reading log on **Goodreads**, plus a Google Sheet text log for rāmānujīya texts (Goodreads is a public, read-only reference — no API/OAuth tooling here; the user shelves/rates/reviews in the web UI, so never claim an entry was logged unless the user confirms it):

- **Profile (Vishvas):** https://www.goodreads.com/user/show/72455655-vishvas
- **Read shelf:** https://www.goodreads.com/review/list/72455655?shelf=read (likewise `shelf=currently-reading`, `shelf=to-read`)
- **Text log (rāmānujīya texts) — Google Sheet** (`chitrANi pustakAni kathAH`, `अकाल्पनिकग्रन्थाः` tab, filter `upagaNa = रामानुजीयम्`): https://docs.google.com/spreadsheets/d/1YTU1e2CIeUXqsu06z_pfugpt3lkMeXeZLbLauOtksCQ/edit?gid=1#gid=1
- Distinct from Supr's account: https://www.goodreads.com/review/list/184092601?shelf=read (also referenced in `Supr.md` under `## Past`).

When the user asks whether a book has been read, what shelf/rating it has, or reports finishing/starting a book, look it up on the shelf/profile above (and, for rāmānujīya texts, the text-log sheet) and link the specific Goodreads book page — do not guess shelf, rating, or read dates. Note Goodreads redirects unauthenticated shelf requests to sign-in; use the signed-in browser session / `user/show` page as needed. For rāmānujīya texts from the sheet, check whether the specific text/edition already exists on Goodreads before suggesting the user add/shelf it; propose a Goodreads book addition only where no suitable edition exists.

#### Goodreads Librarians addition requests — and attending to replies

When a read text has no suitable Goodreads edition, request it in the **Goodreads Librarians Group** (group 220), folder **Adding New Books & Editions** (folder_id `120471` — new-topic form `https://www.goodreads.com/topic/new?context_id=220-goodreads-librarians-group&context_type=Group`, fields `topic[title]`, `topic[folder_id]`, `comment[body_usertext]`; completed requests are later moved to `[Closed] Added Books/Editions`). Use the template from Vishvas's own successful Aug 2025 post (topic 23205571, which got श्रीमद्-रहस्य-त्रय-सार-संस्कृतानुवादः added as book 245800664): `Title` / `* Author(s) name(s)` / `* ISBN (or ASIN)` (or "Doesn't exist.") / `* Publisher` / `* Publication Date Year/Month/Day` / `* Page count` / `* Format` / `* Description` / `* Language` / `* Link`. Show the exact drafts to the user and get approval before posting.

- **The Link is mandatory and must be a non-bookseller source** verifying *all* details incl. the cover (publisher/author/archive.org scan page; Amazon is the only bookseller exception). Librarians (e.g. Brad) will bounce requests without it — an ISBN alone is not enough. Exact-edition archive.org scans and OpenLibrary edition pages have worked; if no public source exists (print-only small-press edition), reply saying so with full title-page transcription and ask what source is acceptable.
- **Rate limit (learned Dec 2026):** only ~2–3 new topics per burst succeed; further posts are rejected with “prohibited this topic… Please try again later” for roughly an hour. Post in bursts of ≤3 with exponential backoff (60s doubling, cap ~900s) between retries, driving the chrome-agent session below.
- **Attend to replies:** periodically re-open each topic and check for librarian messages (a “message 2:” by a librarian). Reply promptly with the missing link/source or corrected metadata, politely and briefly (no attribution line — group etiquette, matching the user's own posts). When a librarian posts the added book link (`/book/show/<id>`), record it, shelf the book as **Read** and rate it (the user's standing preference for these traditional texts is **5 stars**) in the same session, and reply thanks. Then mirror the outcome in the text-log bookkeeping (e.g. the session inventory), rather than relying on chat memory.

## Video log

Personal viewing log on **Letterboxd**, plus a Google Sheet for items not on Letterboxd (Letterboxd is a public, read-only reference — no API/OAuth tooling here; the user logs watches/ratings/reviews in the web UI, so never claim an entry was logged unless the user confirms it):

- **Profile (vishvas):** https://letterboxd.com/vishvas/ — diary, reviews, lists, and watchlist under the same prefix (`/diary/`, `/reviews/`, `/lists/`, `/watchlist/`)
- **Supplemental sheet (items not on Letterboxd) — Google Sheet** (`chitrANi pustakAni kathAH`, `videos` tab): https://docs.google.com/spreadsheets/d/1YTU1e2CIeUXqsu06z_pfugpt3lkMeXeZLbLauOtksCQ/edit?gid=0#gid=0
- **Local backup:** `/home/vvasuki/gitland/vishvAsa/kAvyam/content/AsvAdaH/videos/letterbox/` (`diary.csv`, `ratings.csv`, `reviews.csv`, `watched.csv`, `watchlist.csv`; last export 2024-06-29, so stale vs. the live site — prefer live)

When the user asks whether a film/TV show/episode has been watched or logged, or reports watching something, check the live profile and the supplemental sheet: sweep all paginated `/vishvas/films/` pages plus `/watchlist/` and `/lists/` for the title/slug (TV episodes also appear in the films list). A `404` at `/vishvas/film/<slug>/` while the global `/film/<slug>/` exists means it is not in the Letterboxd log (check the sheet before concluding it was not watched). Link the specific Letterboxd film/review page rather than guessing dates or ratings.

### Logged-in browser automation — chrome-agent + Playwright (not the in-app browser)

For web-UIs with no API here (Goodreads shelving/rating and Librarians-group addition posts, Letterboxd logging), use the dedicated CDP Chrome — **not** the OpenCode in-app browser (a separate, unauthenticated profile) and **never** the user's main Chrome profile:

1. Launch (idempotent; no-ops if already listening): `~/.local/bin/chrome-agent` — uses `--user-data-dir=~/.config/google-chrome-agent`, `--remote-debugging-port=9222`, `--remote-debugging-address=127.0.0.1`, `DISPLAY=:1` (log: `/tmp/opencode/chrome-agent.log`). Verify with `curl -s http://127.0.0.1:9222/json/version`.
2. Drive it from `~/gitland/python_venv/bin/python` via Playwright: `sync_playwright().chromium.connect_over_cdp("http://127.0.0.1:9222")`, then `browser.contexts[0]` (`pages[0]` or `new_page()`; `bring_to_front()` when parking a tab for the user to sign in). Full setup notes also live in the `text-extraction-ocr` skill (Remote execution rules).
3. **Never** pass `--remote-debugging-port` against `~/.config/google-chrome` or interrupt the user's main browsing windows. The user signs in interactively in the chrome-agent window (never ask for or store passwords; do not scrape cookies from other profiles — their Goodreads cookies may be logged-out anonymous sessions anyway). Verify the logged-in state in the agent browser (e.g. username/avatar present, shelf URL not redirecting to sign-in) before acting.
4. Publishing actions in this browser (shelf/rating changes, group posts) still follow the Safety rules below: show the exact action/text and get approval first, then verify the result on the page (shelf state, rating, posted topic) before reporting it as done.

## Safety & Attribution Rules

- **Mandatory draft approval before publishing/sending:** Always run `--dry-run`, show the exact recipient/platform, thread/target, and full text to the user, and wait for explicit approval before sending/posting.
- **Draft presentation format:** When displaying email/post drafts in review artifacts or replies (including messages already sent), render them as proper Markdown inside `<details open><summary>...</summary>...</details>` blocks — **not** inside raw fenced code blocks (` ```text `).
- **Always prepend attribution with the actual LLM name (except short messages):** Every non-short message or post (emails, Telegram messages, GitHub issues/PRs/comments, LinkedIn posts, long Instagram captions, etc.) sent, posted, or drafted on the user's behalf must begin with:
  ```text
  Sent by <LLM name> on behest of vishvAsa's prompt - {<PROMPT>}
  ```
  followed by a blank line before the body (`gmail.prepend_agent_attribution(...)` / `--llm-name` + `--prompt`). Skip this attribution line for short messages (e.g., `<= 280`-character X posts and WhatsApp/Telegram Statuses).
  `<LLM name>` must be the **underlying LLM model name** (e.g., `Gemini 4 Hydrogen`, `Gemini 4 Argon`, `Claude Opus 4.6`, `GPT-5.4`) — **never** a harness, CLI, or IDE name (`Antigravity`, `OpenCode`, `Copilot`, `Kilo`, `Muse`, `Vibe`, `Junie`, `IntelliJ Air`, `Claude Code`). If the active model name is not already explicit in context, check the harness session log or settings (e.g., `~/.gemini/antigravity-cli/log/acp-server-*.log` or `~/.gemini/antigravity-cli/settings.json`) before drafting.
- Never bypass expired/missing OAuth consent or scrape browser cookies/sessions; run the official OAuth consent flow or report the missing credential cleanly.

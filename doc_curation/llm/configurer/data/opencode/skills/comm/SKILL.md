---
name: comm
description: Handles external communication — Gmail, Google Groups (own/manage; subscription toggles), Telegram MTProto (chats/channels/PDFs), LinkedIn, X, Instagram, WhatsApp Status posting and Telegram Status drafts, plus shared safety/attribution rules (referring to yt-pub and video-making for YouTube publishing and video production). Use for mailing-list threads, Google Groups management, Telegram reads/PDFs, OAuth/MTProto auth, or announcements.
---

Inspect and publish external communications cleanly in `~/gitland/python_venv`.

## Channel Support Matrix

Credential, OAuth client, token cache, and session file paths live in the `keys` skill (never print, log, or commit credential values).

| Channel | Tooling | Credentials / Notes |
|---|---|---|
| **Gmail** | `curation_utils.google.gmail` | Google OAuth client & Gmail token (`keys` skill) |
| **Google Groups** (own/manage list, subscriptions) | API first (Directory/Groups Settings — Workspace groups only); `chrome-agent` UI fallback for personal `@googlegroups.com` | Read-only Groups token (`keys` skill); see the Google Groups section |
| **LinkedIn** | `curation_utils.social.linkedin` | LinkedIn API credentials & token cache (`keys` skill) |
| **X (`x.com`)** | Draft-only API (`curation_utils.social.x_post`); live `chrome-agent` Web UI (`@dyugangaa` on `9222`, `@agnimaan` on `9223`) | API posting needs paid credits; Web sessions live on `chrome-agent` (`browser` skill) |
| **Instagram** | `curation_utils.social.instagram` + `doc-curation social post --instagram` (`@vishvaasah` on `9222`) | API needs Business/Creator + `https://` media URL (`keys` skill); Web UI posting & DMs (`/direct/inbox/`) live on `9222` |
| **Facebook** | Live `chrome-agent` Web UI (`9222`) | Personal + `Dyugangā` page, `/notifications/`, and `/messages/` Messenger live on `9222` |
| **Telegram (Messages & Channels)** | `curation_utils.social.telegram` (`grammers` MTProto) + `doc-curation telegram audit` | Telegram API credentials & MTProto session (`keys` skill); see the Telegram section |
| **YouTube** (video creation, publishing, comments, archives) | `video-making` skill (creation & audits) + `yt-pub` skill (upload, Studio, archiving) | Channel `@vishvasv`; both skills use `video_curation` + `chrome-agent` |
| **WhatsApp** (offline archive, live Web audit & send; Status posting) | `doc-curation whatsapp` (`audit`, `salient`, `person`, `web`, `send`); text Status via `doc-curation social post` | Offline `/media/vvasuki/vData/text/whatsapp/<YYYY-MM-DD>/` + live WhatsApp Web in `chrome-agent`; no supported personal-account sending API here (`send` and Status drive the Web UI) |
| **GitHub** (issues, PRs, comments) | `gh` CLI | Prepend the attribution line (see Safety & Attribution Rules) |

Never print, log, or commit API keys, tokens, or session contents (`keys` skill). Local family/education/book/video logs live in the `logging` skill.

## Gmail (`curation_utils.google.gmail`)

1. Authorize: `python -m curation_utils.google.gmail auth` (consents `gmail.readonly`, `gmail.send`, `gmail.modify`)
2. Inspect latest thread: `python -m curation_utils.google.gmail latest --q "to:sanskrit-programmers@googlegroups.com OR list:sanskrit-programmers.googlegroups.com" --limit 5`
3. Mark messages as read: `python -m curation_utils.google.gmail mark-read --q 'is:unread "Run failed"' --dry-run` (drop `--dry-run` to remove `UNREAD` via `messages.batchModify`; also accepts `--id <MSG_ID>`)
4. Preview CLI send: `python -m curation_utils.google.gmail send --to ... --reply-query ... --body-file /path/to/msg.md --llm-name "<ACTUAL LLM NAME>" --prompt "<PROMPT>" --dry-run`
   - `--dry-run` only prints to stdout locally — it does **not** create a draft in Gmail **Drafts** (the CLI token lacks `gmail.compose`).
   - Whenever staging a draft for the user to view, edit, attach files, or send from their own browser, **always create a real server-side Gmail Draft via step 8 (`chrome-agent` web UI)** so it appears in Gmail **Drafts**.
5. Send (only after user approval): drop `--dry-run`.
6. **HTML formatting (default for Gmail):**
   - Gmail does **not** render raw Markdown in plain-text emails.
   - `gmail.send_email`, `gmail.send_manifest`, and the `send` / `send-manifest` CLIs therefore render Markdown (`**bold**`, `*italic*`, lists, blockquotes, tables) to Gmail-compatible **HTML with `font-size: large`** by default.
   - The message is `multipart/alternative` with a plain-text fallback (`gmail.markdown_to_gmail_html`).
   - Override with `--font-size` or `--plain-only` only when explicitly requested.
7. Batch reply manifests (reconciled from archived mail streams via `doc_curation::mail_stream::reconciler`):
   - Dry-run validate: `python -m curation_utils.google.gmail send-manifest send_manifest.json --recipient-mode list-only|preserve-groups|self-only`
   - Live send (only after user approval): add `--execute --delay 6.0` (add `--only D01,D02` / `--skip ...` as needed).
   - Live sends are resumable via `sent_log.json` and rate-limited with 403/429 backoff.
   - `bvparishat` is excluded by default.
8. **Gmail web UI drafts (`chrome-agent` — required whenever user needs to see the draft in Gmail, or when attachments are needed):**
   - Because the Gmail OAuth token (`keys` skill) lacks `gmail.compose`, `--dry-run` only prints locally; staging a visible browser draft requires creating it in Gmail web UI via `chrome-agent` and confirming the **Drafts** save.
   - Gmail's Reply-All control is an icon-only `<button aria-label="Reply to all">` (empty `innerText`), so text-matching selectors fall through to single-recipient Reply.
   - Discard any existing single-recipient draft first, click `button[aria-label="Reply to all"]`, and verify all `To`/`Cc` chips (`[data-hovercard-id]`/`span[email]`) inside the compose form.
   - Gmail enforces `TrustedHTML` CSP (`innerHTML` throws); set text via `textContent`/`innerText` and dispatch an `input` event.

## Google Groups (groups I own/manage; member subscriptions)

- **API first; browser only where the API cannot reach.** Try the official APIs below; fall back to the chrome-agent UI only on documented API ineligibility (account/domain type), never for convenience.
- Setup (done; re-check before API use): APIs `admin.googleapis.com` + `groupssettings.googleapis.com` enabled in proofing project `921715142953` (`gcloud services enable admin.googleapis.com groupssettings.googleapis.com --project=921715142953`).
- Groups OAuth token (path and scopes in `keys` skill) holds readonly directory/settings scopes (`admin.directory.group.readonly`, `admin.directory.group.member.readonly`, `apps.groups.settings`).
- Personal `@googlegroups.com` groups are API-ineligible — verified with correct scopes + enabled APIs, do not retry:
  - Directory API → `404 Domain not found` / members `403 Not Authorized`: a consumer account has no Workspace customer/domain.
  - Groups Settings API GET → `400 Invalid Value`; it also never covers email delivery/subscriptions (Google excludes those).
- Workspace domain groups (different account): use the Directory API first.
  - List a user's groups: `GET https://admin.googleapis.com/admin/directory/v1/groups?userKey=<user>`.
  - Read/change delivery: `GET`/`PUT .../groups/{group}/members/{member}` — `delivery_settings` (`ALL_MAIL`/`DIGEST`/`DAILY`/`NONE`) appears on get/insert/update only, not list. Write scopes differ from the readonly token above; re-consent before any write.
  - Group settings (posting/moderation/access): Groups Settings API `GET`/`PATCH https://www.googleapis.com/groups/v1/groups/{group}`.
- Local message archives for these lists: `~/gitland/hindu-comm/mail_stream/<group>/` — provenance/tooling and the API-vs-scrape archiving rule in the `archival-cataloging` skill, "Blog and mail-stream archives" (`doc-curation mail-stream` / `doc_curation::mail_stream::{projects,ramanuja_org}`); refer there, do not duplicate it here.
- The UI procedures below are the fallback for personal `@googlegroups.com` groups (logged-in `chrome-agent`, see "Logged-in browser automation"); verify the signed-in account button first.
- Listing is read-only and free; any subscription toggle (own or a member's) needs the exact group/member and current → new values shown, plus explicit approval, then a reload-and-verify.

### List groups I own/manage

1. Open `https://groups.google.com/` in chrome-agent, click the search combobox, then click the suggestion chip **Groups that I own/manage**.
2. Read the `1–N of N` count and rows (name, group address, joining date, own subscription).
- The chip result is authoritative for own/manage; `https://groups.google.com/my-groups` lists every joined group, so confirm manage status there via the group's About page (Owners/Managers).
- Automation gotcha: row text lists all four subscription options regardless of state; the current value is the `aria-selected="true"` option in the `Subscription mode` listbox.

### Toggle a member's subscription (owner/manager)

1. Open `https://groups.google.com/g/<group>/members` — table: Member | Role | Joining date | Subscription | Posting (paginated; `Export list` downloads the roster).
2. Locate the member's row and read its current Subscription value.
3. Show `<member>: <current> -> <new>` and wait for approval; then select the new value.
4. Leave Role and Posting untouched unless asked; reload the page and verify the row now shows the new value.
- Values on this page: **All email** (= **Each email** elsewhere), **Digest**, **Abridged**, **No email**.

### Toggle my own subscription

1. Quickest: the Subscription dropdown on the group's row at `https://groups.google.com/my-groups`.
2. Or direct: `https://groups.google.com/g/<group>/membership` → Subscription → **Save changes**.
- **Digest** bundles up to 25 complete messages daily; **Abridged** sends daily summaries of up to 150; both need the group's conversation history on.
- Verify after saving by reloading and re-reading the selected option (see the `aria-selected` gotcha above).

## Telegram (`curation_utils.social.telegram`, Telethon MTProto)

> **Why MTProto instead of `botfather_http` (`jyotir_bot`):** Bot API tokens cannot read personal chats, private/subscribed channel histories (such as **Granthamala**), or files > 20 MB. `curation_utils.social.telegram` uses Telethon MTProto with a personal user session (`telethon` in `~/gitland/python_venv`) and downloads PDFs up to 2 GB.

1. **One-time API credentials:** create an app at `https://my.telegram.org` (**API development tools**) and store credentials per the `keys` skill.
2. **One-time login** (session cache path in the `keys` skill):
   - Phone + OTP (+ optional 2FA password): `python -m curation_utils.social.telegram auth`
   - Or QR code scan (Telegram app -> Settings -> Devices -> Link Desktop Device): `python -m curation_utils.social.telegram auth --qr`
   - Verify: `python -m curation_utils.social.telegram whoami`
3. **Find channels / chats (e.g. Granthamala):** `python -m curation_utils.social.telegram dialogs --query Granthamala`
4. **Read / search messages & list PDFs:**
   - Recent messages: `python -m curation_utils.social.telegram messages --chat Granthamala --limit 30`
   - PDFs only: `python -m curation_utils.social.telegram messages --chat Granthamala --pdfs-only --limit 50`
   - `messages` supports `--search`, `--after YYYY-MM-DD`, `--before YYYY-MM-DD`, `--json`.
5. **Download channel PDFs (e.g. Granthamala) with incremental sync checkpoint:**
   - Dry-run preview: `python -m curation_utils.social.telegram download --chat Granthamala --out-dir ~/Downloads/granthamala --pdfs-only --state-file ~/gitland/vishvAsa/vishvAsa.github.io/content/interests/private/pdf-lib/telegram_sync_state.json --dry-run`
   - Live download: the same command without `--dry-run`.
   - It fetches only messages newer than the saved `last_message_id` / `last_message_date`.
   - It writes `<out-dir>/manifest.json` and advances `--state-file` atomically on completion.
   - It skips identical existing files and disambiguates name collisions with `__<msg_id>`.
   - Pass `--state-file ...` to `messages` to list only fresh posts since the last checkpoint (override anytime with `--min-id` or `--after YYYY-MM-DD`).
   - Transfers are guarded by a stall watchdog (`--stall-timeout`, default 120s) and per-file `--retries`; a half-open connection can no longer hang a run forever.
6. **Backfill an entire channel (dedupe + resume, e.g. Granthamala archive):**
   - Command: `doc-curation telegram-pdfs --chat Granthamala --out-dir ~/Downloads/granthamala --dedupe-dir /media/vvasuki/vData/text/granthasangrahaH --unique-by-size --index-file <msgs.json>`
   - `--dedupe-dir` skips any file whose exact byte size already exists in the local library.
   - `--unique-by-size` keeps only the newest message id when the channel re-posts the same PDF.
   - `--log-file` (`download_log.jsonl`) makes runs resumable.
   - Failed ids go to `<out-dir>/failed_ids.jsonl`.
7. **Send a message (only after `--dry-run` + user approval):** `python -m curation_utils.social.telegram send --chat ... --body-file msg.md --llm-name "<ACTUAL LLM NAME>" --prompt "<PROMPT>" --dry-run`
8. **Audit user DMs against `janaH/` dossiers:** `doc-curation telegram audit --min-dm 4` (single-session MTProto scan via `curation_utils::social::telegram::audit_user_dms_sync`; matches `tg_id`, `@username`/`t.me/`, and phone against `janaH/`, reporting `missing_dm_janah`, `stale_dm_janah`, and `newer_dm_janah`; supports `--json`, `--sample-limit`, `--max-dialogs`, `--only-named`).

## LinkedIn (`curation_utils.social.linkedin`)

1. App setup: enable **Share on LinkedIn** (`w_member_social`) and **Sign In with LinkedIn using OpenID Connect** (`openid`, `profile`), register `http://localhost:18765/callback`, and store app credentials per the `keys` skill.
2. Authorize: `python -m curation_utils.social.linkedin auth` (or `exchange --code <CODE_OR_URL>`)
3. Preview: `python -m curation_utils.social.linkedin post --body-file msg.txt --llm-name ... --prompt ... --dry-run`
4. Post (after user approval): drop `--dry-run`.

## X (`x.com`, draft-only API; `chrome-agent` Web sessions)

> **X API posting requires payment.** By default, do **not** run live `x_post post`.

- **Live Web inspection via `chrome-agent` (`browser` skill):**
  - `@dyugangaa` runs on CDP `9222` (`default`) and `@agnimaan` runs on CDP `9223` (see the `browser` skill's multi-account profiles).
  - Run `doc-curation x web --account dyugangaa|agnimaan [--mode all|notifications|replies|chat]` to extract notifications, replies, and (once unlocked) X Chat previews headlessly (alongside `/media/vvasuki/vData/text/x/` exported archives when available).
  - Encrypted X Chat (`/i/chat`) redirects to `/i/chat/pin/recovery` until the 4-digit X Chat PIN is entered once in `--headed` mode for that profile.
- Prepare a draft fitting `x.com`'s **280-character** limit; it doubles as a WhatsApp Status (and as a Telegram Story, which also has no posting API here).
- Skip the `Sent by ...` attribution header on such short messages, or preview via `--dry-run` without `--llm-name`/`--prompt`.
- **Post a short text to X + WhatsApp Status (+ optional Instagram) (`doc-curation social post`):**
  - Preview first: `doc-curation social post --body-file msg.txt [--instagram] --dry-run` (verifies logins/composers without posting; `--instagram` also renders a quote-card PNG when `--instagram-image` is omitted), show the draft + card for approval per the Safety rules, then drop `--dry-run`.
  - A live run posts to X (default `@dyugangaa`; `--x-account agnimaan` supported), WhatsApp text Status, and (with `--instagram` or `--instagram-image`) Instagram Web UI (`@vishvaasah`); use `--skip-x` / `--skip-whatsapp` to narrow targets and `--json` for permalinks.
  - Gotchas: enforces X's 280-char limit; refuses on handle mismatch, text-insert mismatch, or non-unique Send/Share buttons; revives hung WhatsApp tabs by reload. Details: `doc-curation social post --help`.
- Run steps 1–3 below only if the user explicitly confirms paid X API credits:

1. In X Developer Portal (**User authentication settings**), enable **Read and write**, register callback `http://localhost:18766/callback`, and configure client/token storage per the `keys` skill.
2. Authorize: `python -m curation_utils.social.x_post auth`
3. Preview & post: `python -m curation_utils.social.x_post post --body-file msg.txt --dry-run` (omit `--llm-name`/`--prompt` for short posts; drop `--dry-run` after user approval).

## Instagram & Facebook (`curation_utils.social.instagram`; `chrome-agent` Web sessions)

1. Use a Business/Creator Instagram account with a Meta app (**Instagram API with Instagram Login**, scopes `instagram_business_basic,instagram_business_content_publish`), and store app credentials per the `keys` skill.
2. Authorize: `python -m curation_utils.social.instagram auth` (or `exchange --code <CODE>` if Meta uses an HTTPS callback).
3. Preview & post (requires public `https://` image URL): `python -m curation_utils.social.instagram post --image-url https://... --body-file caption.txt --dry-run`
4. **Live Web posting & inspection via `chrome-agent` `default` (CDP `9222`, `browser` skill):**
   - **Instagram (`@vishvaasah`) posting:** when API credentials or a public image URL aren't set, use `doc-curation social post --body-file caption.txt --skip-x --skip-whatsapp --instagram [--instagram-image img.png]` (dry-run + approval first; auto-renders a Devanāgarī quote card via Chrome HarfBuzz when `--instagram-image` is omitted).
   - **Instagram (`@vishvaasah`) DMs:** `https://www.instagram.com/direct/inbox/` and `/direct/requests/` work headlessly without extra login prompts.
   - **Facebook (`Vishvas Recreated Rareuse Vasuki` + `Dyugangā द्युगङ्गा`):** `https://www.facebook.com/notifications/` and `https://www.facebook.com/messages/` (Messenger) work headlessly on `9222`.

## YouTube

- Video creation, TTS/SRT alignment, correctness auditing, and pre-publish legal review live in the `video-making` skill.
- YouTube uploads, captions, playlists, Studio end screens/moderation, Hugo conversation mirrors, and `vishvasa-videos` archiving live in the `yt-pub` skill (while moderation approvals and reply attribution follow the Safety & Attribution Rules below).

### Logged-in browser automation — chrome-agent + Playwright (not the in-app browser)

For web-UIs with no usable API here (such as Google Groups personal-group fallback: own/manage listing and subscription toggles), use the dedicated CDP Chrome per the `browser` skill's agent-driven Chrome section — **not** the OpenCode in-app browser and **never** the user's main Chrome profile.

- Verify the logged-in state in the agent browser before acting.
- Publishing actions in this browser still follow the Safety rules below: show the exact action/text, get approval first, and verify the result on the page before reporting done.
- For Goodreads/Letterboxd browser logging, use the `logging` skill.

## Safety & Attribution Rules

- **API before browser automation:** use official APIs whenever they support the operation and the account is eligible; use logged-in browser (`chrome-agent`) only where no API exists or the API proves ineligible (insufficient scopes, wrong account/domain type) — record that evidence in the reply.
- **Mandatory draft approval before publishing/sending:** Always run `--dry-run`, show the exact recipient/platform, thread/target, and full text to the user, and wait for explicit approval before sending/posting.
- **Attachments before cover message:** Never send a message claiming files are attached until the attachments are already sent and verified (for separate-turn channels like WhatsApp, upload/verify `--attach` files first, then send the accompanying text).
- **No unverified third-party claims:** Never state or imply in an external message that a lawyer, advocate, CA, or other advisor is reviewing or handling a matter unless you know the user has actually hired one for that purpose.
- **Sign-off default:** Unless specified otherwise, sign off emails and messages with just my first name (`Vishvas`).
- **Addressing recipients (channels vs. DMs):** In group channels, tag/mention the person (e.g., `@mention`) instead of addressing them by plain name; in DMs, omit the recipient's name altogether (especially to friends).
- **Draft presentation format:**
  - Applies when displaying email/post drafts in review artifacts or replies (including messages already sent).
  - Render them as proper Markdown inside `<details open><summary>...</summary>...</details>` blocks.
  - Do **not** use raw fenced code blocks (` ```text `).
- **Always prepend attribution with the actual LLM name (with exceptions):**
  - Every non-exempt message or post (emails, Telegram messages, GitHub issues/PRs/comments, LinkedIn posts, long Instagram captions, etc.) sent, posted, or drafted on the user's behalf must begin with:
    ```text
    Sent by <LLM name> on behest of vishvAsa's prompt - {<PROMPT>}
    ```
  - Follow it with a blank line before the body (`gmail.prepend_agent_attribution(...)` / `--llm-name` + `--prompt`).
  - **Exemptions (skip this header):** short messages (`<= 280`-character X posts, WhatsApp/Telegram Statuses, short YouTube comment replies/link pointers) and communications (emails, WhatsApp, filings) with advocates, courts, or institutional legal/financial entities (exception: **include** the header for Manju / Mesha).
  - `<LLM name>` must be the **underlying LLM model name** (e.g., `Gemini 4 Hydrogen`, `Gemini 4 Argon`, `Claude Opus 4.6`, `GPT-5.4`).
  - Never use a harness, CLI, or IDE name (`Antigravity`, `OpenCode`, `Copilot`, `Kilo`, `Muse`, `Vibe`, `Junie`, `IntelliJ Air`, `Claude Code`).
  - If the active model name is not already explicit in context, check the harness session log or settings (e.g., `~/.gemini/antigravity-cli/log/acp-server-*.log` or `~/.gemini/antigravity-cli/settings.json`) before drafting.
- Never bypass expired/missing OAuth consent or scrape browser cookies/sessions; run the official OAuth consent flow or report the missing credential cleanly.

## Contacts & WhatsApp Archive (`doc-curation whatsapp`)

- **Google Contacts `notes` vs. structured `phone` field:**
  - Numbers kept only in Google Contacts `notes` (and mirrored under `### Google Contacts Notes` in `janaH/`) are placed there so WhatsApp and other phone-syncing apps do **not** share contact/status updates with those people.
  - **Never** promote a `notes`-only phone number into Google Contacts' structured `phoneNumbers` field or `janaH/` frontmatter `phone = ...` without explicit user approval.
- **Offline WhatsApp audit & `ME:`-anchored scan:**
  - Run `doc-curation whatsapp audit`, `doc-curation whatsapp salient` (anchored on Vishvas's `from_me = 1` / `] ME:` lines to skip bystander noise), or `doc-curation whatsapp person --query <PHONE|NAME>` against `/media/vvasuki/vData/text/whatsapp/<YYYY-MM-DD>/`.
  - The matcher resolves `@lid` via `jid_map` + `wa.db` (`wa_contacts` / `wa_block_list`) and indexes both frontmatter `phone` and body/`### Google Contacts Notes` numbers (ASCII and Devanāgarī digits).
- **Live WhatsApp Web audit (`doc-curation whatsapp web`):**
  - `chrome-agent` (`default`, CDP `9222`) maintains its own independent WhatsApp Web Linked Device (do not clone `Default`'s WhatsApp Web storage or click Log out on a cloned session, as Signal key collisions drop messages and can log out the primary Chrome device).
  - Run `doc-curation whatsapp web [--since YYYY-MM-DD]` to summarize active DMs/groups from `model-storage` IndexedDB since the last offline dump and flag missing `janaH/` dossiers.
  - Pass `--chat "<NAME|PHONE>" [--scrolls N]` to extract decrypted messages and `[data-id]` document cards; add `--download-pattern REGEX ... --download-dir DIR` to click matching attachments via CDP `Browser.setDownloadBehavior`.
  - `--chat` brings the WhatsApp Web tab to front (`Page.bringToFront`), recovers stale renderer tabs automatically, expands `"Read more"` spans, and splits quoted-reply previews (`[replying to: ...]`, `WaWebMessage.quoted`) from the replier's own `text` so quoted sentences are never misattributed to the replier.
  - Send a DM or attachment via `doc-curation whatsapp send --chat "<NAME|PHONE>" (--body ... | --body-file ...) [--attach FILE ...] --dry-run` (verifies target, sends `--attach` files first, then sends text; drop `--dry-run` after approval).
  - Post a text Status with `doc-curation social post --body-file msg.txt` (see the X section's `social post` bullet for flags/gotchas).
  - If WhatsApp Web displays the QR screen, switch to `~/.local/bin/chrome-agent --headed https://web.whatsapp.com/`, have the user scan the QR code, then return to `--headless` (keeping the `web.whatsapp.com` tab open in headless mode preserves real-time sync).

---
name: comm
description: Handles external communication — Gmail, Google Groups (own/manage; subscription toggles), Telegram MTProto (chats/channels/PDFs), LinkedIn, X, Instagram, YouTube (uploads, subtitles, playlists, end screens, comments, saved conversations), WhatsApp/Telegram Status drafts — plus local logs (Supr/Vajr education, ghaTanAH events, Goodreads/Letterboxd). Use for mailing-list threads, Google Groups management, Telegram reads/PDFs, YouTube publishing/moderation/archives, OAuth/MTProto auth, announcements, family/class logs, or Goodreads/Letterboxd lookups.
---

Inspect and publish external communications cleanly in `~/gitland/python_venv`.

## Channel Support Matrix

All paths below `kunchikA/` are under `~/gitland/vvasuki-git/sysconf/` (`tokens.toml` is `~/gitland/vvasuki-git/sysconf/kunchikA/tokens.toml`). The Google OAuth client for Gmail and YouTube is `kunchikA/google/proofing/ocr_app_oauth.json`.

| Channel | Tooling | Credentials / Notes |
|---|---|---|
| **Gmail** | `curation_utils.google.gmail` | OAuth client above; token `kunchikA/google/proofing/gmail_tokens.json` |
| **Google Groups** (own/manage list, subscriptions) | API first (Directory/Groups Settings — Workspace groups only); `chrome-agent` UI fallback for personal `@googlegroups.com` | Token `kunchikA/google/proofing/groups_tokens.json` (read scopes); see the Google Groups section |
| **LinkedIn** | `curation_utils.social.linkedin` | `[linkedin]` in `tokens.toml`; token `kunchikA/social/linkedin_tokens.json` |
| **X (`x.com`)** | Draft-only by default (`curation_utils.social.x_post`) | Posting needs paid API credits — see the X section |
| **Instagram** | `curation_utils.social.instagram` | `[instagram]` in `tokens.toml`; token `kunchikA/social/instagram_tokens.json`; Business/Creator account + public `https://` media URL required |
| **Telegram (Messages & Channels)** | `curation_utils.social.telegram` (Telethon MTProto) | `[telegram]` in `tokens.toml`; session `kunchikA/social/telegram.session` (`0o600`); see the Telegram section |
| **YouTube** (uploads, subtitles, playlists, comments, mentions) | Rust `video_curation` CLI; `chrome-agent` + Playwright for End screens, Viewer posts & Mentions | Channel `@vishvasv`; see the YouTube section |
| **WhatsApp / Telegram Status** | Draft-only | No supported personal-account posting API here — prepare concise status text/links |
| **GitHub** (issues, PRs, comments) | `gh` CLI | Prepend the attribution line (see Safety & Attribution Rules) |
| **Goodreads** (book log) | Public web — no `curation_utils` tooling/API | Read-only by default; see the Book log section |
| **Letterboxd** (video log) | Public web — no `curation_utils` tooling/API | Read-only by default; see the Video log section |

Never print, log, or commit `tokens.toml` values or cached OAuth token JSON contents.

## Gmail (`curation_utils.google.gmail`)

1. Authorize: `python -m curation_utils.google.gmail auth`
2. Inspect latest thread: `python -m curation_utils.google.gmail latest --q "to:sanskrit-programmers@googlegroups.com OR list:sanskrit-programmers.googlegroups.com" --limit 5`
3. Preview draft: `python -m curation_utils.google.gmail send --to ... --reply-query ... --body-file /path/to/msg.md --llm-name "<ACTUAL LLM NAME>" --prompt "<PROMPT>" --dry-run`
4. Send (only after user approval): drop `--dry-run`.
5. **HTML formatting (default for Gmail):**
   - Gmail does **not** render raw Markdown in plain-text emails.
   - `gmail.send_email`, `gmail.send_manifest`, and the `send` / `send-manifest` CLIs therefore render Markdown (`**bold**`, `*italic*`, lists, blockquotes, tables) to Gmail-compatible **HTML with `font-size: large`** by default.
   - The message is `multipart/alternative` with a plain-text fallback (`gmail.markdown_to_gmail_html`).
   - Override with `--font-size` or `--plain-only` only when explicitly requested.
6. Batch reply manifests (reconciled from archived mail streams via `doc_curation::mail_stream::reconciler`):
   - Dry-run validate: `python -m curation_utils.google.gmail send-manifest send_manifest.json --recipient-mode list-only|preserve-groups|self-only`
   - Live send (only after user approval): add `--execute --delay 6.0` (add `--only D01,D02` / `--skip ...` as needed).
   - Live sends are resumable via `sent_log.json` and rate-limited with 403/429 backoff.
   - `bvparishat` is excluded by default.
7. **Gmail web UI drafts (`chrome-agent`, when API lacks `gmail.compose` or attachments are needed):**
   - Gmail's Reply-All control is an icon-only `<button aria-label="Reply to all">` (empty `innerText`), so text-matching selectors fall through to single-recipient Reply.
   - Discard any existing single-recipient draft first, click `button[aria-label="Reply to all"]`, and verify all `To`/`Cc` chips (`[data-hovercard-id]`/`span[email]`) inside the compose form.
   - Gmail enforces `TrustedHTML` CSP (`innerHTML` throws); set text via `textContent`/`innerText` and dispatch an `input` event.

## Google Groups (groups I own/manage; member subscriptions)

- **API first; browser only where the API cannot reach.** Try the official APIs below; fall back to the chrome-agent UI only on documented API ineligibility (account/domain type), never for convenience.
- Setup (done; re-check before API use): APIs `admin.googleapis.com` + `groupssettings.googleapis.com` enabled in proofing project `921715142953` (`gcloud services enable admin.googleapis.com groupssettings.googleapis.com --project=921715142953`).
- Token `kunchikA/google/proofing/groups_tokens.json` (`0o600`; same OAuth client as Gmail) holds `admin.directory.group.readonly`, `admin.directory.group.member.readonly`, `apps.groups.settings`.
- Personal `@googlegroups.com` groups are API-ineligible — verified with correct scopes + enabled APIs, do not retry:
  - Directory API → `404 Domain not found` / members `403 Not Authorized`: a consumer account has no Workspace customer/domain.
  - Groups Settings API GET → `400 Invalid Value`; it also never covers email delivery/subscriptions (Google excludes those).
- Workspace domain groups (different account): use the Directory API first.
  - List a user's groups: `GET https://admin.googleapis.com/admin/directory/v1/groups?userKey=<user>`.
  - Read/change delivery: `GET`/`PUT .../groups/{group}/members/{member}` — `delivery_settings` (`ALL_MAIL`/`DIGEST`/`DAILY`/`NONE`) appears on get/insert/update only, not list. Write scopes differ from the readonly token above; re-consent before any write.
  - Group settings (posting/moderation/access): Groups Settings API `GET`/`PATCH https://www.googleapis.com/groups/v1/groups/{group}`.
- Local message archives for these lists: `~/gitland/hindu-comm/mail_stream/<group>/` — provenance/tooling and the API-vs-scrape archiving rule in the `archival-cataloging` skill, "Blog and mail-stream archives" (`doc_curation_projects/mail_stream_dumper.py`); refer there, do not duplicate it here.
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

1. **One-time API credentials:**
   - Create an app at `https://my.telegram.org` (**API development tools**).
   - Add `api_id` / `bhaTa_api_id` (integer) and `api_hash` / `bhaTa_api_hash` (string) under `[telegram]` in `~/gitland/vvasuki-git/sysconf/kunchikA/tokens.toml`.
   - Optional: `phone = "+91..."`.
2. **One-time login** (caches `~/gitland/vvasuki-git/sysconf/kunchikA/social/telegram.session` with `0o600`):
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

## LinkedIn (`curation_utils.social.linkedin`)

1. App setup:
   - Enable **Share on LinkedIn** (`w_member_social`) and **Sign In with LinkedIn using OpenID Connect** (`openid`, `profile`).
   - Register `http://localhost:18765/callback` in the app's **Auth** tab.
   - Ensure `[linkedin]` in `tokens.toml` has `client_id` and `client_secret` (or `gen`), and `redirect_uri="http://localhost:18765/callback"`.
2. Authorize: `python -m curation_utils.social.linkedin auth` (or `exchange --code <CODE_OR_URL>`)
3. Preview: `python -m curation_utils.social.linkedin post --body-file msg.txt --llm-name ... --prompt ... --dry-run`
4. Post (after user approval): drop `--dry-run`.

## X (`x.com`, draft-only unless paid API credits exist)

> **X API posting requires payment.** By default, do **not** run live `x_post post`.

- Prepare a draft fitting `x.com`'s **280-character** limit; it doubles as a WhatsApp Status (and as a Telegram Story, which also has no posting API here).
- Skip the `Sent by ...` attribution header on such short messages, or preview via `--dry-run` without `--llm-name`/`--prompt`.
- Run steps 1–3 below only if the user explicitly confirms paid X API credits:

1. In X Developer Portal (**User authentication settings**), enable **Read and write** and register callback `http://localhost:18766/callback`.
2. Set `[x].client_id` in `tokens.toml` (or pass `--oauth1-json` with fresh OAuth 1.0a keys); the token is cached at `kunchikA/social/x_tokens.json`.
3. Authorize: `python -m curation_utils.social.x_post auth`
4. Preview & post: `python -m curation_utils.social.x_post post --body-file msg.txt --dry-run` (omit `--llm-name`/`--prompt` for short posts; drop `--dry-run` after user approval).

## Instagram (`curation_utils.social.instagram`)

1. Use a Business/Creator Instagram account with a Meta app (**Instagram API with Instagram Login**, scopes `instagram_business_basic,instagram_business_content_publish`).
2. Set `[instagram].app_id`, `[instagram].app_secret` (and `redirect_uri`) in `tokens.toml`.
3. Authorize: `python -m curation_utils.social.instagram auth` (or `exchange --code <CODE>` if Meta uses an HTTPS callback).
4. Preview & post (requires public `https://` image URL): `python -m curation_utils.social.instagram post --image-url https://... --body-file caption.txt --dry-run`

## YouTube (Rust `video_curation` CLI + `chrome-agent` for Viewer posts/Mentions)

- **Primary channel:** `Vishvas Vasuki (विश्वासः)` (`@vishvasv`, channel ID `UCaW_zLS-hoBprSNfSnbkJ1w`).
  - Secondary channels on the same Google account: `@sampige-shrinivasa7104`, `@samskritabharatisf`.
  - Avoid switching channels permanently, or switch back to `UCaW_zLS-hoBprSNfSnbkJ1w`.
- **Approval policy:** read-only checks freely; get approval before moderating/replying.
- **Moderation & replies:** Follow the **Safety & Attribution Rules** below before moderating (`Approve` / `Remove` / `Report` / `Hide user`) or posting any reply.

### YouTube: saved conversations archive

- **Location:** `/home/vvasuki/gitland/vishvAsa/vishvAsa.github.io/content/conversations/YT/_index.md` and its topic subdirectories (`ls` that dir).
- Files follow the site convention: `<div class="videoEmbed" caption="Video" src="https://youtu.be/<id>"></div>` / `Source: [TW](https://youtu.be/<id>)`.
- Optional timestamped `<details><summary>विस्तारः (द्रष्टुं नोद्यम्)</summary>` outline.
- Q&A sections quote viewer comments (`> ... - @handle`) followed by Vishvas's response.
- Check for an existing topic/video file (e.g. `rg <VIDEO_ID> ~/gitland/vishvAsa/vishvAsa.github.io/content/conversations/YT`) before creating a new file or replying.
- **Push before replying:** Commit and push any updated `vishvAsa.github.io` conversation page (and verify the site build) before publishing a YouTube reply that links to it.
- **Do not link to our archives:** Never link to our compiled research/judgment archives (`vishvasa.github.io/...` research pages or our `archive.org/details/...` document collections) in public YouTube descriptions, replies, or conversation files unless explicitly requested.
  - Cite primary authors, sources, dates, or case numbers directly so third parties are not handed our curated research.

### YouTube: Data API v3 via `video_curation`

- **Binary:** pure Rust `video_curation` at `~/gitland/sanskrit-coders/video_curation/target/release/video_curation`.
- **Credentials:** OAuth client `~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json`; token cache `~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/youtube_tokens.json` (scope `youtube.force-ssl`).
- Legacy `kashcit/yt_access_token.json` has a deleted OAuth client.
- **Steps:**
  1. Authorize (one-time browser consent): `video_curation auth` (verify with `video_curation whoami`).
  2. List held comments awaiting approval: `video_curation comments list --moderation-status heldForReview --limit 50` (also supports `published` / `likelySpam`, `--video-id ...`, `--json`, `--markdown`).
  3. Preview moderation / reply with `--dry-run` first, and wait for user approval (commands below).
- **Moderate:** `video_curation comments moderate --id <COMMENT_ID> --status published|rejected|heldForReview [--ban-author] --dry-run`
- **Reply:** `video_curation comments reply --parent-id <COMMENT_ID> --body-file reply.md --llm-name "<ACTUAL LLM NAME>" --prompt "<PROMPT>" --dry-run`
- **Upload, schedule, playlist & captions:** `video_curation videos upload` (run `--dry-run` first; `--help` for all flags), `video_curation playlists add-video`, and `video_curation captions upload`.

### YouTube: publishing audio/slide videos, subtitles & end screens

1. **Slide & image rendering (`video_curation slide-clip`):**
   - Render slides with Pillow (`ImageFont.Layout.RAQM`) using `NotoSerifDevanagari-Bold.ttf` / `TiroDevanagariSanskrit_Regular.ttf` for Devanagari/Indic lines and `DejaVuSerif-Bold.ttf` / `DejaVuSans.ttf` for Latin headings/bodies (never pass pure Latin headings to `NotoSerifDevanagari`, which lacks Latin glyphs), leaving bottom margin (~56px) clear for captions.
   - **Avoid crowded slides:** Show one photo per slide (noting what is depicted), and split dense tables/lists to **~3 items per slide** with generous padding and large readable fonts instead of cramming 6+ rows onto one slide.
   - Use `1280x720` (`30 fps`) when mixing slides with phone/social clips, or `640x360` (`--fps 10`) for static audio-only slide videos.
   - **Retain slide clips and normalized sub-clips separately until YT publish:** cache each slide `.mp4` by `.png`/`.wav` mtime (only modified slides re-render) and normalize video clips once to `1280x720`, `30 fps`, `yuv420p`, `48 kHz` stereo, `-16.0 LUFS`.
   - Use `ffmpeg -f concat -c copy` for `< 1 s` preview assembly during edits; run a single final `video_curation concat` (or `-c copy` if streams already match) before publish, and clean `/tmp/opencode/...` intermediates only after upload/archival.
2. **Grave Indian-accented slide voiceovers (`video_curation tts-gen` / `audio-audit` / `deck-build`):**
   - Load and follow the `tts` skill for TTS engine defaults (`kn-IN` + `Sadaltager`, natural Kannada script to prevent Hindi schwa deletion, `verify_accent`, `tts-clean`, `chime-wav`).
   - Run `video_curation deck-build --manifest deck.json --work-dir ... --output out.mp4 --srt out.en.srt` for mtime-cached TTS + `slide-clip` + `concat` + `srt` validation, and run `video_curation audio-audit` before upload.
   - **Pause between enumerated items:** When narrating multi-item tables or lists, pause noticeably (~0.6–0.7 s silence or separate item clips spliced with silence) between items so narration never sounds rushed.
   - Size `--duration` in `slide-clip` to match the trimmed WAV at `1.0x` pace.
3. **Orientation-fixing, loudness normalization & multi-clip concatenation:**
   - Inspect baked-in orientation on WhatsApp/X clips (`ffprobe` + single-frame check) and pass `:ccw90`/`:cw90`/`:180` to `video_curation concat` to normalize mixed portrait/landscape clips (`1280x720`, `30 fps`, `48 kHz` stereo).
   - `video_curation slide-clip` and `concat` automatically apply two-pass EBU R128 `loudnorm` (`--target-lufs -16.0` by default) across non-silent clips so grave TTS narration and embedded video clips play at uniform volume.
   - For homogeneous chronological `.ogg` voice-note discussions, `ffmpeg -f concat -c copy` remains lossless and fast.
4. **SRT transcription, separation & validation (`video_curation srt`):**
   - Transcribe/translate `<=60 s` audio chunks with Gemini (`gemini-3-flash-preview` / `gemini-3.8-flash`, cross-checking clean speech with `gemini-3.5-transcribe`), verifying each chunk's `last_end` covers clip duration.
   - When foreground speech is masked by loud chanting/chorus, separate tracks remotely via `speechbrain/sepformer-whamr` on Kaggle CPU (`enable_gpu: false`) and feed video + foreground WAV to `gemini-3.8-flash` to transcribe only the foreground speaker.
   - Merge, wrap, and validate cues via `video_curation srt merge-chunks` and `srt validate` (plus `ffmpeg -v error -i <file>.en.srt -f srt -`).
5. **Pre-publish legal & privacy check (required before upload):** Load and run the `legal` skill's **Pre-Publish Legal & Privacy Review** checklist across slides, TTS, `.srt`, and descriptions (defamation/BNS § 356 framing, quashed-FIR/appellate parity on screen, PII blurring for DOB/addresses/IDs, disambiguation, and fair-dealing/profanity hygiene).
6. **API upload & publishing (`video_curation videos upload`):** Publish immediately by default (`--privacy public`), passing `--category-id 27` (Education), `--default-audio-language`, `--default-language`, `--made-for-kids false`, `--playlist-id`, and `--caption-file` / `--caption-lang`.
   - Use `--publish-in-hours` or `--publish-at` (which forces `privacy=private` per Data API v3) only when scheduling is explicitly requested.
   - Common channel defaults (`mAdhva-bodhanam माध्व-बोधनम्`): playlist `PL63uIhJxWbgi9mhhziDbVu5ggd0fUeW1_`, tags `saMskRRitam,sanskrit,संस्कृतम्`.
   - **Description hygiene:** YT descriptions are plain text — no HTML/markup tags (`<details>`/`<summary>`), no YT keyword/hashtag `tags` list in the body, no Hugo TOML frontmatter (`+++…+++`), and no links to our archives (`vishvasa.github.io` research pages or our `archive.org` collections; credit sources/authors by name instead).
   - When reusing a site `.md`, strip frontmatter, tags, and archive links, unwrap `<details>` blocks, and keep only body text (`tags` belong in `--tags`).
   - **Sanskritisms over Dravidisms:** In all public outputs (slides, TTS scripts, captions, descriptions, posts, and replies), normalize Dravidianized Sanskrit loans to standard Sanskrit (*sandanam* → *chandanam*, *thirtham* → *tīrtham*, *neivedhyam* → *naivedyam*, *sannadhi* → *sannidhi*, *archakar* → *arcaka*, *arthi*/*harathi* → *ārati*).
   - **No spurious `-m` endings:** Scrub Dravidian `-m` endings on Sanskrit masculine/feminine stems that never end in `-m` in *prathamā vibhakti* (*utsava* not *utsavam*, *abhiṣeka* not *abhiṣekam*, *prasāda* not *prasādam*, *alaṅkāra* not *alaṅkāram*, *pāṭha* not *pāṭham*, *dīpa* not *dīpam*, *homa* not *homam*, *kalaśa* not *kalaśam*, *kumbha* not *kumbham*, *māsa* not *māsam*).
   - Preserve genuine Tamil terms as Tamil (*Tiruvārādhanam*, *Tirumañjana Kuḍam*, *Āḻvār*).
7. **End screen & comment moderation (`video_curation videos studio-setup` via pure-Rust headless `chrome-agent` CDP):**
   - Run `video_curation videos studio-setup --video-id <ID> --import-from <TEMPLATE_TITLE> --playlist-name "<PLAYLIST>"` (automates `#endscreen-editor-link` wait, `Import from video`, aspect-ratio mismatch fallback, and `Moderation -> Hold all`, using `chrome-agent` headlessly).
   - **Match playlist end-screen convention:** Match earlier videos in the same playlist (typically **Playlist** for that playlist + **Subscribe**, not generic `Video` cards).
   - **Aspect-ratio mismatch fallback:** On `"End screen cannot be imported because of mismatching video aspect ratio"` (e.g. 9:16 portrait vs. 16:9 template), `studio-setup` closes the picker (`#close-button` / `Escape`) and adds `+ Element` → **Playlist** (via `--playlist-name`, e.g. `tenkalai vaDakalai`) + **Subscribe**, then saves.
   - **Comment moderation:** `studio-setup` clicks **Show more** → scrolls `Comments and ratings` into view → opens `ytcp-dropdown-trigger:has-text('Moderation')` → selects **Hold all** → clicks `#save`.
8. **Mirror & archive:**
   - Mirror the **entire** YouTube description (intro/summary, chapters, and links/sources — not just the chapter list) into the `vishvAsa.github.io` conversation page (inside `<details><summary>विस्तारः (द्रष्टुं नोद्यम्)</summary>...</details>`).
   - Move the uploaded video and `.srt` files into the matching topic subfolder under `/media/vvasuki/vData/video/yt-uploads/` (e.g., `mAdhva/`, `rAmAnujIyam/`, `shAnkaras/`, `sv-kalai/`, `tantrAMsha-parichayaH/`).
   - Archive **all** public `@vishvasv` YT uploads to `vishvasa-videos` (compact 720p-class mp4, grouped by main playlist, `<YYYY-MM-DD>_<yt-id>.mp4`) — see `archival-cataloging` ("Own-channel video archive (`vishvasa-videos` item + `yt-map.tsv`)").
   - Append each archived row to `~/gitland/vishvAsa/vishvAsa.github.io/content/conversations/YT/private/yt-map.tsv` (rendered by `archive_index.md`), and upload `yt-map.tsv` to `vishvasa-videos`.
9. **Announce:** Prepare a concise `Title + URL` draft for X (`x.com`, `<= 280` chars) and WhatsApp Status.

### YouTube: daily held-comments notifier

- **Automation id:** `aut_275184da9001TRQjjPyXlZl2Gp`.
- Cron `15 8 * * *` (`Asia/Kolkata`).
- Runs `video_curation comments list --moderation-status heldForReview --limit 50 --markdown`.
- Emails self (`curation_utils.google.gmail send --to self --mark-unread`) only when non-empty.

### YouTube: Studio via `chrome-agent` + Playwright

Use for Viewer posts & Mentions not in Data API v3, or as a fallback if OAuth isn't authorized yet.

1. **Held comments:** `https://studio.youtube.com/channel/UCaW_zLS-hoBprSNfSnbkJ1w/comments/moderate`
   - Expand visible `#more` inside `ytcp-comment-thread`, read `#content-text`.
   - Extract `<VIDEO_ID>` from `i.ytimg.com/vi*/<VIDEO_ID>/default.webp`.
2. **Unresponded published comments:** `https://studio.youtube.com/channel/UCaW_zLS-hoBprSNfSnbkJ1w/comments/inbox`
3. **Viewer posts (published & held):** `https://studio.youtube.com/channel/UCaW_zLS-hoBprSNfSnbkJ1w/activity/viewer-posts/published` -> click `ytcp-chip#chip-0` -> `Held` -> `Apply` (`.../activity/viewer-posts/moderate?...`).
4. **Mentions:** `https://studio.youtube.com/channel/UCaW_zLS-hoBprSNfSnbkJ1w/activity/mentions`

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

- **Root:** `/home/vvasuki/gitland/vishvAsa/rahaShTippanyaH/content/ghaTanAH` (Hugo section `_index.md`, title `+घटनाः`, `order: reverseDate`).
- `saMskArAH.md` at the root is the summary saṃskāra checklist per person.

When the user reports a significant family/personal event to log (rather than a Supr/Vajr class change, which goes in the Education log above):

1. **Location:** create one file per event in the closest existing topical/person subdirectory.
   - Examples: `supratyayaH/`, `vajrayudhmaH/`, `bAlyam/`, `bhRtyatA/`, `vidyA-gRham/`, `svAsthyam/`, `lokAntaram/`, `pitR-parivAraH/`.
   - A new subdirectory needs an `_index.md` with `+++ title = "+<name>" +++` frontmatter.
2. **Filename:** `YYYY-MM-DD_<transliterated-slug>.md` (event date; slug as in neighbouring files, e.g. `2024-03-03_pUjA-naTanam.md`).
3. **Frontmatter** (copy the shape of neighbouring files in that subdirectory):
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
4. **Body:** Sanskrit narrative prose (often `##` subheadings, hard line-breaks).
   - Record only the facts the user reported — do not invent dialogue, dates, or details.
   - Mark approximate dates as such, mirroring existing files.
5. For saṃskāra-type events (birth, upanayana, marriage, etc.), also add the nested date/details bullet under the person's `##` heading in `saMskArAH.md`.

## Book log

Personal reading log on **Goodreads**, plus a Google Sheet text log for rāmānujīya texts.

- Goodreads is a public, read-only reference — no API/OAuth tooling here.
- The user shelves/rates/reviews in the web UI, so never claim an entry was logged unless the user confirms it.
- Logged-in actions (shelving/rating/Librarians posts) go only via the chrome-agent session (see "Logged-in browser automation"), with approval.

Reference locations:

- **Profile (Vishvas, id `72455655-vishvas`):** https://www.goodreads.com/user/show/72455655-vishvas
- **Read shelf:** https://www.goodreads.com/review/list/72455655?shelf=read (likewise `shelf=currently-reading`, `shelf=to-read`)
- **Text log (rāmānujīya texts) — Google Sheet** (`chitrANi pustakAni kathAH`, `अकाल्पनिकग्रन्थाः` tab, filter `upagaNa = रामानुजीयम्`): https://docs.google.com/spreadsheets/d/1YTU1e2CIeUXqsu06z_pfugpt3lkMeXeZLbLauOtksCQ/edit?gid=1#gid=1
- Distinct from Supr's account: https://www.goodreads.com/review/list/184092601?shelf=read (also referenced in `Supr.md` under `## Past`).

When the user asks whether a book has been read, what shelf/rating it has, or reports finishing/starting a book:

1. Look it up on the shelf/profile above (and, for rāmānujīya texts, the text-log sheet).
2. Link the specific Goodreads book page — do not guess shelf, rating, or read dates.
3. Goodreads redirects unauthenticated shelf requests to sign-in; use the signed-in browser session / `user/show` page as needed.
4. For rāmānujīya texts from the sheet, check whether the specific text/edition already exists on Goodreads before suggesting the user add/shelve it.
5. Propose a Goodreads book addition only where no suitable edition exists.

#### Goodreads Librarians addition requests

When a read text has no suitable Goodreads edition, follow the full **Goodreads Librarians Playbook** at `~/gitland/vishvAsa/notes/content/skills/communication/goodreads-librarians.md` (form/template, mandatory non-bookseller link rule, ≤3-topic rate-limit backoff via `chrome-agent`, and reply/5-star shelving follow-up; show drafts for approval before posting).

## Video log

Personal viewing log on **Letterboxd**, plus a Google Sheet for items not on Letterboxd.

- Letterboxd is a public, read-only reference — no API/OAuth tooling here.
- The user logs watches/ratings/reviews in the web UI, so never claim an entry was logged unless the user confirms it.
- Logging goes only via the chrome-agent session (see "Logged-in browser automation"), with approval.

Reference locations:

- **Profile (username `vishvas`):** https://letterboxd.com/vishvas/ — diary, reviews, lists, and watchlist under the same prefix (`/diary/`, `/reviews/`, `/lists/`, `/watchlist/`)
- **Supplemental sheet (items not on Letterboxd) — Google Sheet** (`chitrANi pustakAni kathAH`, `videos` tab): https://docs.google.com/spreadsheets/d/1YTU1e2CIeUXqsu06z_pfugpt3lkMeXeZLbLauOtksCQ/edit?gid=0#gid=0
- **Local backup:** `/home/vvasuki/gitland/vishvAsa/kAvyam/content/AsvAdaH/videos/letterbox/` (`diary.csv`, `ratings.csv`, `reviews.csv`, `watched.csv`, `watchlist.csv`; last export 2024-06-29, so stale vs. the live site — prefer live).

When the user asks whether a film/TV show/episode has been watched or logged, or reports watching something:

1. Check the live profile and the supplemental sheet.
2. Sweep all paginated `/vishvas/films/` pages plus `/watchlist/` and `/lists/` for the title/slug (TV episodes also appear in the films list).
3. A `404` at `/vishvas/film/<slug>/` while the global `/film/<slug>/` exists means it is not in the Letterboxd log; check the sheet before concluding it was not watched.
4. Link the specific Letterboxd film/review page rather than guessing dates or ratings.

### Logged-in browser automation — chrome-agent + Playwright (not the in-app browser)

For web-UIs with no usable API here (Google Groups personal-group fallback: own/manage listing and subscription toggles; Goodreads shelving/rating and Librarians-group addition posts; Letterboxd logging), use the dedicated CDP Chrome — **not** the OpenCode in-app browser (a separate, unauthenticated profile) and **never** the user's main Chrome profile.

- Mechanics (chrome-agent launch, CDP/Playwright connect, interactive-login pattern, never-the-main-profile rule): see the `browser` skill's agent-driven Chrome section.
- Verify the logged-in state in the agent browser (e.g. username/avatar present, shelf URL not redirecting to sign-in) before acting.
- Publishing actions in this browser (shelf/rating changes, group posts) still follow the Safety rules below: show the exact action/text and get approval first.
- Then verify the result on the page (shelf state, rating, posted topic) before reporting it as done.

## Safety & Attribution Rules

- **API before browser automation:** use official APIs whenever they support the operation and the account is eligible; use logged-in browser (`chrome-agent`) only where no API exists or the API proves ineligible (insufficient scopes, wrong account/domain type) — record that evidence in the reply.
- **Mandatory draft approval before publishing/sending:** Always run `--dry-run`, show the exact recipient/platform, thread/target, and full text to the user, and wait for explicit approval before sending/posting.
- **Sign-off default:** Unless specified otherwise, sign off emails and messages with just my first name (`Vishvas`).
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
  - **Exemptions (skip this header):** short messages (`<= 280`-character X posts, WhatsApp/Telegram Statuses, short YouTube comment replies/link pointers) and emails to institutional legal or financial entities (exception: **include** the header for Manju / Mesha).
  - `<LLM name>` must be the **underlying LLM model name** (e.g., `Gemini 4 Hydrogen`, `Gemini 4 Argon`, `Claude Opus 4.6`, `GPT-5.4`).
  - Never use a harness, CLI, or IDE name (`Antigravity`, `OpenCode`, `Copilot`, `Kilo`, `Muse`, `Vibe`, `Junie`, `IntelliJ Air`, `Claude Code`).
  - If the active model name is not already explicit in context, check the harness session log or settings (e.g., `~/.gemini/antigravity-cli/log/acp-server-*.log` or `~/.gemini/antigravity-cli/settings.json`) before drafting.
- Never bypass expired/missing OAuth consent or scrape browser cookies/sessions; run the official OAuth consent flow or report the missing credential cleanly.

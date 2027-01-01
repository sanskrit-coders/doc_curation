---
name: yt-pub
description: Publishes, updates, moderates, mirrors, and archives YouTube videos for @vishvasv via Rust video_curation and chrome-agent CDP — uploads, multi-playlist adds, caption updates, end screens, comment moderation, Hugo conversation mirrors, local masters, and Internet Archive vishvasa-videos + yt-map.tsv sync. Use after video-making completes or for YouTube channel operations.
---

# YouTube Publishing & Archiving (`yt-pub`)

Handle uploads, subtitles, playlists, Studio end screens, comment moderation, Hugo site mirroring, and Internet Archive backups for channel `Vishvasa (विश्वासः)` (`@vishvasv`, `UCaW_zLS-hoBprSNfSnbkJ1w`).

## 1. Binary, Channel & Credentials

- **CLI binary:** pure Rust `video_curation` (`~/gitland/sanskrit-coders/video_curation/target/release/video_curation`).
- **OAuth & cookies:** Google OAuth client and personal/YouTube token paths live in the `keys` skill; authorize once via `video_curation auth --all-personal` (Personal-mode client, no 7-day expiry) and verify via `video_curation whoami`.
- **Secondary channels:** `@sampige-shrinivasa7104`, `@samskritabharatisf` share the Google account — avoid switching permanently, or switch back to `UCaW_zLS-hoBprSNfSnbkJ1w`.
- **Approval policy:** Read-only checks run freely; follow `comm` skill approval/attribution rules before moderating comments or posting replies.

## 2. Upload, Metadata, Captions & Playlists

- **Preview & publish (`video_curation videos upload`):** Run `--dry-run` first; publish immediately by default (`--privacy public`), passing `--category-id 27` (Education), `--default-audio-language`, `--default-language`, `--made-for-kids false`, `--playlist-id`, `--caption-file`, and `--caption-lang`.
- **Scheduled upload:** Pass `--publish-in-hours` or `--publish-at` (forces `privacy=private` per Data API v3) only when scheduling is explicitly requested.
- **Additional playlists & updates:** Add to extra playlists via `video_curation playlists add-video`, update title/description/tags via `video_curation videos update`, and replace `.srt` tracks in-place via `video_curation captions update --caption-id ...`.
- **Common channel defaults:** `mAdhva-bodhanam माध्व-बोधनम्` uses playlist `PL63uIhJxWbgi9mhhziDbVu5ggd0fUeW1_` and tags `saMskRRitam,sanskrit,संस्कृतम्`.

### Description & Archive-Link Hygiene

- Descriptions are plain text — strip HTML/markup tags (`<details>`/`<summary>`), YT keyword/hashtag `tags` lists, and Hugo TOML frontmatter (`+++…+++`); place tags in `--tags`.
- **Do not link to our archives:** Never link to our compiled research/judgment archives (`vishvasa.github.io/...` research pages or our `archive.org/details/...` document collections) in public YouTube descriptions, replies, or conversation files unless explicitly requested; cite primary authors, sources, dates, or case numbers directly.
- Apply the Sanskritisms and no-spurious-`-m` rules from the `video-making` skill.

## 3. End Screen & Comment Moderation (`video_curation videos studio-setup`)

- Run `video_curation videos studio-setup --video-id <ID> --import-from <TEMPLATE_ID> --playlist-name "<PLAYLIST>"` (repeatable `--playlist-name` for multiple playlists; uses headless `chrome-agent` CDP to set `Moderation -> Hold all` and build end screens).
- **Playlist end-screen convention:** Match earlier videos in the same playlist (typically **Playlist** card(s) + **Subscribe**, not generic `Video` cards); pass `--import-from ""` with repeatable `--playlist-name` to build a multi-playlist + Subscribe end screen directly.
- **Aspect-ratio mismatch fallback:** On `"End screen cannot be imported because of mismatching video aspect ratio"`, `studio-setup` closes the picker and adds `+ Element` → Playlist(s) + **Subscribe**, then saves.

## 4. Mirroring, Local Masters & Internet Archive

1. **Saved conversations (`vishvAsa.github.io`):**
   - Archive under `/home/vvasuki/gitland/vishvAsa/vishvAsa.github.io/content/conversations/YT/<topic>/` using `<div class="videoEmbed" caption="Video" src="https://www.youtube.com/watch?v=<ID>"></div>` and `[TW](https://youtu.be/<ID>)`.
   - Mirror the **entire** YouTube description (intro, chapters, and sources) inside `<details><summary>विस्तारः (द्रष्टुं नोद्यम्)</summary>...</details>`; commit and push before linking in any YouTube reply.
2. **Local master copy:** Copy the final `.mp4` and `.en.srt` into the matching topic folder under `/media/vvasuki/vData/video/yt-uploads/` (`mAdhva/`, `rAmAnujIyam/`, `shAnkaras/`, `sv-kalai/`, `tantrAMsha-parichayaH/`).
3. **Internet Archive (`vishvasa-videos` + `yt-map.tsv`):**
   - Upload the 720p MP4 to `vishvasa-videos` (`ia upload vishvasa-videos <file> --remote-name="<playlist-dir>/<YYYY-MM-DD>_<yt-id>.mp4" --no-derive`), prepend its row to `~/gitland/vishvAsa/vishvAsa.github.io/content/conversations/YT/private/yt-map.tsv`, upload `yt-map.tsv` to `vishvasa-videos`, and commit/push `yt-map.tsv` (bulk `archive-upgrade` rules stay in `archival-cataloging`).

## 5. Comments, Viewer Posts, Mentions & Announcements

- **API moderation & replies:** Use `video_curation comments list --moderation-status heldForReview`, `moderate`, and `reply` (`--dry-run` first + user approval + attribution rules in `comm` skill).
- **Daily held-comments notifier:** Cron automation `aut_275184da9001TRQjjPyXlZl2Gp` (`15 8 * * *` IST) runs `comments list --moderation-status heldForReview --markdown` and emails self if non-empty.
- **Studio fallback (`chrome-agent` Playwright):** Use `studio.youtube.com/channel/UCaW_zLS-hoBprSNfSnbkJ1w/comments/{moderate,inbox}` and `.../activity/{viewer-posts/published,mentions}` for Viewer posts & Mentions unavailable in Data API v3.
- **Announce:** Prepare a concise `Title + URL` draft (`<= 280` chars) for X and WhatsApp Status (`comm` skill).

## 6. Post-Publication Error Handling

YouTube cannot replace spoken audio or video frames on a published upload in-place; unless a full re-upload is warranted, fix factual or grammatical errors across the description, SRT, title, and mirrors:

1. **Description:** Add a dated `* Clarification note (<date>): ...` explaining the correction and tag the affected chapter line with `(See Clarification note below)` via `video_curation videos update --description-file ...`.
2. **SRT captions:** Replace the affected cue(s) with a `[Clarification: ...]` note across the same timestamps, validate via `video_curation srt validate`, and push in-place via `video_curation captions update --caption-id <ID> --file ...`.
3. **Title:** Append a brief timestamp flag (e.g. `(9:44 clarified in desc)`) via `video_curation videos update --title ...` so viewers spot the erratum upfront.
4. **Sync mirrors:** Update the local master `.en.srt` under `/media/vvasuki/vData/video/yt-uploads/`, sync the Hugo conversation `.md` + `yt-map.tsv` (commit/push), and re-upload `yt-map.tsv` to `vishvasa-videos`.

---
name: video-making
description: Creates slide-and-clip explainer videos — Pillow/RAQM slide rendering, mixed-clip orientation/loudness normalization, <=45 s chunked SRT transcription and validation via Rust video_curation, factual/grammatical correctness auditing (checking polysemy/alternative parses such as bahuvrihi before calling an opponent wrong), and pre-publish legal/privacy checks. Use whenever producing or editing videos or subtitles before publishing via yt-pub.
---

# Video Making (`video_curation`)

Produce, align, and audit videos and `.srt` subtitles locally before handing off publishing and archiving to the `yt-pub` skill.

Sources live in `~/gitland/sanskrit-coders/video_curation/src/` (`tts_deck.rs`, `ffmpeg_ops.rs`, `srt.rs`; `--help` for flags).

## 1. Slides & Media Preparation (`slide-clip`, `redact-overlay`, `phone-record`)

- **Fonts & layout:** Render slides with Pillow (`ImageFont.Layout.RAQM`) using `NotoSerifDevanagari-Bold.ttf` / `TiroDevanagariSanskrit_Regular.ttf` for Devanagari/Indic lines and `DejaVuSerif-Bold.ttf` / `DejaVuSans.ttf` for Latin/IAST headings and bodies (never pass pure Latin headings to `NotoSerifDevanagari`, which lacks Latin glyphs).
- **Caption clearance & density:** Leave bottom margin (~56 px) clear for captions, show one photo per slide (noting what is depicted), and split dense tables/lists to **~3 items per slide** with generous padding instead of cramming 6+ rows onto one slide.
- **Transition slides between cases & clips:** Never jump abruptly from one case/rebuttal directly into the next source video clip; place a short intro/transition slide (e.g., `"Now let us look at Case 2: ..."`) before each clip to orient the viewer.
- **Resolution & FPS:** Use `1280x720` (`30 fps`) when mixing slides with phone/social clips, or `640x360` (`--fps 10`) for static audio-only slide videos.
- **Framed source clips:** Place 16:9 clips cleanly inside `1280x720` top/bottom header and source-citation bars so source captions and faces are never clipped.
- **Incremental caching & cleanup:** Cache each slide `.mp4` by `.png`/`.wav` mtime via `deck-build` and normalize source clips once (`1280x720`, `30 fps`, `yuv420p`, `48 kHz` stereo, `-16.0 LUFS`); use `ffmpeg -f concat -c copy` for `< 1 s` preview checks and delete `/tmp/opencode/...` intermediates only after upload/archival (`yt-pub`).

## 2. Voiceovers (`tts-gen`, `deck-build`, `audio-audit`)

- Load and follow the `tts` skill for TTS engine defaults (`kn-IN` + `Sadaltager`, Kannada script with anusvāra to avoid Hindi schwa deletion, `--verify-accent`, `tts-clean`, `chime-wav`, and `audio-audit`).
- **Pause between enumerated items:** When narrating multi-item tables or lists, pause ~0.6–0.7 s between items (silence or separate item clips) so narration never sounds rushed.
- **Slide duration:** Size `--duration` in `slide-clip` (or let `deck-build` size it automatically) to match the trimmed WAV at `1.0x` pace.

## 3. Orientation, Loudness & Concatenation (`video_curation concat`)

- Inspect baked-in orientation on WhatsApp/X/phone clips (`ffprobe` + single-frame check) and pass `:ccw90` / `:cw90` / `:180` to `video_curation concat` (or `rotation` in `deck.json`) to normalize mixed portrait/landscape clips.
- `video_curation slide-clip` and `concat` automatically apply two-pass EBU R128 `loudnorm` (`--target-lufs -16.0` by default) across non-silent clips so grave TTS narration and embedded clips play at uniform volume.
- For homogeneous chronological `.ogg` voice-note discussions, `ffmpeg -f concat -c copy` remains lossless and fast.

## 4. SRT Transcription, Alignment & Validation (`video_curation srt`)

- **Strict `<= 45 s` chunk limit:** Split non-slide audio/video clips into **`<= 45 s` chunks** before transcribing or translating with Gemini (`gemini-3-flash-preview` / `gemini-3.8-flash`, cross-checking clean speech with `gemini-3.5-transcribe`).
  - **Why:** Single-pass LLM audits of `60–140 s` clips drift 10–18 s mid-clip and drop clauses; never transcribe >45 s in one call.
- **Pause anchoring & cue sizing:** Anchor clip start/end cuts and cue boundaries against `ffmpeg silencedetect`, keep cue text `<= 84` chars without bare period-terminated initials that split mid-name, and verify `last_end` covers clip duration.
- **Masked speech separation:** When foreground speech is masked by loud chanting/chorus, separate tracks remotely via `speechbrain/sepformer-whamr` on Kaggle CPU (`remote-execution` skill) and feed video + foreground WAV to `gemini-3.8-flash` to transcribe only the foreground speaker.
- **Merge & validate:** Merge, wrap, and validate cues via `video_curation srt merge-chunks` and `srt validate` (confirming `short<1.2s=0` and `long>90ch=0`, plus `ffmpeg -v error -i <file>.en.srt -f srt -`).

## 5. Correctness & Factual Audit (Mandatory Before Render/Publish)

Run this audit on scripts, slide text, and captions **before** final TTS synthesis and upload (since YouTube cannot replace spoken audio in-place after upload):

1. **Primary-text verification & verbatim quoting:** Verify every quoted verse, sūtra, bhāṣya line, opponent pūrvapakṣa, and page citation directly against retrieved primary editions or scans (e.g., Archive.org scan pages, `rAmAnujIyam`, `AgamaH_brAhmaH`).
   - Quote verbatim — never silently skip intervening words or merge non-adjacent clauses as a continuous quote; always insert `…` (`U+2026`) wherever words are condensed or omitted.
2. **Grammatical & polysemy check on critiques:** Before calling an opponent's gloss or translation a grammatical blunder, test all valid Sanskrit parses — especially *bahuvrīhi* ("one who has X") vs. *karmadhāraya* ("X itself") compounds.
   - Separate **whether a compound could grammatically be parsed that way** from **whether any authoritative commentator actually uses it that way in the cited text** (avoiding over-claiming on isolated phrasing).
3. **Biographical & historical cross-check:** Confirm dates, lineages, initiation history, and quoted claims against primary biographies and exact audio timestamps before putting them on slides.
4. **Sanskritisms & style hygiene:**
   - Normalize Dravidianized Sanskrit loans to standard Sanskrit (*sandanam* → *chandanam*, *thirtham* → *tīrtham*, *neivedhyam* → *naivedyam*, *sannadhi* → *sannidhi*, *archakar* → *arcaka*, *arthi*/*harathi* → *ārati*).
   - Scrub spurious `-m` endings on Sanskrit masculine/feminine stems (*utsava* not *utsavam*, *abhiṣeka*, *prasāda*, *alaṅkāra*, *pāṭha*, *dīpa*, *homa*, *kalaśa*, *kumbha*, *māsa*).
   - Preserve genuine Tamil terms (*Tiruvārādhanam*, *Tirumañjana Kuḍam*, *Āḻvār*).

## 6. Pre-Publish Legal & Privacy Review

- Load and run the `legal` skill's **Pre-Publish Legal & Privacy Review** checklist across slides, TTS scripts, `.srt`, and descriptions (defamation/BNS § 356 fair-comment framing, court-order parity, PII blurring, disambiguation, and Section 52(1)(a) fair-dealing attribution).
- Hand off the verified `.mp4`, `.en.srt`, and description to the `yt-pub` skill for YouTube upload, Studio setup, mirroring, and archival.

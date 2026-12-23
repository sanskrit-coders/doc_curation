---
name: tts
description: Synthesizes, cleans, audits, and evaluates Sanskrit, Indic, and Indian-accented English text-to-speech (TTS) — via Rust video_curation (Gemini 3.8 Flash TTS with kn-IN + Sadaltager and Kannada script), sanskrit_tts (Bhashini / GCloud kn-IN), and browser ONNX/AudioWorklet engines (suvaak, Ninada, Vagdhenu). Use for video voiceovers, TTS pronunciation/accent auditing, browser TTS selection, or Sanskrit speech tooling.
---

# TTS (Sanskrit, Indic & Indian-English Speech)

Choose the TTS engine by target surface: `video_curation` (`gemini-3.8-flash-tts`) for mixed English + Sanskrit/Indic video narration, `sanskrit_tts` for standalone Python Sanskrit synthesis, and `suvaak` / `Ninada` for browser reading.

## 1. Video Voiceovers (`video_curation` Rust CLI)

Sources live in `~/gitland/sanskrit-coders/video_curation/src/tts_deck.rs` and `ffmpeg_ops.rs` (`--help` for flags).

- **Default engine (`tts-gen`):** `gemini-3.8-flash-tts` with `language_code = "kn-IN"` and `voice_name = "Sadaltager"` (rotates Gemini keys from `~/gitland/vvasuki-git/sysconf/kunchikA/tokens.toml` and `GEMINI_API_KEY`).
- **Why `kn-IN` + `Sadaltager`:** Deep baritone-bass voice with South Indian phonology that preserves final short `-a` vowels; `Charon` slips into American rhotics and `ta-IN` falls back to General American on English sentences.
- **Kannada script for Indic words:** Write Sanskrit/Tamil/Indic words in natural Kannada script with anusvāra `ಂ` (e.g., `ಅಹೋಬಿಲ ಮಠ`, `ಐತಿಹ್ಯ`, `ಉಪನ್ಯಾಸ`, `ದಶಾವತಾರ`, `ಸಂಪ್ರದಾಯ`, `ತೆಂಕಲೈ`, `ವಡಕಲೈ`, `ನಮ್ಮಾಳ್ವಾರ್`).
- **Why Kannada over Devanagari:** Gemini's Devanagari reader applies Hindi schwa deletion (`मठ` → *Math*, `दशावतार` → *Dashavatar*), whereas Kannada script + `kn-IN` retains terminal `-a` vowels; avoid hyphenated `-s` plurals on Indic stems.
- **Prompt hygiene:** Pass only the target sentence in `--text` (no `system_instruction` or style preambles, which `3.8-flash-tts` reads aloud).
- **WAV hygiene (`tts-clean` & `chime-wav`):** `gemini-3.8-flash-tts` returns a `RIFF` WAV with trailing `trainedAlgorithmicMedia` metadata; `tts-clean` strips it (`silenceremove` + 15 ms `afade` in/out), and `chime-wav` synthesizes the `~0.28 s` `-20 dBFS` transition bell.
- **Accent & schwa gate (`--verify-accent` / `deck-build`):** `verify_accent` checks each generated clip via `gemini-3-flash-preview` and retries up to 5 times if `accent != "indian"`, `indianness < 8`, or any schwa-elided/butchered word is flagged, keeping the best candidate.
- **Pronunciation audit (`audio-audit`):** Run `video_curation audio-audit --input out.mp4` before YouTube upload (verify individual WAVs when long multi-clip audits generalize).

```bash
video_curation tts-gen --text "First, the ಅಹೋಬಿಲ ಮಠ ಐತಿಹ್ಯ..." --with-chime --verify-accent --output 02.wav
video_curation deck-build --manifest deck.json --work-dir /tmp/opencode/deck --output out.mp4 --srt out.en.srt
video_curation audio-audit --input out.mp4
```

## 2. Standalone Sanskrit Python TTS (`sanskrit_tts`)

Installed in `~/gitland/python_venv` (`sanskrit_tts/gcloud_tts.py`, `bhashini_tts.py`, `util.py`).

- Uses the same Kannada-script strategy via `transliterate_text(..., output_encoding=sanscript.KANNADA, visarga_approximation=VisargaApproximation.H)` plus `force_lazy_anusvaara`.
- `GCloudTTS` defaults to `kn-IN-Wavenet-A`; `BhashiniTTS` targets `languageId = "kn"`.

## 3. Browser / Hugo Theme TTS (`suvaak`)

- Live implementation: `themes/sanskrit-documentation-theme-hugo/webpack_src/js/textToSpeech.js` + `static/non_webpack_js/suvakworker.js` AudioWorklet.
- **Unique capability:** Synthesizes Vedic pitch accents (*svara*) in Hz (`ekashruti` 106.67 Hz, `udātta`/`svarita` 150 Hz, `sannatara` 100 Hz) and splits punctuation pauses (`।` 300 ms, `॥` 450 ms) across queued utterances.

## 4. Evaluation of Browser & ONNX Indic TTS Engines

Evaluated against the benchmarks and Hugging Face metadata in [First in the Browser: Sanskrit and Sub-30 MB Indic Speech](https://h3manth.com/scribe/first-sanskrit-and-sub-30mb-indic-speech-in-the-browser/) (Hemanth HM, 2026-12-21):

| Engine / Repo | Weight Size | Languages & Rate | Architecture | Fit for Our Workflows |
|---|---|---|---|---|
| `gnumanth/ninada` Studio | `27.92 MiB` / lang | `sa`, `en`, 10 Indic; `24 kHz` | VITS + `HiFi-GAN v1` ONNX | Best desktop browser neural TTS (`3.22 dB` MCD, `43.3 ms` TTFA) |
| `gnumanth/ninada` Mobile | `21.68 MiB` / lang | `sa`, `en`, 10 Indic; `24 kHz` | Distilled `iSTFTNet` ONNX | Best mobile browser TTS (`3.34 dB` MCD, `0.66x` WASM RTF, Safari-safe) |
| `gnumanth/sanskrit-tts-onnx` / `-wasm` (`prathoshap/vagdhenu`) | `282–284 MiB` | `sa` *pārāyaṇa* chanting | IndicF5 / DiT + Vocos | Too heavy for mobile tabs; desktop/batch verse chanting only |
| `Srinath-Pulaverthi/indic-tts` (Piper `hi_IN`) | `60.57 MiB` | `hi` only; `22 kHz` | Piper VITS ONNX | 2–3x heavier than Ninada, no `sa` model |
| `MatiasLin/sherpa-onnx-vits-rasa-13` | `117.62 MiB` | 13 Indic; `22 kHz` | Multilingual VITS ONNX | Too large for mobile tabs vs Ninada |
| `sulabhkatiyar/indic-tiny-tts-marathi` | `86.80 MiB` | `mr` only; `22 kHz` | Flow + Enc + Vocoder | Single language, >3x Ninada's size |
| `csukuangfj/vits-mimic3-gu_IN-cmu-indic_low` | `72.80 MiB` | `gu` only; `22 kHz` | Sherpa-ONNX VITS | Single language, low-tier quality |
| `facebook/mms-tts-hin` | `138.52 MiB` (FP32) | `hi` (`no sa`); `16 kHz` | PyTorch VITS | No browser ONNX, `16 kHz` (`5.17 dB` MCD), no `sa` |

*(Companion STT models in the same post: `gnumanth/sushrota-sanskrit-asr-onnx` at `178.95 MiB`, and `gnumanth/swanada` at `25.35 MiB` Mobile / `177.38 MiB` Studio — Studio gets `24.18%` FLEURS WER beating `udgamlabs/shruti` `32.20%`, while Mobile drops to `50.15%` WER.)*

### Selection Summary

- **Mixed English + Sanskrit/Indic video voiceovers:** Keep **`video_curation tts-gen`** (`gemini-3.8-flash-tts`, `kn-IN` + `Sadaltager`, Kannada script) — single Indian-English + Sanskrit/Tamil narrator (`Ninada` trains `en` on `MikhailT/hifi-tts` non-Indian English and splits speakers across per-language checkpoints).
- **Vedic *svara*-accented browser reading:** Keep **`suvaak`** (`textToSpeech.js`), as neither `Ninada` nor `Vāgdhenu` renders Vedic *udātta/svarita/sannatara* pitch contours.
- **Non-accented Sanskrit/Indic browser reading (`textToSpeech.js` upgrade path):** Adopt **`Ninada` (`Mobile` `21.68 MiB` on phones / `Studio` `27.92 MiB` on desktop)** — per-language native Unicode tables (`sa` 144 tokens, `kn` 85, `ta` 61) eliminate cross-script accent bleed and match `112 MB` FP32 quality.
- **Mobile & offline resilience (`Ninada`):** Fits under Safari's 30 MB tab ceiling, streams clauses with `0.66x` WASM RTF, uses `CC-BY-4.0`, and includes a `0.0 MB` Cascade Klatt-Akṣara fallback.
- **Metrical Sanskrit *pārāyaṇa* chanting:** Evaluate **`Vāgdhenu`** (`gnumanth/sanskrit-tts-onnx`) only for desktop WebGPU or offline batch audio, not mobile tabs (`284 MiB`).

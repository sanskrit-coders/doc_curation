---
name: legal
description: Searches, retrieves, verifies, and archives court judgments, statutes, public records, and RTI filings/appeals (Indian Kanoon, eCourts, SCI, India Code, RTI portals), and conducts pre-publish defamation/privacy/fair-dealing reviews for public critiques and videos. Use for court rulings, appellate/case status checks, public-record or RTI requests and appeals, saving clean Markdown orders to local collections, or reviewing content for legal and PII risks.
---

# Skill: legal

Search, retrieve, verify, and archive court judgments and statutes accurately from primary sources before summarizing or citing them.

## 1. Free Websites to Search Judgments & Statutes

### 1.1 India — Primary Judgment & Statute Databases

- **Indian Kanoon (`https://indiankanoon.org/`):** Best first-stop full-text search across Supreme Court, High Courts, Tribunals, Privy Council, and Central Acts.
  - Supports search filters such as `doctypes: madras`, `sortby: mostrecent`, `authorid:`, `benchid:`, and citation links (`Cites` / `Cited by`).
  - Fetches cleanly via `webfetch` or `curl`; avoid rapid-fire scraping.
- **Supreme Court of India (`https://www.sci.gov.in/`):** Official SC judgments, daily orders (`Record of Proceedings`), cause lists (`api.sci.gov.in/jonew/cl/...`), and case status by Diary / `SLP(C)` / `C.A.` number.
- **eCourts Judgment Search (`https://judgments.ecourts.gov.in/`) & Case Status (`https://services.ecourts.gov.in/`):** Official portal for High Court and District Court judgments, orders, and CNR lookups (often needs `chrome-agent` from the `browser` skill due to CAPTCHAs).
- **High Court Portals (e.g. Madras HC):** `https://hcmadras.tn.gov.in/cause_judment.php` and `https://www.mhc.tn.gov.in/judis` (official source for recent HC orders and neutral citations like `2025:MHC:2741`).
- **India Code (`https://www.indiacode.nic.in/`):** Official repository of Central and State Acts, rules, and amendments.

### 1.2 India — Fast Fresh-Order & Direct-PDF Sources

Fresh High Court and Supreme Court orders often appear here days before Indian Kanoon indexes them:

- **Sekar Reporter (`https://www.sekarreporter.com/`):** Fast full-text posts of Madras HC and SC orders (including daily SC `Record of Proceedings` text).
- **Direct PDF hosts on legal news portals:** Web searches often surface direct, free PDF URLs on `livelaw.in/pdf_upload/...`, `lawbeat.in/pdf_upload/...`, `verdictum.in/pdf_upload/...`, and `s3.courtbook.in/...` even when article pages are paywalled.
- **CaseMine (`https://www.casemine.com/`) & CourtKutchehry (`https://courtkutchehry.com/`) & CourtMesh (`https://courtmesh.ai/`):** Useful free full-text/metadata archives for older Madras HC decisions (`1910 20 MLJ 530`, `1915 MWN 281`, `1970 ILR 2 Mad 146`) and CNR/WMP disposal records.

### 1.3 Foreign & Pre-Independence / Comparative Portals

- **BAILII (`https://www.bailii.org/`):** UK, Ireland, and Privy Council decisions.
- **CourtListener (`https://www.courtlistener.com/`):** Free US federal and state case law and PACER/RECAP dockets.
- **Google Scholar (`https://scholar.google.com/` → Case law), Justia (`https://law.justia.com/`), Cornell LII (`https://www.law.cornell.edu/`):** US statutes and appellate opinions.
- **Archive.org (`https://archive.org/`):** Scanned `ILR Madras` / `MLJ` volumes (via `_djvu.txt`) for pre-1910 decisions missing from web indexes.

## 2. Verification Workflow

### 2.1 Retrieve Primary Text

1. Search via `websearch` (`site:indiankanoon.org`, `site:casemine.com`, `site:courtkutchehry.com`) or `doc-curation legal search-ik` (space requests by ~3 s to avoid Indian Kanoon HTTP `429`), using case number (`W.P. No.`, `W.A. No.`, `A.S. No.`, `SLP(C)`), neutral citation (`2025:MHC:2741`, `2025 INSC ...`), or party/judge names.
2. Fetch and convert primary texts using the pure-Rust CLI (`doc-curation legal --help` / `doc_curation::legal`):
   - `fetch-ik` (Indian Kanoon HTML -> clean Markdown, supporting `--court-override`, `--title`, `--note`)
   - `batch-fetch-ik` (polite rate-limited JSON batch fetcher with `--cache-dir` and `--delay-ms`)
   - `pdf-to-md` (court PDF/URL via `pdftotext -layout` -> clean Markdown)
   - `audit-citations` (check missing citations in a Markdown directory)
   - `archive-urls` (submit URLs politely to Wayback Machine) and `sha256-manifest` (generate `SHA256SUMS.txt` over an evidence directory)
   - `redact-images` (detect via Gemini `box_2d` and Gaussian-blur personal addresses/phone numbers/IDs across scan images with `--boxes-json` caching and anomaly checks) and `audit-leaks` (scan OCR `.txt`/`.md` files for leaked PII patterns)
3. Never rely solely on news summaries, social-media claims, or memory when the primary order is retrievable.

### 2.2 Check Operative Status & Appellate Chain

1. Always check whether a cited order is **interim** (`W.M.P.`, `I.A.`), **single-judge**, or **contempt** (`Cont.P.`) and whether a Division Bench or Supreme Court stayed, modified, or set it aside.
2. Verify the exact dispositive clauses (`Conclusions`, `Result`, `Ordered`) and read any paragraphs quoted against their surrounding context (for example, `2025:MHC:2741` para 29 vs. paras 26–27).
3. Check whether an SLP or appeal is pending (search `SLP(C)` / `Diary No.` on `sci.gov.in` or legal news sites).

## 3. Saving Judgments & Case Filings to Our Collections

1. **Temple & community litigation archives:** Save Kāñcī Varadarāja temple *goṣṭhi* and administration orders under `~/gitland/vishvAsa/purANam_vaiShNavam/content/history/kAnchI/varadarAja-mandiram/` (`goShTi/articles/` or `administration/articles/`).
2. **Private/active legal case dossiers (`comm/legal/YT/`):** Save clean Markdown versions of filed/drafted pleadings, applications, affidavits, and court orders alongside the case note under `~/gitland/vishvAsa/rahaShTippanyaH/content/comm/legal/YT/<YYYY>-<topic>/YYYY-MM-DD_<slug>.md` (archiving source `.docx`/`.pdf` under `rahaH/` per the `docs` skill, omitting ID numbers).
3. **Filename convention:** `YYYY-MM-DD_<short-slug>.md` (matching existing entries like `2020-02_judgement.md`, `2025-11-28_judgement.md`, `2026-08-17_wp-9273-2019_order.md`).
4. **Formatting:**
   - Include Hugo TOML frontmatter (`+++\ntitle = "..."\n+++`) and a `Source:` line linking Indian Kanoon / official PDF URLs.
   - Strip repetitive PDF page footers (`https://www.mhc.tn.gov.in/judis`, `( Uploaded on: ... )`, `Page X of Y`) and unwrap body prose cleanly while putting the header/cause-title block in a fenced `text` block if heavily indented.
5. **Update cross-references:** If a new appellate order supersedes or modifies an already-archived order, add a short `> **Status note:**` banner at the top of the superseded file and update citing notes (including YouTube conversation pages under `~/gitland/vishvAsa/vishvAsa.github.io/content/conversations/YT/`).
6. **Legal log index:** Track active and past private/public legal disputes, police complaints, and RTI proceedings in `~/gitland/vishvAsa/rahaShTippanyaH/content/comm/legal/log.md` (format & checkbox rules: `logging` skill; person/org assessments: `relationship` skill).
   - For external drafts/messages (including not claiming an unhired lawyer), follow the `comm` skill's `Safety & Attribution Rules`.

## 4. Pre-Publish Legal & Privacy Review (Videos & Public Critiques)

Before publishing any video or public critique naming individuals, institutions, or court proceedings, audit slides, TTS, `.srt`, and descriptions against these checks:

1. **Defamation & public-good framing (BNS § 356 / civil tort):**
   - A `?` or `"You decide"` does not automatically immunize an imputation; ground claims in **truth for the public good** (First Exception), **substantially true judicial reports** (Fourth Exception), or **fair comment** on disclosed primary facts.
   - Replace flat criminal/unproven accusations lacking a judicial finding (e.g., `"perjury!"`, unverified conspiracy/motive claims, family rumors) with open factual comparisons against primary records, and exclude unverified claims from third-party decks.
2. **Court-order & arrest parity (Fourth Exception):**
   - Verify operative status on Indian Kanoon / HC/SC portals first; never display an arrest headline or interim order visually without noting on-slide if it was later **quashed** (e.g., `CrPC § 199` / `BNSS § 222` bar on defamation FIRs), stayed, or set aside.
   - Distinguish arrests/bookings without verified conviction from convictions, and anchor older public records explicitly in testing a subject's public claim or denial rather than character assassination.
3. **PII redaction & disambiguation (YouTube Privacy / IT Act):**
   - Gaussian-blur **DOB**, **street/residential addresses**, **phone numbers**, **passport/ID numbers**, and private bystanders' identifiers in screenshots/booking sheets, and avoid reading DOB or addresses aloud in TTS/SRT.
   - Disambiguate identically named people (e.g., `Nambi Narayanan (Ore Naadu)`) in slides, captions, and descriptions.
4. **Re-publication, fair dealing & platform hygiene:**
   - Frame embedded clips explicitly as critical commentary/rebuttal so third-party allegations inside a quoted clip are not adopted as your own.
   - Keep clip excerpts proportional (`Copyright Act § 52(1)(a)` / `17 U.S.C. § 107`), archive source URLs/timestamps, and keep titles/descriptions free of profanity (`<= 5,000` chars on YouTube).

## 5. Records

### 5.1 Right to Information (RTI)

1. **Portals & coverage:**
   - **Central (`https://rtionline.gov.in/`):** Central ministries/departments for RTI requests (`₹10`, BPL exempt) and online First Appeals.
   - **Tamil Nadu (`https://rtionline.tn.gov.in/`):** TN Secretariat departments and onboarded HODs/sub-ordinate offices; check `displayPa.php` first and file by post if an office is not onboarded.
2. **Check status and transfer chains before appealing:**
   - Check `View Status` (`status.php` / `view_status.php` on TN RTI Online) via `doc-curation legal tn-rti-status --email <EMAIL> [--reg-no <REG_NO>]` (pure-Rust `chrome-agent` CDP + Gmail OTP) or manually in the browser.
   - **Transferred requests get a new registration number:** A parent request marked `REQUEST TRANSFERRED TO OTHER PUBLIC AUTHORITY` lists the receiving office and a new child registration number (e.g., `HRACE/R/...` -> `AEODK/R/...`).
   - Query and appeal on the **child** registration number; `firstAppeal.php` blocks appeals on transferred parent numbers (use a fresh RTI to the originating office if it itself holds the addressed inward record and must not re-transfer).
3. **Statutory timelines & First Appeal (§ 19(1)):**
   - PIO deadline is **30 days** from receipt (**48 hours** for life/liberty; **5 days** to transfer under § 6(3)).
   - First Appeal is free online and due within **30 days** of the PIO decision or expiry of the 30-day period; later appeals require a sufficient-cause condonation request under the § 19(1) proviso.
   - Present the exact registration number, appellate authority, grounds, and condonation explanation (if late) to the user for explicit approval before submitting on the portal.
4. **Second Appeal & record-keeping:**
   - Escalate unresolved First Appeals (30–45 days) to the **CIC** or **TNSIC (`http://www.tnsic.gov.in/`)** within **90 days** (TNSIC requires its prescribed format).
   - Save the **full submitted RTI/appeal text**, filing slips (`Registration Number`, `Date of Filing`, `Online Reference Number`, `Nodal Officer`), transfer details, and replies in `<details><summary>...</summary>` inside the target research note.

### 5.2 Public Archives & Statutory Records

- **Tamil Nadu Archives and Historical Research (`Egmore, Chennai 600008`):** Holds historical government proceedings; where a record is unheld, its PIO directs applicants back to the originating department.
- **Departmental & land portals:** Check `https://eservices.tn.gov.in/` (Patta/Chitta, A-Register, FMB, Adangal) and `https://tnreginet.gov.in/` (Encumbrance Certificates); keep private personal/business land records in the vaults referenced by the `docs` and `money` skills.

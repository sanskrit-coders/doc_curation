---
name: jyotisha
description: Answers jyotiṣa / pañcāṅga and calendar-dating questions — which year in the 1600s is Plava, matching partial inscription/chronicle dates by saṃvatsara/māsa/tithi/vāra/nakṣatra, converting Śaka/Vikrama/Kali/Hijri/Tipu-Maulūdī/Julian/Gregorian dates, today's tithis and festivals — from our pre-generated TSV/ICS calendar tables (jyotishar `generated-output` branch) or on-the-fly with the jyotisha package.
---

# Skill: jyotisha

Answer current and historical Indian calendar / pañcāṅga questions by querying our pre-generated calendar tables first, and falling back to the `jyotisha` Python library when a city, year, or computation system is not pre-generated.

**Prerequisite — a local copy of the tables.**

1. The tables live on the `generated-output` branch of `~/gitland/jyotisham/jyotishar` (the old `jyotisha/hugo-source/content/output` tree no longer exists locally).
2. Check out the branch once as a worktree: `git -C ~/gitland/jyotisham/jyotishar worktree add /tmp/opencode/jyotisha-output generated-output` (or read single files with `git show generated-output:<path>`).
3. Pass that directory to the lookup CLI as `--output-dir /tmp/opencode/jyotisha-output` (put it before the subcommand), and use it as `ROOT` in the recipes below.

## 0. Quick CLI (`jyotisha.panchaanga.writer.generation_project.lookup`)

Start here for almost any lookup — accepts Devanagari, IAST, OPTITRANS, and common English/regional aliases (`plava`, `ashvina`, `bharani`, `shukla-3`/`S3`, `saturday`/`ravi`), handles Hampi→Pune→Mysore→Bengaluru city handoffs automatically, and pre-filters TSVs before parsing:

```bash
# See all pre-generated city/system year ranges:
~/gitland/python_venv/bin/python -m jyotisha.panchaanga.writer.generation_project.lookup inventory

# Narrow down which year(s) in a century/range match a saṃvatsara:
~/gitland/python_venv/bin/python -m jyotisha.panchaanga.writer.generation_project.lookup samvatsara plava --years 1600s --system both

# Full calendar details for a date (auto-matches both Gregorian & Julian for year <= 1800; use --mdy for M-D-YYYY, --compute if not pre-generated):
~/gitland/python_venv/bin/python -m jyotisha.panchaanga.writer.generation_project.lookup date 2-9-1667 --system amaanta

# Narrow down exact dates from partial historical clues:
~/gitland/python_venv/bin/python -m jyotisha.panchaanga.writer.generation_project.lookup search \
  --years 1600s --samvatsara plava --masa vaishakha --tithi shukla-3 --vaara shani --system both

# Northern Bārhaspatya saṃvatsara (matched exactly against the pre-generated Bārhaspatya columns):
~/gitland/python_venv/bin/python -m jyotisha.panchaanga.writer.generation_project.lookup samvatsara raudra --years 2020s --samvatsara-system northern --system amaanta
```

Options:

- `--output-dir <dir>` and `--json` go before the subcommand (machine-readable output with `--json`).
- `--city <name>` or `--all-cities` inspect specific/all cities.
- `--sunrise-tithi` on `search` restricts tithi matching to sunrise only.
- `--samvatsara-system northern` on `samvatsara`/`search` selects Northern Bārhaspatya names (default `southern`; see disambiguation below).
- Run the module with `--help` for all flags.

- **Interactive web lookup page (shareable links):** `https://jyotisham.github.io/jyotishar/lookup/`.
  - Every dropdown with more than 3 options is a type-to-filter combobox (diacritic-insensitive: `shukla` matches `Śukla`, `plava` matches `प्लवः`).
  - Year tables load from the `generated-output` branch via `raw.githubusercontent.com`; the data-source rationale (GitHub Pages 1 GB limit) is in `jyotishar/hugo-source/content/lookup.md`.
  - `#...` URL hash parameters: `region`, `years`, `samvatsara`, `samSys`, `masa`, `adhika`, `tithi`, `sunrise`, `vaara`, `nakshatra`, `era`, `eraYear`, `date`, `dateCal`, `festival`.
  - Example (years + saṃvatsara): `https://jyotisham.github.io/jyotishar/lookup/#years=1600s&samvatsara=%E0%A4%AA%E0%A5%8D%E0%A4%B2%E0%A4%B5%E0%A4%83`
  - Example (date): `https://jyotisham.github.io/jyotishar/lookup/#date=2-9-1667`

### Saṃvatsara disambiguation — Southern vs. Northern (read before answering!)

- **Southern (what tables store in `lunar_samvatsara`):**
  - 60-year lunisolar Prabhavādi cycle, `1987 = प्रभवः`, no skipped saṃvatsaras.
  - Why: Southern almanacs dropped kṣaya-expunction after Śaka 828/831 (≈ 905–908 CE).
- **Northern Bārhaspatya (exact columns in every row):**
  - Columns: `barhaspatya_samvatsara` (auto = Sewell Table I convention), `barhaspatya_samvatsara_surya/_surya_bija/_arya/_brihatsamhita`, and `barhaspatya_kshaya_expunged` (name or empty).
  - Northern almanacs follow mean Jupiter with a kṣaya (expunged) saṃvatsara roughly every 85–86 years.
  - So northern names run ahead of southern ones (≈ +13 in 1971, ≈ +14 in 2026; e.g. 2026 North **रौद्रः** = South **पराभवः**).
- **Web page:** pick the reckoning from the **Saṃvatsara system** dropdown.
  - `southern` matches `lunar_samvatsara` exactly.
  - `northern` matches the query exactly against all five Bārhaspatya label columns.
  - Kṣaya-expunged names are listed in a separate expunction report, since they label no year.
  - Pre-≈906 CE table names are a proleptic Southern back-projection, not contemporary historical names.
- **CLI:** same choice via `--samvatsara-system southern|northern` on `samvatsara` and `search`.

### Accurate Bārhaspatya (northern) computation in Python

`jyotisha.panchaanga.temporal.barhaspatya` is the computation engine behind the pre-generated Bārhaspatya columns (same constants mirrored in the lookup page JS); use it directly when tables are unavailable.

- Implements the siddhantic rules of Sewell & Dikshit, *The Hindu Calendar*, Art. 59: Surya-Siddhanta without/with bīja, Ārya-Siddhanta, Bṛhatsaṃhitā.
- Kṣaya handling per Art. 54; year-coupling per Art. 55 (issue #83).

```python
from jyotisha.panchaanga.temporal import barhaspatya
barhaspatya.samvatsara_index(1948, siddhanta="arya")  # 54 = Raudra (Vikram 2083 / 2026-27)
barhaspatya.kshaya_in_solar_year(1778, siddhanta="surya_bija")  # 2 = Vibhava expunged
```

On a daily panchanga (`DailyPanchaanga`):

```python
p.get_barhaspatya_samvatsara(siddhanta="arya").get_name(script)  # year label (Art. 55 coupling)
p.get_barhaspatya_details(siddhanta="arya")  # label + transition JD + kshaya flag + astronomically-current index
```

- `siddhanta="auto"` (default) follows Sewell Table I: SS without bīja through solar Śaka 1422, with bīja from 1423.
- The traditions diverge near kṣaya boundaries: for 2026–27 Arya/Bṛhatsaṃhitā give Raudra (matching north almanacs), while SS+bīja lags by one.
- When a source just says e.g. "Plava" without origin, check **both**: Southern Plava in the 1600s is 1601–1602 / 1661–1662 CE, while Northern Plava labels different years (1652–1653 CE in the same century).
  - Query each with its `--samvatsara-system`.

## 1. Where the calendar tables live (TSV spreadsheets)

Our pre-generated current and historical calendar tables are **TSV files** (one header row + tab-separated rows, rendered by the site's year-summary viewer — the only other `.tsv` is the city coordinate table `places_lat_lon_tz_db.tsv`).

- **Root directory:** the root of the `generated-output` branch of `~/gitland/jyotisham/jyotishar` (see Prerequisite above; cities are top-level directories). The lookup CLI's built-in default (`jyotisha/hugo-source/content/output`) no longer exists, so always pass `--output-dir`.
- **Path template:**
  ```
  <root>/<city>/<computation_system>/gregorian/<CC>00s/<CC>D0s/<YYYY>.tsv
  ```
  Example: `Pune/MULTI_NEW_MOON_SIDEREAL_MONTH_ADHIKA_AMAANTA__CHITRA_AT_180/gregorian/1600s/1660s/1661.tsv`
- **Per-year `.tsv` + `.ics`** next to each other: `<YYYY>.tsv` (all rows) and `<YYYY>.ics` (calendar events with full day descriptions).
- **Per-year detail bundles** (recent years, amānta only): `<YYYY>.details.toml.gz`.
  - One gzipped `[[day]]` table per date with the fully rendered day text (`title`, `details`, `festivals`).
  - The [day-details viewer](https://jyotisham.github.io/jyotishar/day-details/) fetches the year's bundle, gunzips it in-browser, and renders the requested day (same content the Telegram bot posts, computed on the fly there).
- **Cached annual JSONs** (full `Panchaanga` objects used by `jyotisha.panchaanga.spatio_temporal.annual`): `~/Documents/jyotisha/`
- **Jyotiṣa background notes** (Kauṇḍinyāyana, adhika-māsa, weekday history, etc.): `~/gitland/vishvAsa/jyotiSham/content/kAla-mAnam/`

### Pre-generated coverage inventory

| City | Computation system | Summary `.tsv` years | `.ics` years | Notes |
|---|---|---|---|---|
| `Ujjain` | `..._ADHIKA_AMAANTA__CHITRA_AT_180` | `200..1299` | — | Classical / early-medieval Central/South amānta (`no_fests=True`, no negative pre-622 Hijri dates) |
| `Ujjain` | `..._ADHIKA_PURNIMANTA__CHITRA_AT_180` | `200..923` | — | Classical / early-medieval North/Central pūrṇimānta (continues into Delhi `924..2049`) |
| `Hampi` | `..._ADHIKA_AMAANTA__CHITRA_AT_180` | `1300..1624` | — | Vijayanagara / Deccan amānta |
| `Pune` | `..._ADHIKA_AMAANTA__CHITRA_AT_180` | `1625..1849` | — | Maratha / Deccan amānta (continues directly from Hampi!) |
| `Mysore` | `..._ADHIKA_AMAANTA__CHITRA_AT_180` | `1730..1949` | — | Includes `lunar_month_tipu` & `lunar_year (maudUdI)` in Tipu-era dumps (`1740..1809`); see gotcha below on `1730/1850/1910` |
| `sahakAra nagar, bengaLUru` | `..._ADHIKA_AMAANTA__CHITRA_AT_180` | `1950..2026` | `2020..2026` | Modern amānta (South) |
| `sahakAra nagar, bengaLUru` | `SOLSTICE_POST_DARK_10_ADHIKA__CHITRA_AT_180` | `2010..2026` | `2020..2026` | Kauṇḍinyāyana / ārtava-cāndra |
| `Chennai` | `..._ADHIKA_AMAANTA__CHITRA_AT_180` | `2023..2026` | `2020..2021, 2023..2026` | Modern amānta (Tamil/South) |
| `Dallas` | `..._ADHIKA_AMAANTA__CHITRA_AT_180` | `2026` | `2026` | US timezone |
| `Delhi` | `..._ADHIKA_AMAANTA__CHITRA_AT_180` | `850..1250` (missing `1149`) | — | Early medieval amānta |
| `Delhi` | `..._ADHIKA_PURNIMANTA__CHITRA_AT_180` | `924..2049` | — | North Indian pūrṇimānta (has `lunar_year (vikrama)` throughout) |
| `Delhi` | `MULTI_FULL_MOON_SIDEREAL_MONTH_ADHIKA__CHITRA_AT_180` | `850..2099` | — | Full-moon adhika variant |

*(Full prefix for `..._` above is `MULTI_NEW_MOON_SIDEREAL_MONTH_`.)*

Day and year `.md` pages were retired. Browse any year or day through the site's [year-summary](https://jyotisham.github.io/jyotishar/year-summary/) and [day-details](https://jyotisham.github.io/jyotishar/day-details/) viewers, which read the same `.tsv` files:

- Year: `?city=<slug>&system=<full>&year=`
- Day: `?city=<slug>&system=<full>&date=YYYY-MM-DD`

**Watch city handoffs!**

- South/Deccan amānta coverage of the **1600s** is split across **Hampi (`1600..1624`)** and **Pune (`1625..1699`)** — querying only Pune misses `1601–1602`!
- For a single unbroken tree across `924..2049`, `Delhi/..._PURNIMANTA__CHITRA_AT_180` is contiguous, but remember amānta vs. pūrṇimānta differences (Section 4).

## 2. Schema of each TSV row in `<YYYY>.tsv` (header names)

| Key | Example | Notes |
|---|---|---|
| `gregorian` | `"1661-04-30"` | Proleptic Gregorian civil date (`YYYY-MM-DD`) |
| `julian` | `"1661-04-20"` | Present only for `year <= 1800` |
| `islamic` / `islamic_month` | `"1071-08-30"` / `"Shaʿbān"` | Hijri date & month |
| `Indian_civil` | `"1583-02-10"` | Indian National Calendar (Śaka civil) |
| `lunar` | `"02-02"` or `"2.5-01"` | Sunrise lunar month (`1..12`, or `M.5` for adhika) and sunrise tithi (`01..15` śukla, `16..30` kṛṣṇa; `15`=paurṇamāsī, `30`=amāvāsyā) |
| `lunar_month` | `"वैशाखः"` or `"ज्यैष्ठः-(अधिकः)"` | Devanagari month name; adhika months have `-(अधिकः)` suffix |
| `lunar_samvatsara` | `"प्लवः"` | Devanagari Prabhavādi saṃvatsara name (Southern lunisolar) |
| `barhaspatya_samvatsara` | `"प्लवः"` | Northern Bārhaspatya label, Sewell Table I `auto` convention |
| `barhaspatya_samvatsara_surya` / `_surya_bija` / `_arya` / `_brihatsamhita` | `"प्लवः"` | Per-siddhānta northern labels (agree except near kṣaya boundaries) |
| `barhaspatya_kshaya_expunged` | `"सौम्यः"` or `""` | Saṃvatsara expunged by kṣaya in that solar year (labels no year), or empty |
| `"lunar_year (shaka)"` | `1583` | Elapsed Śaka year (`gregorian - 78`, adjusted before Caitra); absent in a few older Mysore files |
| `"lunar_year (vikrama)"` | `1718` | Elapsed Caitrādi Vikrama year (`gregorian + 57`); present in newer dumps (e.g. Delhi pūrṇimānta, 2026 cities), absent in older Hampi/Pune dumps |
| `"lunar_year (kali)"` | `4762` | Kali year (`gregorian + 3101`) |
| `lunar_month_tipu` / `"lunar_year (maudUdI)"` | `"Yūsafī / Raḥmānī"` / `1224` | Only in Mysore 1740–1809 dumps |
| `tropical` / `tropical_month` | `"02-10"` / `"माधवः"` | Tropical (ārtava) month & day |
| `sidereal_solar` / `sidereal_solar_month` | `"01-17"` / `"मेषः"` | Older dumps store the rāśi name directly in `sidereal_solar` with no `sidereal_solar_month` key |
| `vaara` | `"शनिः"` | Weekday at sunrise |
| `tithis` | `"**तिथिः** — शुक्ल-द्वितीया►20:38; शुक्ल-तृतीया►"` | **All** tithis touched during the sunrise-to-sunrise day with end times (`>24:00` = after midnight before next sunrise) |
| `lunar_nakshatras` | `"**नक्षत्रम्** — रोहिणी►22:46; मृगशीर्षम्►"` | All nakṣatras touched during the sunrise-to-sunrise day |
| `festivals` | `"..."` | Comma-separated festival titles (empty in `no_fests=True` pūrṇimānta/full-moon dumps) |

## 3. Exact `jyotisha` Devanagari spellings & matching pitfalls

Values in `.tsv` files use **`jyotisha`'s exact Devanagari names**, which differ from common modern spellings in several places:

- **Months (`CHANDRA_MASA_NAMES`):** `चैत्रः`, `वैशाखः`, **`ज्यैष्ठः`** (not `ज्येष्ठः`), `आषाढः`, `श्रावणः`, `भाद्रपदः`, **`आश्वयुजः`** (not `आश्विनः`), **`कार्त्तिकः`** (double `त्त्`), `मार्गशीर्षः`, `पौषः`, `माघः`, `फाल्गुनः`. Adhika format: `ज्यैष्ठः-(अधिकः)`.
- **Weekdays (`VARA_NAMES`):** **`भानुः`** (Sun), `सोमः` (Mon), **`मङ्गलः`** (Tue), `बुधः` (Wed), **`गुरुः`** (Thu), `शुक्रः` (Fri), `शनिः` (Sat).
- **Tithis (`TITHI_NAMES`):** `शुक्ल-प्रथमा`..`शुक्ल-चतुर्दशी` (`प्रथमा`, not `प्रतिपदा`), **`पौर्णमासी`** (not `पूर्णिमा`), `कृष्ण-प्रथमा`..`कृष्ण-चतुर्दशी`, `अमावास्या`.
- **Nakṣatras (`NAKSHATRA_NAMES`):** watch **`अपभरणी`**, `मृगशीर्षम्`, **`आश्रेषा`**, **`अनूराधा`**, `मूला`, **`श्रविष्ठा`**, **`पूर्वप्रोष्ठपदा`**, **`उत्तरप्रोष्ठपदा`**.
- **Saṃvatsaras (`SAMVATSARA_NAMES`):** always include visarga where present (`प्लवः`, `प्लवङ्गः`, `नलः`, `विश्वावसुः`, `रक्ताक्षः`, etc.). **Use exact equality (`==`), never substring matching** — `"प्लव" in s` matches both `प्लवः` and `प्लवङ्गः`!
- Whenever unsure of a spelling, inspect `jyotisha.panchaanga.temporal.names.NAMES` in `~/gitland/python_venv/bin/python` or match numeric `lunar` (`"02-03"`).
- **Data gotcha:** Three older Mysore files (`1730.tsv`, `1850.tsv`, `1910.tsv`) recorded `सौम्यः` (#43) as `बुधः`; check Pune (`1730`, `1850`) or Delhi (`1910`) if querying `सौम्यः` in Mysore.

## 4. Recipes for answering questions

Always run with `~/gitland/python_venv/bin/python` (Python 3.12, has stdlib `csv` and editable `jyotisha`).

- **Pre-filter raw file text before `csv.DictReader`:** scanning 100 TSVs takes ~0.45s with pre-filtering vs. ~8s without.

### A. Narrow down which year(s) in a century/range match a saṃvatsara

Example: *"narrow down which year in 1600s is plava"*

```python
import csv, glob, os, re

ROOT = "/tmp/opencode/jyotisha-output"  # worktree of the jyotishar `generated-output` branch
TARGET = "प्लवः"  # exact Devanagari saṃvatsara name

def load_tsv(path):
    with open(path, encoding="utf-8") as fp:
        return [{k: (int(v) if re.fullmatch(r"-?\d+", v) else v)
                 for k, v in row.items()}
                for row in csv.DictReader(fp.read().splitlines(), delimiter="\t")
                if row.get("gregorian")]

# Combine Hampi (1300-1624) + Pune (1625-1849) for continuous amānta 1600s,
# or use Delhi/MULTI_NEW_MOON_SIDEREAL_MONTH_ADHIKA_PURNIMANTA__CHITRA_AT_180 for pūrṇimānta.
patterns = [
    f"{ROOT}/Hampi/MULTI_NEW_MOON_SIDEREAL_MONTH_ADHIKA_AMAANTA__CHITRA_AT_180/gregorian/1600s/*/*.tsv",
    f"{ROOT}/Pune/MULTI_NEW_MOON_SIDEREAL_MONTH_ADHIKA_AMAANTA__CHITRA_AT_180/gregorian/1600s/*/*.tsv",
]
rows = []
for pat in patterns:
    for path in sorted(glob.glob(pat)):
        raw = open(path, encoding="utf-8").read()
        if TARGET not in raw:
            continue
        for r in load_tsv(path):
            if r.get("lunar_samvatsara") == TARGET:
                rows.append((os.path.relpath(path, ROOT).split("/")[0], r))

# Group contiguous runs (each saṃvatsara spans ~Mar/Apr of year N to ~Mar/Apr of year N+1)
from itertools import groupby
for shaka, grp in groupby(rows, key=lambda x: x[1].get("lunar_year (shaka)")):
    g = list(grp)
    first, last = g[0][1], g[-1][1]
    print(f"Śaka {shaka} (Kali {first.get('lunar_year (kali)')}) [{g[0][0]}]: "
          f"Greg {first['gregorian']}..{last['gregorian']} | "
          f"Jul {first.get('julian')}..{last.get('julian')} ({len(g)} days)")
```

For *"which year in 1600s is plava"*, this immediately yields both 60-year-cycle occurrences:
- **1601–1602 CE** (Śaka 1523, Vikrama 1658, Kali 4702): amānta `1601-04-04` to `1602-03-23` (Julian `1601-03-25` to `1602-03-13`); pūrṇimānta `1601-03-19` to `1602-03-08`.
- **1661–1662 CE** (Śaka 1583, Vikrama 1718, Kali 4762): amānta `1661-03-31` to `1662-03-20` (Julian `1661-03-21` to `1662-03-10`); pūrṇimānta `1661-03-16` to `1662-03-04`.

### B. Narrow down an exact historical date from partial clues

When a source gives partial details — e.g. saṃvatsara + lunar month + pakṣa/tithi + weekday (vāra) + optionally nakṣatra, eclipse, or Hijri/Julian date:

1. Check **both** `lunar` (sunrise tithi) and `tithis` (all tithis touched that day) — events occurring after sunrise or on a kṣaya tithi may not be the sunrise tithi.
2. Unless the source's regional convention is known with certainty, check **both amānta** (South/Maharashtra/Gujarat/Karnataka/Andhra/Tamil: Hampi/Pune/Mysore) **and pūrṇimānta** (North India: Delhi `..._PURNIMANTA__CHITRA_AT_180`), because kṛṣṇa pakṣa falls in adjacent month names between the two systems!
3. Check nearby years (±1) if the source might use any of:
   1. **Elapsed (*gata*) vs. current (*vartamāna*)** Śaka/Vikrama numbers.
   2. **Kārttikādi** Vikrama (Gujarat/Western India), where the year increments in Kārttika rather than Caitra.
   3. **Northern Bārhaspatya** (Jupiter-based) saṃvatsara numbering, which skips a saṃvatsara every ~85–86 years, unlike the Southern cycle (see disambiguation above).
4. Report **both Gregorian and Julian** dates for pre-1752 sources (Catholic Europe switched to Gregorian in Oct 1582; Britain and East India Company records in India used Julian until Sep 1752).

```python
import csv, glob, os, re

ROOT = "/tmp/opencode/jyotisha-output"  # worktree of the jyotishar `generated-output` branch
def load_tsv(path):
    with open(path, encoding="utf-8") as fp:
        return [{k: (int(v) if re.fullmatch(r"-?\d+", v) else v)
                 for k, v in row.items()}
                for row in csv.DictReader(fp.read().splitlines(), delimiter="\t")
                if row.get("gregorian")]

def search_days(glob_patterns, samvatsara=None, lunar_month=None, tithi_substr=None,
                vaara=None, nakshatra_substr=None, festival_substr=None,
                shaka=None, vikrama=None, islamic_prefix=None,
                samvatsara_system="southern"):
    from jyotisha.panchaanga.writer.generation_project.lookup import (
        BARHASPATYA_COLUMNS, BARHASPATYA_KSHAYA_COLUMN)
    must_contain = [x for x in (samvatsara, lunar_month, vaara) if x]
    hits = []
    for pat in glob_patterns:
        for path in sorted(glob.glob(pat)):
            raw = open(path, encoding="utf-8").read()
            if any(tok not in raw for tok in must_contain):
                continue
            for r in load_tsv(path):
                if samvatsara:
                    if samvatsara_system == "northern":
                        if not any(r.get(col) == samvatsara for col in BARHASPATYA_COLUMNS): continue
                    elif r.get("lunar_samvatsara") != samvatsara: continue
                if lunar_month and lunar_month not in r.get("lunar_month", ""): continue
                if tithi_substr and tithi_substr not in r.get("tithis", ""): continue
                if vaara and r.get("vaara") != vaara: continue
                if nakshatra_substr and nakshatra_substr not in r.get("lunar_nakshatras", ""): continue
                if festival_substr and festival_substr not in r.get("festivals", ""): continue
                if shaka is not None and r.get("lunar_year (shaka)") != shaka: continue
                if vikrama is not None and r.get("lunar_year (vikrama)") != vikrama: continue
                if islamic_prefix and not r.get("islamic", "").startswith(islamic_prefix): continue
                hits.append(r)
    return hits
```

### C. Current / daily pañcāṅga & festivals lookup

For 2020–2026 in Bengaluru (`sahakAra nagar, bengaLUru`, both amānta and Kauṇḍinyāyana), Chennai, or Dallas:
- **Single day (summary columns: tithis, nakṣatras, festivals, eras, both samvatsara reckonings):** open the day-details viewer — `https://jyotisham.github.io/jyotishar/day-details/?city=<slug>&system=<full-system>&date=YYYY-MM-DD` — or fetch the year's `.tsv` and read the matching row directly.
- **Find when a festival or tithi falls in a year:** query `<YYYY>.tsv` on `festivals` / `tithis` / `lunar_nakshatras`.
- **Full computed details (sunrise/sunset, kālas, planets):** the per-year `.ics` files carry the complete day descriptions; otherwise compute on the fly (section D).

### D. Computing on the fly with `jyotisha` (when not pre-generated)

When a question needs a year outside the pre-generated ranges (e.g. before 850 CE or after 2099 CE), a different city, or a different `ComputationSystem` (e.g. `...__RP` Rāṣṭrīya Pañcāṅga or `SOLSTICE_POST_DARK_10_ADHIKA__CHITRA_180`):

```python
import logging
logging.disable(logging.CRITICAL)
from indic_transliteration import sanscript
from jyotisha.panchaanga.spatio_temporal import City, daily, annual
from jyotisha.panchaanga.temporal import ComputationSystem, FestivalOptions, era
from jyotisha.panchaanga.temporal.festival.rules import RulesRepo
from jyotisha.panchaanga.temporal.time import Date
from jyotisha.panchaanga.temporal.zodiac import AngaType

# Single day (instant, <0.1s; note: festival_id_to_instance is always empty on a lone DailyPanchaanga!)
city = City.get_city_from_db("Ujjain")  # or City("Name", lat, lon, "Asia/Calcutta")
dp = daily.DailyPanchaanga(city=city, date=Date(1601, 5, 5),
                           computation_system=ComputationSystem.MULTI_NEW_MOON_SIDEREAL_MONTH_ADHIKA_AMAANTA__CHITRA_180)
print(dp.get_samvatsara(RulesRepo.LUNAR_MONTH_DIR).get_name(sanscript.DEVANAGARI),
      dp.get_month_str(RulesRepo.LUNAR_MONTH_DIR, sanscript.DEVANAGARI),
      dp.get_year_number(RulesRepo.LUNAR_MONTH_DIR, era.ERA_SHAKA),
      dp.sunrise_day_angas.get_anga_data_md(AngaType.TITHI, sanscript.DEVANAGARI, dp.julian_day_start))
```

- **Look up cities:** `~/gitland/jyotisham/jyotisha/jyotisha/panchaanga/spatio_temporal/data/places_lat_lon_tz_db.tsv` (or `City.get_city_df()`).
- **Full year with festivals:** `annual.get_panchaanga_for_civil_year(city=city, year=..., computation_system=..., allow_precomputed=True)`.
  - It checks `~/Documents/jyotisha/` first and caches new computations there.
  - Pass `precomputed_json_dir=None` or `/tmp/opencode` to avoid writing to `~/Documents/jyotisha`.
- **Fast annual scan without festivals:** pass a `ComputationSystem` with `FestivalOptions(no_fests=True)` (avoids evaluating 64 festival repos).
- **Docs:** `~/gitland/jyotisham/jyotisha/docs-guide/` (`02-quickstart.md`, `03-computation-systems.md`, `04-annual-panchaanga.md`, `06-festivals.md`).

## 5. Quick era-offset reference

| Era | Relation to Gregorian year `Y` (after Caitra new year) | Before Caitra new year (Jan–Mar/Apr) |
|---|---|---|
| Śaka (elapsed) | `Y - 78` | `Y - 79` |
| Vikrama (Caitrādi elapsed) | `Y + 57` | `Y + 56` |
| Kali | `Y + 3101` | `Y + 3100` |
| Tipu Maulūdī | `Y - 572` | `Y - 573` |
| Prabhavādi saṃvatsara (Southern) | `((Y - 1987) % 60) + 1` (`1 = प्रभवः`, `35 = प्लवः`) | `((Y - 1988) % 60) + 1` |

*(Always verify exact year-boundary dates from the `.tsv` files or `DailyPanchaanga`, since Caitra śukla 1 / kṛṣṇa 1 moves between early March and mid-April.)*

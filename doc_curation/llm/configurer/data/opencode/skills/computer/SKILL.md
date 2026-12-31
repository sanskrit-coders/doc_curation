---
name: computer
description: "Computer health and OS/GUI/hardware troubleshooting: checking CPU/RAM hogs (`cpu-table`), attributing processes to LLM sessions, killing orphans, OOM protection, and resolving OS/driver issues against the persistent problem log (`problems_fixes.md`). Use for CPU/memory checks, orphan sweeps, OOM rules, or local OS/desktop/driver problems."
---

# Computer health & troubleshooting

Whenever the user asks about computer health ("what's grinding the CPU?", "check cpu", memory, load), **run `cpu-table` and report its table** — do not hand-roll `ps` pipelines when the tool suffices. For OS, GUI, driver, or hardware problems, follow the troubleshooting workflow below first.

## OS, GUI & hardware troubleshooting

### Looking up similar past problems

- Before debugging from scratch, grep `~/gitland/vishvAsa/notes/content/computing/os/logs/problems_fixes.md` by subsystem or symptom (e.g., `cinnamon`, `nvidia`, `fontconfig`, `x11`) and read the top entries.
- Check `~/gitland/vishvAsa/notes/content/computing/computer_architecture/use_history/` (`current_specs.txt`, linked at the top of `problems_fixes.md`) for GPU, CPU, disk, and peripheral details.

### Solving & verifying

- Run targeted diagnostics, verify fixes empirically (including visual checks for GUI issues), and restore any temporarily modified user configs if ruled out.

### Updating the problem log

- After confirming the fix, prepend a newest-first entry in `problems_fixes.md` following its top `<details>` layout block (also referenced in the `logging` skill, "OS & hardware problem log").

## First move: cpu-table

Rust tool in `~/gitland/vvasuki-git/misc-rust/cpu-table`, symlinked at `~/bin/cpu-table`. It prints load average, top processes by instantaneous %CPU (two-sample `/proc`), RSS, command gist, an orphan-sweep line (PPID=1 & >30% CPU), and an **LLM session column** (title-first: `Access Granthamala Telegram PDFs (build) · ses_…`, nested agy-pin workers, `ORPHAN (PPID=1)`, or desktop app):

```bash
nice -n 19 ionice -c3 ~/bin/cpu-table --top 12
# options: --top N · --sample-ms N · --query-timeout SECS · --db PATH · --exclude-session ses_ID
```

Present the output as-is (Markdown table), followed by a 1–3 sentence human-readable takeaway: biggest CPU/memory consumer, any orphans, memory pressure, and action taken. For a full memory picture add `ps -eo pid,%mem,rss,comm --sort=-rss | head`.

## Manual fallback / deeper attribution

Use when `cpu-table` leaves a row unattributed, or to verify its answer:

```bash
ps -eo pid,ppid,%cpu,%mem,rss,etime,lstart,comm,args --sort=-%cpu | head -15
pstree -s -p <pid>                        # ancestor chain to PID 1
readlink /proc/<pid>/cwd; ls -l /proc/<pid>/fd | head   # pipes (0/1/2) => agent shell heredoc
```

Chain reading:

- `systemd(1)---opencode-pty(<pid>)---<job>` — OpenCode session shell job. The PTY daemon (`opencode-pty daemon --name <uuid>`, state in `~/.local/state/opencode/pty/<uuid>/service.json`) is **long-lived and shared across sessions**; its UUID is **not** a session id.
- `...---bash---.agy-pin.<n>(<pid>)---bash---<job>` — nested Antigravity pinned worker (`*-tui`). Its `-p` prompt and the launching bash command (often `PROMPT=$(cat <data-dir>/..._prompt.txt); agy -p "$PROMPT"`) give a distinctive filename to search; such workers can run for days, so window searches on the *bash wrapper's* start time.
- `PPID=1` + `python -` + pipe fds + state `R` — **orphaned** heredoc job; origin may be unrecoverable across harnesses.

Session match (live store is `~/.local/share/opencode/opencode.db`, tables **`session_v2` + `session_part`**; v1 `session`/`part` are stale):

```bash
DB=~/.local/share/opencode/opencode.db
sqlite3 $DB "select id,title,agent,directory,datetime(time_updated/1000,'unixepoch') from session_v2 order by time_updated desc limit 8;"
sqlite3 $DB "select distinct s.id,s.title,s.agent,s.parent_id from session_part sp join session_v2 s on s.id=sp.session_id where sp.time_created between <start-10m ms> and <start+10m ms> and sp.data like '%<rare token>%' escape '\' limit 8;"
```

- Bound by time first (±10 min around `lstart`, epoch-ms UTC); unbounded `%...%` scans over `session_part.data` take minutes. Use the rarest cmdline token (script basename, prompt filename).
- **Exclude your own session** — your `ps` outputs are stored as tool results and self-match; detect it via the binary name (`cpu-table` does this automatically).
- Corroborate in `~/.local/share/opencode/log/opencode.log` — timestamps are **UTC** (IST = UTC+5:30); `bash pattern=` lines tie commands to `session.id=ses_...`. Shell dumps: `~/.local/share/opencode/shell/<hash>/sh_*.out` by mtime.
- Subagents nest via `parent_id` — report subagent + parent.

## Orphans

Escaped jobs (PPID=1, ~100% CPU, tiny RSS, `python -`/`grep -rn`/`find`) come from agent shells whose parent exited without killing children. Kill `TERM` then `KILL`, report PIDs. Prevention rules live in AGENTS.md, "No orphaned background jobs" (script files not heredocs, `timeout` wrappers, explicit `setsid`+`nohup` with PID/log reporting, child check before ending a turn).

## OOM protection

- **VS Code**: `/etc/systemd/system/protect-code-oom.{service,timer}` sets `oom_score_adj=-900` for `/usr/share/code/code` every 30 s (not `-1000`, to avoid hangs under extreme pressure).
- **earlyoom** (active: `-m 10 -s 80 -r 60 --avoid ^(cinnamon|Xorg|…|agy|antigravity)$` in `/etc/default/earlyoom`): `--avoid` matches process name (`comm`) only — per-Chrome-tab exclusion isn't native (all renderers are `chrome`).
  - Options: exclude all Chrome (broad — 8–15 GiB here); per-renderer `oom_score_adj=-1000` watchdog using PIDs from `chrome://task-manager` (PIDs change on reload); or run Gmail/WhatsApp/Telegram in Firefox/Chromium and add that name to `--avoid` (separate Chrome *profile* doesn't help).

## Reporting format

Lead with load, then the `cpu-table` table, then the takeaway:

```
Load (1/5/15m): 3.27 2.07 1.78 · top 10 by instantaneous %CPU (700 ms sample)

| %CPU | RAM% | RSS | PID | Process | Command gist | LLM session |
|---:|---:|---:|---|---|---|---|
| 100 | 0.1 | 39 MB | 370888 | pdftoppm | /usr/bin/pdftoppm -r 200 …/granthasangrahaH/… | Access Granthamala Telegram PDFs (build) · ses_db1b22121ffeuPgTtjM1NZwbZA |
```

Takeaway example: "Main grinder is the PDF downsize under the pinned agy worker (session `ses_d92c…`); no orphans; Chrome is the largest memory consumer."

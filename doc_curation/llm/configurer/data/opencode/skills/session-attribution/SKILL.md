---
name: session-attribution
description: "Attributes a running process (CPU/memory hog, scan, build) to the OpenCode or *-tui agent session that spawned it — via pstree ancestor chains, the opencode-pty daemon, session_v2/session_part in opencode.db, and the UTC server log. Use when asked which session caused a process, or when hunting orphaned PPID=1 jobs."
---

# Session attribution: which session spawned this process?

## 1. Snapshot and ancestor chain

```bash
ps -eo pid,ppid,%cpu,%mem,rss,etime,lstart,comm,args --sort=-%cpu | head -15
pstree -s -p <pid>                      # full ancestor chain to PID 1
readlink /proc/<pid>/cwd; ls -l /proc/<pid>/fd | head   # pipes (0/1/2) => agent shell heredoc
```

Read the chain root-down:

- `systemd(1)---opencode-pty(<pid>)---python(<pid>)` — an OpenCode session shell job. The PTY daemon (`opencode-pty daemon --name <uuid>`) is **long-lived and shared across sessions** (started days ago; state in `~/.local/state/opencode/pty/<uuid>/service.json`). Its UUID is **not** a session id — never try to map the UUID directly.
- `...---bash---.agy-pin.<n>(<pid>)---bash---<job>` — the OpenCode session delegated to an Antigravity pinned worker (`*-tui`).
  - Attribute the job to that OpenCode session, noting the nested harness.
  - The worker's `-p` prompt (in its cmdline) and the launching bash command (often `PROMPT=$(cat <data-dir>/..._prompt.txt); agy -p "$PROMPT"`) give a distinctive filename/phrase to search in `session_part`.
  - Such workers can run for days, so window the search on the *bash wrapper's* `lstart`, not the job's.
- `PPID=1` + `python -` + pipe fds 0/1/2 + state `R` — **orphaned** heredoc job (parent shell/PTY/subagent exited; see the "No orphaned background jobs" rule in AGENTS.md). Its parent session may be unrecoverable if the harness was another `*-tui`.

## 2. Match to a session in the live store

Current sessions live in `~/.local/share/opencode/opencode.db`, tables **`session_v2`** + **`session_part`** (the v1 `session`/`part` tables are stale — latest rows months old; don't search them).

```bash
DB=~/.local/share/opencode/opencode.db
# recent sessions (times are epoch-ms UTC)
sqlite3 $DB "select id,title,agent,directory,datetime(time_updated/1000,'unixepoch') from session_v2 order by time_updated desc limit 8;"
# find the session whose tool calls contain the job's distinctive command text
sqlite3 $DB "select distinct s.id,s.title,s.agent,s.parent_id from session_part sp join session_v2 s on s.id=sp.session_id where sp.data like '%<distinctive substring>%' limit 8;"
```

Rules that make this work:

- **Bound by time first.** `%substring%` scans over `session_part.data` are slow (minutes on this DB). Add `time_created between <start-5min> and <start+15min>` (epoch ms; get the process start from `ps lstart`), and use the rarest substring of the command (a variable name, a path, a phrase) — not `python`/`grep`.
- **Exclude your own session.** Your `ps`/`pstree` outputs are stored as tool results in *this* session, so it self-matches every search. Get it from `session_v2` order/titles (e.g. the current "High CPU usage" build session) and filter it out.
- Tool *inputs and outputs* are both stored in `session_part.data`; a hit can be a session that merely printed the command (e.g. via `ps`). The true owner has the hit at the process's start time, usually as a tool-call input.
- Subagents nest via `parent_id` in `session_v2` — report both the subagent and its parent session.

## 3. Corroborate with the server log

`~/.local/share/opencode/log/opencode.log` timestamps are **UTC (`Z`)** (local IST = UTC+5:30 — convert before grepping). Lines like `evaluated permission=bash pattern="..."` and `loop session.id=ses_...` tie a command pattern to a session id. Grep the window around the process start:

```bash
grep -E "2026-12-15T01:(1[0-9]|2[0-9])" ~/.local/share/opencode/log/opencode.log | grep -i "<substring>"
```

Shell-tool output dumps also correlate by mtime: `~/.local/share/opencode/shell/<hash>/sh_*.out`.

## 4. Report and act

Report per process: PID, %CPU/RSS, command gist, ancestor chain, owning session id + title + agent (+ parent session for subagents), or "orphan (PPID=1, origin unrecoverable)". Kill PPID=1 CPU hogs per AGENTS.md (TERM, then KILL) and report PIDs; do not kill processes whose parent session is alive without asking.

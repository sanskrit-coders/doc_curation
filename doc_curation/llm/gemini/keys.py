"""API key handling: clients, secrets, statuses, usability gating."""
import inspect
import json
import logging
import os
import threading
from datetime import datetime, timedelta, timezone
from zoneinfo import ZoneInfo

import regex

from curation_utils import creds

_DEFAULT_TOKENS_PATH = inspect.signature(creds.get_toml_value).parameters["path"].default

# Per-request timeout for model calls. See get_client for why it must stay finite.
REQUEST_TIMEOUT_MS = 600_000

# Silence verbose SDK trace and HTTP debug logs
for logger_name in ["google", "google.genai", "_trace", "httpx", "httpcore", "_client", "chats"]:
  logger = logging.getLogger(logger_name)
  logger.setLevel(logging.WARNING)
  logger.propagate = False

_clients = {}


def _resolve_secret(value):
  """Extract the API secret from plain-string or inline-table key entries.

  Supports both `name = "secret"` and `name = {key = "secret", ...}`.
  Anything else (including None) passes through unchanged.
  """
  if isinstance(value, dict):
    return value.get("key")
  return value


def get_client(api_key_path, cred_path=None):
  # Cache per (key, file): the same key name may exist in several files.
  if cred_path is None:
    cred_path = _DEFAULT_TOKENS_PATH
  cache_key = (api_key_path, str(cred_path))
  if cache_key not in _clients:
    from google import genai

    api_key = _resolve_secret(creds.get_toml_value(path=cred_path, key=api_key_path))
    # Finite timeout (ms): None means httpx waits forever, so a frozen
    # socket (e.g. laptop sleep/wake killing the TCP connection, stalled
    # server) hangs the run with no error and no retry. 600s comfortably
    # exceeds legitimate multi-minute generations; the SDK retries
    # timeouts internally, then they surface to our backoff loop.
    _clients[cache_key] = genai.Client(api_key=api_key, http_options={"timeout": REQUEST_TIMEOUT_MS})
  return _clients[cache_key]


def _is_dead_credential_error(exc):
  """Detect deterministically-dead credentials (no retry or wait can help).

  E.g. 401 UNAUTHENTICATED "bound service account is deleted or disabled",
  400 API_KEY_INVALID, 403 PERMISSION_DENIED (key restrictions / API not
  enabled). These are per-key config states: ban the key and rotate.
  """
  code = getattr(exc, "code", None)
  if code in (401, 403):
    return True

  # Duck-typed HTTP status (Anthropic SDK errors carry status_code).
  if getattr(exc, "status_code", None) in (401, 403):
    return True

  status = str(getattr(exc, "status", "") or "").upper()
  if status in ("UNAUTHENTICATED", "PERMISSION_DENIED"):
    return True

  text_lower = str(exc).lower()
  return (
      "api key not valid" in text_lower
      or "api_key_invalid" in text_lower
      or "invalid_api_key" in text_lower
      or "invalid api key" in text_lower
      or "invalid credential" in text_lower
      or "authentication_error" in text_lower
      or "account_state_invalid" in text_lower
      or "deleted or disabled" in text_lower
  )


_QUOTA_DEFAULT_COOLDOWN = 300


_MAX_QUOTA_WAIT = 600


def _utc_now_iso():
  return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def _parse_iso_z(text):
  try:
    return datetime.strptime(str(text).strip(), "%Y-%m-%dT%H:%M:%SZ").replace(tzinfo=timezone.utc)
  except (ValueError, TypeError):
    return None


def _status_kind(status):
  """Classify a key status string: "dead", "quota", or None (usable)."""
  m = regex.match(r"^\s*(DEAD|QUOTA EXCEEDED)\b", str(status or ""), flags=regex.IGNORECASE)
  if not m:
    return None
  return "dead" if m.group(1).upper() == "DEAD" else "quota"


_NIGHT_DEFAULT_HOURS = "22:00-06:00"
_DAY_DEFAULT_HOURS = "06:00-22:00"
_PACIFIC_TZ = ZoneInfo("America/Los_Angeles")
_USAGE_LOCK = threading.Lock()


def _default_usage_path():
  return os.environ.get("GEMINI_USAGE_FILE") or os.path.expanduser(
    "~/.cache/doc_curation/gemini_usage.json"
  )


def _parse_hhmm(text):
  m = regex.fullmatch(r"\s*(\d{1,2}):(\d{2})\s*", str(text or ""))
  if not m:
    return None
  hh, mm = int(m.group(1)), int(m.group(2))
  if not (0 <= hh <= 23 and 0 <= mm <= 59):
    return None
  return hh, mm


def _parse_hours_spec(spec):
  parts = str(spec or "").split("-", 1)
  if len(parts) != 2:
    return None
  start = _parse_hhmm(parts[0])
  end = _parse_hhmm(parts[1])
  if start is None or end is None:
    return None
  return start, end


def _usable_hours_window(entry):
  """Return ((start_h, start_m), (end_h, end_m)) if entry restricts usable hours, else None."""
  if not isinstance(entry, dict):
    return None
  spec = entry.get("usable_hours")
  if not spec and entry.get("night_only"):
    spec = _NIGHT_DEFAULT_HOURS
  if not spec:
    return None
  win = _parse_hours_spec(spec)
  if win is None:
    logging.warning(f"Unparseable usable_hours={spec!r}; ignoring time restriction.")
  return win


def _in_hhmm_window(local_now, window):
  (sh, sm), (eh, em) = window
  cur_mins = local_now.hour * 60 + local_now.minute
  start_mins = sh * 60 + sm
  end_mins = eh * 60 + em
  if start_mins <= end_mins:
    in_win = start_mins <= cur_mins < end_mins
  else:
    in_win = cur_mins >= start_mins or cur_mins < end_mins
  next_local = local_now.replace(hour=sh, minute=sm, second=0, microsecond=0)
  if cur_mins >= start_mins:
    next_local += timedelta(days=1)
  return in_win, next_local


def _is_high_capacity(entry):
  return isinstance(entry, dict) and bool(entry.get("high_capacity"))


def _to_utc(dt):
  if dt.tzinfo is None:
    return dt.astimezone(timezone.utc)
  return dt.astimezone(timezone.utc)


def _last_pacific_midnight_utc(now):
  utc_now = _to_utc(now)
  pt_now = utc_now.astimezone(_PACIFIC_TZ)
  pt_mid = pt_now.replace(hour=0, minute=0, second=0, microsecond=0)
  return pt_mid.astimezone(timezone.utc)


def _next_pacific_midnight_utc(now):
  utc_now = _to_utc(now)
  pt_now = utc_now.astimezone(_PACIFIC_TZ)
  pt_next = (pt_now + timedelta(days=1)).replace(hour=0, minute=0, second=0, microsecond=0)
  return pt_next.astimezone(timezone.utc)


def _load_usage(usage_path=None):
  fp = usage_path or _default_usage_path()
  if not os.path.exists(fp):
    return {}
  try:
    with open(fp, "r", encoding="utf-8") as f:
      data = json.load(f)
    return data if isinstance(data, dict) else {}
  except Exception:
    return {}


def _save_usage(data, usage_path=None):
  fp = usage_path or _default_usage_path()
  os.makedirs(os.path.dirname(fp), exist_ok=True)
  tmp = f"{fp}.tmp.{os.getpid()}.{threading.get_ident()}"
  with open(tmp, "w", encoding="utf-8") as f:
    json.dump(data, f, indent=2, sort_keys=True)
  os.replace(tmp, fp)


def _prune_events(events, utc_now):
  cutoff = utc_now - timedelta(days=7)
  kept = []
  for ts in events or []:
    dt = _parse_iso_z(ts)
    if dt is not None and dt >= cutoff:
      kept.append(dt.strftime("%Y-%m-%dT%H:%M:%SZ"))
  return kept


def record_key_usage(key_id, now=None, usage_path=None):
  """Record one request timestamp for ``key_id`` in the rolling usage ledger."""
  utc_now = _to_utc(now or datetime.now(timezone.utc))
  stamp = utc_now.strftime("%Y-%m-%dT%H:%M:%SZ")
  with _USAGE_LOCK:
    data = _load_usage(usage_path)
    rec = data.setdefault(key_id, {})
    events = _prune_events(rec.get("events", []), utc_now)
    events.append(stamp)
    rec["events"] = events
    _save_usage(data, usage_path)


def record_observed_limit(key_id, exc=None, now=None, usage_path=None):
  """Calibrate observed RPD / 5h / weekly request caps when a key hits 429."""
  utc_now = _to_utc(now or datetime.now(timezone.utc))
  text = str(exc or "")
  with _USAGE_LOCK:
    data = _load_usage(usage_path)
    rec = data.setdefault(key_id, {})
    events = _prune_events(rec.get("events", []), utc_now)
    rec["events"] = events
    parsed_dts = [dt for ts in events if (dt := _parse_iso_z(ts)) is not None]
    if regex.search(r"per[-_]?day|\brpd\b", text, flags=regex.IGNORECASE):
      pt_mid = _last_pacific_midnight_utc(utc_now)
      cnt = sum(1 for dt in parsed_dts if dt >= pt_mid)
      if cnt > 0:
        rec["observed_rpd_limit"] = cnt
    elif regex.search(r"weekly|7[-_ ]?day", text, flags=regex.IGNORECASE):
      cnt = len(parsed_dts)
      if cnt > 0:
        rec["observed_weekly_limit"] = cnt
    elif regex.search(r"5[-_ ]?h", text, flags=regex.IGNORECASE):
      cut_5h = utc_now - timedelta(hours=5)
      cnt = sum(1 for dt in parsed_dts if dt >= cut_5h)
      if cnt > 0:
        rec["observed_5h_limit"] = cnt
    _save_usage(data, usage_path)


def _effective_cap(limit, pct):
  try:
    lim = int(limit)
    p = float(pct)
  except (TypeError, ValueError):
    return None
  if lim <= 0 or p <= 0:
    return 0 if lim > 0 and p <= 0 else None
  if p >= 100:
    return lim
  return int(lim * p / 100.0)


def _check_capacity_cap(key_id, entry, now, usage_data=None):
  """Check configured/learned weekly, 5h (day/all), and RPD percentage caps.

  Returns ``(capped: bool, retry_at: datetime | None, reason_detail: str | None)``.
  """
  if not isinstance(entry, dict) or not key_id:
    return False, None, None
  has_cap_cfg = any(
    k in entry
    for k in ("weekly_max_pct", "day_5h_max_pct", "night_5h_max_pct", "window_5h_max_pct", "rpd_max_pct")
  )
  if not has_cap_cfg:
    return False, None, None

  utc_now = _to_utc(now)
  local_now = now if now.tzinfo is None else now.astimezone()
  rec = (usage_data or {}).get(key_id, {})
  parsed_dts = sorted(
    dt for ts in rec.get("events", []) if (dt := _parse_iso_z(ts)) is not None
  )

  # 1. Weekly rolling cap (e.g. weekly_max_pct = 80 leaves 20% weekly capacity)
  if "weekly_max_pct" in entry:
    w_lim = entry.get("weekly_limit") or rec.get("observed_weekly_limit")
    cap = _effective_cap(w_lim, entry.get("weekly_max_pct"))
    if cap is not None:
      cut_7d = utc_now - timedelta(days=7)
      in_7d = [dt for dt in parsed_dts if dt >= cut_7d]
      if len(in_7d) >= cap:
        retry_at = (in_7d[0] + timedelta(days=7)) if in_7d else (utc_now + timedelta(days=1))
        return True, retry_at, f"weekly cap {len(in_7d)}/{cap}"

  # 2. 5-hour rolling window cap (day_5h_max_pct during day_hours, else night_5h_max_pct / window_5h_max_pct)
  day_win = _parse_hours_spec(entry.get("day_hours", _DAY_DEFAULT_HOURS)) or ((6, 0), (22, 0))
  in_day, day_start_local = _in_hhmm_window(local_now, day_win)
  pct_5h = entry.get("day_5h_max_pct") if in_day else entry.get("night_5h_max_pct")
  if pct_5h is None:
    pct_5h = entry.get("window_5h_max_pct")
  if pct_5h is not None:
    lim_5h = entry.get("window_5h_limit") or rec.get("observed_5h_limit")
    cap = _effective_cap(lim_5h, pct_5h)
    if cap is not None:
      cut_5h = utc_now - timedelta(hours=5)
      in_5h = [dt for dt in parsed_dts if dt >= cut_5h]
      if len(in_5h) >= cap:
        retry_5h = (in_5h[0] + timedelta(hours=5)) if in_5h else (utc_now + timedelta(hours=1))
        return True, retry_5h, f"5h cap {len(in_5h)}/{cap}"

  # 3. RPD cap (resets at 00:00 America/Los_Angeles)
  if "rpd_max_pct" in entry:
    rpd_lim = entry.get("rpd_limit") or rec.get("observed_rpd_limit")
    cap = _effective_cap(rpd_lim, entry.get("rpd_max_pct"))
    if cap is not None:
      pt_mid = _last_pacific_midnight_utc(utc_now)
      in_day_pt = [dt for dt in parsed_dts if dt >= pt_mid]
      if len(in_day_pt) >= cap:
        return True, _next_pacific_midnight_utc(utc_now), f"RPD cap {len(in_day_pt)}/{cap}"

  return False, None, None


def _key_usability(name, entry, now, *, full_key_id=None, usage_data=None):
  """Decide whether a key entry may be used: (usable, reason, retry_at).

  Plain strings are always usable. DEAD never is. Keys with ``usable_hours``
  (e.g. ``"22:00-06:00"``) or ``night_only = true`` are usable only inside that
  local-time window. QUOTA EXCEEDED is usable once its timestamp + retry_after
  has passed; unparseable timestamps fail open (with the in-run ban still
  protecting the run). Capacity-percentage caps (``weekly_max_pct``,
  ``day_5h_max_pct``, ``rpd_max_pct``) are checked against ``usage_data`` when
  explicit or learned limits exist.
  """
  if not isinstance(entry, dict):
    return True, None, None
  kind = _status_kind(entry.get("status"))
  if kind == "dead":
    return False, "dead", None

  window = _usable_hours_window(entry)
  if window is not None:
    local_now = now if now.tzinfo is None else now.astimezone()
    in_window, next_local = _in_hhmm_window(local_now, window)
    if not in_window:
      next_at = next_local if now.tzinfo is None else next_local.astimezone(timezone.utc)
      return False, "outside-hours", next_at

  if kind is not None:
    m = regex.match(r"^\s*QUOTA EXCEEDED\s*-\s*(\S+)\s*$", str(entry.get("status") or ""),
                    flags=regex.IGNORECASE)
    stamped_at = _parse_iso_z(m.group(1)) if m else None
    if stamped_at is None:
      logging.warning(f"Key {name} has an unparseable quota status; treating as usable.")
    else:
      try:
        retry_after = int(entry.get("retry_after", _QUOTA_DEFAULT_COOLDOWN))
      except (ValueError, TypeError):
        retry_after = _QUOTA_DEFAULT_COOLDOWN
      retry_at = stamped_at + timedelta(seconds=max(0, retry_after))
      if now < retry_at:
        return False, "quota-cooling", retry_at

  capped, cap_retry_at, _ = _check_capacity_cap(full_key_id or name, entry, now, usage_data=usage_data)
  if capped:
    return False, "capacity-cap", cap_retry_at

  return True, None, None


def _get_retry_delay(exc, default_delay):
  """
  Extract Gemini retryDelay from exception text, e.g.

      'retryDelay': '27s'

  Falls back to the exponential backoff delay.
  """
  text = str(exc)

  match = regex.search(r"'retryDelay':\s*'(\d+)s'", text)
  if match:
    return int(match.group(1))

  match = regex.search(r"Please retry in ([\d.]+)s", text)
  if match:
    return float(match.group(1))

  # Explicit server hint (e.g. Anthropic retry-after response header).
  # Checked after the provider's own text signals so those keep precedence.
  response = getattr(exc, "response", None)
  headers = getattr(response, "headers", None)
  if headers is not None:
    try:
      retry_after = headers.get("retry-after", None)
      if retry_after is not None:
        return float(retry_after)
    except (ValueError, TypeError, AttributeError):
      pass

  return default_delay


def _quota_cooldown_seconds(exc):
  """How long a fresh quota ban should keep the key out of rotation.

  Per-day quotas need ~a day (their short retryDelay notwithstanding);
  otherwise honor the error's retryDelay, defaulting conservatively.
  """
  text = str(exc)
  if regex.search(r"per[-_]?day", text, flags=regex.IGNORECASE):
    return 86400
  delay = _get_retry_delay(exc, None)
  if delay is None:
    return _QUOTA_DEFAULT_COOLDOWN
  return max(1, int(delay))


def _format_toml_value(val):
  if isinstance(val, bool):
    return "true" if val else "false"
  if isinstance(val, int):
    return str(val)
  if isinstance(val, float):
    return repr(val)
  escaped = str(val).replace("\\", "\\\\").replace('"', '\\"')
  return f'"{escaped}"'


def _parse_inline_extras(inline_table_str):
  """Extract non-status/non-key metadata fields from a single-line TOML inline table."""
  try:
    import tomllib
    parsed = tomllib.loads(f"x = {inline_table_str}")["x"]
    if isinstance(parsed, dict):
      return {
        k: v for k, v in parsed.items()
        if k not in ("key", "status", "retry_after")
      }
  except Exception:
    pass
  return {}


def _mark_key_status(keys_file, table_path, key_name, status, retry_after=None):
  """Record a key status in the keys file; True if the file changed.

  Rewrites `name = "secret"` (or an existing inline table) as single-line
  `name = {key = "secret"[, <extra metadata>][, status = "<STATUS> - <ISO-UTC>"][, retry_after = N]}`
  (single-line: multiline inline tables are invalid TOML 1.0). status=None
  clears the status/retry_after flags while preserving extra metadata fields
  such as ``high_capacity`` and ``usable_hours``. Only touches uncommented
  entries in the target table; multiline values, tables and arrays are left
  alone. Writes atomically.
  """
  with open(keys_file, "r", encoding="utf-8") as f:
    parts = f.read().split("\n")
  orig_mode = os.stat(keys_file).st_mode & 0o777
  target = tuple(table_path.split("."))
  current = None
  changed = False
  out = []
  for line in parts:
    header = regex.match(r"^[ \t]*\[([^\[\]]+)\][ \t]*$", line)
    if header:
      inner = header.group(1).strip()
      if len(inner) >= 2 and inner[0] == inner[-1] and inner[0] in ("\"", "'"):
        current = (inner[1:-1],)
      else:
        current = tuple(part.strip() for part in inner.split("."))
      out.append(line)
      continue
    if current == target and not line.strip().startswith("#"):
      m = regex.match(r"^(\s*)" + regex.escape(key_name) + r"\s*=\s*(.*)$",
                      line, flags=regex.DOTALL)
      if m:
        indent, value = m.group(1), m.group(2).strip()
        secret, extras, trailing = None, {}, ""
        strm = regex.match(r"""^(\"(?:[^\"\\]|\\.)*\"|'(?:[^'\\]|\\.)*')(.*)$""",
                           value, flags=regex.DOTALL)
        if strm:
          secret, trailing = strm.group(1), strm.group(2)
        else:
          inm = regex.match(r"^(\{.*\})(.*)$", value, flags=regex.DOTALL)
          if inm:
            keym = regex.search(r"""\bkey\s*=\s*(\"(?:[^\"\\]|\\.)*\"|'(?:[^'\\]|\\.)*')""",
                                inm.group(1))
            if keym:
              secret, trailing = keym.group(1), inm.group(2)
              extras = _parse_inline_extras(inm.group(1))
        if secret is not None and (not trailing.strip() or trailing.strip().startswith("#")):
          fields = [f"key = {secret}"]
          for ek, ev in extras.items():
            fields.append(f"{ek} = {_format_toml_value(ev)}")
          if status is not None:
            fields.append(f"status = \"{status} - {_utc_now_iso()}\"")
            if retry_after is not None:
              fields.append(f"retry_after = {int(retry_after)}")
          out.append(f"{indent}{key_name} = {{{', '.join(fields)}}}{trailing}")
          changed = True
          continue
    out.append(line)
  if not changed:
    return False
  tmp_path = str(keys_file) + ".tmp"
  with open(tmp_path, "w", encoding="utf-8") as f:
    f.write("\n".join(out))
  os.replace(tmp_path, keys_file)
  os.chmod(keys_file, orig_mode)
  return True

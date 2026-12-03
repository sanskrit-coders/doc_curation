"""Key rotation and retry policy shared by all processors."""
import logging
import random
import time
from datetime import datetime, timedelta, timezone

from curation_utils import creds

from doc_curation.llm.detail_chunker import process_details
from .keys import (
    _DEFAULT_TOKENS_PATH,
    _IST_TZ,
    _MAX_QUOTA_WAIT,
    _get_retry_delay,
    _is_dead_credential_error,
    _is_high_capacity,
    _key_usability,
    _load_limits_table,
    _load_usage,
    _mark_key_status,
    _quota_cooldown_seconds,
    _status_kind,
    record_key_usage,
    record_observed_limit,
)
from doc_curation.llm.pdf_chunker import process_pdf_chunks
from doc_curation.llm.text_chunker import process_text_chunks


class AllQuotaExhaustedError(RuntimeError):
  """All configured keys are quota-exhausted; callers should return fast."""
  pass


def _should_rotate_key(exc):
  """Quota/rate-limit errors are per-key: rotating to a fresh key helps.

  Model overload / transient 5xx (e.g. 503 UNAVAILABLE "high demand ...
  try again later") is global to the model: all keys hit the same
  overloaded backend, so backoff + retry the SAME key instead.
  """
  code = getattr(exc, "code", None)
  if code == 429:
    return True
  if code in (500, 502, 503, 504):
    return False

  # Duck-typed HTTP status (Anthropic SDK errors carry status_code).
  status_code = getattr(exc, "status_code", None)
  if status_code == 429:
    return True
  if status_code in (500, 502, 503, 504, 529):
    return False

  status = str(getattr(exc, "status", "") or "").upper()
  if status == "RESOURCE_EXHAUSTED":
    return True
  if status in ("INTERNAL", "UNAVAILABLE", "DEADLINE_EXCEEDED"):
    return False

  text = str(exc)
  text_lower = text.lower()
  if (
      "resource_exhausted" in text_lower
      or "quota" in text_lower
      or "rate limit" in text_lower
      or "rate_limit" in text_lower
      or "retrydelay" in text_lower
      or "please retry in" in text_lower
      or "429" in text
  ):
    return True
  return False


def _is_retryable_gemini_error(exc):
  # 5xx are transient server-side failures - always retry (same key or rotated,
  # decided by _should_rotate_key).
  try:
    from google.genai.errors import ServerError
    if isinstance(exc, ServerError):
      return True
  except ImportError:
    pass

  # Timeout/connection exception types often carry empty messages - match
  # on the class name too (covers httpx/httpx2/anthropic/stdlib). These
  # surface after the SDKs' own retries give up on a stalled request.
  type_name = type(exc).__name__.lower()
  if "timeout" in type_name or "timedout" in type_name:
    return True
  if "connecterror" in type_name or "connectionerror" in type_name:
    return True

  code = getattr(exc, "code", None)
  if code in (429, 500, 502, 503, 504):
    return True

  # Duck-typed HTTP status (Anthropic SDK errors carry status_code).
  if getattr(exc, "status_code", None) in (429, 500, 502, 503, 504, 529):
    return True

  status = str(getattr(exc, "status", "") or "").upper()
  if status in ("RESOURCE_EXHAUSTED", "INTERNAL", "UNAVAILABLE", "DEADLINE_EXCEEDED"):
    return True

  text = str(exc)
  text_lower = text.lower()

  return (
      "resource_exhausted" in text_lower
      or "429" in text
      or "500" in text
      or "502" in text
      or "503" in text
      or "504" in text
      or "529" in text
      or "quota" in text_lower
      or "rate limit" in text_lower
      or "rate_limit" in text_lower
      or "retrydelay" in text_lower
      or "internal" in text_lower
      or "unavailable" in text_lower
      or "deadline" in text_lower
      or "overloaded" in text_lower
      or "try again" in text_lower
      or "timeout" in text_lower
      or "timed out" in text_lower
      or "connection" in text_lower
      or "reset" in text_lower
      or "temporarily" in text_lower
  )


def _report_dead_keys(keys_file, api_key_path, dead_found, dead_marked, product="Gemini"):
  """End-of-run error alert for dead credentials. Never raises (a reporting
  failure must not mask the run's own outcome). Statuses are recorded at
  ban time; this only informs."""
  if not dead_found:
    return
  skipped = [k for k in dead_found if k not in dead_marked]
  message = (
    f"Dead {product} API credentials detected under {api_key_path}: "
    f"{', '.join(dead_found)}. "
  )
  if dead_marked:
    message += (
      f"Marked DEAD in {keys_file} (will be skipped from "
      f"now on): {', '.join(dead_marked)}. Please replace them with fresh keys. "
    )
  if skipped:
    message += f"NOT marked - edit {keys_file} manually: {', '.join(skipped)}. "
  logging.error(message.strip())


def _call_with_keys(
    func,
    *args,
    api_key_path="gemini_friends",
    cred_path=None,
    usage_path=None,
    max_attempts=None,
    max_transient_retries=8,
    product="Gemini",
    **kwargs,
):
  keys_file = cred_path if cred_path is not None else _DEFAULT_TOKENS_PATH
  if cred_path is None:
    table = creds.get_toml_value(api_key_path)
  else:
    table = creds.get_toml_value(api_key_path, cred_path)
  if not isinstance(table, dict) or not table:
    raise ValueError(f"No API keys found in {api_key_path}")
  keys = list(table.keys())

  # Honor statuses, schedule windows, and capacity-reserve caps recorded for keys.
  now = datetime.now(timezone.utc)
  usage_data = _load_usage(usage_path)
  tier_limits = _load_limits_table(keys_file)
  model_id = kwargs.get("model_id")
  if not model_id and kwargs.get("backend") is not None:
    model_id = getattr(kwargs["backend"], "model", None) or getattr(kwargs["backend"], "DEFAULT_MODEL", None)
  usable, flagged, cooling, outside_hours, capacity_capped = [], {}, [], [], []
  for name in keys:
    entry = table.get(name)
    full_id = f"{api_key_path}.{name}"
    try:
      ok, reason, retry_at = _key_usability(
        name, entry, now, full_key_id=full_id, usage_data=usage_data,
        tier_limits=tier_limits, model_id=model_id,
      )
    except TypeError:
      ok, reason, retry_at = _key_usability(name, entry, now)
    if _status_kind(entry.get("status") if isinstance(entry, dict) else None) is not None:
      flagged[name] = True
    if ok:
      usable.append(name)
    elif reason == "dead":
      logging.warning(f"Skipping dead key {api_key_path}.{name} (status set by an earlier run).")
    elif reason == "outside-hours":
      logging.info(f"Skipping key {api_key_path}.{name} outside usable hours (usable at {retry_at.astimezone().strftime('%H:%M')}).")
      outside_hours.append((name, retry_at))
    elif reason == "capacity-cap":
      until_str = retry_at.astimezone().strftime('%Y-%m-%d %H:%M') if retry_at else "later"
      logging.info(f"Skipping key {api_key_path}.{name} (capacity-reserve cap reached until {until_str}).")
      capacity_capped.append((name, retry_at))
    else:
      cooling.append((name, retry_at))
  if not usable and cooling and len(cooling) == len(keys):
    details = [
      f"{name} (quota until {retry_at.astimezone(_IST_TZ).isoformat(timespec='seconds')})"
      for name, retry_at in cooling
    ]
    logging.warning(f"All Gemini API keys quota-exhausted under {api_key_path}: {'; '.join(details)}")
    raise AllQuotaExhaustedError(
      f"All Gemini API keys quota-exhausted under {api_key_path}: {'; '.join(details)}"
    )
  if not usable and cooling and not outside_hours and not capacity_capped:
    soonest_name, soonest_at = min(cooling, key=lambda item: item[1])
    wait = (soonest_at - datetime.now(timezone.utc)).total_seconds()
    if wait <= _MAX_QUOTA_WAIT:
      logging.warning(
        f"All keys cooling; sleeping {wait:.0f}s until {api_key_path}.{soonest_name} "
        f"may be reused.",
      )
      time.sleep(max(0, wait))
      now = datetime.now(timezone.utc)
      # Grace covers sub-second wobble; the fallback covers frozen clocks
      # and NTP jumps (worst case the key re-bans on immediate reuse).
      usable = [name for name, retry_at in cooling
                if now + timedelta(seconds=5) >= retry_at]
      if not usable:
        usable = [soonest_name]
      # flagged intentionally left intact: a subsequent success clears the
      # stale file status.
  if not usable:
    cooling_names = {c[0] for c in cooling}
    outside_names = {o[0] for o in outside_hours}
    capped_names = {c[0] for c in capacity_capped}
    details = [
      f"{name} (dead)"
      for name in keys
      if name not in cooling_names and name not in outside_names and name not in capped_names
    ]
    details += [
      f"{name} (outside usable hours until {retry_at.astimezone().strftime('%Y-%m-%dT%H:%M')})"
      for name, retry_at in outside_hours
    ]
    details += [
      f"{name} (capacity-cap until {retry_at.astimezone().strftime('%Y-%m-%dT%H:%M') if retry_at else 'later'})"
      for name, retry_at in capacity_capped
    ]
    details += [
      f"{name} (quota until {retry_at.astimezone(_IST_TZ).isoformat(timespec='seconds')})"
      for name, retry_at in cooling
    ]
    if capacity_capped and not [d for d in details if "(dead)" in d] and not outside_hours:
      raise AllQuotaExhaustedError(
        f"No usable Gemini API keys under {api_key_path}: {'; '.join(details)}"
      )
    raise RuntimeError(f"No usable Gemini API keys under {api_key_path}: {'; '.join(details)}")

  high_cap = [name for name in usable if _is_high_capacity(table.get(name))]
  if high_cap:
    regular = [name for name in usable if not _is_high_capacity(table.get(name))]
    random.shuffle(high_cap)
    random.shuffle(regular)
    keys = high_cap + regular
    i = 0
  else:
    keys = usable
    i = random.randrange(len(keys))

  if max_attempts is None:
    max_attempts = len(keys)

  # Keys that hit quota exhaustion (429/RESOURCE_EXHAUSTED) or turn out
  # dead (401/403/auth failures) are banned for the rest of the run: their
  # quota won't recover mid-run and dead accounts won't revive, so never
  # rotate back into them. Statuses are persisted to the keys file so
  # future runs decide smartly; a flag is cleared when its key succeeds.
  banned = set()
  quota_banned = set()
  dead_found = []
  dead_marked = []

  for attempt in range(max_attempts):
    while keys[i % len(keys)] in banned:
      i += 1
      if len(banned) >= len(keys):
        _report_dead_keys(keys_file, api_key_path, dead_found, dead_marked, product)
        if quota_banned == banned:
          raise AllQuotaExhaustedError(
            f"All {len(keys)} API keys quota-exhausted for rest of run: {sorted(banned)}"
          )
        raise RuntimeError(
          f"All {len(keys)} API keys banned for rest of run: {sorted(banned)}"
        )
    key_name = keys[i % len(keys)]
    key = f"{api_key_path}.{key_name}"

    for transient_attempt in range(max_transient_retries + 1):
      try:
        logging.info("Cred %s", key)

        result = func(
          *args,
          api_key_path=key,
          cred_path=keys_file,
          **kwargs,
        )
        try:
          record_key_usage(key, model_id=model_id, usage_path=usage_path)
        except Exception as usage_error:
          logging.warning(f"Could not record usage for {key}: {usage_error}")
        if key_name in flagged:
          # The key works again: drop its stale status flag.
          try:
            if _mark_key_status(keys_file, api_key_path, key_name, None):
              logging.info(f"Cred {key} works again; cleared its status flag in {keys_file}.")
          except Exception as status_error:
            logging.warning(f"Could not clear status flag in {keys_file}: {status_error}")
        _report_dead_keys(keys_file, api_key_path, dead_found, dead_marked, product)
        return result

      except Exception as e:
        if _is_dead_credential_error(e):
          # Dead credential (deleted/disabled account, invalid key, ...):
          # waiting cannot help, so ban immediately and rotate without
          # sleeping.
          banned.add(key_name)
          if key_name not in dead_found:
            dead_found.append(key_name)
          try:
            if _mark_key_status(keys_file, api_key_path, key_name, "DEAD"):
              if key_name not in dead_marked:
                dead_marked.append(key_name)
          except Exception as status_error:
            logging.warning(f"Could not record DEAD status in {keys_file}: {status_error}")
          logging.error(
            f"Cred {key} is dead, banning for rest of run and rotating: {e}",
          )
          if len(banned) >= len(keys):
            _report_dead_keys(keys_file, api_key_path, dead_found, dead_marked, product)
            if quota_banned == banned:
              raise AllQuotaExhaustedError(
                f"All {len(keys)} API keys quota-exhausted for rest of run: {sorted(banned)}"
              )
            raise RuntimeError(
              f"All {len(keys)} API keys dead/banned for rest of run: {sorted(banned)}"
            )
          break

        if getattr(e, "rotate_without_persist", False):
          # Provider-side refusal scoped to this key+model (e.g. a workspace
          # policy block): rotate for this run, but persist nothing (the
          # key itself may be fine for other models).
          banned.add(key_name)
          logging.warning(
            f"Cred {key} refused for this model ({e}). "
            "Banning it for the rest of the run (no status recorded) and rotating.",
          )
          if len(banned) >= len(keys):
            _report_dead_keys(keys_file, api_key_path, dead_found, dead_marked, product)
            if quota_banned == banned:
              raise AllQuotaExhaustedError(
                f"All {len(keys)} API keys quota-exhausted for rest of run: {sorted(banned)}"
              )
            raise RuntimeError(
              f"All {len(keys)} API keys banned for rest of run: {sorted(banned)}"
            )
          break

        if not _is_retryable_gemini_error(e):
          _report_dead_keys(keys_file, api_key_path, dead_found, dead_marked, product)
          raise

        if _should_rotate_key(e):
          banned.add(key_name)
          quota_banned.add(key_name)
          try:
            record_observed_limit(
              key, exc=e, usage_path=usage_path, keys_file=keys_file,
              entry=table.get(key_name), model_id=model_id,
            )
          except Exception as usage_error:
            logging.warning(f"Could not record observed limit for {key}: {usage_error}")
          try:
            _mark_key_status(keys_file, api_key_path, key_name, "QUOTA EXCEEDED",
                             retry_after=_quota_cooldown_seconds(e))
          except Exception as status_error:
            logging.warning(f"Could not record quota status in {keys_file}: {status_error}")
          if len(banned) >= len(keys):
            logging.warning(
              f"Cred {key} quota/rate-limit ({e}); banning it for the rest of the run (no keys left).",
            )
            _report_dead_keys(keys_file, api_key_path, dead_found, dead_marked, product)
            if quota_banned == banned:
              raise AllQuotaExhaustedError(
                f"All {len(keys)} API keys quota-exhausted for rest of run: {sorted(banned)}"
              )
            raise RuntimeError(
              f"All {len(keys)} API keys banned for rest of run: {sorted(banned)}"
            )
          base_delay = min(2 ** attempt, 5)
          delay = min(_get_retry_delay(e, base_delay), 5)
          logging.warning(
            f"Cred {key} quota/rate-limit ({e}). "
            "Banning it for the rest of the run, sleeping %.1fs, and rotating.",
            delay,
          )
          time.sleep(delay)
          break

        # Model overload / transient 5xx / transport blip (e.g. 503
        # UNAVAILABLE "high demand ... try again later"): same backend for
        # every key, so backoff + retry the SAME key.
        if transient_attempt >= max_transient_retries:
          base_delay = min(2 ** attempt, 300)
          delay = _get_retry_delay(e, base_delay)
          logging.warning(
            f"Cred {key} overload persists after "
            f"{max_transient_retries + 1} same-key tries ({e}). "
            "Sleeping %.1fs and rotating as fallback.",
            delay,
          )
          time.sleep(delay)
          break

        base_delay = min(5 * (2 ** transient_attempt), 300)
        delay = _get_retry_delay(e, base_delay)
        # Small jitter so concurrent workers don't wake in lockstep.
        delay = delay + random.uniform(0, 1)
        logging.warning(
          f"Model overloaded/transient ({e}). "
          f"Sleeping {delay:.1f}s and retrying same key {key} "
          f"(try {transient_attempt + 2}/{max_transient_retries + 1}).",
        )
        time.sleep(delay)
        continue

    i += 1

  _report_dead_keys(keys_file, api_key_path, dead_found, dead_marked, product)
  if quota_banned == banned and banned:
    raise AllQuotaExhaustedError(
      f"All {len(keys)} API keys quota-exhausted after {max_attempts} attempts: {sorted(banned)}"
    )
  raise RuntimeError(
    f"Failed after {max_attempts} attempts across {len(keys)} API keys"
  )


def process_pdf_chunks_with_keys(
    file_in,
    *args,
    api_key_path="gemini_friends",
    cred_path=None,
    max_attempts=None,
    max_transient_retries=8,
    **kwargs,
):
  try:
    return _call_with_keys(
      process_pdf_chunks,
      file_in,
      *args,
      api_key_path=api_key_path,
      cred_path=cred_path,
      max_attempts=max_attempts,
      max_transient_retries=max_transient_retries,
      **kwargs,
    )
  except AllQuotaExhaustedError as e:
    logging.warning(f"Quota exhausted; skipping {file_in} without changes: {e}")
    return None


def process_text_chunks_with_keys(
    file_in,
    *args,
    api_key_path="gemini_friends",
    cred_path=None,
    max_attempts=None,
    max_transient_retries=8,
    **kwargs,
):
  try:
    result = _call_with_keys(
      process_text_chunks,
      file_in,
      *args,
      api_key_path=api_key_path,
      cred_path=cred_path,
      max_attempts=max_attempts,
      max_transient_retries=max_transient_retries,
      **kwargs,
    )
  except AllQuotaExhaustedError as e:
    logging.warning(f"Quota exhausted; skipping {file_in} without changes: {e}")
    return None
  # Flash models make characteristic OCR-like slips; fix them after a
  # successful run when the effective model name contains "flash".
  # model_id may arrive as a keyword, a positional arg (process_text_chunks
  # order: prompt, max_chunk_chars, model_id, ...) or via an explicit backend.
  model_id = kwargs.get("model_id")
  if not model_id and len(args) >= 3 and isinstance(args[2], str) and args[2]:
    model_id = args[2]
  if not model_id:
    backend = kwargs.get("backend")
    if backend is None and len(args) >= 6:
      backend = args[5]
    if backend is not None:
      model_id = getattr(backend, "model", None) or getattr(backend, "DEFAULT_MODEL", None) or ""
  if not model_id:
    try:
      from .backend import GeminiBackend
      model_id = GeminiBackend.DEFAULT_MODEL
    except Exception:
      model_id = "gemini-4-hydrogen"
  if isinstance(model_id, str) and "flash" in model_id.lower():
    try:
      from doc_curation.md.content_processor import ocr_helper
    except Exception as e:
      logging.warning(f"Could not import ocr_helper for flash fix: {e}")
      return result
    logging.info(f"Applying fix_gemini_flash_errors for flash model {model_id}")
    dry_run = kwargs.get("dry_run")
    if dry_run is None and len(args) >= 5:
      dry_run = args[4]
    # dry_run default in process_text_chunks is False.
    if not (dry_run is True):
      try:
        from doc_curation.llm.text_chunker import _as_file_path, _dump_md_file_atomic
        from doc_curation.md.file import MdFile
        file_path = _as_file_path(file_in)
        md_file = MdFile(file_path)
        metadata, content = md_file.read()
        fixed = ocr_helper.fix_gemini_flash_errors(content)
        _dump_md_file_atomic(md_file, metadata, fixed)
        return fixed
      except Exception as e:
        logging.warning(f"Could not apply flash fix to file {file_in}: {e}")
        # Fall back to fixing the in-memory return value if file rewrite failed.
    if isinstance(result, str) and result:
      try:
        return ocr_helper.fix_gemini_flash_errors(result)
      except Exception as e:
        logging.warning(f"Could not apply flash fix to result for {file_in}: {e}")
  return result


def process_details_with_keys(
    file_in,
    *args,
    api_key_path="gemini_friends",
    cred_path=None,
    max_attempts=None,
    max_transient_retries=8,
    **kwargs,
):
  try:
    return _call_with_keys(
      process_details,
      file_in,
      *args,
      api_key_path=api_key_path,
      cred_path=cred_path,
      max_attempts=max_attempts,
      max_transient_retries=max_transient_retries,
      **kwargs,
    )
  except AllQuotaExhaustedError as e:
    logging.warning(f"Quota exhausted; skipping {file_in} without changes: {e}")
    return None

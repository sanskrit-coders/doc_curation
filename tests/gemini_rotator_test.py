"""Regression tests for ``doc_curation.llm.gemini.rotator``."""
import time
from doc_curation.llm.gemini import rotator


def test_quota_ban_does_not_sleep_daily_cooldown(tmp_path, monkeypatch):
  keys_file = tmp_path / "keys.toml"
  keys_file.write_text(
    '[gemini_friends]\nk1 = "secret1"\nk2 = "secret2"\n',
    encoding="utf-8",
  )
  monkeypatch.setenv("GEMINI_USAGE_FILE", str(tmp_path / "usage.json"))

  sleeps = []
  monkeypatch.setattr(time, "sleep", lambda s: sleeps.append(s))
  monkeypatch.setattr(rotator.random, "randrange", lambda n: 0)

  calls = []

  def fake_func(*args, api_key_path=None, cred_path=None, **kwargs):
    calls.append(api_key_path)
    if api_key_path.endswith(".k1"):
      raise RuntimeError(
        "429 RESOURCE_EXHAUSTED: GeneraterequestsPerDay, 'retryDelay': '20920s'"
      )
    return "ok"

  result = rotator._call_with_keys(
    fake_func,
    api_key_path="gemini_friends",
    cred_path=str(keys_file),
    max_transient_retries=0,
  )
  assert result == "ok"
  assert len(calls) == 2
  assert all(s <= 5 for s in sleeps), f"Unexpected long sleep while rotating off banned key: {sleeps}"


def test_quota_ban_raises_immediately_when_last_key_exhausted(tmp_path, monkeypatch):
  keys_file = tmp_path / "keys.toml"
  keys_file.write_text('[gemini_friends]\nk1 = "secret1"\n', encoding="utf-8")
  monkeypatch.setenv("GEMINI_USAGE_FILE", str(tmp_path / "usage.json"))

  sleeps = []
  monkeypatch.setattr(time, "sleep", lambda s: sleeps.append(s))

  def always_quota(*args, **kwargs):
    raise RuntimeError("429 RESOURCE_EXHAUSTED: quota exceeded, 'retryDelay': '20920s'")

  try:
    rotator._call_with_keys(
      always_quota,
      api_key_path="gemini_friends",
      cred_path=str(keys_file),
      max_transient_retries=0,
    )
  except rotator.AllQuotaExhaustedError:
    pass
  else:
    raise AssertionError("Expected AllQuotaExhaustedError")
  assert sleeps == []


def test_usable_hours_and_high_capacity_preference(tmp_path, monkeypatch):
  from datetime import datetime
  from doc_curation.llm.gemini import keys as gemini_keys

  monkeypatch.setenv("GEMINI_USAGE_FILE", str(tmp_path / "usage.json"))
  keys_file = tmp_path / "keys.toml"
  keys_file.write_text(
    '[gemini]\n'
    'regular = {key = "s_reg"}\n'
    'night_pro = {key = "s_pro", high_capacity = true, usable_hours = "22:00-06:00"}\n',
    encoding="utf-8",
  )

  # Helper to simulate a fixed local time via _key_usability directly
  day_local = datetime(2026, 12, 2, 14, 0, 0)
  night_local = datetime(2026, 12, 2, 23, 30, 0)
  early_local = datetime(2026, 12, 3, 2, 15, 0)

  pro_entry = {"key": "s_pro", "high_capacity": True, "usable_hours": "22:00-06:00"}
  ok_day, reason_day, next_day = gemini_keys._key_usability("night_pro", pro_entry, day_local)
  assert (ok_day, reason_day) == (False, "outside-hours")
  assert next_day == datetime(2026, 12, 2, 22, 0, 0)
  assert gemini_keys._key_usability("night_pro", pro_entry, night_local) == (True, None, None)
  assert gemini_keys._key_usability("night_pro", pro_entry, early_local) == (True, None, None)

  # During daytime, rotator skips night_pro and picks regular
  monkeypatch.setattr(
    rotator,
    "_key_usability",
    lambda name, entry, now, **kw: gemini_keys._key_usability(name, entry, day_local, **kw),
  )
  calls_day = []
  res_day = rotator._call_with_keys(
    lambda *a, api_key_path=None, cred_path=None, **kw: calls_day.append(api_key_path) or "ok",
    api_key_path="gemini",
    cred_path=str(keys_file),
  )
  assert res_day == "ok"
  assert calls_day == ["gemini.regular"]

  # At night, rotator prioritizes high_capacity night_pro ahead of regular
  monkeypatch.setattr(
    rotator,
    "_key_usability",
    lambda name, entry, now, **kw: gemini_keys._key_usability(name, entry, night_local, **kw),
  )
  calls_night = []
  res_night = rotator._call_with_keys(
    lambda *a, api_key_path=None, cred_path=None, **kw: calls_night.append(api_key_path) or "ok",
    api_key_path="gemini",
    cred_path=str(keys_file),
  )
  assert res_night == "ok"
  assert calls_night == ["gemini.night_pro"]


def test_capacity_caps_day_5h_weekly_and_rpd_auto_calibration(tmp_path, monkeypatch):
  from datetime import datetime, timedelta, timezone
  from doc_curation.llm.gemini import keys as gemini_keys

  usage_file = tmp_path / "usage.json"
  monkeypatch.setenv("GEMINI_USAGE_FILE", str(usage_file))
  keys_file = tmp_path / "keys.toml"
  keys_file.write_text(
    '[gemini]\n'
    'vv = {key = "s_vv", rpd_max_pct = 90}\n'
    'dokania_mohita_pro = {key = "s_pro", high_capacity = true, day_5h_max_pct = 80, weekly_max_pct = 80, window_5h_limit = 10, weekly_limit = 20}\n',
    encoding="utf-8",
  )

  # 1. Daytime 80% 5h cap on dokania_mohita_pro (8/10)
  day_now = datetime(2026, 12, 2, 14, 0, 0)
  for m in range(8):
    gemini_keys.record_key_usage("gemini.dokania_mohita_pro", now=day_now - timedelta(minutes=m + 1))

  usage_data = gemini_keys._load_usage()
  pro_entry = {"key": "s_pro", "high_capacity": True, "day_5h_max_pct": 80, "weekly_max_pct": 80, "window_5h_limit": 10, "weekly_limit": 20}
  ok, reason, _ = gemini_keys._key_usability("dokania_mohita_pro", pro_entry, day_now, full_key_id="gemini.dokania_mohita_pro", usage_data=usage_data)
  assert (ok, reason) == (False, "capacity-cap")

  # At night (23:00), 8/10 in 5h is usable (no day_5h_max_pct), while weekly 16/20 is enforced
  night_now = datetime(2026, 12, 2, 23, 0, 0)
  ok_n, reason_n, _ = gemini_keys._key_usability("dokania_mohita_pro", pro_entry, night_now, full_key_id="gemini.dokania_mohita_pro", usage_data=usage_data)
  assert (ok_n, reason_n) == (True, None)

  for d in range(1, 5):
    for j in range(2):
      gemini_keys.record_key_usage("gemini.dokania_mohita_pro", now=night_now - timedelta(days=d, hours=j + 1))
  usage_data = gemini_keys._load_usage()
  ok_w, reason_w, _ = gemini_keys._key_usability("dokania_mohita_pro", pro_entry, night_now, full_key_id="gemini.dokania_mohita_pro", usage_data=usage_data)
  assert (ok_w, reason_w) == (False, "capacity-cap")

  # 2. vv 90% RPD auto-calibration and PT midnight reset
  pt_day1 = datetime(2026, 12, 2, 18, 0, 0, tzinfo=timezone.utc)  # 10:00 PST
  for m in range(10):
    gemini_keys.record_key_usage("gemini.vv", now=pt_day1 - timedelta(minutes=m + 1))
  gemini_keys.record_observed_limit("gemini.vv", exc=RuntimeError("429 GeneraterequestsPerDay"), now=pt_day1)

  vv_entry = {"key": "s_vv", "rpd_max_pct": 90}
  usage_data = gemini_keys._load_usage()
  assert usage_data["gemini.vv"]["observed_rpd_limit"] == 10
  # 10 >= 9 (90% of 10), so capped on day1
  ok_r1, reason_r1, _ = gemini_keys._key_usability("vv", vv_entry, pt_day1, full_key_id="gemini.vv", usage_data=usage_data)
  assert (ok_r1, reason_r1) == (False, "capacity-cap")

  # Next PT day (after 08:00 UTC = 00:00 PST), 90% of 10 allows 9 calls and blocks the 10th
  pt_day2 = datetime(2026, 12, 3, 9, 0, 0, tzinfo=timezone.utc)
  for m in range(8):
    gemini_keys.record_key_usage("gemini.vv", now=pt_day2 - timedelta(minutes=m + 1))
  usage_data = gemini_keys._load_usage()
  assert gemini_keys._key_usability("vv", vv_entry, pt_day2, full_key_id="gemini.vv", usage_data=usage_data) == (True, None, None)
  gemini_keys.record_key_usage("gemini.vv", now=pt_day2)
  usage_data = gemini_keys._load_usage()
  ok_r2, reason_r2, _ = gemini_keys._key_usability("vv", vv_entry, pt_day2 + timedelta(seconds=10), full_key_id="gemini.vv", usage_data=usage_data)
  assert (ok_r2, reason_r2) == (False, "capacity-cap")


def test_mark_key_status_preserves_metadata_fields(tmp_path):
  import tomllib
  from doc_curation.llm.gemini import keys as gemini_keys

  keys_file = tmp_path / "keys.toml"
  keys_file.write_text(
    '[gemini]\n'
    'dokania_mohita_pro = {key = "sec", high_capacity = true, day_5h_max_pct = 80, weekly_max_pct = 80}\n',
    encoding="utf-8",
  )
  assert gemini_keys._mark_key_status(str(keys_file), "gemini", "dokania_mohita_pro", "QUOTA EXCEEDED", retry_after=300)
  parsed = tomllib.loads(keys_file.read_text(encoding="utf-8"))
  entry = parsed["gemini"]["dokania_mohita_pro"]
  assert entry["high_capacity"] is True
  assert entry["day_5h_max_pct"] == 80
  assert entry["weekly_max_pct"] == 80
  assert entry["status"].startswith("QUOTA EXCEEDED")
  assert entry["status"].endswith("+05:30")
  assert gemini_keys._parse_iso_z(entry["status"].split(" - ", 1)[1]) is not None
  assert gemini_keys._parse_iso_z("2026-12-02T15:42:50Z") is not None

  assert gemini_keys._mark_key_status(str(keys_file), "gemini", "dokania_mohita_pro", None)
  parsed2 = tomllib.loads(keys_file.read_text(encoding="utf-8"))
  entry2 = parsed2["gemini"]["dokania_mohita_pro"]
  assert entry2 == {"key": "sec", "high_capacity": True, "day_5h_max_pct": 80, "weekly_max_pct": 80}


def test_tier_limits_table_and_toml_limit_recording(tmp_path, monkeypatch):
  import tomllib
  from datetime import datetime, timedelta, timezone
  from doc_curation.llm.gemini import keys as gemini_keys

  usage_file = tmp_path / "usage.json"
  monkeypatch.setenv("GEMINI_USAGE_FILE", str(usage_file))
  keys_file = tmp_path / "tokens.toml"
  keys_file.write_text(
    '[gemini]\n'
    'vv = {key = "s_vv", tier = "free", rpd_max_pct = 90}\n'
    'dokania_mohita_pro = {key = "s_pro", tier = "pro", high_capacity = true, day_5h_max_pct = 80, weekly_max_pct = 80}\n\n'
    '[limits.gemini.free]\n'
    'rpd = 20\n'
    '"gemini-3-flash" = {rpd = 20}\n'
    '"gemini-3.1-pro-preview" = {rpd = 0}\n\n'
    '[limits.gemini.pro]\n'
    'window_5h = 10\n'
    'weekly = 25\n',
    encoding="utf-8",
  )

  # 1. Free tier 90% of 20 RPD = 18 on gemini-3-flash-preview (normalizes -preview -> gemini-3-flash)
  pt_now = datetime(2026, 12, 3, 18, 0, 0, tzinfo=timezone.utc)
  for m in range(18):
    gemini_keys.record_key_usage("gemini.vv", now=pt_now - timedelta(minutes=m + 1), model_id="gemini-3-flash-preview")
  tier_limits = gemini_keys._load_limits_table(str(keys_file))
  usage_data = gemini_keys._load_usage()
  vv_entry = {"key": "s_vv", "tier": "free", "rpd_max_pct": 90}
  assert gemini_keys._key_usability(
    "vv", vv_entry, pt_now, full_key_id="gemini.vv", usage_data=usage_data,
    tier_limits=tier_limits, model_id="gemini-3-flash-preview",
  )[:2] == (False, "capacity-cap")

  # rpd = 0 blocks gemini-3.1-pro-preview immediately
  assert gemini_keys._key_usability(
    "vv", {"key": "s_vv", "tier": "free"}, pt_now, full_key_id="gemini.vv",
    usage_data={}, tier_limits=tier_limits, model_id="gemini-3.1-pro-preview",
  )[:2] == (False, "capacity-cap")

  # 2. Pro tier uses [limits.gemini.pro] window_5h=10 (80%=8 during day) & weekly=25 (80%=20)
  day_now = datetime(2026, 12, 3, 14, 0, 0)
  for m in range(8):
    gemini_keys.record_key_usage("gemini.dokania_mohita_pro", now=day_now - timedelta(minutes=m + 1))
  usage_data = gemini_keys._load_usage()
  pro_entry = {"key": "s_pro", "tier": "pro", "high_capacity": True, "day_5h_max_pct": 80, "weekly_max_pct": 80}
  assert gemini_keys._key_usability(
    "dokania_mohita_pro", pro_entry, day_now, full_key_id="gemini.dokania_mohita_pro",
    usage_data=usage_data, tier_limits=tier_limits, model_id="gemini-3-flash-preview",
  )[:2] == (False, "capacity-cap")

  # 3. record_observed_limit extracts quotaValue='20' and writes to [limits.gemini.pro]
  exc = RuntimeError("429 RESOURCE_EXHAUSTED: GenerateRequestsPerDay, 'quotaValue': '20', 'model': 'gemini-3-flash', 'retryDelay': '58629s'")
  assert gemini_keys._quota_cooldown_seconds(exc) == 58629
  gemini_keys.record_observed_limit(
    "gemini.dokania_mohita_pro", exc=exc, keys_file=str(keys_file), entry=pro_entry,
  )
  parsed = tomllib.loads(keys_file.read_text(encoding="utf-8"))
  assert parsed["limits"]["gemini"]["pro"]["gemini-3-flash"]["rpd"] == 20

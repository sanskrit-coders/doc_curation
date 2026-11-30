"""Regression tests for ``doc_curation.llm.gemini.rotator``."""
import time
from doc_curation.llm.gemini import rotator


def test_quota_ban_does_not_sleep_daily_cooldown(tmp_path, monkeypatch):
  keys_file = tmp_path / "keys.toml"
  keys_file.write_text(
    '[gemini_friends]\nk1 = "secret1"\nk2 = "secret2"\n',
    encoding="utf-8",
  )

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

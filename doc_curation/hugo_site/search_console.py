"""Google Search Console (Webmasters) helper for listing and submitting sitemaps via OAuth 2.0."""

from __future__ import annotations

import argparse
import glob
import json
import os
from pathlib import Path
from typing import TYPE_CHECKING, Sequence
import urllib.error
import urllib.request

if TYPE_CHECKING:
  from google.oauth2.credentials import Credentials

DEFAULT_GOOGLE_KEY = os.path.expanduser(
  "~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json"
)
DEFAULT_SCOPES = ("https://www.googleapis.com/auth/webmasters",)
VISHVASA_ROOT = "/home/vvasuki/gitland/vishvAsa"
EXCLUDED_VISHVASA_REPOS = frozenset(
  {"agnirahas.bitbucket.org", "rahaShTippanyaH", "dyumatsyAH", "image-pub"}
)


def default_google_key() -> str:
  return os.path.expanduser(
    os.environ.get("SEARCH_CONSOLE_OAUTH_CLIENT", "").strip() or DEFAULT_GOOGLE_KEY
  )


def default_token_file(google_key: str | os.PathLike[str] | None = None) -> str:
  override = os.environ.get("SEARCH_CONSOLE_TOKEN_PATH", "").strip()
  if override:
    return os.path.expanduser(override)
  key_path = os.path.expanduser(str(google_key or default_google_key()))
  return os.path.join(os.path.dirname(os.path.abspath(key_path)), "searchconsole_tokens.json")


def _write_token_file(token_file: str, creds: Credentials) -> None:
  os.makedirs(os.path.dirname(os.path.abspath(token_file)), exist_ok=True)
  data = {
    "token": creds.token,
    "refresh_token": creds.refresh_token,
    "token_uri": creds.token_uri,
    "client_id": creds.client_id,
    "client_secret": creds.client_secret,
    "scopes": list(creds.scopes or ()),
    "expiry": creds.expiry.isoformat() if getattr(creds, "expiry", None) else None,
  }
  with open(token_file, "w", encoding="utf-8") as f:
    json.dump(data, f, indent=2)


def load_credentials(
  google_key: str | os.PathLike[str] | None = None,
  token_file: str | os.PathLike[str] | None = None,
  scopes: Sequence[str] = DEFAULT_SCOPES,
  interactive: bool = True,
  oauth_timeout_seconds: int | None = 120,
) -> Credentials:
  from google.auth.transport.requests import Request
  from google.oauth2.credentials import Credentials

  key_path = os.path.expanduser(str(google_key or default_google_key()))
  tok_path = os.path.expanduser(str(token_file or default_token_file(key_path)))
  req_scopes = list(scopes)

  creds: Credentials | None = None
  if os.path.exists(tok_path):
    creds = Credentials.from_authorized_user_file(tok_path, req_scopes)
    if hasattr(creds, "has_scopes") and not creds.has_scopes(req_scopes):
      creds = None

  if creds and creds.valid:
    return creds

  if creds and creds.expired and creds.refresh_token:
    creds.refresh(Request())
    _write_token_file(tok_path, creds)
    return creds

  if not interactive:
    raise RuntimeError(
      f"Valid Search Console OAuth credentials not found at {tok_path}. Run auth interactively first."
    )
  if not os.path.exists(key_path):
    raise FileNotFoundError(f"Google OAuth client-secrets file not found: {key_path}")

  from google_auth_oauthlib.flow import InstalledAppFlow

  flow = InstalledAppFlow.from_client_secrets_file(key_path, req_scopes)
  creds = flow.run_local_server(port=0, timeout_seconds=oauth_timeout_seconds)
  _write_token_file(tok_path, creds)
  return creds


def build_service(
  google_key: str | os.PathLike[str] | None = None,
  token_file: str | os.PathLike[str] | None = None,
  scopes: Sequence[str] = DEFAULT_SCOPES,
  interactive: bool = True,
):
  from googleapiclient.discovery import build

  creds = load_credentials(
    google_key=google_key,
    token_file=token_file,
    scopes=scopes,
    interactive=interactive,
  )
  return build("searchconsole", "v1", credentials=creds, cache_discovery=False)


def _check_url_ok(url: str, timeout: int = 10) -> bool:
  try:
    req = urllib.request.Request(url, method="HEAD")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
      return 200 <= resp.status < 300
  except (urllib.error.HTTPError, urllib.error.URLError, TimeoutError):
    return False


def discover_vishvasa_sitemaps(
  vishvasa_root: str = VISHVASA_ROOT,
  verify_http: bool = True,
) -> list[str]:
  """Return expected sitemap.xml URLs for all active vishvAsa sites (incl. book-pub)."""
  repo_names = {
    os.path.basename(d)
    for d in glob.glob(os.path.join(vishvasa_root, "*"))
    if os.path.isdir(d)
  }
  repo_names.add("book-pub")
  repo_names -= EXCLUDED_VISHVASA_REPOS

  candidates: list[str] = []
  if "vishvAsa.github.io" in repo_names:
    candidates.append("https://vishvasa.github.io/sitemap.xml")
    repo_names.discard("vishvAsa.github.io")
  for name in sorted(repo_names, key=str.casefold):
    candidates.append(f"https://vishvasa.github.io/{name}/sitemap.xml")

  if not verify_http:
    return candidates
  return [url for url in candidates if _check_url_ok(url)]


def ensure_vishvasa_sitemaps(
  svc=None,
  site_url_candidates: Sequence[str] = ("sc-domain:vishvasa.github.io", "https://vishvasa.github.io/"),
  vishvasa_root: str = VISHVASA_ROOT,
  dry_run: bool = False,
) -> dict[str, list[str]]:
  """Submit any missing vishvAsa sitemaps to Google Search Console."""
  sitemaps = discover_vishvasa_sitemaps(vishvasa_root=vishvasa_root, verify_http=True)
  if svc is None:
    svc = build_service()

  sites_resp = svc.sites().list().execute()
  site_entries = {e["siteUrl"]: e for e in sites_resp.get("siteEntry", [])}

  # Match each sitemap to the most specific registered Search Console property (or domain property).
  submitted: list[str] = []
  already_present: list[str] = []
  unregistered: list[str] = []

  existing_by_prop: dict[str, set[str]] = {}
  for prop in site_entries:
    sm_resp = svc.sitemaps().list(siteUrl=prop).execute()
    existing_by_prop[prop] = {s["path"].lower(): s["path"] for s in sm_resp.get("sitemap", [])}

  domain_prop = next((c for c in site_url_candidates if c.startswith("sc-domain:") and c in site_entries), None)
  root_prop = next((c for c in site_url_candidates if c in site_entries), None)

  for sm_url in sitemaps:
    prefix_prop = sm_url.rsplit("sitemap.xml", 1)[0]
    target_prop = None
    for cand in (prefix_prop, root_prop, domain_prop):
      if cand and cand in site_entries:
        target_prop = cand
        break
    if not target_prop:
      unregistered.append(sm_url)
      continue

    known = existing_by_prop.get(target_prop, {})
    if sm_url.lower() in known:
      already_present.append(sm_url)
      continue
    if not dry_run:
      svc.sitemaps().submit(siteUrl=target_prop, feedpath=sm_url).execute()
    submitted.append(sm_url)

  return {
    "submitted": submitted,
    "already_present": already_present,
    "unregistered": unregistered,
  }


def main(argv: Sequence[str] | None = None) -> int:
  parser = argparse.ArgumentParser(description="Inspect and submit vishvAsa sitemaps to Google Search Console.")
  parser.add_argument("--dry-run", action="store_true")
  parser.add_argument("--list-only", action="store_true", help="Only print discovered sitemaps without calling Google API.")
  args = parser.parse_args(argv)

  if args.list_only:
    for url in discover_vishvasa_sitemaps(verify_http=True):
      print(url)
    return 0

  res = ensure_vishvasa_sitemaps(dry_run=args.dry_run)
  print(json.dumps(res, indent=2))
  return 0


if __name__ == "__main__":
  raise SystemExit(main())

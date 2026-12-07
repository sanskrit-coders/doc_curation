"""Google Search Console (Webmasters) & IndexNow helper for listing and submitting sitemaps."""

from __future__ import annotations

import argparse
import glob
import json
import os
import time
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import TYPE_CHECKING, Sequence

if TYPE_CHECKING:
  from google.oauth2.credentials import Credentials

DEFAULT_GOOGLE_KEY = os.path.expanduser(
  "~/gitland/vvasuki-git/sysconf/kunchikA/google/proofing/ocr_app_oauth.json"
)
KASHCIDV_TOKEN_PATH = os.path.expanduser(
  "~/gitland/vvasuki-git/sysconf/kunchikA/google/kashcit/searchconsole_tokens.json"
)
KASHCIDV_GOOGLE_KEY = os.path.expanduser(
  "~/gitland/vvasuki-git/sysconf/kunchikA/google/kashcit/native_client_id.json"
)
KASHCIDV_HOSTS = frozenset({"hindutva.github.io", "become-hindu.github.io"})
DEFAULT_SCOPES = ("https://www.googleapis.com/auth/webmasters",)
VERIFY_SCOPES = (
  "https://www.googleapis.com/auth/webmasters",
  "https://www.googleapis.com/auth/siteverification",
)
GITLAND_ROOT = "/home/vvasuki/gitland"
VISHVASA_ROOT = os.path.join(GITLAND_ROOT, "vishvAsa")
EXCLUDED_VISHVASA_REPOS = frozenset(
  {
    "agnirahas.bitbucket.org",
    "rahaShTippanyaH",
    "dyumatsyAH",
    "image-pub",
    "epigraphy",
    "epigraphy_corpora",
    "coins",
  }
)
INDEXNOW_ENDPOINT = "https://api.indexnow.org/indexnow"
INDEXNOW_MAX_URLS = 10_000
STANDALONE_ORG_SITES = (
  "sanskrit",
  "hindutva",
  "become-hindu",
  "jyotisham",
  "subhashita",
  "xetram",
  "indic-dict",
  "vyasaonline",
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
    try:
      saved = json.loads(Path(tok_path).read_text(encoding="utf-8"))
      saved_scopes = set(saved.get("scopes") or ())
    except Exception:
      saved_scopes = set()
    if set(req_scopes).issubset(saved_scopes):
      creds = Credentials.from_authorized_user_file(tok_path, req_scopes)
      if hasattr(creds, "has_scopes") and not creds.has_scopes(req_scopes):
        creds = None

  if creds and creds.valid:
    return creds

  if creds and creds.expired and creds.refresh_token:
    try:
      creds.refresh(Request())
      _write_token_file(tok_path, creds)
      return creds
    except Exception:
      if not interactive:
        raise
      creds = None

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


def build_site_verification_service(
  google_key: str | os.PathLike[str] | None = None,
  token_file: str | os.PathLike[str] | None = None,
  scopes: Sequence[str] = VERIFY_SCOPES,
  interactive: bool = True,
):
  from googleapiclient.discovery import build

  creds = load_credentials(
    google_key=google_key,
    token_file=token_file,
    scopes=scopes,
    interactive=interactive,
  )
  return build("siteVerification", "v1", credentials=creds, cache_discovery=False)


def verify_and_add_site(
  site_url: str,
  sc_svc,
  verif_svc,
  verification_method: str = "FILE",
) -> dict:
  """Verify ``site_url`` via Google Site Verification API and register it in Search Console."""
  body = {"site": {"type": "SITE", "identifier": site_url}}
  verif_resp = verif_svc.webResource().insert(verificationMethod=verification_method, body=body).execute()
  sc_svc.sites().add(siteUrl=site_url).execute()
  return verif_resp


def account_for_sitemap(sitemap_url: str) -> str:
  host = urllib.parse.urlparse(sitemap_url).netloc.lower()
  return "kashcidv" if host in KASHCIDV_HOSTS else "main"


def _account_credentials_paths(account: str) -> tuple[str, str]:
  if account == "kashcidv":
    # Reuse the active OAuth client (kashcit/native_client_id.json is deleted_client)
    # while storing kashcidv's refresh token separately in kashcit/searchconsole_tokens.json.
    return default_google_key(), KASHCIDV_TOKEN_PATH
  return default_google_key(), default_token_file()


def _check_url_ok(url: str, timeout: int = 10) -> bool:
  try:
    req = urllib.request.Request(url, method="HEAD")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
      return 200 <= resp.status < 300
  except (urllib.error.HTTPError, urllib.error.URLError, TimeoutError):
    return False


def _is_hugo_site_dir(path: Path) -> bool:
  return (
    (path / "config.toml").is_file()
    or (path / "hugo.toml").is_file()
    or (path / "hugo-source" / "config.toml").is_file()
    or (path / "hugo-source" / "hugo.toml").is_file()
    or (path / "themes" / "sanskrit-documentation-theme-hugo").exists()
    or (path / "sitemap.xml").is_file()
  )


def discover_org_sitemaps(
  org: str,
  root_dir: str | None = None,
  excluded_repos: Sequence[str] = (),
  verify_http: bool = True,
) -> list[str]:
  """Discover expected sitemap.xml URLs for an org checkout (e.g. ``vishvAsa`` or ``sanskrit-coders``)."""
  org_lower = org.lower()
  if root_dir is None:
    root_dir = os.path.join(GITLAND_ROOT, org)

  if org_lower == "vishvasa":
    return discover_vishvasa_sitemaps(vishvasa_root=root_dir, verify_http=verify_http)

  excluded = {x.lower() for x in excluded_repos}
  root_p = Path(root_dir)
  candidates: list[str] = []
  root_repo_name = f"{org_lower}.github.io"
  sub_repos: list[str] = []

  if root_p.is_dir():
    for entry in sorted(root_p.iterdir(), key=lambda p: p.name.casefold()):
      if not entry.is_dir() or entry.name.lower() in excluded:
        continue
      if entry.name.lower() == root_repo_name:
        candidates.insert(0, f"https://{org_lower}.github.io/sitemap.xml")
      elif _is_hugo_site_dir(entry):
        sub_repos.append(entry.name)

  for name in sub_repos:
    candidates.append(f"https://{org_lower}.github.io/{name}/sitemap.xml")

  if not verify_http:
    return candidates
  return [url for url in candidates if _check_url_ok(url)]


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


def ensure_sitemaps(
  sitemaps: Sequence[str],
  svc=None,
  verif_svc=None,
  verify: bool = False,
  dry_run: bool = False,
) -> dict[str, list[str]]:
  """Submit any missing ``sitemap.xml`` URLs in ``sitemaps`` to Google Search Console.

  When ``verify`` is True, attempts to verify and register any ``unregistered`` or
  ``unverified`` root sites via Google Site Verification API (``FILE`` method) before
  submitting sitemaps.
  """
  if svc is None:
    svc = build_service(scopes=VERIFY_SCOPES if verify else DEFAULT_SCOPES)
  if verify and verif_svc is None:
    verif_svc = build_site_verification_service()

  sites_resp = svc.sites().list().execute()
  site_entries = {e["siteUrl"]: e for e in sites_resp.get("siteEntry", [])}

  submitted: list[str] = []
  already_present: list[str] = []
  unregistered: list[str] = []
  unverified: list[str] = []
  verified: list[str] = []
  verify_errors: dict[str, str] = {}

  existing_by_prop: dict[str, dict[str, str]] = {}
  inaccessible_props: set[str] = set()
  for prop, entry in site_entries.items():
    perm = str(entry.get("permissionLevel", "")).lower()
    if "unverified" in perm:
      inaccessible_props.add(prop)
      continue
    try:
      sm_resp = svc.sitemaps().list(siteUrl=prop).execute()
      existing_by_prop[prop] = {s["path"].lower(): s["path"] for s in sm_resp.get("sitemap", [])}
    except Exception as exc:
      if "403" in str(exc) or "forbidden" in str(exc).lower():
        inaccessible_props.add(prop)
      else:
        raise

  for sm_url in sitemaps:
    parsed = urllib.parse.urlparse(sm_url)
    host = parsed.netloc
    prefix_prop = sm_url.rsplit("sitemap.xml", 1)[0]
    root_prop = f"{parsed.scheme}://{host}/"
    domain_prop = f"sc-domain:{host}"

    target_prop = None
    for cand in (prefix_prop, root_prop, domain_prop):
      if cand in site_entries:
        target_prop = cand
        break

    if (not target_prop or target_prop in inaccessible_props) and verify and verif_svc is not None and not dry_run:
      try:
        verify_and_add_site(root_prop, svc, verif_svc, verification_method="FILE")
        site_entries[root_prop] = {"siteUrl": root_prop, "permissionLevel": "siteOwner"}
        inaccessible_props.discard(root_prop)
        target_prop = root_prop
        verified.append(root_prop)
        existing_by_prop.setdefault(root_prop, {})
      except Exception as exc:
        verify_errors[root_prop] = str(exc)[:300]

    if not target_prop:
      unregistered.append(sm_url)
      continue
    if target_prop in inaccessible_props:
      unverified.append(sm_url)
      continue

    known = existing_by_prop.get(target_prop, {})
    if sm_url.lower() in known:
      already_present.append(sm_url)
      continue
    if not dry_run:
      try:
        svc.sitemaps().submit(siteUrl=target_prop, feedpath=sm_url).execute()
      except Exception as exc:
        if "403" in str(exc) or "forbidden" in str(exc).lower():
          unverified.append(sm_url)
          continue
        raise
    submitted.append(sm_url)

  out = {
    "submitted": submitted,
    "already_present": already_present,
    "unregistered": unregistered,
  }
  if unverified:
    out["unverified"] = unverified
  if verified:
    out["verified"] = list(dict.fromkeys(verified))
  if verify_errors:
    out["verify_errors"] = verify_errors
  return out


def ensure_vishvasa_sitemaps(
  svc=None,
  site_url_candidates: Sequence[str] = ("sc-domain:vishvasa.github.io", "https://vishvasa.github.io/"),
  vishvasa_root: str = VISHVASA_ROOT,
  dry_run: bool = False,
) -> dict[str, list[str]]:
  """Submit any missing vishvAsa sitemaps to Google Search Console."""
  sitemaps = discover_vishvasa_sitemaps(vishvasa_root=vishvasa_root, verify_http=True)
  return ensure_sitemaps(sitemaps, svc=svc, dry_run=dry_run)


def parse_sitemap_urls(xml_bytes: bytes) -> list[str]:
  """Extract all ``<loc>`` page URLs from a sitemap XML payload (recursing 1 level on sitemapindex if needed)."""
  root = ET.fromstring(xml_bytes)
  locs = [el.text.strip() for el in root.iter() if el.tag.endswith("loc") and el.text and el.text.strip()]
  if root.tag.endswith("sitemapindex"):
    nested: list[str] = []
    for sub_url in locs:
      with urllib.request.urlopen(sub_url, timeout=15) as resp:
        nested.extend(parse_sitemap_urls(resp.read()))
    return nested
  return locs


def submit_indexnow(
  sitemap_urls: Sequence[str],
  key: str,
  key_location: str | None = None,
  dry_run: bool = False,
  batch_size: int = INDEXNOW_MAX_URLS,
  retry_wait_seconds: float = 3.0,
) -> list[dict]:
  """Submit all page URLs from ``sitemap_urls`` to IndexNow (chunked at ``batch_size`` <= 10,000)."""
  results: list[dict] = []
  by_host: dict[str, list[str]] = {}
  for sm_url in sitemap_urls:
    with urllib.request.urlopen(sm_url, timeout=15) as resp:
      urls = parse_sitemap_urls(resp.read())
    host = urllib.parse.urlparse(sm_url).netloc
    by_host.setdefault(host, []).extend(urls)

  for host, urls in by_host.items():
    deduped = list(dict.fromkeys(urls))
    kloc = key_location or f"https://{host}/{key}.txt"
    for start in range(0, len(deduped), batch_size):
      batch = deduped[start : start + batch_size]
      payload = {
        "host": host,
        "key": key,
        "keyLocation": kloc,
        "urlList": batch,
      }
      if dry_run:
        results.append({"host": host, "count": len(batch), "total_host_urls": len(deduped), "keyLocation": kloc, "status": "dry_run"})
        continue
      body = json.dumps(payload).encode("utf-8")
      for attempt in (0, 1):
        req = urllib.request.Request(
          INDEXNOW_ENDPOINT,
          data=body,
          headers={"Content-Type": "application/json; charset=utf-8"},
          method="POST",
        )
        try:
          with urllib.request.urlopen(req, timeout=20) as resp:
            results.append({"host": host, "count": len(batch), "total_host_urls": len(deduped), "keyLocation": kloc, "status": resp.status})
            break
        except urllib.error.HTTPError as err:
          err_txt = err.read().decode("utf-8", errors="replace")[:300]
          if attempt == 0 and err.code == 403 and "SiteVerificationNotCompleted" in err_txt and retry_wait_seconds > 0:
            time.sleep(retry_wait_seconds)
            continue
          results.append({
            "host": host,
            "count": len(batch),
            "total_host_urls": len(deduped),
            "keyLocation": kloc,
            "status": err.code,
            "error": err_txt,
          })
          break
  return results


def discover_all_sitemaps(gitland_root: str = GITLAND_ROOT, verify_http: bool = True) -> list[str]:
  """Discover all live Hugo/GitHub Pages sitemaps across ``vishvAsa``, ``sanskrit-coders``, and standalone orgs."""
  urls = discover_vishvasa_sitemaps(vishvasa_root=os.path.join(gitland_root, "vishvAsa"), verify_http=verify_http)
  urls.extend(discover_org_sitemaps("sanskrit-coders", root_dir=os.path.join(gitland_root, "sanskrit-coders"), verify_http=verify_http))
  for org in STANDALONE_ORG_SITES:
    urls.extend(discover_org_sitemaps(org, root_dir=os.path.join(gitland_root, org), verify_http=verify_http))
  return list(dict.fromkeys(urls))


def main(argv: Sequence[str] | None = None) -> int:
  parser = argparse.ArgumentParser(description="Inspect and submit Hugo sitemaps to Google Search Console and IndexNow.")
  parser.add_argument("--org", default="vishvAsa", help="Org directory under ~/gitland (e.g. vishvAsa, sanskrit-coders, or all).")
  parser.add_argument("--root", default=None, help="Explicit local directory of repos for --org.")
  parser.add_argument("--account", default="auto", choices=("auto", "main", "kashcidv"), help="Google Search Console account routing.")
  parser.add_argument("--verify", action="store_true", help="Attempt Site Verification API (FILE method) for unregistered/unverified sites.")
  parser.add_argument("--dry-run", action="store_true")
  parser.add_argument("--list-only", action="store_true", help="Only print discovered sitemaps without calling APIs.")
  parser.add_argument("--indexnow-key", default=None, help="IndexNow key to submit discovered sitemap URLs.")
  parser.add_argument("--indexnow-key-location", default=None, help="Override keyLocation URL for IndexNow.")
  parser.add_argument("--indexnow-only", action="store_true", help="Skip Google Search Console API and only submit to IndexNow.")
  args = parser.parse_args(argv)

  if args.org.lower() == "all":
    sitemaps = discover_all_sitemaps(verify_http=True)
  else:
    sitemaps = discover_org_sitemaps(args.org, root_dir=args.root, verify_http=True)

  if args.list_only:
    for url in sitemaps:
      print(url)
    return 0

  res: dict[str, object] = {}
  if not args.indexnow_only:
    by_acct: dict[str, list[str]] = {}
    for sm in sitemaps:
      acct = account_for_sitemap(sm) if args.account == "auto" else args.account
      by_acct.setdefault(acct, []).append(sm)
    gsc_out: dict[str, object] = {}
    scopes = VERIFY_SCOPES if args.verify else DEFAULT_SCOPES
    for acct, acct_sitemaps in by_acct.items():
      key_p, tok_p = _account_credentials_paths(acct)
      svc = build_service(google_key=key_p, token_file=tok_p, scopes=scopes)
      vsvc = build_site_verification_service(google_key=key_p, token_file=tok_p, scopes=scopes) if args.verify else None
      gsc_out[acct] = ensure_sitemaps(acct_sitemaps, svc=svc, verif_svc=vsvc, verify=args.verify, dry_run=args.dry_run)
    res["google_search_console"] = gsc_out if len(gsc_out) > 1 or args.account == "auto" else next(iter(gsc_out.values()))
  if args.indexnow_key:
    res["indexnow"] = submit_indexnow(
      sitemaps,
      key=args.indexnow_key,
      key_location=args.indexnow_key_location,
      dry_run=args.dry_run,
    )
  print(json.dumps(res, indent=2))
  return 0


if __name__ == "__main__":
  raise SystemExit(main())

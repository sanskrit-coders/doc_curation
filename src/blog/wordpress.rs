//! Port of `doc_curation.blog.wordpress`.

use chrono::{Datelike, NaiveDate};
use regex::Regex;
use scraper::Selector;
use std::path::Path;

use super::util::parse_date_flexible;
use super::{get_post_html, scrape_index_from_anchors, scrape_post_markdown};

pub fn month_str_from_url(url: &str) -> Option<String> {
    let re = Regex::new(r".+/(2\d\d\d/\d\d)/").ok()?;
    let caps = re.captures(url)?;
    Some(caps.get(1)?.as_str().to_string())
}

pub fn scrape_index(url: &str, dir_path: &Path, dry_run: bool) {
    let scraper_fn = |u: &str, d: &Path, dr: bool| {
        scrape_post_markdown(u, d, 50, dr, None, None, None, None, false)
    };
    let allow_all = |_: &scraper::ElementRef<'_>| true;
    scrape_index_from_anchors(
        url,
        dir_path,
        &scraper_fn,
        None,
        None,
        Some(&["ul li a"]),
        &allow_all,
        None,
        None,
        dry_run,
    );
}

pub fn get_month_urls(
    url: &str,
    reverse: bool,
    init_year_month_str: Option<&str>,
) -> Vec<String> {
    let (_, doc_opt) = get_post_html(url, None, None);
    let Some(doc) = doc_opt else {
        return Vec::new();
    };
    let mut urls: Vec<String> = Vec::new();
    if let Ok(sel) = Selector::parse(".widget_archive a") {
        for a in doc.select(&sel) {
            if let Some(href) = a.value().attr("href") {
                urls.push(href.to_string());
            }
        }
    }
    if urls.is_empty() {
        if let Ok(sel) = Selector::parse("[name='archive-dropdown'] option") {
            for opt in doc.select(&sel) {
                if let Some(v) = opt.value().attr("value") {
                    if !v.is_empty() {
                        urls.push(v.to_string());
                    }
                }
            }
        }
    }
    urls.sort();
    if reverse {
        urls.reverse();
    }
    if let Some(init) = init_year_month_str {
        urls.retain(|u| month_str_from_url(u).is_some());
        if !reverse {
            urls = urls
                .into_iter()
                .skip_while(|u| init > month_str_from_url(u).as_deref().unwrap_or(""))
                .collect();
        } else {
            urls = urls
                .into_iter()
                .take_while(|u| init <= month_str_from_url(u).as_deref().unwrap_or(""))
                .collect();
        }
    }
    urls
}

pub fn scrape_monthly_indexes(
    url: &str,
    dir_path: &Path,
    reverse: bool,
    init_year_month_str: Option<&str>,
    final_year_month_str: Option<&str>,
    delay_secs: Option<f64>,
    dry_run: bool,
) {
    let month_urls: Vec<String> = if let Some(final_ym) = final_year_month_str {
        let init_ym = init_year_month_str.unwrap_or("2020/01");
        let Some(init_d) = parse_date_flexible(&format!("{init_ym}/01")) else {
            return;
        };
        let final_d = if final_ym == "current" {
            chrono::Local::now().date_naive()
        } else if let Some(d) = parse_date_flexible(&format!("{final_ym}/01")) {
            d
        } else {
            return;
        };
        let mut out = Vec::new();
        let mut cur = NaiveDate::from_ymd_opt(init_d.year(), init_d.month(), 1).unwrap();
        while cur <= final_d {
            out.push(format!("{}/{}/{}", url.trim_end_matches('/'), cur.year(), cur.month()));
            let (ny, nm) = if cur.month() == 12 {
                (cur.year() + 1, 1)
            } else {
                (cur.year(), cur.month() + 1)
            };
            cur = NaiveDate::from_ymd_opt(ny, nm, 1).unwrap();
        }
        out
    } else {
        get_month_urls(url, reverse, init_year_month_str)
    };

    let scraper_fn = |u: &str, d: &Path, dr: bool| {
        scrape_post_markdown(u, d, 50, dr, None, None, None, None, false)
    };
    let allow_all = |_: &scraper::ElementRef<'_>| true;
    for mu in month_urls {
        scrape_index_from_anchors(
            &mu,
            dir_path,
            &scraper_fn,
            None,
            None,
            None,
            &allow_all,
            None,
            delay_secs,
            dry_run,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_month_str_from_url() {
        assert_eq!(month_str_from_url("https://example.com/2021/12/").as_deref(), Some("2021/12"));
        assert_eq!(month_str_from_url("https://example.com/nope/"), None);
    }
}

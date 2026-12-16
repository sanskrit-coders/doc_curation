//! Port of `doc_curation.image.checker.detect_blocks`.
//!
//! Detect core (top) vs commentary (body) blocks on scanned book pages, deskew,
//! find section rules, snap crop boundaries off ink, and validate crop edges.

use image::{GrayImage, Luma, Rgb, RgbImage};
use imageproc::contrast::otsu_level;
use imageproc::region_labelling::{connected_components, Connectivity};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct HLine {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub yc: f64,
    pub ink_below: f64,
    pub rule: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RefinedRule {
    pub span: i32,
    pub angle: f64,
    pub x0: i32,
    pub x1: i32,
    pub c: f64,
    pub below: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BoxRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EdgeCutInfo {
    pub ink: usize,
    pub runs: usize,
    pub maxrun: usize,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cut: Option<bool>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SectionRulesResult {
    pub rules: Vec<HLine>,
    pub header_bottom: i32,
    pub angle: f64,
    pub w: u32,
    pub h: u32,
    pub all_lines: Vec<HLine>,
    pub sections: Vec<(i32, i32)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RuleExtent {
    pub y0: i32,
    pub y1: i32,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PageBlocks {
    #[serde(default)]
    pub plate: bool,
    #[serde(default)]
    pub ghost: bool,
    pub header_lines: Vec<HLine>,
    pub all_lines: Vec<HLine>,
    pub w: u32,
    pub h: u32,
    pub skew_angle: f64,
    pub separator: Option<HLine>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule_extent: Option<RuleExtent>,
    pub core_box: Option<BoxRect>,
    pub comm_box: Option<BoxRect>,
}

pub fn default_root() -> PathBuf {
    let mut cands = Vec::new();
    if let Ok(env) = std::env::var("MANIPRAVALA_OCR_ROOT") {
        if !env.trim().is_empty() {
            cands.push(PathBuf::from(env));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for p in exe.ancestors() {
            cands.push(p.join("maNipravALa-ocr"));
            cands.push(p.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for p in cwd.ancestors() {
            cands.push(p.join("maNipravALa-ocr"));
            cands.push(p.to_path_buf());
        }
    }
    for c in cands {
        if c.join("data").join("RTS_sb_01").join("pages_raw").is_dir() {
            return c;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn otsu_inv_binary(gray: &GrayImage) -> (Vec<bool>, usize, usize) {
    let thr = otsu_level(gray);
    let w = gray.width() as usize;
    let h = gray.height() as usize;
    let raw = gray.as_raw();
    let bw: Vec<bool> = raw.iter().map(|&p| p <= thr).collect();
    (bw, w, h)
}

fn resize_nearest_bool(bw: &[bool], w: usize, h: usize, scale: f64) -> (Vec<bool>, usize, usize) {
    let ww = ((w as f64) * scale).round().max(1.0) as usize;
    let hh = ((h as f64) * scale).round().max(1.0) as usize;
    let mut out = vec![false; ww * hh];
    for y in 0..hh {
        let sy = ((y as f64) / scale).floor().min((h - 1) as f64) as usize;
        for x in 0..ww {
            let sx = ((x as f64) / scale).floor().min((w - 1) as f64) as usize;
            out[y * ww + x] = bw[sy * w + sx];
        }
    }
    (out, ww, hh)
}

/// Rotate binary image about center using OpenCV `getRotationMatrix2D` angle convention (CCW for +angle).
fn rotate_bool_nearest(bw: &[bool], w: usize, h: usize, angle_deg: f64) -> Vec<bool> {
    if angle_deg.abs() < 1e-9 {
        return bw.to_vec();
    }
    let rad = angle_deg * PI / 180.0;
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let cx = w as f64 / 2.0;
    let cy = h as f64 / 2.0;
    let mut out = vec![false; w * h];
    for y in 0..h {
        let dy = y as f64 - cy;
        for x in 0..w {
            let dx = x as f64 - cx;
            // Inverse transform of OpenCV [[cos, sin], [-sin, cos]]
            let sx = (cos_a * dx - sin_a * dy + cx).round() as isize;
            let sy = (sin_a * dx + cos_a * dy + cy).round() as isize;
            if sx >= 0 && sx < w as isize && sy >= 0 && sy < h as isize {
                out[y * w + x] = bw[sy as usize * w + sx as usize];
            }
        }
    }
    out
}

pub fn deskew_image(img: &RgbImage, angle_deg: f64) -> RgbImage {
    if angle_deg.abs() < 0.05 {
        return img.clone();
    }
    let w = img.width() as usize;
    let h = img.height() as usize;
    let rad = angle_deg * PI / 180.0;
    let cos_a = rad.cos();
    let sin_a = rad.sin();
    let cx = w as f64 / 2.0;
    let cy = h as f64 / 2.0;
    let src = img.as_raw();
    let mut dst = vec![255u8; w * h * 3];
    for y in 0..h {
        let dy = y as f64 - cy;
        for x in 0..w {
            let dx = x as f64 - cx;
            let sx = cos_a * dx - sin_a * dy + cx;
            let sy = sin_a * dx + cos_a * dy + cy;
            let x0 = sx.floor() as isize;
            let y0 = sy.floor() as isize;
            if x0 < 0 || y0 < 0 || x0 + 1 >= w as isize || y0 + 1 >= h as isize {
                continue;
            }
            let fx = sx - x0 as f64;
            let fy = sy - y0 as f64;
            let (x0u, y0u) = (x0 as usize, y0 as usize);
            let i00 = (y0u * w + x0u) * 3;
            let i10 = (y0u * w + x0u + 1) * 3;
            let i01 = ((y0u + 1) * w + x0u) * 3;
            let i11 = ((y0u + 1) * w + x0u + 1) * 3;
            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;
            let di = (y * w + x) * 3;
            for c in 0..3 {
                let v = w00 * src[i00 + c] as f64
                    + w10 * src[i10 + c] as f64
                    + w01 * src[i01 + c] as f64
                    + w11 * src[i11 + c] as f64;
                dst[di + c] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    RgbImage::from_raw(img.width(), img.height(), dst).unwrap()
}

pub fn rgb_to_gray(img: &RgbImage) -> GrayImage {
    image::imageops::grayscale(img)
}

/// 1D horizontal morphological erosion with width `kw` (centered).
fn horiz_erode(bw: &[bool], w: usize, h: usize, kw: usize) -> Vec<bool> {
    if kw <= 1 || w == 0 {
        return bw.to_vec();
    }
    let left = (kw - 1) / 2;
    let right = kw - 1 - left;
    let mut out = vec![false; w * h];
    let mut pref = vec![0usize; w + 1];
    for y in 0..h {
        let row = &bw[y * w..(y + 1) * w];
        pref[0] = 0;
        for x in 0..w {
            pref[x + 1] = pref[x] + usize::from(row[x]);
        }
        for x in 0..w {
            if x < left || x + right >= w {
                continue;
            }
            let sum = pref[x + right + 1] - pref[x - left];
            if sum == kw {
                out[y * w + x] = true;
            }
        }
    }
    out
}

/// 1D horizontal morphological dilation with width `kw` (centered).
fn horiz_dilate(bw: &[bool], w: usize, h: usize, kw: usize) -> Vec<bool> {
    if kw <= 1 || w == 0 {
        return bw.to_vec();
    }
    let left = (kw - 1) / 2;
    let right = kw - 1 - left;
    let mut out = vec![false; w * h];
    let mut pref = vec![0usize; w + 1];
    for y in 0..h {
        let row = &bw[y * w..(y + 1) * w];
        pref[0] = 0;
        for x in 0..w {
            pref[x + 1] = pref[x] + usize::from(row[x]);
        }
        for x in 0..w {
            let a = x.saturating_sub(left);
            let b = (x + right + 1).min(w);
            if pref[b] > pref[a] {
                out[y * w + x] = true;
            }
        }
    }
    out
}

fn horiz_close(bw: &[bool], w: usize, h: usize, kw: usize) -> Vec<bool> {
    let d = horiz_dilate(bw, w, h, kw);
    horiz_erode(&d, w, h, kw)
}

fn horiz_open(bw: &[bool], w: usize, h: usize, kw: usize) -> Vec<bool> {
    let e = horiz_erode(bw, w, h, kw);
    horiz_dilate(&e, w, h, kw)
}

fn dilate_3x3(bw: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut out = vec![false; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(h - 1);
        for x in 0..w {
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            let mut any = false;
            'outer: for yy in y0..=y1 {
                for xx in x0..=x1 {
                    if bw[yy * w + xx] {
                        any = true;
                        break 'outer;
                    }
                }
            }
            out[y * w + x] = any;
        }
    }
    out
}

#[derive(Clone, Debug)]
struct ComponentStats {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    area: usize,
}

fn connected_components_stats(bw: &[bool], w: usize, h: usize) -> (Vec<u32>, HashMap<u32, ComponentStats>) {
    let raw: Vec<u8> = bw.iter().map(|&b| if b { 255u8 } else { 0u8 }).collect();
    let img = GrayImage::from_raw(w as u32, h as u32, raw).unwrap();
    let labels = connected_components(&img, Connectivity::Eight, Luma([0u8]));
    let lab_raw = labels.into_raw();
    let mut bounds: HashMap<u32, (usize, usize, usize, usize, usize)> = HashMap::new();
    for y in 0..h {
        for x in 0..w {
            let id = lab_raw[y * w + x];
            if id == 0 {
                continue;
            }
            let e = bounds.entry(id).or_insert((x, y, x, y, 0));
            e.0 = e.0.min(x);
            e.1 = e.1.min(y);
            e.2 = e.2.max(x);
            e.3 = e.3.max(y);
            e.4 += 1;
        }
    }
    let stats = bounds
        .into_iter()
        .map(|(id, (x0, y0, x1, y1, area))| {
            (
                id,
                ComponentStats {
                    x: x0 as i32,
                    y: y0 as i32,
                    w: (x1 - x0 + 1) as i32,
                    h: (y1 - y0 + 1) as i32,
                    area,
                },
            )
        })
        .collect();
    (lab_raw, stats)
}

pub fn estimate_skew(gray: &GrayImage, maxa: f64, step: f64, scale: f64) -> (f64, usize) {
    let (bw_full, w, h) = otsu_inv_binary(gray);
    let (bw, ww, hh) = resize_nearest_bool(&bw_full, w, h, scale);
    let kw = ((0.6 * ww as f64) as usize).max(1);
    let mut best = (0.0f64, 0usize);
    let mut a = -maxa;
    while a <= maxa + 1e-9 {
        let r = rotate_bool_nearest(&bw, ww, hh, a);
        let rc = horiz_close(&r, ww, hh, 3);
        let op = horiz_open(&rc, ww, hh, kw);
        let score = op.iter().filter(|&&b| b).count();
        if score > best.1 {
            best = ((a * 100.0).round() / 100.0, score);
        }
        a += step;
    }
    if best.1 >= 200 {
        best
    } else {
        (0.0, best.1)
    }
}

fn hough_rule_fallback(gray: &GrayImage) -> Option<RefinedRule> {
    let (bw, w, h) = otsu_inv_binary(gray);
    let wf = w as f64;
    let hf = h as f64;
    let mut best: Option<RefinedRule> = None;
    let mut a = -2.0f64;
    while a <= 2.0 + 1e-9 {
        let rad = a * PI / 180.0;
        let sin_a = rad.sin();
        let cos_a = rad.cos();
        let y_lo = (0.12 * hf) as i32;
        let y_hi = (0.92 * hf) as i32;
        for c_int in y_lo..y_hi {
            let c = c_int as f64;
            let mut active_start: Option<usize> = None;
            let mut gap = 0usize;
            let mut segs: Vec<(usize, usize)> = Vec::new();
            for x in 0..w {
                let yl = ((c + x as f64 * sin_a) / cos_a).round() as isize;
                let hit = if yl >= 1 && (yl + 1) < h as isize {
                    let yu = yl as usize;
                    bw[(yu - 1) * w + x] || bw[yu * w + x] || bw[(yu + 1) * w + x]
                } else {
                    false
                };
                if hit {
                    if active_start.is_none() {
                        active_start = Some(x);
                    }
                    gap = 0;
                } else if let Some(st) = active_start {
                    gap += 1;
                    if gap > 12 {
                        let end = x - gap;
                        if end > st && (end - st) as f64 >= 0.08 * wf {
                            segs.push((st, end));
                        }
                        active_start = None;
                    }
                }
            }
            if let Some(st) = active_start {
                let end = w - 1;
                if end > st && (end - st) as f64 >= 0.08 * wf {
                    segs.push((st, end));
                }
            }
            if segs.is_empty() {
                continue;
            }
            let mut x0 = segs[0].0;
            let mut x1 = segs[0].1;
            for &(s0, s1) in &segs[1..] {
                if s0 as f64 - x1 as f64 > 0.12 * wf + 20.0 {
                    if (x1 - x0) as f64 >= 0.32 * wf {
                        break;
                    }
                    x0 = s0;
                    x1 = s1;
                } else {
                    x1 = x1.max(s1);
                }
            }
            let span = x1.saturating_sub(x0);
            if (span as f64) < 0.32 * wf {
                continue;
            }
            let mut ext = Vec::new();
            let mut ink = Vec::new();
            let mut above = Vec::new();
            let mut x = x0;
            while x < x1 {
                let yl = ((c + x as f64 * sin_a) / cos_a).round() as isize;
                if yl - 15 >= 0 && yl + 16 < h as isize {
                    let yu = yl as usize;
                    let mut ys_min = None;
                    let mut ys_max = 0usize;
                    for dy in (yu - 15)..(yu + 16) {
                        if bw[dy * w + x] {
                            if ys_min.is_none() {
                                ys_min = Some(dy);
                            }
                            ys_max = dy;
                        }
                    }
                    if let Some(ymin) = ys_min {
                        ext.push((ys_max - ymin) as f64);
                    }
                    let mut b_cnt = 0usize;
                    let mut b_tot = 0usize;
                    for dy in (yu + 4)..(yu + 12) {
                        b_tot += 1;
                        if bw[dy * w + x] {
                            b_cnt += 1;
                        }
                    }
                    if b_tot > 0 {
                        ink.push(b_cnt as f64 / b_tot as f64);
                    }
                    let mut a_cnt = 0usize;
                    let mut a_tot = 0usize;
                    for dy in (yu - 9)..(yu - 2) {
                        a_tot += 1;
                        if bw[dy * w + x] {
                            a_cnt += 1;
                        }
                    }
                    if a_tot > 0 {
                        above.push(a_cnt as f64 / a_tot as f64);
                    }
                }
                x += 3;
            }
            ext.sort_by(|u, v| u.partial_cmp(v).unwrap());
            let med = if ext.is_empty() { 999.0 } else { ext[ext.len() / 2] };
            let below = if ink.is_empty() { 1.0 } else { ink.iter().sum::<f64>() / ink.len() as f64 };
            let abv = if above.is_empty() { 1.0 } else { above.iter().sum::<f64>() / above.len() as f64 };
            if med > 9.0 || below > 0.15 || abv > 0.10 {
                continue;
            }
            if best.as_ref().is_none_or(|b| span as i32 > b.span) {
                best = Some(RefinedRule {
                    span: span as i32,
                    angle: (a * 100.0).round() / 100.0,
                    x0: x0 as i32,
                    x1: x1 as i32,
                    c,
                    below,
                });
            }
        }
        a += 0.1;
    }
    best
}

pub fn refine_rule_angle(gray: &GrayImage, maxa: f64, step: f64, scale: f64) -> Option<RefinedRule> {
    let (bw_full, w, h) = otsu_inv_binary(gray);
    let (bws, ww, hh) = resize_nearest_bool(&bw_full, w, h, scale);
    let kw = ((0.30 * ww as f64) as usize).max(20);
    let mut best: Option<(f64, i32, i32, i32, f64, f64)> = None;
    let mut a = -maxa;
    while a <= maxa + 1e-9 {
        let r = rotate_bool_nearest(&bws, ww, hh, a);
        let rc = horiz_close(&r, ww, hh, 3);
        let op = horiz_open(&rc, ww, hh, kw);
        let (_labs, stats) = connected_components_stats(&op, ww, hh);
        for st in stats.values() {
            if (st.w as f64) < 0.32 * ww as f64
                || st.h > 8
                || !(st.y as f64 > hh as f64 * 0.12 && (st.y as f64) < hh as f64 * 0.92)
            {
                continue;
            }
            let y0_b = (st.y + st.h + 1).max(0) as usize;
            let y1_b = (st.y + st.h + 5).min(hh as i32) as usize;
            let x0_b = st.x.max(0) as usize;
            let x1_b = (st.x + st.w).min(ww as i32) as usize;
            let mut cnt = 0usize;
            let mut tot = 0usize;
            for yy in y0_b..y1_b {
                for xx in x0_b..x1_b {
                    tot += 1;
                    if rc[yy * ww + xx] {
                        cnt += 1;
                    }
                }
            }
            let ink = if tot > 0 { cnt as f64 / tot as f64 } else { 1.0 };
            if ink < 0.15 && best.as_ref().is_none_or(|b| st.w > b.1) {
                best = Some((
                    (a * 100.0).round() / 100.0,
                    st.w,
                    st.x,
                    st.x + st.w,
                    st.y as f64 + st.h as f64 / 2.0,
                    ink,
                ));
            }
        }
        a += step;
    }
    if let Some((ang, cw, x0, x1, yc, ink)) = best {
        let x0f = x0 as f64 / scale;
        let x1f = x1 as f64 / scale;
        let ym = yc / scale;
        let xm = (x0f + x1f) / 2.0;
        let rad = ang * PI / 180.0;
        let c = -xm * rad.sin() + ym * rad.cos();
        return Some(RefinedRule {
            span: (cw as f64 / scale) as i32,
            angle: ang,
            x0: x0f as i32,
            x1: x1f as i32,
            c,
            below: ink,
        });
    }
    hough_rule_fallback(gray)
}

fn ink_below_mean(bw: &[bool], w: usize, h: usize, x: i32, y: i32, cw: i32, ch: i32) -> f64 {
    let y0 = (y + ch + 2).max(0) as usize;
    let y1 = (y + ch + 12).min(h as i32).max(0) as usize;
    let x0 = x.max(0) as usize;
    let x1 = (x + cw).min(w as i32).max(0) as usize;
    if y1 <= y0 || x1 <= x0 {
        return 1.0;
    }
    let mut cnt = 0usize;
    let mut tot = 0usize;
    for yy in y0..y1 {
        for xx in x0..x1 {
            tot += 1;
            if bw[yy * w + xx] {
                cnt += 1;
            }
        }
    }
    if tot == 0 { 1.0 } else { cnt as f64 / tot as f64 }
}

pub fn find_hlines(gray: &GrayImage) -> (Vec<HLine>, Vec<HLine>, u32, u32) {
    let (bw, w, h) = otsu_inv_binary(gray);
    let kw = ((w as f64 * 0.3) as usize).max(80);
    let horiz = horiz_open(&bw, w, h, kw);
    let (_, stats) = connected_components_stats(&horiz, w, h);
    let mut segs: Vec<HLine> = stats
        .into_values()
        .filter(|st| st.w as f64 > w as f64 * 0.15 && (1..=8).contains(&st.h))
        .map(|st| HLine {
            x: st.x,
            y: st.y,
            w: st.w,
            h: st.h,
            yc: st.y as f64 + st.h as f64 / 2.0,
            ink_below: 1.0,
            rule: false,
        })
        .collect();
    segs.sort_by(|a, b| a.yc.partial_cmp(&b.yc).unwrap().then(a.x.cmp(&b.x)));

    let mut merged: Vec<HLine> = Vec::new();
    for s in segs {
        let mut placed = false;
        for m in &mut merged {
            if (s.yc - m.yc).abs() <= 6.0 && s.x <= m.x + m.w + 20 && m.x <= s.x + s.w + 20 {
                let x0 = m.x.min(s.x);
                let x1 = (m.x + m.w).max(s.x + s.w);
                let y0 = m.y.min(s.y);
                let y1 = (m.y + m.h).max(s.y + s.h);
                m.x = x0;
                m.w = x1 - x0;
                m.y = y0;
                m.h = y1 - y0;
                m.yc = m.y as f64 + m.h as f64 / 2.0;
                placed = true;
                break;
            }
        }
        if !placed {
            merged.push(s);
        }
    }
    let mut lines: Vec<HLine> = merged.into_iter().filter(|m| m.w as f64 > w as f64 * 0.3).collect();
    lines.sort_by(|a, b| a.yc.partial_cmp(&b.yc).unwrap());
    for m in &mut lines {
        let ib = ink_below_mean(&bw, w, h, m.x, m.y, m.w, m.h);
        m.ink_below = ib;
        m.rule = ib < 0.15;
    }

    let kw2 = ((w as f64 * 0.12) as usize).max(60);
    let horiz2 = horiz_open(&bw, w, h, kw2);
    let (_, stats2) = connected_components_stats(&horiz2, w, h);
    let mut frags: Vec<HLine> = stats2
        .into_values()
        .filter(|st| st.w as f64 > w as f64 * 0.12 && (1..=8).contains(&st.h))
        .map(|st| {
            let ib = ink_below_mean(&bw, w, h, st.x, st.y, st.w, st.h);
            HLine {
                x: st.x,
                y: st.y,
                w: st.w,
                h: st.h,
                yc: st.y as f64 + st.h as f64 / 2.0,
                ink_below: ib,
                rule: ib < 0.15,
            }
        })
        .collect();
    frags.sort_by(|a, b| a.yc.partial_cmp(&b.yc).unwrap());
    (lines, frags, w as u32, h as u32)
}

pub fn header_and_seps(lines: &[HLine], frags: &[HLine], w: u32, h: u32) -> (i32, Vec<HLine>, Vec<HLine>) {
    let wf = w as f64;
    let hf = h as f64;
    let mut header_bottom = (hf * 0.045) as i32 + 8;
    let rule_lines: Vec<HLine> = lines.iter().filter(|l| l.rule).cloned().collect();
    let seps: Vec<HLine> = rule_lines
        .iter()
        .filter(|l| hf * 0.12 < l.yc && l.yc < hf * 0.92 && l.w as f64 > wf * 0.32)
        .cloned()
        .collect();
    let sep_yc = seps.first().map(|s| s.yc);
    let hlim = match sep_yc {
        Some(sy) => (hf * 0.14).min(sy - 10.0),
        None => hf * 0.14,
    };
    let mut top_lines: Vec<HLine> = rule_lines.iter().filter(|l| l.yc < hlim).cloned().collect();
    if top_lines.is_empty() {
        top_lines = lines.iter().filter(|l| l.yc < hlim).cloned().collect();
    }
    if top_lines.len() >= 2 {
        header_bottom = top_lines.iter().take(3).map(|l| l.y + l.h).max().unwrap_or(0) + 5;
    } else if top_lines.len() == 1 {
        header_bottom = top_lines[0].y + top_lines[0].h + 5;
    } else {
        let frag_tops: Vec<&HLine> = frags.iter().filter(|f| f.yc < hf * 0.14 && f.rule).collect();
        if !frag_tops.is_empty() {
            let max_fb = frag_tops.iter().map(|f| f.y + f.h).max().unwrap_or(0) + 5;
            header_bottom = header_bottom.max(max_fb);
        }
    }
    (header_bottom, top_lines, seps)
}

fn row_runs(mask: &[bool], min_len: usize) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut s: Option<usize> = None;
    let n = mask.len();
    for (i, &v) in mask.iter().enumerate() {
        if v && s.is_none() {
            s = Some(i);
        }
        if (!v || i + 1 == n) && s.is_some() {
            let st = s.unwrap();
            let end = if v && i + 1 == n { i + 1 } else { i };
            if end.saturating_sub(st) >= min_len {
                runs.push((st, end - st));
            }
            s = None;
        }
    }
    runs
}

pub fn cropped_over_line(img: &RgbImage, dark: u8) -> Option<BTreeMap<String, EdgeCutInfo>> {
    let gray = rgb_to_gray(img);
    let w = gray.width() as usize;
    let h = gray.height() as usize;
    if w == 0 || h == 0 {
        return None;
    }
    let bw: Vec<bool> = gray.as_raw().iter().map(|&p| p < dark).collect();
    let mut out = BTreeMap::new();

    for edge in ["top", "bottom"] {
        let row_idx = if edge == "top" { 0 } else { h - 1 };
        let row = &bw[row_idx * w..(row_idx + 1) * w];
        let runs = row_runs(row, 2);
        let ink = row.iter().filter(|&&b| b).count();
        if (ink as f64) < (0.0015 * w as f64).max(6.0) {
            continue;
        }
        let mr = runs.iter().map(|&(_, rl)| rl).max().unwrap_or(0);
        let kind = if mr as f64 >= 0.10 * w as f64 && runs.len() <= 6 {
            "rule"
        } else {
            "text-strokes"
        };
        out.insert(
            edge.to_string(),
            EdgeCutInfo {
                ink,
                runs: runs.len(),
                maxrun: mr,
                kind: kind.to_string(),
                cut: None,
            },
        );
    }

    for edge in ["left", "right"] {
        let col_idx = if edge == "left" { 0 } else { w - 1 };
        let col: Vec<bool> = (0..h).map(|y| bw[y * w + col_idx]).collect();
        let runs = row_runs(&col, 1);
        let long_runs: Vec<usize> = runs.into_iter().filter(|&(_, rl)| rl >= 6).map(|(_, rl)| rl).collect();
        let ink: usize = long_runs.iter().sum();
        if long_runs.len() >= 2 && (ink as f64) >= (0.004 * h as f64).max(12.0) {
            let mr = long_runs.iter().copied().max().unwrap_or(0);
            let kind = if mr as f64 >= 0.10 * h as f64 { "rule" } else { "text-strokes" };
            out.insert(
                edge.to_string(),
                EdgeCutInfo {
                    ink,
                    runs: long_runs.len(),
                    maxrun: mr,
                    kind: kind.to_string(),
                    cut: None,
                },
            );
        }
    }

    if out.is_empty() { None } else { Some(out) }
}

pub fn edge_continues(page_bw: &[bool], w: usize, h: usize, bx: &BoxRect, edge: &str, dark_band: usize) -> bool {
    let x0 = bx.x0.max(0).min(w as i32) as usize;
    let x1 = bx.x1.max(0).min(w as i32) as usize;
    let y0 = bx.y0.max(0).min(h as i32) as usize;
    let y1 = bx.y1.max(0).min(h as i32) as usize;
    let (ry0, ry1, rx0, rx1) = match edge {
        "top" => (y0.saturating_sub(dark_band), y0, x0, x1),
        "bottom" => (y1, (y1 + dark_band).min(h), x0, x1),
        "left" => (y0, y1, x0.saturating_sub(dark_band), x0),
        _ => (y0, y1, x1, (x1 + dark_band).min(w)),
    };
    for y in ry0..ry1 {
        for x in rx0..rx1 {
            if page_bw[y * w + x] {
                return true;
            }
        }
    }
    false
}

fn is_rule_row(runs: &[(usize, usize)], w: usize, rule_frac: f64) -> bool {
    if runs.is_empty() {
        return false;
    }
    let mr = runs.iter().map(|&(_, rl)| rl).max().unwrap_or(0);
    mr as f64 >= rule_frac * w as f64 && runs.len() <= 6
}

fn row_has_strokes(r: &[bool], w: usize, rule_frac: f64) -> bool {
    let rr = row_runs(r, 1);
    let s = r.iter().filter(|&&b| b).count();
    if rr.is_empty() || (s as f64) <= 0.01 * w as f64 {
        return false;
    }
    let mr = rr.iter().map(|&(_, rl)| rl).max().unwrap_or(0);
    rr.len() > 6 || (mr as f64) < rule_frac * w as f64
}

fn snap_top(bw: &[bool], w: usize, h: usize, y0: i32, margin: i32, max_move: i32, rule_frac: f64) -> i32 {
    if y0 <= 0 || y0 as usize >= h {
        return y0;
    }
    let row0 = &bw[y0 as usize * w..(y0 as usize + 1) * w];
    if !row0.iter().any(|&b| b) {
        return y0;
    }
    let runs = row_runs(row0, 1);
    if runs.is_empty() {
        return y0;
    }
    if is_rule_row(&runs, w, rule_frac) {
        let has_below = ((y0 + 3).max(0) as usize..(y0 + 9).min(h as i32).max(0) as usize)
            .any(|yy| row_has_strokes(&bw[yy * w..(yy + 1) * w], w, rule_frac));
        if !has_below {
            let mut b1 = y0;
            while b1 + 1 < h as i32 && b1 + 1 - y0 <= max_move {
                let nr = &bw[(b1 + 1) as usize * w..(b1 + 2) as usize * w];
                let rr = row_runs(nr, 1);
                let s = nr.iter().filter(|&&b| b).count();
                if is_rule_row(&rr, w, rule_frac) || (s as f64) < 0.03 * w as f64 {
                    b1 += 1;
                } else {
                    break;
                }
            }
            let y_rule = (h as i32 - 1).min(b1 + margin);
            for y in y0..(h as i32).min(y0 + max_move) {
                let row = &bw[y as usize * w..(y as usize + 1) * w];
                let rr = row_runs(row, 1);
                let s = row.iter().filter(|&&b| b).count();
                if rr.len() > 6 && (s as f64) > 0.03 * w as f64 {
                    if y < y_rule {
                        return 1.max(y - margin);
                    }
                    break;
                }
            }
            return y_rule;
        }
    }
    let mut tops = Vec::new();
    for (x, rl) in runs {
        if rl as f64 >= rule_frac * w as f64 {
            continue;
        }
        let c = x + rl / 2;
        let mut y = y0;
        while y - 1 >= 0 && y0 - y < max_move {
            let yy = (y - 1) as usize;
            let cx0 = c.saturating_sub(2);
            let cx1 = (c + 3).min(w);
            if !bw[yy * w + cx0..yy * w + cx1].iter().any(|&b| b) {
                break;
            }
            if is_rule_row(&row_runs(&bw[yy * w..(yy + 1) * w], 1), w, rule_frac) {
                break;
            }
            y -= 1;
        }
        tops.push(y);
    }
    if tops.is_empty() {
        return y0;
    }
    tops.sort_unstable();
    let idx = ((tops.len() - 1) as f64 * 0.10).round() as usize;
    1.max(tops[idx] - margin)
}

fn fix_boundary_top(bw: &[bool], w: usize, h: usize, y0: i32, floor: i32, max_steps: usize) -> i32 {
    if y0 <= 0 || y0 as usize >= h {
        return y0;
    }
    let row0 = &bw[y0 as usize * w..(y0 as usize + 1) * w];
    let s0 = row0.iter().filter(|&&b| b).count();
    if s0 == 0 || (s0 as f64) < (0.0015 * w as f64).max(6.0) {
        return y0;
    }
    let mut y = y0;
    let mut seen = HashSet::new();
    for _ in 0..max_steps {
        if !seen.insert(y) || y <= 0 || y as usize >= h {
            break;
        }
        let row = &bw[y as usize * w..(y as usize + 1) * w];
        let s = row.iter().filter(|&&b| b).count();
        if s == 0 {
            break;
        }
        let rr = row_runs(row, 1);
        let mr = rr.iter().map(|&(_, rl)| rl).max().unwrap_or(0);
        if s >= 6
            && (rr.len() == 1
                || !row_has_strokes(row, w, 0.08)
                || (rr.len() <= 3 && mr as f64 >= 0.02 * w as f64)
                || (rr.len() <= 8 && mr as f64 >= 0.10 * w as f64))
        {
            y = (h as i32 - 1).min(y + 3);
            continue;
        }
        let y2 = floor.max(snap_top(bw, w, h, y, 3, 60, 0.10));
        if y2 >= y || seen.contains(&y2) {
            return if seen.contains(&y2) && y2 < y { y } else { y2 };
        }
        y = y2;
    }
    y
}

fn snap_bottom(bw: &[bool], w: usize, h: usize, y1: i32, margin: i32, max_move: i32, rule_frac: f64, cap: Option<i32>, up_only: bool) -> i32 {
    if y1 >= h as i32 || y1 <= 1 {
        return y1;
    }
    let row = &bw[(y1 - 1) as usize * w..y1 as usize * w];
    if !row.iter().any(|&b| b) {
        return y1;
    }
    let runs = row_runs(row, 1);
    if runs.is_empty() {
        return y1;
    }
    if up_only {
        let mut t = y1;
        while t - 1 >= 0 && y1 - t < max_move {
            let rr = row_runs(&bw[(t - 1) as usize * w..t as usize * w], 3);
            let s: usize = rr.iter().map(|&(_, rl)| rl).sum();
            if rr.is_empty() || s < 6 {
                break;
            }
            let mr = rr.iter().map(|&(_, rl)| rl).max().unwrap_or(0);
            if !(rr.len() == 1
                || is_rule_row(&rr, w, 0.08)
                || (rr.len() <= 3 && mr as f64 >= 0.02 * w as f64)
                || (rr.len() <= 8 && mr as f64 >= 0.10 * w as f64))
            {
                break;
            }
            t -= 1;
        }
        return if t < y1 { 1.max(t - margin) } else { y1 };
    }
    let below_strokes = (y1.max(0) as usize..(y1 + 7).min(h as i32).max(0) as usize)
        .any(|yy| row_has_strokes(&bw[yy * w..(yy + 1) * w], w, rule_frac));
    if is_rule_row(&runs, w, rule_frac) && !below_strokes {
        let mut t0 = y1 - 1;
        while t0 - 1 >= 0 && (y1 - 1) - t0 < max_move {
            let rr = row_runs(&bw[(t0 - 1) as usize * w..t0 as usize * w], 1);
            if is_rule_row(&rr, w, rule_frac) {
                t0 -= 1;
            } else {
                break;
            }
        }
        return 1.max(t0 - margin);
    }
    let mut b1 = y1 - 1;
    while b1 + 1 < h as i32 && b1 + 1 - (y1 - 1) < max_move {
        let r = &bw[(b1 + 1) as usize * w..(b1 + 2) as usize * w];
        if !r.iter().any(|&b| b) || is_rule_row(&row_runs(r, 1), w, rule_frac) {
            break;
        }
        b1 += 1;
    }
    let mut y_new = (h as i32 - 1).min(b1 + 1 + margin);
    if let Some(c) = cap {
        y_new = y_new.min(c);
    }
    y1.max(y_new)
}

fn footer_cut(gray: &GrayImage, w: usize, h: usize, dark: u8) -> i32 {
    let bw: Vec<bool> = gray.as_raw().iter().map(|&p| p < dark).collect();
    let y_lim = (h as f64 * 0.94) as usize;
    let lo = (h as f64 * 0.25) as usize;
    let gap_thr = 0.08 * h as f64;
    let cand_row = |row: &[bool]| -> (bool, usize) {
        let rr = row_runs(row, 1);
        if rr.len() < 6 {
            return (false, 0);
        }
        let x0 = rr.iter().map(|&(s, _)| s).min().unwrap_or(0);
        let x1 = rr.iter().map(|&(s, rl)| s + rl).max().unwrap_or(0);
        let ok = (x1 - x0) as f64 >= 0.15 * w as f64;
        let sum = rr.iter().map(|&(_, rl)| rl).sum();
        (ok, sum)
    };
    let mut inks: Vec<usize> = (lo..y_lim)
        .filter_map(|y| {
            let (ok, ink) = cand_row(&bw[y * w..(y + 1) * w]);
            if ok { Some(ink) } else { None }
        })
        .collect();
    inks.sort_unstable();
    let m = if inks.is_empty() { 0 } else { inks[inks.len() / 2] };
    let thr = 8.0f64.max(0.03 * w as f64).max(0.5 * m as f64);
    let mut c: Option<usize> = None;
    for y in ((lo + 1)..y_lim).rev() {
        let (ok, ink) = cand_row(&bw[y * w..(y + 1) * w]);
        if !ok || (ink as f64) < thr {
            continue;
        }
        if c.is_none() || (c.unwrap() - y) as f64 > gap_thr {
            c = Some(y);
        } else {
            break;
        }
    }
    let Some(c_y) = c else {
        return y_lim as i32;
    };
    let mut y2 = c_y;
    let lim2 = h.min(y_lim + 60);
    while y2 + 1 < lim2 {
        let s = bw[(y2 + 1) * w..(y2 + 2) * w].iter().filter(|&&b| b).count();
        if (s as f64) < (0.0025 * w as f64).max(3.0) {
            break;
        }
        y2 += 1;
    }
    ((y2 + 4).min(h - 1)) as i32
}

pub fn find_section_rules_image(raw: &RgbImage, angle: Option<f64>) -> SectionRulesResult {
    let gray_raw = rgb_to_gray(raw);
    let eff_angle = angle.unwrap_or_else(|| estimate_skew(&gray_raw, 2.0, 0.1, 0.5).0);
    let img = if eff_angle.abs() >= 0.05 {
        deskew_image(raw, eff_angle)
    } else {
        raw.clone()
    };
    let gray = rgb_to_gray(&img);
    let (lines, frags, w, h) = find_hlines(&gray);
    let (header_bottom, _top_lines, _seps) = header_and_seps(&lines, &frags, w, h);
    let lo = (header_bottom + 2).max((h as f64 * 0.06) as i32) as f64;
    let hi = (h as f64 * 0.94) as i32 as f64;
    let mut rules: Vec<HLine> = lines
        .iter()
        .filter(|l| l.rule && l.w as f64 > 0.30 * w as f64 && lo < l.yc && l.yc < hi)
        .cloned()
        .collect();
    if rules.is_empty() {
        if let Some(rf) = refine_rule_angle(&gray_raw, 2.0, 0.2, 0.5) {
            if lo < rf.c && rf.c < hi {
                rules.push(HLine {
                    x: rf.x0,
                    y: (rf.c as i32) - 2,
                    w: rf.x1 - rf.x0,
                    h: 4,
                    yc: rf.c,
                    ink_below: rf.below,
                    rule: true,
                });
            }
        }
    }
    rules.sort_by(|a, b| a.yc.partial_cmp(&b.yc).unwrap());
    let mut merged: Vec<HLine> = Vec::new();
    for l in rules {
        if let Some(last) = merged.last_mut() {
            if (l.yc - last.yc).abs() <= 10.0 {
                if l.w > last.w {
                    *last = l;
                }
                continue;
            }
        }
        merged.push(l);
    }
    SectionRulesResult {
        rules: merged,
        header_bottom,
        angle: eff_angle,
        w,
        h,
        all_lines: lines,
        sections: Vec::new(),
    }
}

pub fn find_section_rules(img_path: &Path, angle: Option<f64>) -> SectionRulesResult {
    let Ok(dyn_img) = image::open(img_path) else {
        return SectionRulesResult::default();
    };
    let raw = dyn_img.to_rgb8();
    find_section_rules_image(&raw, angle)
}

pub fn split_page_sections(img_path: &Path, angle: Option<f64>) -> SectionRulesResult {
    let mut meta = find_section_rules(img_path, angle);
    let footer = if meta.h > 0 { (meta.h as f64 * 0.94) as i32 } else { 0 };
    let mut ys = vec![meta.header_bottom];
    for l in &meta.rules {
        ys.push(l.yc.round() as i32);
    }
    ys.push(footer);
    meta.sections = ys
        .windows(2)
        .filter(|w| w[1] > w[0] + 5)
        .map(|w| (w[0], w[1]))
        .collect();
    meta
}

fn mean_hsv_saturation(img: &RgbImage) -> f64 {
    let raw = img.as_raw();
    let n = raw.len() / 3;
    if n == 0 {
        return 0.0;
    }
    let mut sum = 0.0f64;
    for px in raw.chunks_exact(3) {
        let r = px[0] as f64;
        let g = px[1] as f64;
        let b = px[2] as f64;
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        if mx > 0.0 {
            sum += ((mx - mn) / mx) * 255.0;
        }
    }
    sum / n as f64
}

fn percentile_05_body(gray: &GrayImage) -> f64 {
    let w = gray.width() as usize;
    let h = gray.height() as usize;
    let y0 = (h as f64 * 0.05) as usize;
    let y1 = (h as f64 * 0.94) as usize;
    if y1 <= y0 || w == 0 {
        return 0.0;
    }
    let mut hist = [0usize; 256];
    let raw = gray.as_raw();
    let mut total = 0usize;
    for y in y0..y1 {
        for &px in &raw[y * w..(y + 1) * w] {
            hist[px as usize] += 1;
            total += 1;
        }
    }
    if total == 0 {
        return 0.0;
    }
    let target = (total as f64 * 0.005) as usize;
    let mut acc = 0usize;
    for (val, &cnt) in hist.iter().enumerate() {
        acc += cnt;
        if acc > target {
            return val as f64;
        }
    }
    255.0
}

pub fn split_page(
    img_path: &Path,
    out_dir: Option<&Path>,
    stem: &str,
    mut angle: f64,
) -> Result<(PageBlocks, RgbImage), String> {
    let raw = image::open(img_path).map_err(|e| e.to_string())?.to_rgb8();
    let mut img = raw.clone();
    let w0 = img.width();
    let h0 = img.height();

    if mean_hsv_saturation(&img) > 30.0 {
        return Ok((
            PageBlocks {
                plate: true,
                skew_angle: angle,
                w: w0,
                h: h0,
                ..Default::default()
            },
            img,
        ));
    }
    let gray_raw = rgb_to_gray(&raw);
    if percentile_05_body(&gray_raw) > 100.0 {
        return Ok((
            PageBlocks {
                ghost: true,
                skew_angle: angle,
                w: w0,
                h: h0,
                ..Default::default()
            },
            img,
        ));
    }

    if angle.abs() >= 0.05 {
        img = deskew_image(&img, angle);
    }
    let mut gray = rgb_to_gray(&img);
    let (mut lines, mut frags, mut w, mut h) = find_hlines(&gray);
    let (mut header_bottom, mut top_lines, mut seps) = header_and_seps(&lines, &frags, w, h);

    if seps.is_empty() {
        if let Some(rf) = refine_rule_angle(&gray_raw, 2.0, 0.2, 0.5) {
            let ra = rf.angle;
            let img2 = if (ra - angle).abs() >= 0.05 {
                deskew_image(&raw, ra)
            } else {
                img.clone()
            };
            let gray2 = rgb_to_gray(&img2);
            let (lines2, frags2, w2, h2) = find_hlines(&gray2);
            let (hb2, tl2, mut sp2) = header_and_seps(&lines2, &frags2, w2, h2);
            if sp2.is_empty() {
                let rad = ra * PI / 180.0;
                let cos_a = rad.cos();
                let sin_a = rad.sin();
                let cx = w2 as f64 / 2.0;
                let cy = h2 as f64 / 2.0;
                let rot_pt = |xx: f64| -> (f64, f64) {
                    let yy = (rf.c + xx * sin_a) / cos_a;
                    let dx = xx - cx;
                    let dy = yy - cy;
                    // OpenCV warpAffine forward rotation [[cos, sin], [-sin, cos]]
                    (cos_a * dx + sin_a * dy + cx, -sin_a * dx + cos_a * dy + cy)
                };
                let (p0x, p0y) = rot_pt(rf.x0 as f64);
                let (p1x, p1y) = rot_pt(rf.x1 as f64);
                let (xa, xb) = if p0x <= p1x { (p0x, p1x) } else { (p1x, p0x) };
                let yc = (p0y + p1y) / 2.0;
                if (0.10 * h2 as f64) < yc && yc < (0.92 * h2 as f64) && (xb - xa) > (0.28 * w2 as f64) {
                    sp2.push(HLine {
                        x: xa as i32,
                        y: (yc as i32) - 2,
                        w: (xb - xa) as i32,
                        h: 4,
                        yc,
                        ink_below: rf.below,
                        rule: true,
                    });
                }
            }
            if !sp2.is_empty() {
                angle = ra;
                img = img2;
                gray = gray2;
                w = w2;
                h = h2;
                lines = lines2;
                frags = frags2;
                header_bottom = hb2;
                top_lines = tl2;
                seps = sp2;
            }
        }
    }

    let _ = frags;
    let footer_top = (h as f64 * 0.94) as i32;
    let mut blocks = PageBlocks {
        header_lines: top_lines,
        all_lines: lines,
        w,
        h,
        skew_angle: angle,
        ..Default::default()
    };
    let mut core_box: Option<BoxRect> = None;
    let mut comm_box: Option<BoxRect> = None;
    let wu = w as usize;
    let hu = h as usize;
    let (bw, _, _) = otsu_inv_binary(&gray);
    let mut rbot_saved = 0i32;

    if let Some(sep) = seps.first().cloned() {
        let mut rtop = sep.y;
        let mut rbot = sep.y + sep.h;
        let mut grew = false;
        let dil = dilate_3x3(&bw, wu, hu);
        let (lab, comp_stats) = connected_components_stats(&dil, wu, hu);
        let cy = (sep.y + sep.h / 2).max(0).min(h as i32 - 1) as usize;
        let mut id = 0u32;
        for fx in [0.5, 0.35, 0.65, 0.2, 0.8] {
            let cx = (sep.x + (sep.w as f64 * fx) as i32).max(0).min(w as i32 - 1) as usize;
            id = lab[cy * wu + cx];
            if id > 0 {
                break;
            }
        }
        if id > 0 {
            if let Some(st) = comp_stats.get(&id) {
                let bot = st.y + st.h - 2;
                if (st.w as f64) > wu as f64 * 0.3 && bot - rbot <= 28 && bot > rbot {
                    let sx0 = st.x.max(0) as usize;
                    let sx1 = (st.x + st.w).min(w as i32).max(0) as usize;
                    let ok = ((rbot + 1) as usize..(bot as usize)).all(|rr| {
                        let mr = row_runs(&bw[rr * wu + sx0..rr * wu + sx1], 1)
                            .into_iter()
                            .map(|(_, rl)| rl)
                            .max()
                            .unwrap_or(0);
                        mr as f64 >= 0.08 * wu as f64
                    });
                    if ok {
                        rbot = bot;
                        grew = true;
                    }
                }
                if (st.w as f64) > wu as f64 * 0.3
                    && st.y + 1 < rtop
                    && rtop - (st.y + 1) <= 12
                    && st.y >= 1
                {
                    let y_prev = (st.y - 1) as usize;
                    let y_cur = st.y as usize;
                    let blank_prev = !bw[y_prev * wu..(y_prev + 1) * wu].iter().any(|&b| b);
                    let blank_cur = !bw[y_cur * wu..(y_cur + 1) * wu].iter().any(|&b| b);
                    if blank_prev && blank_cur {
                        let sx0 = st.x.max(0) as usize;
                        let sx1 = (st.x + st.w).min(w as i32).max(0) as usize;
                        let mut ok = true;
                        for rr in (st.y + 1)..rtop {
                            let mr = row_runs(&bw[rr as usize * wu + sx0..rr as usize * wu + sx1], 1)
                                .into_iter()
                                .map(|(_, rl)| rl)
                                .max()
                                .unwrap_or(0);
                            let thr = if rr == st.y + 1 { 6.0 } else { 0.10 * wu as f64 };
                            if (mr as f64) < thr {
                                ok = false;
                                break;
                            }
                        }
                        if ok {
                            rtop = st.y + 1;
                        }
                    }
                }
            }
        }
        for yy in rbot..(h as i32).min(sep.y + sep.h + 15) {
            let s = bw[yy as usize * wu..(yy as usize + 1) * wu].iter().filter(|&&b| b).count();
            if (s as f64) > wu as f64 * 0.6 {
                rbot = rbot.max(yy + 1);
                grew = true;
            }
        }
        if grew {
            let sx0 = sep.x.max(0) as usize;
            let sx1 = (sep.x + sep.w).min(w as i32).max(0) as usize;
            for yy in (rbot + 1)..(h as i32).min(rbot + 40) {
                let seg = &bw[yy as usize * wu + sx0..yy as usize * wu + sx1];
                let m_seg = if seg.is_empty() {
                    0.0
                } else {
                    seg.iter().filter(|&&b| b).count() as f64 / seg.len() as f64
                };
                let full_row = &bw[yy as usize * wu..(yy as usize + 1) * wu];
                let m_full = full_row.iter().filter(|&&b| b).count() as f64 / wu as f64;
                if m_seg > 0.10 && m_full > 0.10 {
                    if rbot + 4 > yy - 1 {
                        rbot = yy - 5;
                    }
                    break;
                }
            }
        }
        rbot_saved = rbot;
        if rtop - 2 - header_bottom > 40 {
            core_box = Some(BoxRect {
                x0: 0,
                y0: header_bottom,
                x1: w as i32,
                y1: rtop - 2,
                label: "core".to_string(),
            });
        }
        comm_box = Some(BoxRect {
            x0: 0,
            y0: rbot + 4,
            x1: w as i32,
            y1: footer_top,
            label: "commentary".to_string(),
        });
        blocks.separator = Some(sep.clone());
        blocks.rule_extent = Some(RuleExtent { y0: rtop, y1: rbot });
    } else {
        comm_box = Some(BoxRect {
            x0: 0,
            y0: header_bottom,
            x1: w as i32,
            y1: footer_top,
            label: "commentary".to_string(),
        });
    }

    let foot = footer_cut(&gray, wu, hu, 100);
    if let Some(ref mut cb) = core_box {
        cb.y0 = fix_boundary_top(&bw, wu, hu, cb.y0, 1, 14);
        let sep_y = blocks.separator.as_ref().map(|s| s.y - 2);
        cb.y1 = snap_bottom(&bw, wu, hu, cb.y1, 3, 45, 0.10, sep_y, true);
        if cb.y1 - cb.y0 <= 30 {
            core_box = None;
        }
    }
    if let Some(ref mut mb) = comm_box {
        let floor = if blocks.separator.is_some() { rbot_saved + 2 } else { 1 };
        mb.y0 = fix_boundary_top(&bw, wu, hu, mb.y0, floor, 14);
        mb.y1 = snap_bottom(&bw, wu, hu, mb.y1.min(foot), 3, 45, 0.10, Some(foot), false);
        if mb.y1 - mb.y0 <= 30 {
            comm_box = None;
        }
    }
    blocks.core_box = core_box.clone();
    blocks.comm_box = comm_box.clone();

    if let Some(odir) = out_dir {
        std::fs::create_dir_all(odir).map_err(|e| e.to_string())?;
        if let Some(cb) = &core_box {
            let crop = image::imageops::crop_imm(
                &img,
                cb.x0.max(0) as u32,
                cb.y0.max(0) as u32,
                (cb.x1 - cb.x0).max(1) as u32,
                (cb.y1 - cb.y0).max(1) as u32,
            )
            .to_image();
            crop.save(odir.join(format!("{stem}_core.jpg")))
                .map_err(|e| e.to_string())?;
        }
        if let Some(mb) = &comm_box {
            let crop = image::imageops::crop_imm(
                &img,
                mb.x0.max(0) as u32,
                mb.y0.max(0) as u32,
                (mb.x1 - mb.x0).max(1) as u32,
                (mb.y1 - mb.y0).max(1) as u32,
            )
            .to_image();
            crop.save(odir.join(format!("{stem}_comm.jpg")))
                .map_err(|e| e.to_string())?;
        }
    }
    Ok((blocks, img))
}

pub fn save_jpeg_88(img: &RgbImage, path: &Path) -> Result<(), String> {
    let mut f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, 88);
    enc.encode_image(img).map_err(|e| e.to_string())
}

pub fn check_crops(root: &Path) -> Result<usize, String> {
    let mut total = 0usize;
    for vol in ["01", "02"] {
        let meta_p = root.join("data").join(format!("RTS_sb_{vol}")).join("metadata").join("blocks.json");
        let mut entries: HashMap<String, serde_json::Value> = HashMap::new();
        if meta_p.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&meta_p) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(arr) = val["blocks"].as_array() {
                        for b in arr {
                            if !b["box"].is_null() {
                                let k = format!(
                                    "{}_{}",
                                    b["block"].as_str().unwrap_or(""),
                                    b["page"].as_str().unwrap_or("")
                                );
                                entries.insert(k, b.clone());
                            }
                        }
                    }
                }
            }
        }
        let mut page_bw: HashMap<String, (Vec<bool>, usize, usize)> = HashMap::new();
        let mut bad = Vec::new();
        for label in ["core", "comm"] {
            let dir = root.join("data").join(format!("RTS_sb_{vol}")).join("images").join(label);
            if !dir.is_dir() {
                continue;
            }
            let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
                .map_err(|e| e.to_string())?
                .filter_map(|e| e.ok().map(|x| x.path()))
                .filter(|p| {
                    p.file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(|n| n.starts_with('p') && n.ends_with(".jpg"))
                })
                .collect();
            paths.sort();
            for p in paths {
                let Ok(dyn_img) = image::open(&p) else {
                    continue;
                };
                let rgb = dyn_img.to_rgb8();
                let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
                if let Some(mut err) = cropped_over_line(&rgb, 100) {
                    if let Some(e) = entries.get(&format!("{label}_{stem}")) {
                        if !page_bw.contains_key(&stem) {
                            let rp = root
                                .join("data")
                                .join(format!("RTS_sb_{vol}"))
                                .join("pages_raw")
                                .join(format!("{stem}.jpg"));
                            if let Ok(pd) = image::open(&rp) {
                                let mut pimg = pd.to_rgb8();
                                let a = e["skew_angle"].as_f64().unwrap_or(0.0);
                                if a.abs() >= 0.05 {
                                    pimg = deskew_image(&pimg, a);
                                }
                                let g = rgb_to_gray(&pimg);
                                let pw = g.width() as usize;
                                let ph = g.height() as usize;
                                let pbw = g.as_raw().iter().map(|&px| px < 100).collect();
                                page_bw.insert(stem.clone(), (pbw, pw, ph));
                            }
                        }
                        if let Some((pbw, pw, ph)) = page_bw.get(&stem) {
                            if let Ok(bx) = serde_json::from_value::<BoxRect>(e["box"].clone()) {
                                for (edge, info) in err.iter_mut() {
                                    info.cut = Some(edge_continues(pbw, *pw, *ph, &bx, edge, 2));
                                }
                            }
                        }
                    }
                    bad.push((label.to_string(), stem, err));
                }
            }
        }
        println!("vol{vol}: {} crops with ink on an edge", bad.len());
        for (label, stem, err) in &bad {
            println!("   {label}/{stem}: {err:?}");
        }
        total += bad.len();
    }
    println!("total: {total} crops cropped over a line");
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_blocks_synthetic_core_sep_comm() {
        // Synthetic 400x500 white page with:
        // - header bar at y=20..22
        // - core text rows at y=60..120
        // - separator rule at y=160..162 (width 280)
        // - commentary text rows at y=200..350
        let w = 400u32;
        let h = 500u32;
        let mut img = RgbImage::from_pixel(w, h, Rgb([255, 255, 255]));
        for x in 40..360 {
            for y in 20..22 {
                img.put_pixel(x, y, Rgb([0, 0, 0]));
            }
            for y in 160..162 {
                img.put_pixel(x, y, Rgb([0, 0, 0]));
            }
        }
        // Core & comm simulated glyph strokes (short vertical dashes so ink_below is high / multi-run)
        for y in (60..115).step_by(12) {
            for x in (40..360).step_by(10) {
                for dx in 0..5 {
                    for dy in 0..6 {
                        img.put_pixel(x + dx, y + dy, Rgb([0, 0, 0]));
                    }
                }
            }
        }
        for y in (200..350).step_by(12) {
            for x in (40..360).step_by(10) {
                for dx in 0..5 {
                    for dy in 0..6 {
                        img.put_pixel(x + dx, y + dy, Rgb([0, 0, 0]));
                    }
                }
            }
        }

        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("page.png");
        img.save(&p).unwrap();

        let (blocks, _) = split_page(&p, None, "p0001", 0.0).unwrap();
        assert!(!blocks.plate && !blocks.ghost);
        let sep = blocks.separator.expect("separator detected");
        assert!((sep.yc - 161.0).abs() <= 5.0);
        let cb = blocks.core_box.expect("core_box detected");
        assert!(cb.y0 < 70 && cb.y1 > 115 && cb.y1 <= 160);
        let mb = blocks.comm_box.expect("comm_box detected");
        assert!(mb.y0 >= 162 && mb.y0 < 210 && mb.y1 >= 340);

        let sec_meta = split_page_sections(&p, Some(0.0));
        assert!(!sec_meta.rules.is_empty());
        assert!(sec_meta.sections.len() >= 2);
    }
}

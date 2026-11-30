//! sixel のエンコードと、端末が sixel に対応しているかの問い合わせ。

use std::fmt::Write as _;

/// 譜面で使う色（core::render::svg と合わせる）。アンチエイリアスは白との混色で表す
const BASES: [(u8, u8, u8); 5] = [(0x1b, 0x1a, 0x17), (0x3f, 0x7a, 0x4a), (0xb0, 0x7a, 0x1a), (0xc4, 0x39, 0x1d), (0x99, 0x99, 0x99)];
const BLENDS: [f32; 4] = [1.0, 0.7, 0.45, 0.2];

fn palette() -> Vec<(u8, u8, u8)> {
    let mut p = vec![(255, 255, 255)];
    for &(r, g, b) in &BASES {
        for &t in &BLENDS {
            let mix = |c: u8| (c as f32 * t + 255.0 * (1.0 - t)).round() as u8;
            let c = (mix(r), mix(g), mix(b));
            // 混色が別の色と一致することがあるので重複は入れない
            if !p.contains(&c) {
                p.push(c);
            }
        }
    }
    p
}

/// RGBA（不透明前提）の画素列を sixel 文字列にする
pub fn encode(rgba: &[u8], w: usize, h: usize) -> Vec<u8> {
    let pal = palette();
    // 各画素を最も近いパレット色へ
    let mut idx = vec![0u8; w * h];
    let mut memo = std::collections::HashMap::<(u8, u8, u8), u8>::new();
    for (i, px) in rgba.as_chunks::<4>().0.iter().enumerate().take(w * h) {
        let c = (px[0], px[1], px[2]);
        idx[i] = *memo.entry(c).or_insert_with(|| {
            pal.iter()
                .enumerate()
                .min_by_key(|(_, p)| {
                    let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
                    d(p.0, c.0) + d(p.1, c.1) + d(p.2, c.2)
                })
                .map(|(i, _)| i as u8)
                .unwrap_or(0)
        });
    }

    let mut s = String::with_capacity(w * h / 4);
    // P2=1: 0 の画素は背景のまま（ここでは全画素を塗るので影響なし）
    let _ = write!(s, "\x1bP0;1;0q\"1;1;{w};{h}");
    for (i, &(r, g, b)) in pal.iter().enumerate() {
        let pct = |c: u8| (c as u32 * 100 + 127) / 255;
        let _ = write!(s, "#{i};2;{};{};{}", pct(r), pct(g), pct(b));
    }
    let mut used = vec![false; pal.len()];
    for band in (0..h).step_by(6) {
        let rows = (h - band).min(6);
        used.iter_mut().for_each(|u| *u = false);
        for y in band..band + rows {
            for x in 0..w {
                used[idx[y * w + x] as usize] = true;
            }
        }
        let mut first = true;
        for (c, _) in used.iter().enumerate().filter(|(_, u)| **u) {
            if !first {
                s.push('$');
            }
            first = false;
            let _ = write!(s, "#{c}");
            let mut run_ch = 0u8;
            let mut run = 0usize;
            let flush = |s: &mut String, ch: u8, n: usize| {
                if n == 0 {
                    return;
                }
                let chr = (ch + 63) as char;
                if n > 3 {
                    let _ = write!(s, "!{n}{chr}");
                } else {
                    for _ in 0..n {
                        s.push(chr);
                    }
                }
            };
            for x in 0..w {
                let mut bits = 0u8;
                for dy in 0..rows {
                    if idx[(band + dy) * w + x] as usize == c {
                        bits |= 1 << dy;
                    }
                }
                if bits == run_ch {
                    run += 1;
                } else {
                    flush(&mut s, run_ch, run);
                    run_ch = bits;
                    run = 1;
                }
            }
            // 行末の空白は省略できる
            if run_ch != 0 {
                flush(&mut s, run_ch, run);
            }
        }
        s.push('-');
    }
    s.push_str("\x1b\\");
    s.into_bytes()
}

/// DA1（`ESC [ c`）で端末に問い合わせ、属性 4（sixel）があるか調べる。
/// 入力スレッドを起動する前（raw モードで）に呼ぶこと。
#[cfg(unix)]
pub fn terminal_supports_sixel() -> bool {
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;

    let Ok(mut tty) = std::fs::OpenOptions::new().read(true).write(true).open("/dev/tty") else {
        return false;
    };
    if ratatui::crossterm::terminal::enable_raw_mode().is_err() {
        return false;
    }
    let mut resp = Vec::new();
    if tty.write_all(b"\x1b[c").and_then(|_| tty.flush()).is_ok() {
        let fd = tty.as_raw_fd();
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(300);
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                break;
            }
            let mut pfd = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            // SAFETY: pfd は有効な pollfd 1つ
            let n = unsafe { libc::poll(&mut pfd, 1, left.as_millis() as libc::c_int) };
            if n <= 0 {
                break;
            }
            let mut buf = [0u8; 64];
            match tty.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(k) => resp.extend_from_slice(&buf[..k]),
            }
            if resp.contains(&b'c') {
                break;
            }
        }
    }
    let _ = ratatui::crossterm::terminal::disable_raw_mode();
    parse_da1(&resp)
}

#[cfg(not(unix))]
pub fn terminal_supports_sixel() -> bool {
    false
}

fn parse_da1(resp: &[u8]) -> bool {
    let s = String::from_utf8_lossy(resp);
    let Some(start) = s.find("\x1b[?") else { return false };
    let Some(end) = s[start..].find('c') else { return false };
    s[start + 3..start + end].split(';').any(|p| p == "4")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn da1() {
        assert!(parse_da1(b"\x1b[?62;4;22c"));
        assert!(!parse_da1(b"\x1b[?62;22c"));
        assert!(!parse_da1(b""));
    }

    #[test]
    fn encodes_small_image() {
        // 2x7 の画像: 白と黒
        let mut px = Vec::new();
        for y in 0..7 {
            for _x in 0..2 {
                let v = if y % 2 == 0 { 0 } else { 255 };
                px.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let out = String::from_utf8(encode(&px, 2, 7)).unwrap();
        assert!(out.starts_with("\x1bP") && out.ends_with("\x1b\\"));
        assert!(out.contains("\"1;1;2;7"));
        assert_eq!(out.matches('-').count(), 2); // 6行 + 1行 の2バンド
    }

    /// 最小限の sixel デコーダ（テスト用）: パレット番号の画素列を返す
    fn decode(data: &[u8], w: usize, h: usize) -> Vec<u8> {
        let s = String::from_utf8_lossy(data);
        let body = &s[s.find('q').unwrap() + 1..s.rfind("\x1b\\").unwrap()];
        let mut out = vec![255u8; w * h];
        let (mut x, mut band, mut color) = (0usize, 0usize, 0u8);
        let b = body.as_bytes();
        let mut i = 0;
        let num = |i: &mut usize| {
            let st = *i;
            while *i < b.len() && b[*i].is_ascii_digit() {
                *i += 1;
            }
            body[st..*i].parse::<usize>().unwrap_or(0)
        };
        while i < b.len() {
            match b[i] {
                b'"' => {
                    i += 1;
                    for _ in 0..4 {
                        num(&mut i);
                        if i < b.len() && b[i] == b';' {
                            i += 1;
                        }
                    }
                }
                b'#' => {
                    i += 1;
                    color = num(&mut i) as u8;
                    if i < b.len() && b[i] == b';' {
                        // 色定義
                        for _ in 0..4 {
                            i += 1;
                            num(&mut i);
                        }
                    }
                }
                b'$' => {
                    x = 0;
                    i += 1;
                }
                b'-' => {
                    x = 0;
                    band += 1;
                    i += 1;
                }
                b'!' => {
                    i += 1;
                    let n = num(&mut i);
                    let bits = b[i] - 63;
                    for _ in 0..n {
                        put(&mut out, w, h, x, band, bits, color);
                        x += 1;
                    }
                    i += 1;
                }
                c @ 63..=126 => {
                    put(&mut out, w, h, x, band, c - 63, color);
                    x += 1;
                    i += 1;
                }
                _ => i += 1,
            }
        }
        out
    }

    fn put(out: &mut [u8], w: usize, h: usize, x: usize, band: usize, bits: u8, color: u8) {
        for dy in 0..6 {
            let y = band * 6 + dy;
            if bits & (1 << dy) != 0 && y < h && x < w {
                out[y * w + x] = color;
            }
        }
    }

    #[test]
    fn round_trip() {
        let pal = palette();
        let (w, h) = (37, 23);
        let mut px = Vec::new();
        let mut expect = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let k = (x * 7 + y * 3 + (x * y) % 5) % pal.len();
                // 塊ができるように
                let k = if x % 9 < 4 { 0 } else { k };
                let (r, g, b) = pal[k];
                px.extend_from_slice(&[r, g, b, 255]);
                expect.push(k as u8);
            }
        }
        let got = decode(&encode(&px, w, h), w, h);
        // 白(0)は行末で省略されることがあるので 255 も白として扱う
        let got: Vec<u8> = got.into_iter().map(|c| if c == 255 { 0 } else { c }).collect();
        assert_eq!(got, expect);
    }
}

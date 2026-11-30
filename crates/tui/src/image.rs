//! 画像表示: core の SVG → resvg でラスタライズ →
//! - sixel 対応端末: 自前で sixel にエンコードし、ratatui の描画後に譜面領域へ直接書き込む
//! - それ以外: timg で文字ブロック（quarter / half）に変換して ratatui の Text として描く
//!
//! `TAP_RHYTHM_IMAGE=sixel|quarter|half` で強制できる（既定は DA1 問い合わせで自動判定）。

use std::io::Write;
use std::path::PathBuf;
use std::process::Command;

use ansi_to_tui::IntoText;
use anyhow::{Context, Result};
use ratatui::layout::Rect;
use ratatui::text::Text;
use resvg::{tiny_skia, usvg};
use rhythm_core::eval::EvalResult;
use rhythm_core::model::Score;
use rhythm_core::render::svg::{best_measures_per_system, render_svg, svg_size, SvgOptions, SP};

use crate::sixel;

static BRAVURA: &[u8] = include_bytes!("../../../assets/Bravura.otf");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Sixel,
    /// timg の文字ブロック（'q' = quarter, 'h' = half）
    Blocks(char),
    None,
}

impl Protocol {
    /// 環境変数 → DA1 問い合わせ → timg の有無 の順に決める。入力スレッド起動前に呼ぶこと
    pub fn detect() -> Self {
        let timg = || Command::new("timg").arg("--version").output().is_ok_and(|o| o.status.success());
        match std::env::var("TAP_RHYTHM_IMAGE").as_deref() {
            Ok("sixel") | Ok("s") => return Protocol::Sixel,
            Ok("half") | Ok("h") => return if timg() { Protocol::Blocks('h') } else { Protocol::None },
            Ok("quarter") | Ok("q") => return if timg() { Protocol::Blocks('q') } else { Protocol::None },
            Ok("none") => return Protocol::None,
            _ => {}
        }
        if sixel::terminal_supports_sixel() {
            Protocol::Sixel
        } else if timg() {
            Protocol::Blocks('q')
        } else {
            Protocol::None
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Protocol::Sixel => "sixel",
            Protocol::Blocks('h') => "half-block",
            Protocol::Blocks(_) => "quarter-block",
            Protocol::None => "なし",
        }
    }
}

/// (SVG, 幅, 高さ)。sixel ではピクセル、文字ブロックではセル数
type Key = (String, u32, u32);

/// sixel 表示で、譜線間隔（staff space）を1セルの高さの何倍までにするか
const MAX_SP_PER_CELL: f64 = 0.5;

pub struct ImageCache {
    pub protocol: Protocol,
    opts: usvg::Options<'static>,
    tmp: PathBuf,
    /// 1セルのピクセルサイズ
    cell_px: (u16, u16),
    // 文字ブロック用
    blocks: Option<(Key, Option<Text<'static>>)>,
    // sixel 用: 今回の描画で要求された画像 / 端末に出ている画像 / エンコード済み
    pending: Option<(Key, Rect)>,
    emitted: Option<(Key, Rect)>,
    sixel_cache: Option<(Key, Rect, Vec<u8>)>,
}

impl ImageCache {
    pub fn new(protocol: Protocol) -> Self {
        let mut opts = usvg::Options::default();
        opts.fontdb_mut().load_font_data(BRAVURA.to_vec());
        let tmp = std::env::temp_dir().join(format!("tap_rhythm_{}.png", std::process::id()));
        let mut c = ImageCache {
            protocol,
            opts,
            tmp,
            cell_px: (10, 20),
            blocks: None,
            pending: None,
            emitted: None,
            sixel_cache: None,
        };
        c.update_cell_size();
        c
    }

    pub fn available(&self) -> bool {
        self.protocol != Protocol::None
    }

    /// 端末のピクセルサイズからセルの大きさを求める（取れなければ 10x20 と仮定）
    pub fn update_cell_size(&mut self) {
        if let Ok(ws) = ratatui::crossterm::terminal::window_size()
            && ws.width > 0 && ws.height > 0 && ws.columns > 0 && ws.rows > 0 {
                self.cell_px = ((ws.width / ws.columns).max(1), (ws.height / ws.rows).max(1));
            }
    }

    /// 端末に出ている sixel を忘れる（全画面クリア後・リサイズ時）
    pub fn invalidate(&mut self) {
        self.emitted = None;
        self.update_cell_size();
    }

    fn aspect(&self, cols: u16, rows: u16) -> f64 {
        match self.protocol {
            Protocol::Sixel => {
                (cols as f64 * self.cell_px.0 as f64) / (rows.max(1) as f64 * self.cell_px.1 as f64)
            }
            // 端末の1セルはおよそ 1:2
            _ => cols as f64 / (rows.max(1) as f64 * 2.0),
        }
    }

    pub fn svg_for(score: &Score, fb: Option<&EvalResult>, aspect: f64) -> (String, f64, f64) {
        let per = best_measures_per_system(score, aspect);
        render_svg(score, &SvgOptions { measures_per_system: per, feedback: fb, background: true })
    }

    /// SVG を (px_w, px_h) の白い画像の中央にフィットさせて描く
    fn raster(&self, svg: &str, px_w: u32, px_h: u32) -> Result<tiny_skia::Pixmap> {
        let tree = usvg::Tree::from_str(svg, &self.opts).context("parse svg")?;
        let size = tree.size();
        let scale = (px_w as f32 / size.width()).min(px_h as f32 / size.height());
        let dx = (px_w as f32 - size.width() * scale) / 2.0;
        let dy = (px_h as f32 - size.height() * scale) / 2.0;
        let mut pix = tiny_skia::Pixmap::new(px_w.max(1), px_h.max(1)).context("pixmap")?;
        pix.fill(tiny_skia::Color::WHITE);
        resvg::render(&tree, tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, dx, dy), &mut pix.as_mut());
        Ok(pix)
    }

    pub fn png(&self, svg: &str, w: f64, h: f64, px_w: u32) -> Result<Vec<u8>> {
        let px_h = (px_w as f64 * h / w).ceil() as u32;
        self.raster(svg, px_w, px_h)?.encode_png().context("encode png")
    }

    /// 描画中に呼ぶ。文字ブロックならその Text を返す。sixel なら領域を予約して空の Text を返す
    /// （実際の出力は描画後の [`Self::flush`]）。表示できなければ None。
    pub fn show(&mut self, score: &Score, fb: Option<&EvalResult>, area: Rect) -> Option<Text<'static>> {
        let (cols, rows) = (area.width, area.height);
        if cols < 4 || rows < 2 {
            return None;
        }
        match self.protocol {
            Protocol::None => None,
            Protocol::Blocks(p) => {
                let (svg, w, h) = Self::svg_for(score, fb, self.aspect(cols, rows));
                let key = (svg, cols as u32, rows as u32);
                if self.blocks.as_ref().map(|b| &b.0) != Some(&key) {
                    let t = self.timg_blocks(&key.0, w, h, cols, rows, p).ok();
                    self.blocks = Some((key.clone(), t));
                }
                self.blocks.as_ref().and_then(|b| b.1.clone())
            }
            Protocol::Sixel => {
                let (cw, ch) = (self.cell_px.0 as f64, self.cell_px.1 as f64);
                let (aw, ah) = (cols as f64 * cw, rows as f64 * ch);
                let user = std::env::var("TAP_RHYTHM_IMAGE_SCALE").ok().and_then(|v| v.parse::<f64>().ok());
                let max_scale = ch * MAX_SP_PER_CELL * user.unwrap_or(1.0) / SP;
                // 上限の大きさで収まる中では、1段に多くの小節を並べる
                let mut best = (1, 0.0f64);
                for per in 1..=score.measures.len().max(1) {
                    let (w, h) = svg_size(score, per);
                    let sc = (aw / w).min(ah / h).min(max_scale);
                    if sc >= best.1 * 0.99 {
                        best = (per, sc);
                    }
                }
                let (per, sc) = best;
                let (svg, w, h) =
                    render_svg(score, &SvgOptions { measures_per_system: per, feedback: fb, background: true });
                let px_w = (w * sc).ceil().min(aw) as u32;
                // 下のセルにはみ出してスクロールしないよう、高さは6の倍数で領域内に収める
                let px_h = (((h * sc).ceil() as u32).div_ceil(6) * 6).min(ah as u32 / 6 * 6);
                let used_cols = (px_w as f64 / cw).ceil() as u16;
                let used_rows = (px_h as f64 / ch).ceil() as u16;
                let rect = Rect {
                    x: area.x + cols.saturating_sub(used_cols) / 2,
                    y: area.y,
                    width: used_cols.min(cols),
                    height: used_rows.min(rows),
                };
                self.pending = Some(((svg, px_w, px_h), rect));
                Some(Text::default())
            }
        }
    }

    /// 描画後、前回出した sixel を消す必要があるか（画像の場所が変わった・画像をやめた）
    pub fn needs_clear(&self) -> bool {
        match (&self.emitted, &self.pending) {
            // 場所か大きさが変わったら、前の画像がはみ出して残る
            (Some((k0, r0)), Some((k1, r1))) => r0 != r1 || (k0.1, k0.2) != (k1.1, k1.2),
            (Some(_), None) => true,
            _ => false,
        }
    }

    /// 描画後に呼ぶ。予約された sixel を必要なら書き出す
    pub fn flush(&mut self, out: &mut impl Write) -> Result<()> {
        let Some((key, rect)) = self.pending.take() else {
            self.emitted = None;
            return Ok(());
        };
        if self.emitted.as_ref() == Some(&(key.clone(), rect)) {
            return Ok(());
        }
        let cached = matches!(&self.sixel_cache, Some((k, r, _)) if *k == key && *r == rect);
        if !cached {
            let (px_w, px_h) = (key.1, key.2);
            let pix = self.raster(&key.0, px_w, px_h)?;
            let data = sixel::encode(pix.data(), px_w as usize, px_h as usize);
            self.sixel_cache = Some((key.clone(), rect, data));
        }
        let data = &self.sixel_cache.as_ref().unwrap().2;
        write!(out, "\x1b7\x1b[{};{}H", rect.y + 1, rect.x + 1)?;
        out.write_all(data)?;
        write!(out, "\x1b8")?;
        out.flush()?;
        self.emitted = Some((key, rect));
        Ok(())
    }

    fn timg_blocks(&self, svg: &str, w: f64, h: f64, cols: u16, rows: u16, p: char) -> Result<Text<'static>> {
        let png = self.png(svg, w, h, (cols as u32 * 10).clamp(400, 2400))?;
        std::fs::write(&self.tmp, png)?;
        let out = Command::new("timg")
            .arg(format!("-g{cols}x{rows}"))
            .arg(format!("-p{p}"))
            .arg("-U")
            .arg(&self.tmp)
            .output()
            .context("run timg")?;
        anyhow::ensure!(out.status.success(), "timg failed: {}", String::from_utf8_lossy(&out.stderr));
        Ok(strip_non_sgr(&out.stdout).into_text()?)
    }
}

impl Drop for ImageCache {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.tmp);
    }
}

/// CSI ... m（色指定）以外のエスケープシーケンスを除く
fn strip_non_sgr(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == 0x1b && i + 1 < b.len() && b[i + 1] == b'[' {
            let mut j = i + 2;
            while j < b.len() && !(0x40..=0x7e).contains(&b[j]) {
                j += 1;
            }
            if j < b.len() && b[j] == b'm' {
                out.extend_from_slice(&b[i..=j]);
            }
            i = j + 1;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

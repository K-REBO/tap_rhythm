mod app;
mod image;
mod sixel;
mod view;

use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::Result;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

use app::{App, Screen, ViewMode};
use image::{ImageCache, Protocol};

struct Args {
    level: Option<u32>,
    seed: Option<u64>,
    view: ViewMode,
    no_save: bool,
    /// 譜面を PNG/SVG に書き出して終了（確認用）
    dump: Option<String>,
}

fn parse_args() -> Result<Args> {
    let mut a = Args { level: None, seed: None, view: ViewMode::Notation, no_save: false, dump: None };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--level" | "-l" => a.level = Some(it.next().unwrap_or_default().parse()?),
            "--seed" | "-s" => a.seed = Some(it.next().unwrap_or_default().parse()?),
            "--view" | "-v" => {
                a.view = match it.next().as_deref() {
                    Some("grid") => ViewMode::Grid,
                    Some("image") => ViewMode::Image,
                    _ => ViewMode::Notation,
                }
            }
            "--no-save" => a.no_save = true,
            "--dump" => a.dump = it.next(),
            "-h" | "--help" => {
                println!(
                    "tap-rhythm [--level N] [--seed N] [--view notation|grid|image] [--no-save]\n\n\
                     楽譜のリズムを読んで、キーを叩いて練習します。"
                );
                std::process::exit(0);
            }
            other => anyhow::bail!("unknown argument: {other}"),
        }
    }
    Ok(a)
}

fn main() -> Result<()> {
    let args = parse_args()?;
    if let Some(path) = &args.dump {
        return dump(&args, path);
    }
    let save_path = (!args.no_save)
        .then(|| directories::ProjectDirs::from("", "", "tap_rhythm"))
        .flatten()
        .map(|d| d.data_dir().join("progress.json"));
    // sixel の問い合わせは入力スレッドより前に行う（応答を横取りされないように）
    let mut images = ImageCache::new(Protocol::detect());
    let image_ok = images.available();
    let view = if args.view == ViewMode::Image && !image_ok { ViewMode::Notation } else { args.view };
    let mut app = App::new(save_path, args.level, args.seed, view, image_ok);
    app.image_protocol = images.protocol.label();

    // 打鍵時刻は描画と独立したスレッドで記録する
    let (tx, rx) = mpsc::channel::<(Event, Instant)>();
    std::thread::spawn(move || {
        while let Ok(ev) = event::read() {
            if tx.send((ev, Instant::now())).is_err() {
                break;
            }
        }
    });

    let mut terminal = ratatui::init();
    let res = (|| -> Result<()> {
        let mut dirty = true;
        while !app.quit {
            if dirty {
                terminal.draw(|f| view::draw(f, &app, &mut images))?;
                if images.needs_clear() {
                    // 前の sixel 画像の残りを消すため全体を描き直す
                    hard_clear(&mut terminal, &mut images)?;
                    terminal.draw(|f| view::draw(f, &app, &mut images))?;
                }
                images.flush(terminal.backend_mut())?;
                app.after_draw();
                dirty = false;
            }
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok((ev, at)) => {
                    if matches!(ev, Event::Resize(..)) {
                        terminal.autoresize()?;
                        hard_clear(&mut terminal, &mut images)?;
                    }
                    dirty = handle(&mut app, ev, at);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            let before = matches!(app.screen, Screen::Play(_));
            app.tick(Instant::now());
            if before && !matches!(app.screen, Screen::Play(_)) {
                dirty = true;
            }
        }
        Ok(())
    })();
    ratatui::restore();
    res
}

/// 戻り値: 再描画が必要か
fn handle(app: &mut App, ev: Event, at: Instant) -> bool {
    let key = match ev {
        Event::Key(k) if k.kind == KeyEventKind::Press => k,
        Event::Resize(..) => return true,
        _ => return false,
    };
    if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
        app.quit = true;
        return true;
    }
    match &app.screen {
        Screen::Menu { .. } => match key.code {
            KeyCode::Up | KeyCode::Char('k') => app.menu_move(-1),
            KeyCode::Down | KeyCode::Char('j') => app.menu_move(1),
            KeyCode::Enter | KeyCode::Char(' ') => app.menu_select(),
            KeyCode::Tab => app.toggle_view(),
            KeyCode::Char('q') | KeyCode::Esc => app.quit = true,
            _ => {}
        },
        Screen::Play(_) => match key.code {
            KeyCode::Char(' ') | KeyCode::Char('f') | KeyCode::Char('j') | KeyCode::Char('d') | KeyCode::Char('k') => {
                app.tap(at);
            }
            KeyCode::Enter => app.finish(),
            KeyCode::Backspace => app.retry(),
            KeyCode::Tab => app.toggle_view(),
            KeyCode::Esc => app.back_to_menu(),
            _ => return false,
        },
        Screen::Result(..) => match key.code {
            KeyCode::Enter | KeyCode::Char('n') => app.next(),
            KeyCode::Char('r') => app.retry(),
            KeyCode::Tab => app.toggle_view(),
            KeyCode::Esc => app.back_to_menu(),
            KeyCode::Char('q') => app.quit = true,
            _ => return false,
        },
    }
    true
}

/// 譜面（と、少しズラした疑似タップの評価）を書き出す
fn dump(args: &Args, path: &str) -> Result<()> {
    use rhythm_core::{eval::evaluate, generate::generate, levels::level};
    let l = level(args.level.unwrap_or(1)).ok_or_else(|| anyhow::anyhow!("no such level"))?;
    let score = generate(&l, args.seed.unwrap_or(1));
    let p = score.onset_quarters();
    let taps: Vec<f64> =
        p.iter().enumerate().map(|(i, x)| 500.0 + 500.0 * x + [0.0, 30.0, -15.0, 70.0][i % 4]).collect();
    // 抜けと余分なタップも1つずつ混ぜる
    let mut taps = taps;
    if taps.len() > 5 {
        taps.remove(2);
        let extra = (taps[3] + taps[4]) / 2.0;
        taps.insert(4, extra);
    }
    let fb = evaluate(&p, &taps);
    let (svg, w, h) = ImageCache::svg_for(&score, fb.as_ref(), 2.0);
    if path.ends_with(".svg") {
        std::fs::write(path, svg)?;
    } else {
        std::fs::write(path, ImageCache::new(Protocol::None).png(&svg, w, h, 1600)?)?;
    }
    Ok(())
}

/// 画面全体を消して、次の描画で全セルを書き直させる。
///
/// `Terminal::clear()` はカーソル位置を端末に問い合わせるが、入力スレッドが
/// `event::read()` で待っている間は応答を受け取れずタイムアウトする。そのため
/// 消去シーケンスを直接送り、空のフレームを描いて ratatui の差分バッファを空に揃える。
fn hard_clear(terminal: &mut ratatui::DefaultTerminal, images: &mut ImageCache) -> Result<()> {
    use ratatui::crossterm::{execute, terminal::{Clear, ClearType}};
    execute!(terminal.backend_mut(), Clear(ClearType::All))?;
    terminal.draw(|f| f.render_widget(ratatui::widgets::Clear, f.area()))?;
    images.invalidate();
    Ok(())
}

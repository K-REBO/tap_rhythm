//! 描画。

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Paragraph, Wrap};
use ratatui::Frame;

use rhythm_core::eval::EvalResult;
use rhythm_core::model::Score;
use rhythm_core::render::text::{self, Class, TextOptions, GOOD_PCT};

use crate::app::{App, Exercise, Outcome, Screen, ViewMode};
use crate::image::ImageCache;

pub fn draw(f: &mut Frame, app: &App, images: &mut ImageCache) {
    match &app.screen {
        Screen::Menu { cursor } => draw_menu(f, app, *cursor),
        Screen::Play(ex) => draw_play(f, app, ex, images),
        Screen::Result(ex, out) => draw_result(f, app, ex, out, images),
    }
}

fn style_of(c: Class) -> Style {
    match c {
        Class::Plain => Style::default(),
        Class::Dim => Style::default().fg(Color::DarkGray),
        Class::Accent => Style::default().fg(Color::Cyan),
        Class::Good => Style::default().fg(Color::Green),
        Class::Warn => Style::default().fg(Color::Yellow),
        Class::Bad => Style::default().fg(Color::Red).add_modifier(Modifier::BOLD),
    }
}

fn score_text(score: &Score, view: ViewMode, width: u16, fb: Option<&EvalResult>) -> Text<'static> {
    let lines = text::render(
        score,
        &TextOptions { mode: view.text_mode(), max_width: width.saturating_sub(2) as usize, feedback: fb },
    );
    Text::from(
        lines
            .into_iter()
            .map(|l| Line::from(l.into_iter().map(|s| Span::styled(s.text, style_of(s.class))).collect::<Vec<_>>()))
            .collect::<Vec<_>>(),
    )
}

/// 目標テンポの表示（まだ合格がなければ目標なし）
pub fn target_label(score: &Score, target: Option<f64>) -> String {
    match target {
        Some(t) => tempo_label(score, t),
        None => "なし（まず正確に）".into(),
    }
}

/// 複合拍子なら付点四分基準でテンポを表示
pub fn tempo_label(score: &Score, bpm_q: f64) -> String {
    let compound = score.measures.first().is_some_and(|m| m.ts.is_compound());
    if compound { format!("♩.={:.0}", bpm_q / 1.5) } else { format!("♩={:.0}", bpm_q) }
}

fn header(f: &mut Frame, area: Rect, app: &App, ex: &Exercise) {
    let target = app.progress.target_bpm(&ex.level);
    let st = app.progress.stats(ex.level.id);
    let recent: String = st.recent.iter().map(|&p| if p { '●' } else { '○' }).collect();
    let line = Line::from(vec![
        Span::styled(format!(" Lv{} {} ", ex.level.id, ex.level.name), Style::default().bold().fg(Color::Cyan)),
        Span::raw(format!(" 目標 {}  許容ズレ {:.0}%  ", target_label(&ex.score, target), ex.level.max_err_pct)),
        Span::styled(format!("直近 {recent:<5}"), Style::default().fg(Color::DarkGray)),
        Span::styled(
            match app.view {
                ViewMode::Image => format!("  表示:画像/{} (Tab)", app.image_protocol),
                v => format!("  表示:{} (Tab)", v.label()),
            },
            Style::default().fg(Color::DarkGray),
        ),
    ]);
    f.render_widget(Paragraph::new(line), area);
}

fn draw_score(
    f: &mut Frame,
    area: Rect,
    app: &App,
    ex: &Exercise,
    fb: Option<&EvalResult>,
    images: &mut ImageCache,
) {
    let block = Block::bordered().border_style(Style::default().fg(Color::DarkGray));
    let inner = block.inner(area);
    f.render_widget(block, area);
    if app.view == ViewMode::Image
        && let Some(t) = images.show(&ex.score, fb, inner)
    {
        f.render_widget(Paragraph::new(t), inner);
        return;
    }
    f.render_widget(Paragraph::new(score_text(&ex.score, app.view, inner.width, fb)), inner);
}

fn draw_play(f: &mut Frame, app: &App, ex: &Exercise, images: &mut ImageCache) {
    let [top, body, status, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(8),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(f.area());
    header(f, top, app, ex);
    draw_score(f, body, app, ex, None, images);

    let n = ex.taps.len();
    let total = ex.onsets_q.len();
    let state = if n == 0 {
        Span::styled(" 譜面を読んで、準備ができたら自分のテンポで叩き始めてください", Style::default().fg(Color::Yellow))
    } else {
        Span::styled(format!(" 打鍵 {n} / {total}"), Style::default().fg(Color::Green))
    };
    f.render_widget(Paragraph::new(Line::from(state)), status);
    f.render_widget(
        Paragraph::new(" Space/F/J: 叩く   Enter: 終了   Backspace: やり直し   Tab: 表示切替   Esc: メニュー")
            .style(Style::default().fg(Color::DarkGray)),
        help,
    );
}

fn draw_result(f: &mut Frame, app: &App, ex: &Exercise, out: &Outcome, images: &mut ImageCache) {
    let [top, body, stats, help] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(10),
        Constraint::Length(10),
        Constraint::Length(1),
    ])
    .areas(f.area());
    header(f, top, app, ex);
    draw_score(f, body, app, ex, out.result.as_ref(), images);

    let mut lines: Vec<Line> = Vec::new();
    match (&out.result, &out.judgement) {
        (Some(r), Some(j)) => {
            let verdict = if j.passed {
                Span::styled(" 合格 ", Style::default().bg(Color::Green).fg(Color::Black).bold())
            } else {
                Span::styled(" 不合格 ", Style::default().bg(Color::Red).fg(Color::Black).bold())
            };
            let mut l = vec![verdict, Span::raw("  ")];
            if !j.reasons.is_empty() {
                l.push(Span::styled(j.reasons.join(" / "), Style::default().fg(Color::Red)));
            }
            if let Some(p) = out.promoted {
                l.push(Span::styled(format!("  Lv{p} に昇格！"), Style::default().fg(Color::Yellow).bold()));
            }
            lines.push(Line::from(l));
            let mut tempo = vec![Span::raw(format!(" テンポ      {}  ", tempo_label(&ex.score, r.bpm())))];
            let next = out.next_target_bpm.map(|t| tempo_label(&ex.score, t)).unwrap_or_default();
            match (j.passed, j.tempo_met, j.target_bpm) {
                (true, true, _) => {
                    tempo.push(Span::styled("目標達成！", Style::default().fg(Color::Green).bold()));
                    tempo.push(Span::raw(format!(" 次の目標 {next}")));
                }
                (true, false, None) => tempo.push(Span::raw(format!("このテンポを基準に、次の目標は {next}"))),
                (_, _, Some(t)) => tempo.push(Span::styled(
                    format!("目標 {}（合否には影響しません）", tempo_label(&ex.score, t)),
                    Style::default().fg(Color::DarkGray),
                )),
                _ => {}
            }
            lines.push(Line::from(tempo));
            let ps = app.progress.promotion_status(&ex.level);
            lines.push(Line::from(Span::styled(
                format!(
                    " 昇格条件    正確に合格 {}/{}（直近{}回中）{}  目標テンポ達成 {}",
                    ps.passes,
                    ps.needed,
                    ps.window,
                    if ps.passes >= ps.needed { "✓" } else { "" },
                    if ps.tempo_met { "✓" } else { "まだ" }
                ),
                Style::default().fg(Color::DarkGray),
            )));
            let ms = r.mean_abs_err_pct / 100.0 * r.ms_per_quarter;
            lines.push(Line::from(vec![
                Span::raw(format!(" 平均ズレ    {:.1}%  (≈{:.0}ms)   最大 {:.0}%", r.mean_abs_err_pct, ms, r.max_abs_err_pct)),
                Span::styled(format!("    ※♩1拍に対する割合 / ✓は±{GOOD_PCT:.0}%以内"), Style::default().fg(Color::DarkGray)),
            ]));
            lines.push(Line::from(format!(" 抜け/余分   {} / {}", r.missed, r.extra.len())));
            let drift = if r.drift_pct.abs() < 5.0 {
                "安定".to_string()
            } else if r.drift_pct > 0.0 {
                format!("後半で {:.0}% 遅くなった（もたり）", r.drift_pct)
            } else {
                format!("後半で {:.0}% 速くなった（走り）", -r.drift_pct)
            };
            lines.push(Line::from(format!(" テンポ変化  {drift}")));
            lines.push(Line::from(format!(" 読み始め    {:.1}秒（表示から1小節目の頭まで）", r.start_ms / 1000.0)));
            let legend = if app.view == ViewMode::Image {
                " ● 正確(±5%以内)  ◀12 12%早い  12▶ 12%遅い（♩1拍に対する%）  ✗ 抜け  + 余分なタップ"
            } else {
                " ✓ 正確  ← 早い  → 遅い  ✗ 抜け  ▲ あなたのタップ  ✕ 余分なタップ"
            };
            lines.push(Line::from(Span::styled(legend, Style::default().fg(Color::DarkGray))));
        }
        _ => {
            lines.push(Line::from(Span::styled(
                " タップが少なすぎて評価できませんでした（2回以上必要）",
                Style::default().fg(Color::Red),
            )));
        }
    }
    if let Some(m) = &app.message {
        lines.push(Line::from(Span::styled(format!(" {m}"), Style::default().fg(Color::Red))));
    }
    f.render_widget(Paragraph::new(lines), stats);
    f.render_widget(
        Paragraph::new(" Enter/N: 次の問題   R: 同じ譜面をもう一度   Tab: 表示切替   Esc: メニュー   Q: 終了")
            .style(Style::default().fg(Color::DarkGray)),
        help,
    );
}

fn draw_menu(f: &mut Frame, app: &App, cursor: usize) {
    let [title, list, desc, help] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(app.levels.len() as u16 + 2),
        Constraint::Length(3),
        Constraint::Length(1),
    ])
    .areas(f.area());
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(" tap rhythm ", Style::default().bold().fg(Color::Black).bg(Color::Cyan)),
            Span::raw("  楽譜のリズムを読んで叩く練習"),
        ])),
        title,
    );
    let mut lines = Vec::new();
    for (i, l) in app.levels.iter().enumerate() {
        let st = app.progress.stats(l.id);
        let unlocked = app.is_unlocked(l.id);
        let sel = i == cursor;
        let mark = if sel { "▶ " } else { "  " };
        let lock = if unlocked { "  " } else { "🔒" };
        let mut style = if unlocked { Style::default() } else { Style::default().fg(Color::DarkGray) };
        if sel {
            style = style.add_modifier(Modifier::REVERSED);
        }
        let recent: String = st.recent.iter().map(|&p| if p { '●' } else { '○' }).collect();
        let info = if st.attempts > 0 {
            format!(
                "合格 {:>3}/{:<3} 直近 {:<5}  目標{}  最高♩={:.0}",
                st.passes,
                st.attempts,
                recent,
                app.progress.target_bpm(l).map_or("なし".to_string(), |t| format!("♩={t:.0}")),
                st.best_bpm
            )
        } else {
            String::new()
        };
        lines.push(Line::from(vec![
            Span::styled(format!("{mark}{lock} Lv{:<2} {:<12}", l.id, l.name), style),
            Span::styled(format!("  {info}"), Style::default().fg(Color::DarkGray)),
        ]));
    }
    f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" レベル ")), list);
    let l = &app.levels[cursor];
    let mut d = vec![Line::from(format!(
        " {}  （拍子: {}）",
        l.description,
        l.meters.iter().map(|m| m.label()).collect::<Vec<_>>().join(" ")
    ))];
    if let Some(m) = &app.message {
        d.push(Line::from(Span::styled(format!(" {m}"), Style::default().fg(Color::Yellow))));
    }
    f.render_widget(Paragraph::new(d).wrap(Wrap { trim: false }), desc);
    f.render_widget(
        Paragraph::new(" ↑↓/JK: 選択   Enter: 開始   Tab: 表示切替   Q: 終了").style(Style::default().fg(Color::DarkGray)),
        help,
    );
}

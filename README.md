# tap rhythm

楽譜のリズムを読んで、キーを叩いて答える練習ソフト。core は Rust（UI 非依存）、UI は現在ターミナル版のみ。

```sh
cargo run --release -p rhythm-tui            # メニューから開始
cargo run --release -p rhythm-tui -- --level 7 --view image
```

- Space / F / J で叩く。Enter で終了（しばらく叩かないと自動で終了）
- Tab で表示切替: 記譜（Unicode）/ グリッド（1 e & a）/ 画像（SVG 五線譜）
- 画像は起動時の DA1 問い合わせで sixel 対応を判定し、対応していれば sixel で高精細表示、
  非対応なら timg の文字ブロックで表示。`TAP_RHYTHM_IMAGE=sixel|quarter|half|none` で強制できる
- 成績は `~/.local/share/tap_rhythm/progress.json`。直近5回中4回合格で次のレベルが解放される

## 音なしでの評価方法

メトロノームと同期できないため、タップ時刻 `t` を譜面上の位置 `p`（四分音符単位）に
直線 `t ≈ a + b·p` で当てはめる（Huber 重みのロバスト回帰 + 抜け・余分を許す DP 対応付け）。

- `b` → あなたのテンポ（BPM）。レベルごとに目標テンポがあり、合格するたびに上がる
- 残差 / `b` → 各音のズレ（四分音符1拍に対する %）
- 二次の当てはめ → 後半で走った/もたったか
- `a` → 譜面を表示してから1小節目の頭までの時間（読み始めの速さ）

## 構成

- `crates/core` … モデル（有理数）、レベル定義、譜面生成、評価、成績、テキスト/SVG 描画
- `crates/tui` … ratatui のターミナル UI。sixel は自前エンコード（timg 不要）、文字ブロック表示は `timg` を使う
- `assets/Bravura.otf` … SMuFL フォント（SIL OFL 1.1, `assets/OFL.txt`）

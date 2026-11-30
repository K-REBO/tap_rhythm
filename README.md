# tap rhythm

楽譜のリズムを読んで、キーを叩いて答える練習ソフト。core は Rust（UI 非依存）、UI はターミナル版と web 版（Svelte + wasm）。

## web 版

```sh
cd web
npm install
npm run wasm     # crates/wasm を wasm-pack でビルド（web/src/lib/pkg に出力）
npm run dev      # 開発サーバー
npm run build    # wasm のビルド + dist/ に静的ファイル出力（相対パスなのでどこに置いても動く）
```

- Space / F / J または画面の TAP パッドで叩く（キーの押しっぱなしは無視）
- 打鍵時刻はイベントのタイムスタンプ（`event.timeStamp`）で記録
- 成績はブラウザの localStorage に保存

## ターミナル版

```sh
cargo run --release -p rhythm-tui            # メニューから開始
cargo run --release -p rhythm-tui -- --level 7 --view image
```

- Space / F / J で叩く。Enter で終了（しばらく叩かないと自動で終了）
- Tab で表示切替: 記譜（Unicode）/ グリッド（1 e & a）/ 画像（SVG 五線譜）
- 画像は起動時の DA1 問い合わせで sixel 対応を判定し、対応していれば sixel で高精細表示、
  非対応なら timg の文字ブロックで表示。`TAP_RHYTHM_IMAGE=sixel|quarter|half|none` で強制できる
- 成績は `~/.local/share/tap_rhythm/progress.json`

## 音なしでの評価方法

メトロノームと同期できないため、タップ時刻 `t` を譜面上の位置 `p`（四分音符単位）に
直線 `t ≈ a + b·p` で当てはめる（Huber 重みのロバスト回帰 + 抜け・余分を許す DP 対応付け）。

- `b` → あなたのテンポ（BPM）
- 残差 / `b` → 各音のズレ（四分音符1拍に対する %）
- 二次の当てはめ → 後半で走った/もたったか
- `a` → 譜面を表示してから1小節目の頭までの時間（読み始めの速さ）

## 合否と昇格

- 毎回の合否は**正確さだけ**（抜け・余分なし、平均ズレが許容内）。ゆっくりでも合格
- 目標テンポは自分の実績から: そのレベルで最初に合格したテンポの +5%。達成するとそのテンポの +5% へ
- 昇格: 直近5回中4回合格し、そのうち1回以上目標テンポで合格していること

web 版はスマホではカードを左に払うとやり直し（演奏中も可）、結果画面では右に払うと次の問題。

## 構成

- `crates/core` … モデル（有理数）、レベル定義、譜面生成、評価、成績、テキスト/SVG 描画
- `crates/tui` … ratatui のターミナル UI。sixel は自前エンコード（timg 不要）、文字ブロック表示は `timg` を使う
- `crates/wasm` … core を wasm-bindgen で公開（`Trainer` / `Exercise`）
- `web/` … Vite + Svelte 5 の web UI。楽譜は core の SVG をそのまま使う
- `assets/Bravura.otf` … SMuFL フォント（SIL OFL 1.1, `assets/OFL.txt`）

# mpv-custom-kit

Windows 向けのポータブル `mpv` カスタム構成です。`uosc` ベースの UI カスタマイズ、Anime4K シェーダー、サムネイルプレビュー、タスクバー操作ボタン／ホイール音量調整などをまとめたパッケージを Releases で配布しています。

## インストール方法

1. [Releases](https://github.com/Nqruse52/mpv-custom-kit/releases/latest) から `mpv-custom-kit-v*.zip` をダウンロードします。
2. 好きなフォルダに展開します（ポータブル構成のため、フォルダごと移動しても動作します）。
3. フォルダ内の `mpv.exe` を起動して使用します。

### 任意の設定

- **動画ファイルの関連付け登録**：`mpv-register.bat` を実行します（自動で管理者権限の確認が表示されます）。
- **関連付けの解除**：`mpv-unregister.bat` を実行します。
- **`mpv` / `yt-dlp` の更新**：`updater.bat` を実行します。

## 使い方

- 動画ファイルを `mpv.exe` にドラッグ＆ドロップするか、関連付け後にダブルクリックして再生します。
- スクリーンショットは、ポータブルフォルダ直下の `screenshots/` に保存されます。既定は汎用性が高く高速な **WebP** 形式で、左上メニュー（`Screenshot format`）から **10-bit AVIF（`SVT-AV1`）** へ 1 クリックで切り替え・自動保存できます。
- **Anime4K が ON の状態で `s` キーを押すと**、ウィンドウサイズに依存せず、内蔵の `anime4k_shot`（Vulkan / DirectX 12 自動対応）により字幕・UI なしで **Anime4K 反映済みの 4K 画像** を裏スレッドで高速保存します（YouTube 再生にも対応、mpv 終了時も未完了分を保存し切ってから終了）。
- 初期設定は「単体ループ ON / フォルダ連続再生 OFF」です。`p` キーまたは右側ボタンで切り替えられます。
- マウスカーソルを 3 秒動かさないと UI は自動的に非表示になります。
- **YouTube 高速再生**：YouTube URL を開くと、内蔵の `yt_fast`（`yt_stream_engine`：InnerTube + ローカル 4 並列先読みプロキシ）で高速再生し、再生開始後に裏スレッドで複数字幕・日本語自動翻訳を後付けします。`--ytdl-format`（解像度指定・単体ストリーム）、`--no-video`（音声のみ）、`--script-opts-append=yt_fast-sub=no`（字幕取得スキップ）、`--script-opts-append=yt_fast-enabled=no`（全体無効化）に対応し、非対応動画や他サイトは自動で `yt-dlp` にフォールバックします。

### 主な UI・独自操作

- **左上メニュー**：`Screenshot format` からスクリーンショット形式（WebP / 10-bit AVIF）を切り替え・自動保存
- **シークバー左下ボタン**：最初に戻る / 5 秒戻す / 5 秒進む
- **右側ボタン群**：Anime4K ON/OFF、スクリーンショット、字幕表示切替、最前面固定、ウィンドウサイズ（0.6 倍 / 0.7 倍）、フォルダ連続再生／単体ループ切替
- **画面最下部中央**：再生速度スライダー
- **Windows タスクバーのホバープレビュー**
  - 下部ツールバーに「前へ / 5 秒戻る / 再生・一時停止 / 5 秒進む / 次へ」を表示
  - プレビュー上でマウスホイールを回すと、そのウィンドウの音量を `±2` ずつ調整（複数起動時も個別操作可能）

## ショートカット一覧

### マウス操作

| 操作 | 動作 |
|---|---|
| 左クリック長押し | 押している間 2 倍速再生 |
| 右クリック | 再生 / 一時停止 |
| ダブルクリック | フルスクリーン切り替え |
| ホイールクリック | プレーヤーを閉じる |
| マウスホイール | 音量調整（±2） |
| `Shift` + ホイール | ウィンドウ拡大 / 縮小 |

### 再生・シーク

| キー | 動作 |
|---|---|
| `Space`（短押し） / `k` / `K` | 再生 / 一時停止 |
| `Space`（長押し） | 押している間 2 倍速再生 |
| `Left` / `Right` | 再生中：5 秒戻る / 進む<br>一時停止中：1 コマ戻る / 進む（音声・中央アイコンなし） |
| `3` / `4` | 再生速度 `-0.1` / `+0.1` |
| `Backspace` | 再生速度を `1.0` にリセット |

### 音量

| キー | 動作 |
|---|---|
| `Up` / `Down` | 音量調整（±5） |

### 字幕

| キー | 動作 |
|---|---|
| `e` / `E` | 字幕トラック切り替え |
| `c` / `C` | 字幕の表示 / 非表示切り替え |
| `Ctrl+c` | 字幕背景（半透明黒枠）の ON / OFF 切り替え |

### スクリーンショット・画質・表示

| キー | 動作 |
|---|---|
| `s` | スクリーンショット（映像のみ・字幕なし。Anime4K ON 時はシェーダー反映の 4K 保存） |
| `Ctrl+s` | スクリーンショット（字幕あり） |
| `a` / `u` | Anime4K ON / OFF（Ultra Mode A） |
| `A` / `U` | Anime4K モード順次切り替え（OFF → Mode A → B → C → OFF） |
| `Ctrl+q` | オンライン動画の高画質 / 低画質（360p 以下）切り替え |
| `i` | 再生統計を一時表示 |
| `I` / `v` | 再生統計の表示を固定切り替え |

### プレイリスト・ウィンドウ

| キー | 動作 |
|---|---|
| `<` / `>` | 前 / 次の動画へ移動 |
| `p` / `P` | 単体ループ / フォルダ連続再生の切り替え |
| `L` | プレイリスト全体のループ ON / OFF |
| `t` / `T` | 最前面固定の切り替え |
| `2` | ウィンドウ最小化 |

※ 誤操作防止のため、`[`、`]`、`o`、`O`、`b`、`x`、`X`、`z`、`Z`、`r`、`R` は無効化しています。

## カスタマイズ・編集方法

配布 ZIP を展開した状態では `portable_config/` 配下の設定ファイルやスクリプトをメモ帳などのテキストエディタで編集できます（変更を反映するには `mpv` を再起動してください）。
また、本リポジトリ内では保守しやすさのため次のように分離しており、GitHub Actions（`.github/workflows/release.yml`）が `vendor/` の上に `custom/` を重ねて配布 ZIP の `portable_config/` を組み立てます。

- `custom/config/`：`mpv.conf` / `input.conf` / `script-opts/`
- `custom/scripts/`：自作スクリプト、`uosc/` の改造・追加ファイルのみ（11 ファイル）
- `custom/tools/`：ネイティブ DLL と共通クレート（`yt_stream_engine` / `yt_fast` / `anime4k_shot` / `taskbar_thumbbar`）
- `vendor/`：無改造の外部・公式ファイル（`uosc` 本体、`thumbfast.lua`、フォント、Anime4K シェーダー、ライセンス、更新スクリプト等）

※ `mpv.conf` 末尾の `[default]` 下で `include=~~/local.conf` を読み込むため、個人用の上書き設定は `portable_config/local.conf` に分離できます（ファイルが存在しない場合は無視されます）。

### ショートカットキーの変更（配布版：`portable_config/input.conf` / リポジトリ：`custom/config/input.conf`）

1 行ごとに `キー コマンド` の形式で記述します。無効化したいキーは `ignore` を指定します。

```ini
# 例：上下矢印キーの音量刻みを 5 から 2 に変更
UP add volume 2
DOWN add volume -2

# 例：無効化しているキー（[ や ]）をコメントアウトして戻す
# [ ignore
# ] ignore

# 例：f キーでフルスクリーン切り替えを追加
f cycle fullscreen
```

一部の操作はスクリプト内に直接キーが割り当てられています。変更したい場合は各 `.lua` ファイルを編集してください。

| 対象 | ファイル |
|---|---|
| Space / 左クリック長押しで 2 倍速 | `portable_config/scripts/hold_speed.lua` |
| `p` / `P`（単体ループ / フォルダ連続再生） | `input.conf`（本体は `scripts/autoload_toggle.lua`） |
| `a` / `A` / `u` / `U`（Anime4K 切り替え） | `portable_config/scripts/anime4k_toggle.lua` |

### 基本設定の変更（配布版：`portable_config/mpv.conf` / リポジトリ：`custom/config/mpv.conf`）

| 項目 | 設定例 | 説明 |
|---|---|---|
| 初期ウィンドウサイズ | `window-scale=0.7` | 起動時の倍率（`0.5`〜`1.0` など） |
| 枠なし表示 | `border=no` | `yes` にすると通常のタイトルバー付き |
| 単体ループ | `loop-file=inf` | `no` にすると再生終了後に停止 |
| 初期音量 / 上限 | `volume=70` / `volume-max=150` | 起動時の音量とブースト上限（%） |
| 字幕の初期表示 | `sub-visibility=no` | `yes` にすると起動時から表示 |
| 字幕背景枠 | `sub-border-style=background-box` | `outline-and-shadow` にすると通常の縁取り |
| スクショ保存先 | `screenshot-directory=~~/../screenshots` | 任意のフォルダパスに変更可能 |
| スクショ形式 | `screenshot-format=webp` | 左上メニュー `Screenshot format` から WebP / 10-bit AVIF を切替・自動保存可能 |
| カーソル自動非表示 | `cursor-autohide=3000` | ミリ秒単位（`3000` = 3 秒） |

### UI 設定の変更（配布版：`portable_config/script-opts/` / リポジトリ：`custom/config/script-opts/`）

- **`uosc.conf`**：UI 全体の見た目や動作
  - `timeline_size=35`（シークバーの太さ）
  - `volume_size=28`（音量スライダーの大きさ）
  - `autohide=yes`（`no` にするとカーソル停止時の自動非表示を無効化）
  - `controls=...`（下部コントロールボタンの並び順）
- **`thumbfast.conf`**：シークバー上のサムネイルプレビュー設定
- **`stats.conf`**：`i` / `v` キーで表示される再生統計の見た目
- **`anime4k_shot.json`**：メニューから形式を切り替えると自動生成され、画質（`webp_quality` / `avif_crf`）や圧縮レベル（`webp_compression` / `avif_preset`）を細かく調整可能

### 機能の有効・無効切り替え（配布版：`portable_config/scripts/` / リポジトリ：`custom/scripts/`）

不要なスクリプトは、ファイルを削除するか拡張子を `.lua.disabled` に変更すると無効化できます。

- **YouTube 高速再生（`yt_fast`）を無効にして常に `yt-dlp` を使う場合**：`portable_config/scripts/yt_fast/` フォルダごと別の場所へ移動するか削除します（一時的な無効化は `--script-opts-append=yt_fast-enabled=no`）。
- **タスクバーボタン・ホイール音量調整を無効にする場合**：`portable_config/scripts/taskbar_thumbbar/` フォルダごと別の場所へ移動するか削除します。
- **Anime4K 4K スクリーンショット（`anime4k_shot`）を無効にする場合**：`portable_config/scripts/anime4k_shot/` フォルダを移動または削除し、`input.conf` の `s` を `screenshot video` へ戻します。
- **任意機能（既定はキー未割り当て）**：`right_click_action.lua`（未読み込み時の右クリック貼り付け再生）と `playlist_panel.lua`（右側サムネイル付きプレイリストパネル）を同梱しています。使いたい場合は `input.conf`（または `local.conf` 構成の個人設定）で `script-binding right_click_action/right-click-action` / `script-binding playlist_panel/toggle` を割り当ててください。

## ライセンス

- 本リポジトリのオリジナル設定・カスタムスクリプト・改変箇所は [MIT License](vendor/root/LICENSE) の下で提供されます。
- 同梱しているサードパーティコンポーネント（`uosc`、`thumbfast`、`Anime4K`、`mpv-winbuild` の `updater.ps1`、および Release zip に同梱される `mpv` / `yt-dlp`）のライセンス表記・全文は [THIRD_PARTY_LICENSES.txt](vendor/root/THIRD_PARTY_LICENSES.txt) と `vendor/root/licenses/` を参照してください。

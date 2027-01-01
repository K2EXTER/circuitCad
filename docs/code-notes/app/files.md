# app: ファイルごとの一覧(CLAUDE.md の地図の元の文)

(`docs/code-notes/app.md` の目次から分けた。内容は元のまま)

## ファイル一覧(app、schematic/、board_editor/)

(CLAUDE.md の地図から移した、ファイルごとの詳しい一覧。CLAUDE.md には1行ずつの要約だけ残してある)
| ファイル | 内容 |
|---|---|
| `main.rs` | `App`・ウィンドウ・メニュー |
| `style/` | 見た目の表 (`mod.rs` トークンと読み直し・`sheet.rs` 読み取りと書き戻し・`dom.rs` 範囲の印・`inspect.rs` 調査の窓・`text.rs` 文言の変更・`aids.rs` 余白とコントラスト)。`dev-catalog.md` |
| `canvas_theme.rs` | 回路図のキャンバスの色の役の表 (`Role`・`ROLES`)、暗い地 `DARK` と紙 `PAPER`、使う人の色 `build`、書き出しの紙 `with_paper`、コントラスト `hard_to_see` |
| `actions.rs` / `app_actions.rs` | 操作の表 `ACTIONS` (名前・キー・説明) と Ctrl+K のパレット (`show`・`rows`) / 窓全体のキー `global_keys`、パレットの中身 `palette_entries`、実行 `run_act` |
| `prefs.rs` | 設定の保存 (`settings.json`)。数字は範囲の外なら既定に戻す。ホイールの拡大の速さと向きは全体の `zoom_scroll` (回路図・基板・3D・波形が使う) |
| `settings_window.rs` | 「設定 → 設定…」の窓。タブは 表示 (言語・画面の大きさ・ヒント・豆知識・アイコン・線の縁) / 操作 (ホイールの速さと向き・連動・シミュレーション設定…) / ファイル (自動保存の間隔・起動したとき前回のファイルを開き直すか・図枠の作者の既定) / 基板 (起動したときのグリッド)。変えるとすぐ効き、すぐ保存する (窓の持つ鍵だけ書く。要件の枠・モデルの zip はファイルのまま)。`apply_prefs` は起動のときも使う。作者の既定は図枠の窓を開いたとき、作者が空なら入る。`--settings look\|input\|files\|board` で開ける |
| `icons.rs` | ツールのアイコンと「アイコン+文字/アイコンのみ」切替 |
| `toolbar.rs` | メニューの行の右の道具の列: 保存・元に戻す・やり直し (絵だけ)・全体・右端の ▶ 計算 (F5 と同じ、最後に動かした解析)。描く道具は左のパネルに残す (役割: 上 = 全体に対する操作、左 = 置く物といじる物。`docs/ui-comparison.md` 7.) |
| `args/` / `files.rs` / `autosave.rs` / `session.rs` / `screenshot.rs` / `startup.rs` / `tips.rs` | 起動引数 / 保存・読込・未保存の確認 / 自動保存と復旧(1分ごと) / 前回のファイルとタブを開き直す (Z10) / 画面保存 / クラッシュログ・フォント / 豆知識 `TIPS` |
| `tests/` | 統合テスト `flow.rs` と、サンプル回路の生成 `examples/` の `write_*` (`--ignored` で実行) |
| `plot.rs` | 波形描画 (`scale_bar`・`draw_group`・測定カーソル)。`plot/xy.rs` は平面の図 (`draw_xy`: ナイキスト・ニコルス・根軌跡。`docs/code-notes/app/schematic.md`) |
| `logic_plot.rs` | 過渡解析のデジタル表示 (High/Low の帯・バスの値。`docs/code-notes/app/analysis.md` の「デジタル表示」) |
| `part_form/` | 部品作成フォーム (`parse` 入力→`PartDef` / `kind` 種類 / `tabs` 各タブ / `chip` チップ部品 / `template` 充電IC / `step3d` STEPの3Dの形 / `preview` / `checklist` / `datasheet_view` データシート(PDF)の窓 / `graph_reader` グラフから点を読む小窓 (1 点ずつ・「曲線をたどる」で 1 本まるごと。`docs/datasheet-viewer-design.md` の段階7) / `mosfet` MOSFET のかんたん作成 (表の typ → `part_lib::fit` → ずれの表 `fit_table`。段階8)) |
| `glossary.rs` | 用語集・索引 (「学ぶ」→「用語集・索引…」、`--glossary [語]`)。`TERMS` に語(名前・読み・別名・説明。回路の言葉とソフトの言葉)を足す。どのレッスンに出るかは、レッスンの本文から自動で探す(手で対応表は書かない)。レッスンの窓の「このレッスンの用語」にも使う |
| `learn/`(`mod.rs` 記録・型・進み具合の計算 / `paths.rs` 各パスの段階と項目 / `window.rs` 窓・樹形図・ウェルカムカード / `color_code.rs` 抵抗の色を読む練習の窓 (問題 `Question`・間違いの種類 `Verdict`。絵の帯の位置は 3D と同じ `band_places`。`--color-practice`) / `tests.rs`) / `measure_guide.rs` / `bench_guide.rs` / `power_on_guide.rs` / `breadboard/` / `bench_tab.rs` / `help.rs` / `project.rs` | 学習パス(直線と樹形図。ウェルカムカードも) / 学習パス最後の「組み立てて測る」の窓 / 実機の作業のチェックリスト窓(はんだ付け・ブートローダ。`Kind::Hands`) / 最初の電源投入のガイド(電流制限の値・正常な電流・測った電流の判定。中身は実機のタブにも埋め込む) / 試作のタブ(`Mode::Proto`、ブレッドボード、`app/breadboard.md`) / 実機のタブ(`Mode::Bench`、`app/bench-tab.md`) / 操作ガイド窓 (操作の説明はここに足す) / `.ccproj` |
| `samples.rs` | 「ファイル → サンプル回路を開く」の一覧 (`docs/examples` を埋め込む) |
| `source_form.rs` | 電源値フォーム |
| `xcheck.rs` / `xcheck_tran.rs` / `xcheck_ac.rs` | 開発用: ngspice との検算 (`--xcheck`) |

エディタは1つの型を複数ファイルの `impl` に分割している (子モジュールから親の非公開フィールドが見える)。型・フィールドは各 `mod.rs`。

### `schematic/` (`SchEditor`) — ファイル一覧: `docs/code-notes/app.md`
`mod.rs` 型 / `canvas.rs`・`draw.rs`(図の文字の 3 段 `Tier`)・`interact.rs`・`symbols.rs` 描画と操作 / `vscale.rs` 電圧の色の段・凡例・基準のネット・古い結果を薄く・再計算の帯 / `acts.rs` 操作の表の回路図の分 (`run_act`・`why_not`・W・N・Ctrl+A・ERC) / `panel/`(`mod.rs` タブ・ツール・ERC・フォーム / `parts.rs` 部品一覧とライブラリの木 / `properties.rs` 選択部品の設定と右クリックの窓)・`analysis_panel.rs`・`hint.rs` 左パネル / `edit.rs`・`stretch.rs` 部品を動かすと配線が付いてくる・`erc_skip.rs` 描きかけの範囲をERC対象外に・`net_hints.rs` ネットの電流・差動ペアの指定・`sch-core/noconnect.rs` 意図して未接続のピンの印 (NC)・`selfheat.rs`・`selfheat_tran.rs` 自己発熱と温度の時間変化の窓・`requirements.rs` 設計の要件の表の窓・`snippet.rs` 選択を保存して再利用・`sheets_ui.rs` シートのタブ(複数シートの中身は `sch-core/sheets.rs`)・`crossref.rs` シートをまたぐ相互参照 (ラベルの下の「→ 電源」・ポートの「← 親」、クリックでそのシートへ)・`clipboard.rs` コピー&貼り付け・`history.rs`・`file.rs`・`library.rs` / `quick.rs` クイック追加 / `lessons/`(`mod.rs`=型と窓、`conditions.rs`=手順の自動チェック、`basics/devices/analog/supply/models/signals/debug.rs`=レッスンのデータ)・`challenge/`(`mod.rs`=型、`basic.rs`/`power.rs`=データ、`judge.rs`=判定、`window.rs`)・`wizard.rs` 学習・`filter_place.rs` 値の決め方のアクティブフィルタを回路図に置いて AC で目標と重ねる / `dc.rs`・`tran.rs`・`ac.rs`・`sweep.rs`・`noise.rs`・`wave.rs` 各解析 / `fault.rs`・`param.rs`・`rootlocus.rs` 根軌跡・`variation.rs`・`sensitivity.rs` 感度の実行と表・`psrr.rs` 電源除去比・`troubleshoot.rs` 症状から原因を探す・`repair_practice.rs` 修理の練習 (仮想テスター)・`live_logic.rs` デジタル回路を動かしながら見る (学習のモード、`app/live-logic.md`)・`spec_table.rs`・`bench_data.rs` 実測を波形に重ねる・`battery.rs` 電池の持ち時間 (B2、解析の「確かめる」)・`power_ui.rs`・`settings.rs`

### `board_editor/` (`BoardEditor`)
`mod.rs` 型 / `ribbon.rs` 配線を鎖にして帯の三角形で描く / `padlead.rs` パッドの両端の吸着点と垂直な出入り / `align.rs` 選んだ部品の整列ボタン / `livepath.rs` 自動経路(出発点からカーソルまでの探索) / `lengths.rs` 長さ合わせ(蛇行) / `canvas.rs`・`interact.rs`・`draw.rs`・`panel.rs` / `select.rs`・`route.rs`・`tools.rs` / `view3d/`(`mod.rs`=状態、`window.rs`=窓、`scene.rs`=立体と描画、`camera.rs`、`picture.rs`、`glow.rs`)・`raster3d.rs` 3D / `width.rs` 配線の太さ・電圧降下 / `order.rs` 発注の準備 / `netwindow.rs` ネットをクリックしたときの設定の窓(電流・推奨の線幅・ネットクラス) / `file.rs`・`actions.rs`・`history.rs`・`view.rs` / `acts.rs` 操作の表の基板の分 (`run_act`・`why_not`・Ctrl+A) / `layers.rs` 層 / `pairs.rs` 差動ペア / `shoving.rs` 押しのけ / `tracking.rs` 延長線トラッキング(吸着点からのガイド) / `requirements.rs` 取り込んだ組と距離の点検の表示

## 部品作成フォーム `part_form/` のファイル (CLAUDE.md から移した元の文、2026-12-15)

- `parse` 入力→部品
- `tabs` `kind` `chip` `template` `thru` `diode` 種類ごとの入力
- `pintable` `padtable` `pin_import` ピンとパッド、`hole_read` 穴の図から読んだ穴を「絵で直す」のパッドに
- `symedit` 記号のピン配置をドラッグで
- `symdraw` 記号の絵を自由に描く (線・四角・円・円弧・文字。`sch_core::symbol_art`)
- `step3d`
- `datasheet_view` `pdf_*` データシートの窓
- `graph_reader` グラフから点を読む
- `mosfet` MOSFET を表の値から
- `bjt` トランジスタをグラフの点から
- `darlington` ダーリントン
- `opto` フォトカプラ・フォトダイオード
- `table_fill` その 3 つを電気的特性の表から
- `reg_fill` レギュレータを表から
- `elcap_lineup` 電解コンデンサを型番の一覧の表から
- `coil_lineup` パワーインダクタを同じく
- `emi_form` フェライトビーズ・コモンモードチョークをインピーダンスの曲線 (製品ページの SVG の図) から、ビーズはシリーズの表でまとめて
- `linear` オペアンプ・レギュレータを表の typ から
- `refldo` 電圧基準・SET ピンの LDO を表の typ から
- `buck_form` 降圧 DC-DC を表の typ から
- `logic` ロジック IC を論理式から
- `base_on` 似た部品を元に作る・保存の前に同じ部品を知らせる
- `pkg_dims` 寸法の欄と絵の寸法線・長方形のクアッドと BGA と面実装の 2 列
- `origin` 値の出どころの印と「未確認」を回るボタン
- `keep` 作りかけの部品をファイルに残す・一覧
- `pin_paste` 写した表 (タブ・縦棒・コンマ・空白・1 行 1 セル) をピン表に貼る
- `drawn_model` 描いた等価回路をモデルに (端子・データシートの数字の名前・フォームに入れる)。描く画面は `schematic/model_desk`
- `try_circuit` 作った部品を種類ごとの決まった回路で試す・回路図として開く
- `card` 「部品の点検」の札 (止まる所・注意・できれば確かめること)
- `draft` データシートから下書き (タブや縦横の違う形のパッドは `draft_land`)
- `drawing_pick` 切り出した図の縮尺合わせ
- `checklist` `ratings` 定格の表 (行を足す・消す)
- `trial` `vendor` `zchart` `preview`

## 前の版とくらべる (`version_diff.rs`、2027-01-01、J14)

- 計算: `sch_core::diff::diff(old, new)` と `pcb_core::diff::diff(old, new)` が `Change { refdes, what, old, new }` を返す。`text()` が言葉、`old`・`new` が図の上の場所 (`Mark`)。
- 回路図: 部品は部品番号 (とユニット) で組にし、同じ場所に同じ種類と値で番号だけ違えば「部品番号が変わった」。ネットは名前でなく**ピンの集まり**で組にする (名前のない線の番号は 1 本引くたびに変わるため。共有するピンの多い順に 1 対 1)。組にならなかったネットに移ったピンだけを出す。`electrical()` が回路の変わるもの。
- 基板: 配線は切れ目でなく銅として比べる (`design_spec::spans::uncovered`: 同じ層・同じ太さで同じ直線の上に重なる分を引く)。ネットごとに mm とビアの数。ベタは中身が同じものを先に外し、残りをネットと層で組にする。パッドは部品の中心からの距離の絶対値で比べるので、鏡写しに置き換わったパッドは見分けない。
- 画面: 相手は保存してある版・git (`git log`・`git show` を呼ぶだけ。無ければその旨を出す)・ファイル。複数の基板のプロジェクトは、いま開いている基板と同じ名前のもの。くらべ直すのは `rev` が変わったときと、マウスかキーを離したとき (`rev` は編集の始めに進むため)。色は `CAME`・`GONE`・`CHANGED` (表の銅が赤なので、消した所は赤にしない)。一覧の行は `line`: 印は `Change::sign()`、増減の数字は `amounts` が文から拾う (`amounts_after()` のある変更だけ。「+5V」のようなネット名は読みとばす)。文字の色は `word_colors` で、明るいパネルでは濃くする。全文は塗らない (足した分と消した分が 1 行に入るため)。
- 起動引数 `--compare 前のファイル [board]` (基板のタブは `--drc` などと一緒に)。

## 設計の報告書 (`report/`、2026-12-26、候補 T5)

- `report/mod.rs`: 文書 (`html`: 題名・図枠の版と日付・書き出した日時・ひとこと・目次・節) と窓 (`App::report_window`)。節 `Section { key, title, html, stale, how, verdict, tight }` は、回路図 `schematic/report.rs`・`report_more.rs` と基板 `board_editor/report.rs` の `report_sections` が作る。各関数は `Body` (中身と、まとめに出す言葉 `says`) を返し、計算が失敗したときは `Body::failed` で理由を書く (節を黙って消さない)。
- 最初の節「まとめ」(`summary`) は、文書に入れた節の `verdict` (合否と言葉)・`tight` (限りに対する割合。50 % 以上を 5 つまで) から作る。古い結果は合否に数えない。外した節と、まだ回していない解析の名前も書く。
- 古いかどうか: 解析の結果を入れる所で `mark_made(key)` (`schematic/made.rs`) が、回路のハッシュ (`circuit_key`) と欄の値を控える。見ているシート・図枠・付箋・要件の表は回路に数えない (`signature` は電線の色のためにシートでも変わるので、別にしてある)。別スレッドの解析は、始めたときの回路を控える (`job_made`)。目標と合否の表は行ごとに見て、古い値の行は合否を決めない。
- `schematic/report_more.rs`: 計算の条件・モデルの前提・要件と理由・実測との比べ (スペックの実測・テスターの読み・重ねた波形の差・部品の実物の値) と、表の解析 (自己発熱・予算表・雑音の予算・電池・値の自動合わせ・突入電流・故障の一覧・誤り・漏れ・位相余裕)。位相余裕は 30° 未満を × にする。
- `board_editor/report.rs`: 基板の絵・層の構成と設計ルール・電流と線幅・要件との照らし合わせ・DRC・発注前のチェック・熱の地図。
- `report/chart.rs`: 白い紙の SVG のグラフ (直線・対数の軸、1・2・5 の目盛り、点が多いときは半画素ごとに最大・最小だけ残す)。過渡・AC・効率・検証プラン・SOA が使う。それ以外の解析は、波形の窓をそのまま描いた図形を `shapes_to_svg` で絵にする (`viewer_picture`。暗い地のまま)。
- 回路図は全部のシートを `switch_sheet` で順に描いて戻す。DRC と ERC は書き出すときに点検し直し、画面の一覧は変えない。
- 外から取り込むものは無い (テスト `the_report_of_a_sample_holds_what_was_run_and_nothing_else`)。
- 新しい解析を足したら: 結果を入れる所に `mark_made` を 1 行。表とグラフを自分で書くなら `report_sections` に 1 行と関数、絵でよければ `others` の表と `failure_of` に 1 行。
- まとめて回す (`schematic/batch.rs`): `batch_items` が、この回路に合う解析と一度回した解析を、まだ・古い・済みに分ける。`ORDER` の順に、前のものが終わったら次を始める (`poll_batch`)。過渡解析を使う解析 (SOA・雑音の予算) は、過渡解析のあと。解析を足したら `ORDER` と `start_analysis` に 1 行。
- 報告書の窓 (2026-12-27): 上に題名とひとこと、左の列「① 解析をそろえる」(`batch_boxes`)、右の列「② 入れるもの」(`section_boxes`)、下に保存。2 つの列は画面の高さに合わせて中で動くので、保存のボタンはいつも見える。解析の結果が入ると (`made_count` が進むと) 一覧を作り直す。回路図や基板を直しただけのときは「見直す」。
- AC の画面を共有する解析 (AC・ループゲイン・PSRR・CMRR・極と零) は、別の種類が来たとき、前のものを `ac_kept` に残す (`show_ac`)。報告書には両方が出る。ファイルを開くと `made` と `ac_kept` を空にし、前のファイルの結果は入れない。
- 起動引数 `--report-run` (合う解析を回す。`--report` の前に)、`--report FILE.html` (ほかの引数の解析を回したあとに書いて終わる)、`--report-window`。

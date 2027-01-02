# circuitCad — コードマップ

目的: 回路図 → SPICEシミュレーション → 基板 → ガーバー出力を1本のソフトで。初学者向け(日本語UI、ホバー説明、ヒント、サンプル)。
機能を足すときは「GUI表示 + サンプル + 説明文」までセットで作る。UIの文言は日本語、コード・コメントは英語。

作業前に全ファイルを読まず、下の表で目的のファイルを特定してから読むこと。各ファイルの詳しい説明(数式・しきい値・設計判断・ファイルごとの一覧)は `docs/code-notes/` にある。必要な所だけ読む。

```
cargo test --workspace        # 全テスト (CIと同じ)
python tools/test_changed.py  # 変わったクレートと、それを使うクレートだけ test + clippy (コミット前。--list で選んだ理由)
python tools/test_times.py    # 1件ずつの時間と 2 秒を超えたテスト
python tools/fam.py           # データシートの表から売れ筋のシリーズの読みを作る (make / rows / text / page)
python tools/table.py check   # 1 行 1 型番の表 (films・varistors・ptcs) をデータシートから読み直して点検 (make で書く。レシピ tools/table_recipes)
python tools/getds.py look URL   # データシートの大きさを見る (保存しない)。OK をもらってから get
python tools/land.py 部品 -o x.png   # 部品のパッドにメーカーのランド (寸法から) を重ねた絵
python tools/sync_samples.py  # サンプル (docs/examples) に置いた部品を同梱のライブラリの版にそろえる (--list で見るだけ)
python tools/clean_target.py  # target/ にたまった古いビルドを消す (test_changed.py が最後に自動で。--dry-run で見るだけ、--extra で別の置き場所も)
powershell -File tools/shot.ps1 -AppArgs "docs\examples\x.schjson --proto" -Out x.png   # 画面を 1 枚撮る (-Crop "x,y,w,h" -Scale 2 で一部を拡大、-NoBuild、-AppArgs "A || B" で何枚も、-Join で横に並べる)
cargo clippy --workspace --all-targets   # CIはエラーを禁止 (警告は可)
cargo run -p cli -- script.ccad   # 画面なしで実行 (docs/cli.md)
cargo run -p app              # 起動 (引数で .schjson / .pcbjson / .ccproj を開ける: args/mod.rs apply_args)
```

## クレート (依存: app → pcb-core, sch-core, sim-core, avr-sim, bench-io, part-lib, datasheet / web → sch-core, sim-core, i18n) — 詳細: `docs/code-notes/crates.md`

| クレート | 役割 |
|---|---|
| `sch-core` | 回路図モデル(`Schematic`/`Component`/`Wire`/`Label`/`Kind`)、ネット抽出と ERC `netlist.rs`(指摘は `Problem{message,at,hint,severity}`、hintに原因と直し方)、SPICE出力 `spice.rs`・`ngspice.rs`、階層 `hierarchy.rs`・選んだ部分を子シートに `child_sheet.rs`、設計レビュー `review.rs`、ロジックのレベルの照合 `logic_levels.rs` (表 `logic_levels.json`)、部品の役割 `roles.rs`、複数の基板 `system.rs`、ハーネス `harness.rs`、試作 (`breadboard.rs`・`stripboard/`・`perfboard/`・部品の本体を当てない `rooms.rs`・`mount.rs`・`build_order.rs`)、ファーム (`pindefs.rs`・`firmware.rs`)、記号 `symbol_shapes.rs`・`glyphs.rs`・自分で描いた絵 `symbol_art.rs`、整える `tidy.rs`・記号のピンを役割で並べる `pin_plan.rs`・描いた等価回路を `.subckt` に `model_sheet.rs`・モデルの文を図に `model_read.rs`・引いた線を分ける・重なりをまとめる `wire_join.rs`、電流の点 `flow.rs`、接点 `contact.rs`。ファイルごとの一覧は `docs/code-notes/crates.md` の「ファイルの地図」 |
| `sim-core` | GUI非依存のシミュレータ。`from_schematic.rs` で回路図→`Circuit` |
| `design-spec` | 設計の要件の表の型(`DesignSpec`)。回路図 `Schematic.requirements` と基板 `Board.place_groups`/`keep_apart` が共有 |
| `pcb-core` | 基板モデル `model.rs`、DRC、ラッツネスト、自動配線、Gerber/Excellon/BOM出力 |
| `part-lib` | 部品JSON(`*.part.json`、`examples/` が同梱部品。`build.rs` がフォルダから並べる)、シリーズと型番違いの展開 (`series.rs`・`variants.rs`・使う人のシリーズ `own_series.rs`)、メーカーの表から作る部品 (電解 `elcap.rs`・コイル `coil.rs`・スライドスイッチ `slide.rs`・ツェナー `zener.rs`・ビーズ `bead.rs`・タンタル `tantalum.rs`・セラミック `mlcc.rs`・足つきセラミック `leadcap.rs`・フィルム `film.rs`・PTC `ptc.rs`・ヒューズ `fuse.rs`・バリスタ `varistor.rs`・定電流ダイオード `crd.rs`・リレー `relay.rs`・水晶とセラロック `crystal.rs`・チップの NTC `ntc.rs`・シャント形の電圧基準 `shuntref.rs`・リセット IC `supervisor.rs`・集合抵抗 `rarray.rs`・電気二重層 `edlc.rs`・TVS `tvs.rs`・USB の ESD アレイ `esdarray.rs`・ショットキー `schottky.rs`・600 V の MOSFET `mosfet.rs`・ROHM のデジタルトランジスタ `digitr.rs`・JST のヘッダ `jst.rs`・ピンヘッダと端子台と半固定 `headers.rs`・ソケットやジャックや LCD や電池ホルダー `shop_parts.rs`・当てはめ済みの面実装の売れ筋 `fitfam.rs`・絶縁型 DC-DC `isodcdc.rs`、表から作る部品の登録 `sources.rs` (新しい種類はここに 1 行)、シリーズの家族 `capfamily.rs`、ドラム 1 つのシリーズの共通の形 `drumfam.rs`)、部品の表の最小・最大 `tables.rs`・メーカーのランドの寸法と比べる `lands.rs`、取り込み (KiCad `kicad*.rs` (自由な形のパッド `kicad_pad.rs`)・EasyEDA `easyeda.rs`・LTspice `ltspice*.rs`)、データシートの読みから等価モデル `fit/`(`ccad fit`。読みの点検 `doubts.rs`。フォトリレー・ゲートドライバ・ダーリントン出力のカプラは `optoout.rs`)、条件から部品を選ぶ `choose.rs`(`ccad choose`)・同じ部品を探す `similar.rs`・置いた部品を今の版に `placed.rs`(`ccad libsync`)、手で組む基板の部品の立体とぶつかり `hand_board.rs`、1 ファイルで渡す `bundle.rs`。一覧は `docs/code-notes/part-lib.md` (目次) と `crates.md` の「ファイルの地図」 |
| `datasheet` | データシート(PDF)の表示・検索と読み取り: 丸ごとの下書き `draft.rs`、ピン (`pin_diagram.rs`・`lead_pins.rs`)、ランド (`land.rs`・描かれたパッドから `land_drawn.rs`・4 辺とタブ `land_sides.rs`・`case_land.rs`)・穴の図 `holes.rs`、定格と表 (`absmax.rs`・`spec_table.rs`・`thermal.rs`・低減曲線 `derating.rs`・NTC の抵抗-温度表 `rt_table.rs`・`lineup.rs`・`revision.rs`・`companions.rs`)、グラフ (`graph/` (軸・インク・1 回のクリック `trace.rs`・両端の指定 `between.rs`・合わせる `fit.rs`)・破線 `dashes.rs`・全部の曲線 `curves.rs`・曲線の名前をラベルと引き出し線と矢じりから `curve_names.rs`・格子を取り除く `gridmask.rs`・図を丸ごと読む `plot_curves.rs`・PDF の線と比べて精度を測る `accuracy.rs`・`figures.rs`・`axes.rs`・`pick.rs`・`plot_read.rs`・`svg.rs`・`zf_chart.rs`)、OCR (`ocr.rs`・`glyphs.rs`)、メーカー別 (`murata.rs`・`taiyo.rs`・`tdk.rs`)、コマンドライン `examples/ds.rs`。設計は `docs/datasheet-viewer-design.md`、一覧は `crates.md` の「ファイルの地図」 |
| `avr-sim` | 本物の AVR マイコンの命令 (W5 (b))。simavr (`simavr/`、GPL。写すのは `tools/vendor_simavr.py`) を包み、arduino-cli の ELF を回路と一緒に動かす `Board::advance` (ボードの表 `NANO`・`MEGA`・`TINY85`)。I²C の相手の部品は `c/i2c_parts.c` (SHT3x・EEPROM)・`c/i2c_chips.c` (DAC・ADC・入出力の増設・時計)・`c/i2c_sensors.c` (センサーと 16 本の PWM)、SPI・1 本線・タイミングの部品は `c/pin_parts.c` (回路とのつなぎは `app/breadboard/pin_parts.rs`)。試作のタブの「本物のマイコンの命令で動かす」。`docs/code-notes/avr-sim.md` |
| `bench-io` | 実機とケーブルで話す: シリアルポートの一覧と接続・LAN の SCPI・行から計器の値を読む (N4)。画面は `app/bench_io.rs` (シリアルモニタ・計器から読む)。`docs/code-notes/app/bench-tab.md` |
| `i18n` | 英語の画面。日本語の文を鍵にした表 `en/*.tsv`、`tr` / `trf!` / `tr_dyn`、`tools/i18n.py`(包む・未訳の一覧)。`docs/code-notes/i18n.md` |
| `app` | egui のGUI。回路図エディタ・基板エディタ・波形表示 |
| `web` | ブラウザ版 (B9。学習の部分だけ。`crates/web` で `trunk serve`)。サンプル `samples.rs`・回路図の絵と DC の色 `view.rs`・狭い画面の割り付け `app.rs`。`docs/code-notes/web.md`。フォントは `tools/web_font_subset.py` で絞る |
| `cli` | `ccad`: 画面なしの操作窓口(1行1コマンドのスクリプト。`ccad mcp` で MCP サーバー。`board/` は基板の命令を話題ごとのファイルに分けてある。`docs/cli.md`、`docs/code-notes/cli.md`) |

## sim-core (`crates/sim-core/src`) — 詳細: `docs/code-notes/sim-core.md`(目次。ファイル一覧は `sim-core/files.md`)
- 動作点 `dc/`(build・devices・mna・newton・linalg・digital)/ 過渡 `tran.rs`(`TranRun` で続きから解く・途中で電源を変える)/ `ac.rs` / `noise.rs` / `dcsweep.rs` / `spectrum.rs`(FFT・THD)/ `temperature.rs`
- 回路図→素子 `from_schematic.rs`(新しい部品種別はここ)/ `spice_in.rs` ライブラリ読込 / `spice_flat.rs` ベンダー形式のSPICE文の展開 / `expr.rs` 式の評価 / `netcurrent.rs` ネットごとの電流 / `dc/seq.rs` 記憶つき素子 / `waveform.rs` / `value.rs` / `options.rs` / `par.rs` 並列 / `diagnose.rs` 失敗時の原因
- 解析 (1 ファイル 1 解析): `paramsweep` `montecarlo` `worstcase` `sensitivity` `psrr` `cmrr` `troubleshoot` `loopgain` `polezero` `rootlocus` `impedance` `measure` `stepmetrics` `power` `spec` `ratings` `ripple` `fault` `chain` `coverage` `battery` `tran_ratings` `misuse` `inrush` `budget` `supplynoise` `filterres` `antires` (バイパスコンデンサの反共振) `settle` (落ち着くまで解いて効率と損失・効率の曲線) `supplyplan` (電源の検証プラン) `fra` (スイッチングしたままのループゲイン) `soa` (安全動作領域。データは `sch-core/soa.rs`) `valuefit` (目標から部品の値) `asbuilt` (実測の条件) `adcread` `adcmeasure` `timelog` `poweron` `leakage` (汚れの漏れの点検)。何をするか・画面のファイル・CLI の命令は `docs/code-notes/sim-core/files.md` の「解析の一覧」
- 発熱を入れた過渡解析 (接合部の温度を途中でモデルに戻す) `tran_thermal.rs`
- 過渡の部品の電力・区間の熱と I²t・トランジスタの接合部の温度 `tran_power.rs` (`tran_ratings` の熱の指摘、CLI `tran` の `P(part)`・`V(a,b)`・`window=`)。停電の電源は `waveform.rs` の `DIP(...)`
- 熱: `selfheat.rs` 自己発熱 / `ambient.rs` 周囲の温度を振る(自己発熱込みの最悪ケース)/ `heat_tran.rs` 温度の時間変化 / `zth.rs` 過渡熱抵抗の段(データシートの曲線に当てはめ。本体は `sch-core/zth.rs`、部品の表も使う)
- デジタル回路を動かしながら見る (B8) の動かす部分 `live_logic.rs`(app と web が共有。High/Low の判定 `logic_level.rs`)
- 音: `audio.rs`(波形を WAV に・WAV を電源の波形 `WAV(…)` に。画面は過渡解析の表のタブ「音で聴く」`schematic/audio_ui.rs`)
- 作ったオペアンプ・レギュレータ・電圧基準・SET ピンの LDO・降圧のモデルを試験の回路で測る `model_meas/` (画面は `part_form/measure_model.rs`、値のある PDF のページは `sheet_page.rs`、ロジック IC は `logic/measure.rs`)
- `designcalc.rs` 値の計算(足すときは `schematic/wizard.rs` の `CALCS` と `cli/src/design.rs` の `CALCS` にも)/ `filterdesign.rs` アクティブフィルタの段と部品(回路図に置くのは `schematic/filter_place.rs`)
- `tests_*.rs` は機能別。同梱の部品を置く共通の道具は `test_kit.rs`

## pcb-core (`crates/pcb-core/src`) — 詳細: `docs/code-notes/pcb-core.md`(目次。ファイル一覧は `pcb-core/output.md` の末尾)
- モデル `model.rs`(層は `Side`、`NetClass`、`Rules`)/ フットプリント `footprints.rs` `package.rs` `parts.rs` `polypad.rs`(多角形のパッド。輪郭の表への参照) `land.rs`(寸法表からガルウィングのランド) / 回路図取込 `netlist.rs`・取り込む前の変更の一覧 `changes.rs`
- `drc/`(clearance・connectivity・path・pour・decoupling・thermal・silk・acute・area・slit・patch・geo・穴どうし `holes`・はんだ付け `reflow`・指摘を承知する `accept` …)/ `current.rs` `irdrop.rs` `nettable.rs`(ネットの一覧) `keepout.rs`(禁止領域) `impedance.rs`(式) `layerstack.rs`(層ごとの積層構成の表: 銅の厚さ・ベタ・コアとプリプレグ。インピーダンスと熱の地図が使う) `tline.rs`(伝送線路として扱う長さの点検。遅れと立ち上がり時間の 1/6)`fieldsolve/`(断面の電界ソルバ。4分木のメッシュ `quad.rs`) `diffpair.rs` `requirements.rs`
- 配置: `autoplace/`(order・blocks・ics・finish) `align.rs` `connectors.rs` `orient.rs` `swap.rs` `nudge.rs`(配線後に近くの部品を動かして引き直す)`renumber.rs`(部品番号を位置順に振り直す)`snippet.rs`(配置・配線のスニペット)`replicas.rs`(繰り返し構造の検出)
- 熱: `heat_copper.rs`(ピンにつながった銅から部品の θ を見積もる。回路図に反映で自己発熱へ)`thermal.rs`(基板の熱の地図: 升目の熱伝導と自然対流・放射。画面は `board_editor/thermalmap.rs`。Elmer FEM での検算 `thermal_elmer.rs`・結果 `docs/code-notes/pcb-core/thermal-check.md`)`thermal_emf.rs`(µV を測る 2 本の線の熱起電力。熱の地図の窓)`noisemap.rs`(ノイズの地図: 過渡解析の電流が銅を流れて作る磁界・ベタの鏡像・スリットの回り道。画面 `board_editor/noiseview.rs`)`efield.rs`(その電界: 電圧の変わる銅の電荷・静かなネットへの結合の pF と雑音電流)`case_heat.rs`(閉じたケースに入れたときの中の温度)`surfleak.rs`(汚れの漏れの地図: 表面を汚れの膜として解き、高い電圧の銅からゲートへの漏れと壊れ始める汚れの程度。画面は「基板の地図」の窓のタブ (`board_editor/maps.rs`。熱・磁界・電界・漏れ)、CLI `board leakmap`。守るネットと許せる電流を指定もできる: 計器の入力)`creepage.rs`(沿面距離の点検: 回路図の電圧と置き場所の汚れで IEC 60664-1 の距離と比べる。画面 `board_editor/creepage.rs`、CLI `board creepage`)`advice/`(ノイズと割れの点検: 速い信号の帰り道・保護の位置・水晶の下、端やネジ穴のそばのセラミックコンデンサ・重い部品。画面 `board_editor/advice_ui.rs`、CLI `board advice`)
- 銅・形: `zonefill.rs`(ベタの銅)`copper.rs`(配線後に足す銅)`groundpour.rs`(GNDベタ)`stitch.rs`(ビアの縫い付け)`fiducial.rs`(フィデューシャル)`outline.rs` `shape.rs` `geom.rs` `pinlabels.rs`
- 配線: `autoroute.rs`(混んだ基板で線を譲り合わせる `autoroute/negotiate.rs`) `shove.rs` `ratsnest.rs` `reroute.rs` `merge.rs` `breakout.rs` `bridge.rs` `trunk.rs` `slot.rs` `padentry.rs` `meander.rs` `smooth.rs` `quality.rs`
- 3D・ケース: `shape_script.rs`(本体のひな形を SolidCraft の台本に。`ccad shape`。基板を SolidCraft で開く・絵)`case_shape.rs`(ケースそのものを SolidCraft で)`stack.rs`(複数の基板を 3D で重ねる・ぶつかり・置き方)`body.rs` `model3d.rs` `step.rs` `step_out.rs`(STEP の書き出し。銅とシルクの薄い立体は `step_layers.rs`)`mesh_io.rs`(OBJ の読み書き) `mesh_build.rs`(線・回転体・箱の立体を作る) `body_clash.rs`(部品の立体どうしのぶつかり) `mesh.rs` `case.rs` `dxf.rs` `dxf_in.rs` `case_model.rs`(ケースの STEP を重ねてぶつかりを見る) `dimension.rs`(寸法線) / 絵と図: `svg.rs` `picture.rs`
- 出力: `fab.rs`(発注前チェック)`panel.rs`(面付け: V カット・マウスバイト・捨て板)`silkart.rs`(シルクの QR・バーコード・画像、銅箔の文字)`paste.rs`(はんだペースト: ステンシルの穴・放熱パッドの窓・実装しない部品)`assembly_sheet.rs`(はんだ付けの順・向きの印・印刷用の組み立て表 SVG。B3)`print_check.rs`(原寸の確かめの図: パッドと穴を 1:1 で白地に・50 mm の目盛り。X4)`export.rs` `gerber.rs` `excellon.rs` `assembly.rs` `shops.rs` `gerber_view.rs`
- 修理の練習 `breakage.rs`、文字 `labels.rs`(部品番号をよける。7 か所+力)`strokefont.rs` `silkedit.rs`(シルクの文字・部品番号・線を手で直す。発注先の下限を守る)

## app (`crates/app/src`) — 詳細: `docs/code-notes/app.md`(目次。ファイル一覧は `app/files.md`)
| ファイル | 内容 |
|---|---|
| `main.rs` / `toolbar.rs` / `prefs.rs` / `settings_window.rs` / `icons.rs` | `App`・メニュー / 上の列 (保存・元に戻す・全体・▶ 計算) / 設定の保存 / 設定の窓 / ツールのアイコン |
| `args/` `files.rs` `autosave.rs` `session.rs` `screenshot.rs` `startup.rs` `tips.rs` | 起動引数 / 保存・未保存の確認 / 自動保存と復旧 / 前回のファイルとタブを開き直す / 画面保存 / クラッシュログ・フォント / 豆知識 `TIPS` |
| `plot.rs` `logic_plot.rs` / `part_form/` | 波形描画・デジタル表示 (High/Low の帯とバス) / 部品作成フォーム(`parse` 入力→部品、種類ごとの入力 `tabs` `kind` `chip` `template` `thru` `diode`、ピンとパッド `pintable` `padtable` `pin_import` `symedit` `symdraw` `padedit` `hole_read`、データシートの窓 `datasheet_view` `pdf_*`・グラフ `graph_reader`、表やグラフから作る `mosfet` `bjt` `darlington` `opto` `table_fill` `reg_fill` `linear` `refldo` `buck_form` `logic` `elcap_lineup` `coil_lineup` `emi_form`、似た部品を元に `base_on`、寸法の欄と絵の寸法線 `pkg_dims`、値の出どころの印 `origin`、作りかけを残す `keep`、写した表を貼る `pin_paste`、点検の札 `card`、試す回路 `try_circuit`、描いた等価回路をモデルに `drawn_model`、下書き `draft` `drawing_pick`、定格 `checklist` `ratings`、ほか `step3d` `trial` `vendor` `zchart` `preview`。ファイルごとの説明は `docs/code-notes/app/files.md` の「部品作成フォーム」、詳しくは `app/partform.md`) |
| `corners.rs` | 図形の角を丸める・落とす欄とメニュー (多角形のパッド・シルク・ベタで共有。計算は `pcb-core/shape.rs` の `soften`) |
| `glossary.rs` | 用語集(`TERMS` に語を足す) |
| `notes_ui.rs` | 付箋 (レビューのコメント、U6): 図の上の番号の印と一覧・返事・解決済みの窓。回路図と基板が共有 (`design_spec::Note`) |
| `multiboard.rs` | 複数の基板 (E5): プロジェクトの基板の切り替え・足す・外す、「基板どうしのつなぎ」の窓(`project.rs` の `System`、形式 2) |
| `learn/`(`paths` パスの中身 / `window` 窓とウェルカムカード / `color_code` 抵抗の色を読む練習)`proto_lessons.rs`(試作のレッスン: 試作のタブの状態で手順を判定。状態は `breadboard/lesson_state.rs`)`measure_guide.rs` `bench_guide.rs` `help.rs` `project.rs` | 学習パス / 試作のレッスン / 組み立てて測る窓 / 実機作業の窓 / 操作ガイド(操作の説明はここ) / `.ccproj` |
| `breadboard/` | 試作のタブ(`Mode::Proto`。回路図をブレッドボードに差す穴の絵・ドラッグで差し替え・回路図との照合・電源を入れて動かす `live.rs`・Arduino のスケッチ `sketch_ui.rs` (色分け・整形 `code_edit.rs`・ブロックで書く `blocks_ui.rs`、ブロックとコードの行き来は `sim-core/sketch/blocks.rs`)(実行は `sim-core/sketch/`)・ストリップ基板とユニバーサル基板の並べ方 `strip_view.rs`・その 3D `board3d.rs`・部品のぶつかり `clash.rs`・組む順と各段の通電の窓 `build_steps.rs`(並べ方と照合は `sch-core/stripboard/`)。データと自動の並べ方は `sch-core/breadboard.rs`。`docs/code-notes/app/breadboard.md` が目次、話題ごとに `app/proto/`) |
| `guide.rs` `cat.rs` | 何を作る? (作るもの → 確かめる解析の順・レッスン・チャレンジ。表 `MAKES`) / 右下の猫 (押すと案内、区切りで次にやること。`docs/code-notes/app/guide-cat.md`) |
| `bench_io.rs` | シリアルモニタ (実機) と計器から読む (N4。つなぐ部分は `crates/bench-io`、設定は `bench_io.json`) |
| `bench_tab.rs` | 実機のタブ(`Mode::Bench`。組み立て → 電源投入 → 測る → 合否 → 修理 の手順と、光る基板の配置図。`docs/code-notes/app/bench-tab.md`) |
| `version_diff.rs` | 前の版とくらべる (J14): 保存した版・git のコミット・別のファイルとの違いの一覧と、図と基板の上の色。計算は `sch-core/diff.rs`・`pcb-core/diff.rs` (線の重なりは `design-spec/spans.rs`)、絵は `schematic/version_marks.rs`・`board_editor/version_marks.rs`、CLI は `cli/diffcmd.rs` (`docs/code-notes/app/files.md`) |
| `report/` | 設計の報告書 (T5): 回路図・結果・合否・基板を 1 つの HTML に。文書と窓 `mod.rs`・SVG のグラフ `chart.rs`、節は `schematic/report.rs`・`report_more.rs` (条件・実測・要件・表の解析)・`board_editor/report.rs`、結果が今の回路のものか `schematic/made.rs`、まとめて回す `schematic/batch.rs` (`docs/code-notes/app/files.md`) |
| `theme.rs` `widgets.rs` | 色・余白・ボタン・窓の位置の決まり(`docs/code-notes/app/ui-rules.md`) |
| `catalog.rs` `ui_svg.rs` | 画面カタログ (`--catalog [名前]`、一覧は `docs/ui-catalog.tsv`)。画面を直すときはここで開いて撮る / 画面を Figma 用の SVG に (`--ui-svg F`)。Figma との流れ・ホットリロードは `docs/code-notes/app/dev-catalog.md` |
| `style/` | 見た目の表 `assets/ui.css` (CSS に似た形、`sheet.rs`) を保存で画面に反映・影の DOM (`dom::scope` で範囲に印、親子のセレクタ)・F12 の調査の窓 (`inspect.rs`、値を変えると表に書き戻す・文言の変更 `text.rs` → `tools/apply_ui_text.py`・余白と読みにくい色 `aids.rs`)。前後の比べは `tools/style_compare.py`。`docs/code-notes/app/dev-catalog.md` |
| `canvas_theme.rs` `actions.rs` `app_actions.rs` | 回路図のキャンバスの色の役の表 (暗い地 / 紙・使う人の色) / 操作とキーの表と Ctrl+K のパレット / 窓全体のキーとパレットの中身 |
| `samples.rs` `source_form.rs` `link.rs` `xcheck*.rs` | サンプル一覧(`docs/examples`)/ 電源値フォーム / 回路図・基板・3D の連動 / ngspice との検算 |
| `tests/` | 統合テスト `flow.rs` と、サンプル生成 `examples/` の `write_*`(`--ignored`。話題ごとのファイルと、共通の道具 `mod.rs`) |

エディタは1つの型を複数ファイルの `impl` に分割している(子モジュールから親の非公開フィールドが見える)。

- `schematic/`(`SchEditor`): `mod.rs` 型 / `canvas` `draw` `interact` `symbols` 描画と操作 / `panel/`(`mod` ツール・ERC・フォーム / `parts` 部品一覧 / `properties` 選択部品の設定)`analysis_panel` `hint` 左パネル / `edit` `stretch` `history` `file` `clipboard` `snippet` `sheets_ui` `hierarchy_ui` `crossref`(シートをまたぐ相互参照) `title_block`(図枠)`svg`・`pdf`(回路図の書き出し)`vscale`(電圧の色の段・凡例・基準のネット・古い結果を薄く)`acts`(操作の表の回路図の分)`requirements`(設計の要件の窓)`bench_data`(実測を波形に重ねる)`bench_marks`(実測を回路図のネットのそばに)`repair_practice`(修理の練習の仮想テスター)`live_logic`(デジタル回路を動かしながら見る学習のモード。スイッチをクリック・High/Low の色・真理値表・7 セグメント・フリップフロップの記憶。`docs/code-notes/app/live-logic.md`)`quick` `library` `settings` `glyphs` `erc_skip` `net_hints` `kicad_import` `result_tables` `linked` `model_desk`(部品のモデルを描く画面。いまの回路図は下に残る)`series_form`(自分の抵抗のシリーズを作る窓)/ 各解析 `dc` `tran` (`tran_estimate` 長い過渡解析の前の見積もり) `ac` `sweep` `noise` `wave` `fault` `param` `variation` `sensitivity` `psrr` `cmrr` `troubleshoot` `spec_table` `power_ui` `selfheat*` / 学習 `lessons/` `challenge/` `wizard.rs`
- `board_editor/`(`BoardEditor`): `mod.rs` 型 / `canvas` `interact` `draw` `panel` / `select` `route` `tools` `ribbon` `padlead` `livepath` `tracking` `shoving` / `align` `lengths` `pairs` `layers` `netclass` `netwindow` `nettable`(ネットの一覧の窓。電流と推奨の線幅も) `fieldview`(断面と電界の窓。インピーダンス) `zoneedit` `repair` `ruler` `measure`(距離を測るツール)`dimensions`(寸法線)`accept_ui`(指摘を承知する)`import_ask`(取り込む前の確認の窓)`livedrc`(作業中の点検)`keepouts`(禁止領域のツール)`snippet``smoothing` `linked` `netglow` `width` `order` / `file` `actions` `history` `view` / `view3d/`(camera・scene・glow・gpu(GPU で描く)・heat(温度の色))と `raster3d.rs`(3D のソフトウェア描画)/ `requirements.rs`

## 「〜を変えたい」早見表
- 新しい解析を足す → `sim-core/<名前>.rs` + `schematic/<名前>.rs` (実行+パネル。入力欄と結果はそのファイルの型に束ね、`SchEditor` には 1 フィールド) + `schematic/panel/mod.rs` の `ANALYSIS_SECTIONS` にボタン・`ANALYSIS_GROUPS` に鍵・`analysis_has_result` + `mod.rs` の `WaveMode` と `wave.rs` + `docs/examples/` にサンプル
- 新しい部品種別(基本素子) → `sch-core/lib.rs` の `Kind`、`symbols.rs`、`sim-core/from_schematic.rs`
- ライブラリ部品を足す → `part-lib/examples/*.part.json` (形式は `docs/part-format.md`)
- レッスン → `schematic/lessons/` に1件の `const` を足して `mod.rs` の `LESSONS` に並べる / チャレンジ → `schematic/challenge/` に1件の `const` を足して `mod.rs` の `CHALLENGES` に並べる (答えが通るテストも) / 学習パス → `learn.rs` の `PATHS`
- 値の計算 → `sim-core/designcalc.rs` + `schematic/wizard.rs` の `CALCS`
- DRCルール → `pcb-core/drc/` / 設計ルール既定値 → `model.rs` の `Rules`
- 英訳 → 画面の日本語は `i18n::tr` / `trf!` で包み(`python tools/i18n.py wrap crates/app/src`)、訳を `crates/i18n/en/*.tsv` に足す
- ヒント文 → `schematic/hint.rs`, `board_editor/panel.rs` の `hint` / 豆知識 → `tips.rs` の `TIPS` / 操作の説明 → `help.rs`

## ドキュメント・サンプル
- `docs/code-notes/` コードの詳細メモ。`sim-core.md` `pcb-core.md` `app.md` `part-lib.md` は目次で、話題ごとのファイル(`sim-core/` `pcb-core/` `app/` `part-lib/`)に分けてある。ほかに `samples.md` `cli.md` `crates.md`
- `docs/features.md` 実装済みの機能の一覧(使う人から見た「何ができるか・どこから使うか」、タブの順。候補を選ぶ前に「もうあるか」をここで確かめる)
- `docs/part-coverage.md` 同梱部品の過不足(初学者の定番と突き合わせ、足りない部品と優先度。足したら行を消す)
- `docs/candidates.md` 機能の候補と優先順位(次に何を作るかの一覧。着手したら該当行を消す)
- `docs/competitor-comparison.md` 他の電気CADとの機能比較 / `docs/quality-bench.md` 配置・配線の質を前後で比べる道具(配置・自動配線を変えたら、前後で回して `problems` が 0 のままか確かめる) / `tools/ds_compare.py` データシートのグラフの読みを前後で比べる道具(graph・curves・curve_names などを変えたら `snapshot` を前後で取り `compare`。`accuracy` で PDF の線を正解に精度も) / `tools/sim_compare.py` シミュレータの答え・波形・速さを前後で比べる道具(sim-core を変えたら前後で回す。`.claude/skills/sim-compare`)
- `docs/routing-guidelines.md` 配線の考え方 / `docs/learning-path.md` 学習パス / `docs/board-editor.md` 基板の使い方 / `docs/library.md` 部品ライブラリ (目次。部品の表は種類ごとに `docs/library/`) / `docs/part-format.md` 部品JSON形式
- `docs/integration-policy.md` 外部のソフト(FPGA・ファーム・ngspice など)との連携の方針: 何を自分で持ち何を任せるか、ファイルでつなぐ・無くても困らない・正本は回路図
- `docs/model-policy.md` 同梱する部品のモデルの作り方(等価モデル・使ってよい情報・LTspice の許諾)・表示・誤差の表 / `docs/shop-api-design.md` 部品店の API(在庫・候補、J5)の計画
- `docs/examples/*.schjson` サンプル回路 (説明と生成テストは `docs/code-notes/samples.md`)

## 配布 — 詳細: `docs/release-process.md`
ブラウザ版 (`crates/web`) は main への push で `.github/workflows/pages.yml` が Pages の `try/` に出す (`docs/` も同じワークフローで出す)。依存クレートを変えたら `python tools/gen_third_party_licenses.py` で `THIRD_PARTY_LICENSES.txt` を作り直す(CIが検査)。リリースはタグ `v*` で Windows 用の zip を作る。**タグを打つ前に `docs/release-notes/<タグ>.md` を置くこと**。READMEの画像は `tools/gen_screenshots.ps1`(英語の画面は `-Lang en` で `docs/images/en/` へ。README.en.md が使う)、操作録画は `tools/gen_demo_live.ps1`(英語は `-Lang en` で `demo-live-en.gif`)で作り直す。

## 規約
- テストの回し方と足し方の決まり(2 秒を超えたら直す・同じ形は表に 1 行・正しさは下の層で)は `docs/code-notes/tests.md`。
- ビルドは本体の `target/` だけを使う。`CARGO_TARGET_DIR` で `target/` の中や外に別の置き場所を作らない(依存を丸ごとビルドし直して数 GB 増える)。撮影などで起動する exe は一時フォルダに写してから起動する(動いている exe は上書きできないので、次のビルドが止まらない)。worktree のセッションは、マージしたら worktree ごと消す。
- 子のセッションを worktree で並べるとき(親が管理し子が実装する形): 子が最初のビルドをする前に、親が本体の `target/debug` をその worktree に写しておく(`robocopy E:\circuitCad\target\debug <worktree>\target\debug /E /XD incremental /MT:8 /NFL /NDL /NJH`)。空の `target/` だと依存を最適化つきで全部ビルドし直し、何本も同時だと CPU を取り合って遅い(2026-11-18、3 本で rustc 17 本・CPU 100 %)。写したあとの最初のビルドで、自分のクレートだけがビルドされることを確かめる。同時に走らせる子は 2 本まで(論理 8 スレッド)。リポジトリは NVMe の `E:\circuitCad` に置く(2026-11-18 にハードディスクの F: から移した。F: では target の 5 GB を写すのに 98 秒かかり、ビルドも遅かった)。
- ボタン・入力欄には `on_hover_text` で説明を付ける。エラーメッセージは原因と対処が分かる日本語で。
- 回路図の変更はフレームごとの比較(`schematic/history.rs`)でUndoに入る。`self.sch` を直接変えれば自動で履歴になる。基板は変更前に `checkpoint()` を呼ぶ。
- 自動配線・自動再計算のように「結果を採用する前に検証する」処理は、失敗時に元の状態を変えないこと。
- 新しい機能を足したら、詳細を `docs/code-notes/` の該当する話題のファイルに書き(1ファイルが大きくなったら話題で分ける)、`docs/features.md` に使う人から見た 1 行を足し(解析と `ccad` の命令は書き忘れるとテスト `every_analysis_and_command_is_in_the_feature_list` が落ちる)、CLAUDE.md には地図の1行だけ足す(長い説明をここに戻さない)。

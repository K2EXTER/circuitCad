# circuitCad — コードマップ

目的: 回路図 → SPICEシミュレーション → 基板 → ガーバー出力を1本のソフトで。初学者向け(日本語UI、ホバー説明、ヒント、サンプル)。
機能を足すときは「GUI表示 + サンプル + 説明文」までセットで作る。UIの文言は日本語、コード・コメントは英語。

作業前に全ファイルを読まず、下の表で目的のファイルを特定してから読むこと。各ファイルの詳しい説明(数式・しきい値・設計判断・ファイルごとの一覧)は `docs/code-notes/` にある。必要な所だけ読む。

```
cargo test --workspace        # 全テスト (CIと同じ)
python tools/test_changed.py  # 変わったクレートと、それを使うクレートだけ test + clippy (コミット前。--list で選んだ理由)
python tools/test_times.py    # 1件ずつの時間と 2 秒を超えたテスト
python tools/clean_target.py  # target/ にたまった古いビルドを消す (test_changed.py が最後に自動で。--dry-run で見るだけ、--extra で別の置き場所も)
powershell -File tools/shot.ps1 -AppArgs "docs\examples\x.schjson --proto" -Out x.png   # 画面を 1 枚撮る (-Crop "x,y,w,h" -Scale 2 で一部を拡大、-NoBuild)
cargo clippy --workspace --all-targets   # CIはエラーを禁止 (警告は可)
cargo run -p cli -- script.ccad   # 画面なしで実行 (docs/cli.md)
cargo run -p app              # 起動 (引数で .schjson / .pcbjson / .ccproj を開ける: args/mod.rs apply_args)
```

## クレート (依存: app → pcb-core, sch-core, sim-core, avr-sim, bench-io, part-lib, datasheet / web → sch-core, sim-core, i18n) — 詳細: `docs/code-notes/crates.md`

| クレート | 役割 |
|---|---|
| `sch-core` | 回路図モデル(`Schematic`/`Component`/`Wire`/`Label`/`Kind`)、ネット抽出と ERC `netlist.rs`(指摘は `Problem{message,at,hint,severity}`、hintに原因と直し方)、SPICE出力 `spice.rs`・`ngspice.rs`(デジタルセルは `ngspice_digital.rs` で XSPICE に)、`backannotate.rs`、`bus.rs`、`programming.rs`、階層 `hierarchy.rs`(`docs/hierarchy-design.md`)、ピンの電気的な種類 `pinkind.rs`(ERC が使う)、推奨の周辺部品を置く `companions.rs`、設計レビューの点検 (推奨の部品の付け忘れ・水晶の負荷容量・出力に直接の LED・電源の入口・雑音を決めるピンのコンデンサの種類) `review.rs`、選んだ部品の役割 (分圧・RC・LED の抵抗・プルアップ・パスコン・帰還。画面は `schematic/roles_ui.rs`) `roles.rs`、複数の基板のつなぎの照合と全体の部品表 `system.rs`、ケーブルの線の表・配線図・部品 (E11) `harness.rs`、ブレッドボードの穴と自動の並べ方と照合 `breadboard.rs`、手で組むときの部品の付け方 (IC ソケット・変換基板・リード部品に替える) `mount.rs`、区画の案 (つながりの少ない所で分ける) `section_plan.rs`、ストリップ基板の並べ方を手で直す `strip_edit.rs`、印刷用の図 `strip_print.rs`、区画ごとに組む順 `build_order.rs`、ファームのピン定義の書き出しと照合 `pindefs.rs`、ファームのビルドと書き込み (外部のツールを呼ぶ。W4) `firmware.rs`、回路図を整える (信号は左から右・電源は上・GND は下) `tidy.rs`、記号の線と円 (app と web が描く) `symbol_shapes.rs`・ライブラリ部品の標準の記号 `glyphs.rs`、ユニバーサル基板専用の並べ方 (部品を近くに・裏の線を縦横に・表の線で飛ぶ) `perfboard.rs`(試す流れと選び方。`perfboard/` に部品の形 `shape`・要件 `wants`・置き方 `place`・二次配置法 + SimPL の広げ方 `simpl`・焼きなまし `anneal`・裏のチップ `back`・川 `river`・配線 `route`・引いたあと 1 ネットずつ引き直して短く `reroute`・並べたあとの線 (面・自動配線・足した部品) `wires`・先に固定する部品 `lock`)、電線の区間ごとの電流 (動く点。画面は `app/flow_dots.rs`) `flow.rs`、スイッチの接点の動き (閉じる・開く・ばたつき。過渡解析で。CLI `contact`) `contact.rs` |
| `sim-core` | GUI非依存のシミュレータ。`from_schematic.rs` で回路図→`Circuit` |
| `design-spec` | 設計の要件の表の型(`DesignSpec`)。回路図 `Schematic.requirements` と基板 `Board.place_groups`/`keep_apart` が共有 |
| `pcb-core` | 基板モデル `model.rs`、DRC、ラッツネスト、自動配線、Gerber/Excellon/BOM出力 |
| `part-lib` | 部品JSON(`*.part.json`)、`examples/` が同梱部品。メーカーのシリーズ(値ごとの部品に展開。`series.rs`、`series/*.series.json`)。1 冊の型番違い(電圧・パッケージ)を版ごとの部品に展開する `variants.rs`。電解コンデンサを型番の一覧の表とシリーズの共通の表(`elcaps/*.elcap.json`)から作る `elcap.rs`(`ccad lineup`)、パワーインダクタを同じく(`coils/*.coil.json`)作る `coil.rs`、ツェナーダイオードを同じく(`zeners/*.zener.json`)作る `zener.rs`、フェライトビーズを値ごとの曲線の表 (`beads/*.bead.json`、村田 BLM18PG・BLM18AG) から作る `bead.rs`、タンタルコンデンサをデータシートの表を写した `tantalums/*.tant.json` から作る `tantalum.rs`、積層セラミック (村田 GRM の E6、DC バイアスつき) を `mlccs/*.mlcc.json` から作る `mlcc.rs`(`ccad mlcc`)、電解・タンタル・セラミックの表の行をシリーズごとの耐圧・容量・大きさの家族にする `capfamily.rs`(起動時に部品に。部品一覧で 1 行)(KEMET T491。定格の `polar` で DC の定格の点検が使う電圧を見る)。絶縁型 DC-DC モジュール (村田 MEJ2) をセレクションガイドの表と図(`isodcdc/*.isodcdc.json`)から作る `isodcdc.rs`(`ccad fit …isodcdc.json`)。KiCad の記号・フットプリント・回路図の取り込み(`kicad*.rs`)、LTspice の回路図の取り込み(`ltspice*.rs`)、データシートの読み(`fits/*.fit.json`)から等価モデルを当てはめる `fit/`(`ccad fit`。電圧基準 `reference.rs`・SET ピンの LDO `setldo.rs`・EN と SENSE ピンの LDO (ADP71xx) `regulator.rs` の `sense`・同期整流の降圧 `buck.rs`・ダイオード整流の電圧モードの降圧 `buck_vm.rs`・ゲートつき発振の DC-DC (MC34063A) `gated.rs`・チャージポンプ (ICL7660) `chargepump.rs`・オーディオアンプ (LM386) `audioamp.rs`・モータードライバ (H ブリッジ) `hbridge.rs`・トライアックとフォトトライアック `triac.rs` のひな形も。フェライトビーズとコモンモードチョークはインピーダンスの曲線から `emi.rs`)、置いた部品の写しをライブラリの今の版にする `placed.rs`(`ccad libsync`)、部品を 1 ファイル (`.ccpart`) で渡す `bundle.rs`、チップ部品・ダイオード・リード付き部品の計算、メーカーのSPICEモデルzipの索引 |
| `datasheet` | データシート(PDF)の表示・検索・見出し・型番の候補・表からのピン突き合わせ・丸ごとの下書き `draft.rs`(パッケージ名・ピンの表・寸法表)・ピン配置の図 `pin_diagram.rs`・推奨ランドパターン `land.rs`・面実装の電解コンデンサのケースごとのランド `case_land.rs`・絶対最大定格 `absmax.rs`・グラフの軸と点と曲線の読み `graph.rs`(PDF の線・塗った輪郭から曲線を読む `vector_curves` も)・図の見出しと何のグラフか `figures.rs`・目盛りを図の数字から `axes.rs`・欄の曲線を選んでたどる `pick.rs`・数字が絵の図を図の番号 (枠)・格子の値・凡例で読む `plot_read.rs`・絵の文字を Windows の OCR で `ocr.rs`・電気的特性の表の値 `spec_table.rs`・熱抵抗 (θJA・θJC・低減の行) `thermal.rs`・型番の一覧の表 (1 行 = 1 型番。電解コンデンサの値) `lineup.rs`・データシートの版と表の値の比べ `revision.rs`・村田の積層セラミックの Electrical Characteristics Data (絵の図を画素の字の表と色で) `murata.rs`・太陽誘電のスペックシート (図は線) `taiyo.rs`・TDK の積層セラミックのカタログの型番 (文字の色で NRND を除く) `tdk.rs`・製品ページの図を SVG で `svg.rs`・その中のビーズ・チョークのインピーダンスの図を目盛りと色から自動で `zf_chart.rs`・Unicode の無い字形の文字を OCR から決める `glyphs.rs`・推奨のコンデンサ (CIN = 1µF) `companions.rs`・番号の無いトランジスタ・MOSFET のピン (文・図の E・B・C や G・D・S の並び・よくある並び) `lead_pins.rs`・コマンドラインで調べる `examples/ds.rs`(`docs/datasheet-viewer-design.md`) |
| `avr-sim` | 本物の AVR マイコンの命令 (W5 (b))。simavr (`simavr/`、GPL。写すのは `tools/vendor_simavr.py`) を包み、arduino-cli の ELF を回路と一緒に動かす `Board::advance` (ボードの表 `NANO`・`MEGA`・`TINY85`)。I²C の相手の部品 (SHT3x) は `c/i2c_parts.c`。試作のタブの「本物のマイコンの命令で動かす」。`docs/code-notes/avr-sim.md` |
| `bench-io` | 実機とケーブルで話す: シリアルポートの一覧と接続・LAN の SCPI・行から計器の値を読む (N4)。画面は `app/bench_io.rs` (シリアルモニタ・計器から読む)。`docs/code-notes/app/bench-tab.md` |
| `i18n` | 英語の画面。日本語の文を鍵にした表 `en/*.tsv`、`tr` / `trf!` / `tr_dyn`、`tools/i18n.py`(包む・未訳の一覧)。`docs/code-notes/i18n.md` |
| `app` | egui のGUI。回路図エディタ・基板エディタ・波形表示 |
| `web` | ブラウザ版 (B9。学習の部分だけ。`crates/web` で `trunk serve`)。サンプル `samples.rs`・回路図の絵と DC の色 `view.rs`・狭い画面の割り付け `app.rs`。`docs/code-notes/web.md`。フォントは `tools/web_font_subset.py` で絞る |
| `cli` | `ccad`: 画面なしの操作窓口(1行1コマンドのスクリプト。`ccad mcp` で MCP サーバー。`board/` は基板の命令を話題ごとのファイルに分けてある。`docs/cli.md`、`docs/code-notes/cli.md`) |

## sim-core (`crates/sim-core/src`) — 詳細: `docs/code-notes/sim-core.md`(目次。ファイル一覧は `sim-core/files.md`)
- 動作点 `dc/`(build・devices・mna・newton・linalg・digital)/ 過渡 `tran.rs`(`TranRun` で続きから解く・途中で電源を変える)/ `ac.rs` / `noise.rs` / `dcsweep.rs` / `spectrum.rs`(FFT・THD)/ `temperature.rs`
- 回路図→素子 `from_schematic.rs`(新しい部品種別はここ)/ `spice_in.rs` ライブラリ読込 / `spice_flat.rs` ベンダー形式のSPICE文の展開 / `expr.rs` 式の評価 / `netcurrent.rs` ネットごとの電流 / `dc/seq.rs` 記憶つき素子 / `waveform.rs` / `value.rs` / `options.rs` / `par.rs` 並列 / `diagnose.rs` 失敗時の原因
- 解析: `paramsweep` `montecarlo` `worstcase` `sensitivity` `psrr` `cmrr` `troubleshoot` `loopgain`(ナイキスト・ニコルスの印も) `polezero` `rootlocus`(根軌跡) `impedance` `measure` `stepmetrics` `power` `spec` `ratings` `ripple` `fault` `chain` `coverage` `battery`(電池の持ち時間: 過渡解析の平均の電流と、残量を減らして DC で探す止まる残量。画面は `schematic/battery.rs`)`tran_ratings`(一瞬だけの定格の超え: 過渡の波形でトランジスタ・ダイオードの電圧と IC のピンを電源と GND と。逆起電力・チャタリング。画面は波形の窓の上、CLI `tran` の `peaks`)`misuse`(使う人の誤り: 逆接続・高すぎる電源・コネクタのショートで部品の定格。画面 `schematic/misuse_ui.rs`、CLI `misuse`)`inrush`(突入電流: 電源を入れた瞬間のピーク・I²t と通り道の部品の定格。画面 `schematic/inrush.rs`、CLI `inrush`)`budget`(電源の予算表: レールの木・あと何 mA・レギュレータの発熱。画面 `schematic/budget.rs`、CLI `budget`)`supplynoise`(電源の雑音の予算: 負荷から電源までの DC-DC・フィルタ・LDO の鎖で、段ごとのリップル・部品の雑音・下げた dB・LC の共振。画面 `schematic/supply_noise_ui.rs`、CLI `supplynoise`)`filterres`(フィルタの共振の点検: LC・ビーズの山と Q・ダンピングの案・DC-DC の入力の Middlebrook。画面 `schematic/filter_res_ui.rs`、CLI `filterres`)`adcread`(ADC が DC の動作点で読むコードと、データシートの雑音の表からの揺れ・実効の分解能。表は `adcnoise_*.txt`。画面 `schematic/adc_ui.rs`、CLI `adc`)`adcmeasure`(ADC で測る量の表: 条件 (リレー・スイッチ・部品の値) を入れ、測る物 (ネットの間の電圧・抵抗・電流か部品の値) を試す値で、読み・測る量での揺れ・止まって見える桁・公差と温度係数と漏れの誤差。温度センサーは °C で。表は `Schematic.adc_measures`(`sch-core/adc_measure.rs`)。画面 `schematic/adc_measure_ui.rs`、CLI `adcmeasure`、サンプル `adc_measure`)`timelog`(長い時間の記録: 見出しの名前で列・平均・揺れ・ドリフト/時・温度係数 (時刻と温度を同時に当てはめ)。画面 `schematic/time_log.rs`、CLI `timelog`)`poweron`(最初の電源投入: 電流制限の値と正常な電流の範囲。画面 `power_on_guide.rs`、CLI `poweron`)
- 熱: `selfheat.rs` 自己発熱 / `ambient.rs` 周囲の温度を振る(自己発熱込みの最悪ケース)/ `heat_tran.rs` 温度の時間変化 / `zth.rs` 過渡熱抵抗の段(データシートの曲線に当てはめ)
- デジタル回路を動かしながら見る (B8) の動かす部分 `live_logic.rs`(app と web が共有。High/Low の判定 `logic_level.rs`)
- 音: `audio.rs`(波形を WAV に・WAV を電源の波形 `WAV(…)` に。画面は過渡解析の表のタブ「音で聴く」`schematic/audio_ui.rs`)
- 作ったオペアンプ・レギュレータのモデルを同梱と同じ回路で測る `model_meas.rs` (画面は `part_form/measure_model.rs`)
- `designcalc.rs` 値の計算(足すときは `schematic/wizard.rs` の `CALCS` と `cli/src/design.rs` の `CALCS` にも)/ `filterdesign.rs` アクティブフィルタの段と部品(回路図に置くのは `schematic/filter_place.rs`)
- `tests_*.rs` は機能別

## pcb-core (`crates/pcb-core/src`) — 詳細: `docs/code-notes/pcb-core.md`(目次。ファイル一覧は `pcb-core/output.md` の末尾)
- モデル `model.rs`(層は `Side`、`NetClass`、`Rules`)/ フットプリント `footprints.rs` `package.rs` `parts.rs` `land.rs`(寸法表からガルウィングのランド) / 回路図取込 `netlist.rs`
- `drc/`(clearance・connectivity・path・pour・decoupling・thermal・silk・acute・area・slit・patch・geo …)/ `current.rs` `irdrop.rs` `nettable.rs`(ネットの一覧) `keepout.rs`(禁止領域) `impedance.rs`(式) `layerstack.rs`(層ごとの積層構成の表: 銅の厚さ・ベタ・コアとプリプレグ。インピーダンスと熱の地図が使う) `tline.rs`(伝送線路として扱う長さの点検。遅れと立ち上がり時間の 1/6)`fieldsolve/`(断面の電界ソルバ。4分木のメッシュ `quad.rs`) `diffpair.rs` `requirements.rs`
- 配置: `autoplace/`(order・blocks・ics・finish) `align.rs` `connectors.rs` `orient.rs` `swap.rs` `nudge.rs`(配線後に近くの部品を動かして引き直す)`renumber.rs`(部品番号を位置順に振り直す)`snippet.rs`(配置・配線のスニペット)`replicas.rs`(繰り返し構造の検出)
- 熱: `heat_copper.rs`(ピンにつながった銅から部品の θ を見積もる。回路図に反映で自己発熱へ)`thermal.rs`(基板の熱の地図: 升目の熱伝導と自然対流・放射。画面は `board_editor/thermalmap.rs`)`thermal_emf.rs`(µV を測る 2 本の線の熱起電力。熱の地図の窓)`noisemap.rs`(ノイズの地図: 過渡解析の電流が銅を流れて作る磁界・ベタの鏡像・スリットの回り道。画面 `board_editor/noiseview.rs`)`efield.rs`(その電界: 電圧の変わる銅の電荷・静かなネットへの結合の pF と雑音電流)`case_heat.rs`(閉じたケースに入れたときの中の温度)
- 銅・形: `zonefill.rs`(ベタの銅)`copper.rs`(配線後に足す銅)`groundpour.rs`(GNDベタ)`stitch.rs`(ビアの縫い付け)`fiducial.rs`(フィデューシャル)`outline.rs` `shape.rs` `geom.rs` `pinlabels.rs`
- 配線: `autoroute.rs` `shove.rs` `ratsnest.rs` `reroute.rs` `merge.rs` `breakout.rs` `bridge.rs` `trunk.rs` `slot.rs` `padentry.rs` `meander.rs` `smooth.rs` `quality.rs`
- 3D・ケース: `shape_script.rs`(本体のひな形を SolidCraft の台本に。`ccad shape`。基板を SolidCraft で開く・絵)`case_shape.rs`(ケースそのものを SolidCraft で)`stack.rs`(複数の基板を 3D で重ねる・ぶつかり・置き方)`body.rs` `model3d.rs` `step.rs` `step_out.rs`(STEP の書き出し。銅とシルクの薄い立体は `step_layers.rs`)`mesh_io.rs`(OBJ の読み書き) `mesh.rs` `case.rs` `dxf.rs` `dxf_in.rs` `case_model.rs`(ケースの STEP を重ねてぶつかりを見る) `dimension.rs`(寸法線) / 絵と図: `svg.rs` `picture.rs`
- 出力: `fab.rs`(発注前チェック)`assembly_sheet.rs`(はんだ付けの順・向きの印・印刷用の組み立て表 SVG。B3)`print_check.rs`(原寸の確かめの図: パッドと穴を 1:1 で白地に・50 mm の目盛り。X4)`export.rs` `gerber.rs` `excellon.rs` `assembly.rs` `shops.rs` `gerber_view.rs`
- 修理の練習 `breakage.rs`、文字 `labels.rs`(部品番号をよける。7 か所+力)`strokefont.rs` `silkedit.rs`(シルクの文字・部品番号・線を手で直す。発注先の下限を守る)

## app (`crates/app/src`) — 詳細: `docs/code-notes/app.md`(目次。ファイル一覧は `app/files.md`)
| ファイル | 内容 |
|---|---|
| `main.rs` / `toolbar.rs` / `prefs.rs` / `settings_window.rs` / `icons.rs` | `App`・メニュー / 上の列 (保存・元に戻す・全体・▶ 計算) / 設定の保存 / 設定の窓 / ツールのアイコン |
| `args/` `files.rs` `autosave.rs` `screenshot.rs` `startup.rs` `tips.rs` | 起動引数 / 保存・未保存の確認 / 自動保存と復旧 / 画面保存 / クラッシュログ・フォント / 豆知識 `TIPS` |
| `plot.rs` `logic_plot.rs` / `part_form/` | 波形描画・デジタル表示 (High/Low の帯とバス) / 部品作成フォーム(`parse` 入力→部品 / `tabs` `kind` `chip` `template` `thru` `diode` 種類ごとの入力 / `pintable` `padtable` `pin_import` ピンとパッド / `symedit` 記号のピン配置をドラッグで / `step3d` / `datasheet_view` `pdf_*` データシートの窓 / `graph_reader` グラフから点を読む / `mosfet` MOSFET を表の値から / `bjt` トランジスタをグラフの点から / `darlington` ダーリントン / `opto` フォトカプラ・フォトダイオード / `table_fill` その 3 つを電気的特性の表から / `reg_fill` レギュレータを表から / `elcap_lineup` 電解コンデンサを型番の一覧の表から / `coil_lineup` パワーインダクタを同じく / `emi_form` フェライトビーズ・コモンモードチョークをインピーダンスの曲線 (製品ページの SVG の図) から、ビーズはシリーズの表でまとめて / `linear` オペアンプ・レギュレータを表の typ から / `refldo` 電圧基準・SET ピンの LDO を表の typ から / `buck_form` 降圧 DC-DC を表の typ から / `logic` ロジック IC を論理式から / `draft` データシートから下書き / `drawing_pick` 切り出した図の縮尺合わせ / `checklist` `ratings` 定格の表 (行を足す・消す) / `trial` `vendor` `zchart` `preview`) |
| `glossary.rs` | 用語集(`TERMS` に語を足す) |
| `notes_ui.rs` | 付箋 (レビューのコメント、U6): 図の上の番号の印と一覧・返事・解決済みの窓。回路図と基板が共有 (`design_spec::Note`) |
| `multiboard.rs` | 複数の基板 (E5): プロジェクトの基板の切り替え・足す・外す、「基板どうしのつなぎ」の窓(`project.rs` の `System`、形式 2) |
| `learn/`(`paths` パスの中身 / `window` 窓とウェルカムカード)`proto_lessons.rs`(試作のレッスン: 試作のタブの状態で手順を判定。状態は `breadboard/lesson_state.rs`)`measure_guide.rs` `bench_guide.rs` `help.rs` `project.rs` | 学習パス / 試作のレッスン / 組み立てて測る窓 / 実機作業の窓 / 操作ガイド(操作の説明はここ) / `.ccproj` |
| `breadboard/` | 試作のタブ(`Mode::Proto`。回路図をブレッドボードに差す穴の絵・ドラッグで差し替え・回路図との照合・電源を入れて動かす `live.rs`・Arduino のスケッチ `sketch_ui.rs` (色分け・整形 `code_edit.rs`・ブロックで書く `blocks_ui.rs`、ブロックとコードの行き来は `sim-core/sketch/blocks.rs`)(実行は `sim-core/sketch/`)・ストリップ基板とユニバーサル基板の並べ方 `strip_view.rs`・組む順と各段の通電の窓 `build_steps.rs`(並べ方と照合は `sch-core/stripboard/`)。データと自動の並べ方は `sch-core/breadboard.rs`。`docs/code-notes/app/breadboard.md` が目次、話題ごとに `app/proto/`) |
| `guide.rs` `cat.rs` | 何を作る? (作るもの → 確かめる解析の順・レッスン・チャレンジ。表 `MAKES`) / 右下の猫 (押すと案内、区切りで次にやること。`docs/code-notes/app/guide-cat.md`) |
| `bench_io.rs` | シリアルモニタ (実機) と計器から読む (N4。つなぐ部分は `crates/bench-io`、設定は `bench_io.json`) |
| `bench_tab.rs` | 実機のタブ(`Mode::Bench`。組み立て → 電源投入 → 測る → 合否 → 修理 の手順と、光る基板の配置図。`docs/code-notes/app/bench-tab.md`) |
| `theme.rs` `widgets.rs` | 色・余白・ボタン・窓の位置の決まり(`docs/code-notes/app/ui-rules.md`) |
| `canvas_theme.rs` `actions.rs` `app_actions.rs` | 回路図のキャンバスの色の役の表 (暗い地 / 紙・使う人の色) / 操作とキーの表と Ctrl+K のパレット / 窓全体のキーとパレットの中身 |
| `samples.rs` `source_form.rs` `link.rs` `xcheck*.rs` | サンプル一覧(`docs/examples`)/ 電源値フォーム / 回路図・基板・3D の連動 / ngspice との検算 |
| `tests/` | 統合テスト `flow.rs` と、サンプル生成 `examples.rs` の `write_*`(`--ignored`) |

エディタは1つの型を複数ファイルの `impl` に分割している(子モジュールから親の非公開フィールドが見える)。

- `schematic/`(`SchEditor`): `mod.rs` 型 / `canvas` `draw` `interact` `symbols` 描画と操作 / `panel/`(`mod` ツール・ERC・フォーム / `parts` 部品一覧 / `properties` 選択部品の設定)`analysis_panel` `hint` 左パネル / `edit` `stretch` `history` `file` `clipboard` `snippet` `sheets_ui` `hierarchy_ui` `title_block`(図枠)`svg`・`pdf`(回路図の書き出し)`vscale`(電圧の色の段・凡例・基準のネット・古い結果を薄く)`acts`(操作の表の回路図の分)`requirements`(設計の要件の窓)`bench_data`(実測を波形に重ねる)`bench_marks`(実測を回路図のネットのそばに)`repair_practice`(修理の練習の仮想テスター)`live_logic`(デジタル回路を動かしながら見る学習のモード。スイッチをクリック・High/Low の色・真理値表・7 セグメント・フリップフロップの記憶。`docs/code-notes/app/live-logic.md`)`quick` `library` `settings` `glyphs` `erc_skip` `net_hints` `kicad_import` `result_tables` `linked`/ 各解析 `dc` `tran` (`tran_estimate` 長い過渡解析の前の見積もり) `ac` `sweep` `noise` `wave` `fault` `param` `variation` `sensitivity` `psrr` `cmrr` `troubleshoot` `spec_table` `power_ui` `selfheat*` / 学習 `lessons/` `challenge/` `wizard.rs`
- `board_editor/`(`BoardEditor`): `mod.rs` 型 / `canvas` `interact` `draw` `panel` / `select` `route` `tools` `ribbon` `padlead` `livepath` `tracking` `shoving` / `align` `lengths` `pairs` `layers` `netclass` `netwindow` `nettable`(ネットの一覧の窓。電流と推奨の線幅も) `fieldview`(断面と電界の窓。インピーダンス) `zoneedit` `repair` `ruler` `measure`(距離を測るツール)`dimensions`(寸法線)`livedrc`(作業中の点検)`keepouts`(禁止領域のツール)`snippet``smoothing` `linked` `netglow` `width` `order` / `file` `actions` `history` `view` / `view3d/`(camera・scene・glow・gpu(GPU で描く)・heat(温度の色))と `raster3d.rs`(3D のソフトウェア描画)/ `requirements.rs`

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
- `docs/code-notes/` コードの詳細メモ。`sim-core.md` `pcb-core.md` `app.md` は目次で、話題ごとのファイル(`sim-core/` `pcb-core/` `app/`)に分けてある。ほかに `samples.md` `cli.md` `part-lib.md` `crates.md`
- `docs/features.md` 実装済みの機能の一覧(使う人から見た「何ができるか・どこから使うか」、タブの順。候補を選ぶ前に「もうあるか」をここで確かめる)
- `docs/part-coverage.md` 同梱部品の過不足(初学者の定番と突き合わせ、足りない部品と優先度。足したら行を消す)
- `docs/candidates.md` 機能の候補と優先順位(次に何を作るかの一覧。着手したら該当行を消す)
- `docs/competitor-comparison.md` 他の電気CADとの機能比較 / `docs/quality-bench.md` 配置・配線の質を前後で比べる道具(配置・自動配線を変えたら、前後で回して `problems` が 0 のままか確かめる) / `tools/sim_compare.py` シミュレータの答え・波形・速さを前後で比べる道具(sim-core を変えたら前後で回す。`.claude/skills/sim-compare`)
- `docs/routing-guidelines.md` 配線の考え方 / `docs/learning-path.md` 学習パス / `docs/board-editor.md` 基板の使い方 / `docs/library.md` 部品ライブラリ / `docs/part-format.md` 部品JSON形式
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

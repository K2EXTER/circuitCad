# sim-core: ファイルごとの一覧(CLAUDE.md の地図の元の文)

(`docs/code-notes/sim-core.md` の目次から分けた。内容は元のまま)

## ファイル一覧(sim-core)

(CLAUDE.md の地図から移した、ファイルごとの詳しい一覧。CLAUDE.md には1行ずつの要約だけ残してある)
- `dc/` 動作点 (`build.rs` 回路→コンパイル済み形 / `devices.rs` 素子の式 / `mna.rs` 行列 / `newton.rs` ニュートン反復 / `linalg.rs` 疎LU / `digital.rs` デジタルセル(ゲート・FF を方程式の外で評価。部品の `Y` 行。設計 `docs/digital-engine-design.md`))
- `tran.rs` 過渡(刻みは自動調整) / `ac.rs` / `noise.rs` / `dcsweep.rs` / `spectrum.rs` FFT・統計 / `paramsweep.rs` パラメータスイープ / `montecarlo.rs` ばらつき解析 / `mcyield.rs` 合格率と Cpk / `temperature.rs` 温度
- `from_schematic.rs` 部品→素子の変換 (新しい部品種別はここ) / `waveform.rs` 電源波形 / `sch-core/value.rs` SPICE数値 / `spice_in.rs` ライブラリ部品の `.model`/`.subckt` 読込
- `options.rs` 計算精度 `SimOptions` / `par.rs` 独立な計算を全コアで並列(`par_map`。ばらつき解析・パラメータスイープ・故障・CLI の `sens`) / `diagnose.rs` 失敗時の原因と直し方
- `measure.rs` 波形の自動測定・安定余裕 / `stepmetrics.rs` ステップ応答の指標・整定時間(`settling_times`。CLI の `tran settle=`)・負荷の急変(`load_step`) / `power.rs` 電力と効率 / `spec.rs` スペック(合否の表)
- `troubleshoot.rs` 故障診断(測った電圧から故障を推定、次に測る点。画面は「症状から原因を探す」、CLI `diagnose`)
- `psrr.rs` 電源除去比(1つの電源だけを揺らす回路と、除去比のまとめ。画面は「電源除去比 (PSRR)」、CLI `psrr`)
- `cmrr.rs` 同相除去比(+ と − の入力の信号源を逆向き・同じ向きに揺らす 2 回の AC 解析と、抵抗のばらつき。画面は「同相除去比 (CMRR)」、CLI `cmrr`)
- `sensitivity.rs` 感度(部品を1つずつ ±1% 動かして効く順に。画面は「温度とばらつき」の「感度を計算」)
- `worstcase.rs` 最悪ケース解析(全部品を許容差の端に置いた角を実際に解く。CLI `worst`、画面はばらつき解析の窓の「最悪ケース」。スペックの合否には `SpecKind::*Worst`)
- `battery.rs` 電池の持ち時間(B2。過渡解析の平均の電流と、残量を減らして DC で探す止まる残量。CLI `battery`、画面は `app/src/schematic/battery.rs`)
- `poweron.rs` 最初の電源投入のガイド(B1。電源ごとの電流・正常な範囲・電流制限の値・測った電流の判定と疑う所。CLI `poweron`、画面は `app/src/power_on_guide.rs`)
- `loopgain.rs` ループゲイン(ループを1か所切って電圧・電流を1回ずつ注入する Middlebrook 法。位相余裕。ナイキスト線図・ニコルス線図の印。CLI `loopgain` `nyquist`、画面は解析タブの「ループゲイン」)
- `polezero.rs` 極と零(AC応答に分数の式を当てはめて根を求める。CLI `pz`、画面は解析タブの「極と零」)
- `rootlocus.rs` 根軌跡(部品の値を振りながら極と零を求め、極の道すじをつなぐ。CLI `locus`、画面は解析タブの「根軌跡」)。ループゲインのナイキスト線図・ニコルス線図の印は `loopgain.rs` の `stability_marks`・`nyquist_squeeze`(CLI `nyquist`)
- `impedance.rs` ネットから見たインピーダンス(電源をすべて切り 1 A の試験電流を入れる。山・谷の検出。CLI `zout`、画面は解析タブの「インピーダンス」)
- `ratings.rs` 定格チェック / `ripple.rs` 電解コンデンサのリップルと寿命
- `fault.rs` 故障シミュレーション / `chain.rs` 連鎖故障
- `selfheat.rs` 抵抗の自己発熱(電力×熱抵抗で温まり、温度係数で値が変わるのを落ち着くまで計算。CLI `heat`/`thermal`、画面は解析タブの「自己発熱」)
- `heat_tran.rs` 温度の時間変化(過渡解析の電力 → 部品ごとの熱容量・熱抵抗 → 温度。部品どうしの熱の結合。半導体・抵抗は温度で値・モデルが戻る。CLI `heattran`、画面は解析タブの「自己発熱」の下)
- `coverage.rs` シミュレーションが知らないこと(モデルがない部品・汎用の標準値の部品・モデルの注意書き・試験用。CLI `coverage`、画面は解析タブの「モデルの前提」)
- `designcalc.rs` 初学者向けの値の計算 (足すときは `schematic/wizard.rs` の `CALCS` と `cli/src/design.rs` の `CALCS` にも)
- `filterdesign.rs` アクティブフィルタの設計 (バターワース・ベッセル・チェビシェフの極、RC・サレンキー・多重帰還の段、E12 / E24 / E96。`filter-design.md`)
- `spectrum.rs` の `thd` ひずみ率(整数周期に切ってフーリエ和。CLI `thd`、画面は過渡解析の波形の「ひずみ率 (THD)」)
- `tests_*.rs` は機能別 (555, logic, ac, noise, thermal ...)

## 解析の一覧 (CLAUDE.md から移した元の文、2026-12-15)

CLAUDE.md の sim-core の節の「解析」の行にあった説明 (何をするか・画面のファイル・CLI の命令)。CLAUDE.md には名前だけ残してある。解析を足したら、ここに 1 行足す。

- `paramsweep`
- `montecarlo`
- `worstcase`
- `sensitivity`
- `psrr`
- `cmrr`
- `troubleshoot`
- `loopgain`(ナイキスト・ニコルスの印も)
- `polezero`
- `rootlocus`(根軌跡)
- `impedance`
- `measure`
- `stepmetrics`
- `power`
- `spec`
- `ratings`
- `ripple`
- `fault`
- `chain`
- `coverage`
- `battery`(電池の持ち時間: 過渡解析の平均の電流と、残量を減らして DC で探す止まる残量。画面は `schematic/battery.rs`)`tran_ratings`(一瞬だけの定格の超え: 過渡の波形でトランジスタ・ダイオードの電圧と IC のピンを電源と GND と。逆起電力・チャタリング。画面は波形の窓の上、CLI `tran` の `peaks`。トランジスタの接合部の温度も)`tran_power`(過渡の波形から部品の電力 `part_power` (モデルの中の抵抗・ダイオード・トランジスタ・スイッチの V×I の和)・時間の範囲の平均・実効値・積分 `window`・過渡熱抵抗の段 `package_thermal` (データシートの Zth か、形の目安の 4 段を θJA・θJC に合わせる)・接合部の温度 `junction_temperature`・全トランジスタの `P(REF)` の信号。画面は波形の W の軸とカーソルの間の数、CLI `tran` の `P(part)`・`window=`)`misuse`(使う人の誤り: 逆接続・高すぎる電源・コネクタのショートで部品の定格。画面 `schematic/misuse_ui.rs`、CLI `misuse`)`inrush`(突入電流: 電源を入れた瞬間のピーク・I²t と通り道の部品の定格。画面 `schematic/inrush.rs`、CLI `inrush`)`budget`(電源の予算表: レールの木・あと何 mA・レギュレータの発熱。画面 `schematic/budget.rs`、CLI `budget`)`supplynoise`(電源の雑音の予算: 負荷から電源までの DC-DC・フィルタ・LDO の鎖で、段ごとのリップル・部品の雑音・下げた dB・LC の共振。画面 `schematic/supply_noise_ui.rs`、CLI `supplynoise`)`filterres`(フィルタの共振の点検: LC・ビーズの山と Q・ダンピングの案・DC-DC の入力の Middlebrook。画面 `schematic/filter_res_ui.rs`、CLI `filterres`)`adcread`(ADC が DC の動作点で読むコードと、データシートの雑音の表からの揺れ・実効の分解能。表は `adcnoise_*.txt`。画面 `schematic/adc_ui.rs`、CLI `adc`)`adcmeasure`(ADC で測る量の表: 条件 (リレー・スイッチ・部品の値) を入れ、測る物 (ネットの間の電圧・抵抗・電流か部品の値) を試す値で、読み・測る量での揺れ・止まって見える桁・公差と温度係数と漏れの誤差。温度センサーは °C で。表は `Schematic.adc_measures`(`sch-core/adc_measure.rs`)。画面 `schematic/adc_measure_ui.rs`、CLI `adcmeasure`、サンプル `adc_measure`)`timelog`(長い時間の記録: 見出しの名前で列・平均・揺れ・ドリフト/時・温度係数 (時刻と温度を同時に当てはめ)。画面 `schematic/time_log.rs`、CLI `timelog`)`poweron`(最初の電源投入: 電流制限の値と正常な電流の範囲。画面 `power_on_guide.rs`、CLI `poweron`)`leakage`(汚れの漏れの点検: 高い電圧のネットからゲート・ベースへの漏れの抵抗を振って壊れ始める値。画面 `schematic/leakage_ui.rs`、CLI `leak`)`valuefit`(スペックの目標から部品の値を探す。画面 `schematic/value_fit_ui.rs`、CLI `fitvalues`)`antires`(値の違うバイパスコンデンサの反共振。画面 `schematic/antires_ui.rs`、CLI `antires`)`settle`(スイッチング電源を落ち着くまで解いて、効率・リップル・部品の損失と、効率の曲線。画面 `schematic/settle_ui.rs`、CLI `settle`)`supplyplan`(電源の検証プラン: 起動・負荷・急変・短絡の合否の表。画面 `schematic/supply_plan_ui.rs`、CLI `supplyplan`)`soa`(トランジスタの安全動作領域。画面 `schematic/soa_ui.rs`、CLI `soa`)`asbuilt`(実測の条件: 部品の実測値・発生器の出力抵抗・部屋の温度を `Circuit` に入れる。画面 `schematic/bench_cond.rs`、CLI `asbuilt`)`tran_thermal`(発熱を入れた過渡解析: トランジスタの接合部の温度を計算の途中でモデルに戻す、`T(REF)`。画面は過渡解析の「発熱を入れる」、CLI `tran ... heat=1`)

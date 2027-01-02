# sim-core: 自己発熱・インピーダンス・最悪ケース・ループゲイン・極と零など、解析の個別の記録

(`docs/code-notes/sim-core.md` の目次から分けた。内容は元のまま)

## selfheat.rs (抵抗・ダイオード・トランジスタの自己発熱)
`self_heat(&Circuit, &[Heater], t_amb)`: 電流の流れる部品が `P·θ` だけ温まり、抵抗は温度係数(`tc1`/`tc2`、27 ℃ からの差)で値が変わり、ダイオード・LED・BJT・MOSFET はモデルが部品の温度になり(`Circuit::at_temperatures(周囲, &[(素子名, 温度)])`、`heat_tran` と同じ。電力は DC の `I·V`)、電流と電力が変わる、の不動点を求める(直流の定常状態。候補 H1、2026-11-15)。1回目は全部品が周囲温度の「冷えた」答え(`cold`)、そのあと温度を動かしながら動作点をやり直し、動きが 1e-6 K を切ったら終わり(最大60回)。歩幅は部品ごとに前の 2 回の割線から 1/(1−傾き)(初回と暴走の向きは 0.6)、動作点は前の回の答えから解く(`dc_op_from`)。ふつう 3〜5 回(`performance.md` の「自己発熱の繰り返しが遅かった」)。温度が 1000 ℃ を超えると熱暴走として `SimError::Invalid`。`Heater` は部品1つ(ライブラリ部品の中の抵抗は `REF.` で始まる名前で集め、1つの温度を共有)。部品の熱(`part_power`): ふつうの部品と電池は、中の抵抗・ダイオード・トランジスタの電力の和。ライブラリ部品(`Heater.through_pins`、`Kind::Custom` で記号が電池でないもの)は、中の**全部の素子**(制御電源も)の吸う電力の和 = ピンから入る電力(テレゲンの定理)。ただし電力を出している独立電源は除く(電池の起電力は熱でなく蓄え)。電源ピンの間の独立電流源(オペアンプの静止電流)は熱に入る。全体で負なら 0。前は抵抗・ダイオード・トランジスタだけを数えていて、レギュレータの (入力 − 出力) × 電流(制御電源が受け持つ)が入らず(7805 で 0.000003 W)、入力が 0 V のときは出力の頭打ちの 1 kΩ に数千 V がかかる見かけの電力を熱としていた(`variable_supply` の LM317 が 1587 W で 1000 ℃ を超える誤り。2026-11-16 に直した。いまは 7805 0.39 W・+16.5 K、充電 IC の `li_ion_cell_charge` U1 1.34 W・+134 K)。`heaters_from_schematic` は `Component.theta`(K/W。0 ならライブラリの `PartRatings.theta_ja`(データシートの最小のパッドの θJA、2026-11-17)、無ければ `default_theta` = 85 K ÷ パッケージの定格電力。定格が分からなければ 100)と `Component.tc_ppm`(0 ならモデルの `TC=` = `Circuit.tempcos`)から作る。熱の広がり(基板・隣の部品)はシミュレーションせず θ にまとめる。基板を回路図に反映していると、ピンにつながった銅のコンダクタンスを足す(`part_theta`。3 つ目の引数 `copper`、`pcb-core/heat_copper.md`)。θ はケースで分ける(候補 H5、2026-11-16): θ = θjc + 1/(1/(θ − θjc) + G_銅 + 1/θ_放熱板)(`split_theta`)。θjc は `theta_jc(comp)`(部品の `theta_jc` → ライブラリの `PartRatings.theta_jc` → θ × 12/110 の目安。目安かどうかも返す。θ を超えない)、放熱板は `Component.heatsink`(ケースから空気、取り付けを含む K/W、0 で無し)。銅も放熱板も無ければ θ のまま。画面は表の θ の横の「放熱」(θjc は目安なら「?」、放熱板を入れると「放熱✓」と、銅込みと同じ「→ θ」)。部品作成フォームの定格に「熱抵抗 θjc」。CLI `thermal REF jc= sink=`、`heat` に `theta_jc_k_per_w`・`heatsink_k_per_w`。値の計算 `cooling_design` の銅の面積も θca にだけ銅を並べる(放熱板の側は前から θjc + θcs + θsa)。過渡(`heat_tran`)の Foster の段は、θ の残り(放熱板・銅込みの θ − ΣR)が 1 段になるので、放熱板はそこに効く。基板を回路図に反映しているときは、電力の大きい部品の θ と部品どうしの熱の結合を基板の格子から取る(`board_heaters`・`heaters_with_matrix`・`self_heat_coupled`、過渡は `network_from_matrix`・`nodes_with_matrix`。`pcb-core/thermal.md` の段 ②)。定格の点検(`check_ratings` の電力)は、放熱板のある部品にはパッケージの空気中の目安(TO-220 で 2 W)ではなく、(上限の温度 − 25 ℃) ÷ 放熱板込みの θ を使う(「放熱板つきの目安」。データシートの p_max があればそちら)。同梱のサンプルが定格を超えないことを見る試験は、`regulator_heatsink` の U1(放熱板なしで熱すぎるのを見せる部品)だけ外す。サンプル `regulator_heatsink`(LM7805 を 2 つ、12 V → 5 V・0.5 A で 3.5 W。θ 50 K/W(ライブラリ部品の行の値)、θjc は目安 5.45。U1 は放熱板なしで +177 K・上限超え、U2 は 10 K/W の放熱板で θ 13.6・+48 K。試験 `heatsink_sample_keeps_the_regulator_on_the_sink_cool`)。試験 `copper_and_a_heat_sink_act_beyond_the_case_only`、CLI の `a_heat_sink_cools_a_part_only_beyond_its_case`。対象は `Kind::Resistor`・`Custom` の抵抗と、`Diode`・`Led`・`Npn`・`Custom` の中のダイオード・BJT・MOSFET(ライブラリ部品のマクロモデルの中の素子も、その部品の温度)。`HeatedPart.junctions` は中の接合の数、`junction_v` は接合が 1 つの部品の、冷えたときと温まったときの電圧(ダイオード a−k、トランジスタ C−E / D−S)。画面の「値の変化」の列はこれを mV で出す(半導体だけの部品は温度係数の欄を「—」)。CLI の `heat` は `junctions`・`junction_cold_v`・`junction_warm_v`。ベースを分圧で決めた BJT は温まると電流が増え、それでさらに温まる(正の帰還)。コレクタの抵抗で頭打ちになれば落ち着き、ならなければ 1000 ℃ を超えて熱暴走の誤りになる。温度の上限の点検(候補 H2、2026-11-15): `ratings.rs` の `check_temperatures(sch, parts, 周囲)` が、自己発熱の結果の部品の温度を `temperature_limit`(部品の `Component.t_max` → ライブラリの `PartRatings.t_max` → 種類の目安: 抵抗 155 ℃・70 ℃ から下げる、ダイオード/NPN 150 ℃・25 ℃、LED 100 ℃、接合のある IC 125 ℃、接合のないライブラリ部品は抵抗あつかい)と比べる。上限を超えたら Over、周囲から上限までの 8 割(計算機の目標と同じ)を超えたら Caution。定格電力(ライブラリの `p_max`、無ければ抵抗はパッケージの目安)があり周囲が `derate_from` を超えるときは、`p × (t_max − 周囲) / (t_max − derate_from)` と比べて超えたら Over。メーカーのシリーズの抵抗は `series.rs` が `derate_zero_c`・`derate_from_c` を `t_max`・`derate_from` に入れる。画面は自己発熱の表の「上限 ℃」の列(編集でき、目安には「?」)と、上昇の色と、表の下の ⚠ の行(ホバーで直し方)。CLI は `heat` の `t_max_c`・`t_max_from`・`margin_k`・`derated_power_w`・`temperature` と `temperature_problems`、`thermal REF tmax=`。部品作成フォームの定格に「最高温度」「電力を下げ始める温度」。試験 `ratings.rs` の `temp_tests`、CLI の `heat_judges_each_part_against_its_temperature_limit_and_lowered_rating`。サンプル `bjt_self_heat`(Q1: エミッタ抵抗なし 5.5→12.4 mA・33 K、Q2: エミッタ 100 Ω で 5.3→5.5 mA)、試験 `selfheat.rs` の `a_diode_that_warms_itself_drops_less_voltage_in_the_steady_state`(1.2〜2.6 mV/K)と CLI の `a_transistor_without_an_emitter_resistor_draws_more_current_as_it_warms`。CLI `heat` / `thermal`、画面は解析タブの「自己発熱」。
資料: ROHM 64AN040J(GMR シリーズの抵抗体〜端子の熱抵抗 9.5 K/W、一般品 31 K/W。基板の銅箔は厚く・面積が広く・多層ほど温度上昇が小さい)。

## ambient.rs (周囲の温度を振る、候補 H8、2026-11-16)
`ambient_sweep(sch, circuit, heaters, mutual, 開始, 終了, 刻み)`: 周囲の温度ごとに `self_heat_coupled` を解き(部品は周囲 + 自分の熱の上昇。ふつうの温度スイープ `temp_sweep` は部品を周囲と同じ温度にする)、`check_temperatures` で上限と比べる。部品ごとの最悪ケース `PartWorst`: いちばん熱い温度とその周囲、上限(目安かどうか)、上限に届く周囲 `over_from`(点の間は直線、最初から超えていれば開始の温度)、注意の帯に入る周囲、範囲の両端での上昇、温度で下げた定格電力を超えるか。上限までの余裕の小さい順。動くネット `NetDrift`(両端と最小・最大、動きの大きい順に 8)。ある周囲で自己発熱が落ち着かなければ(1000 ℃ を超える熱暴走)そこで止めて `runaway` に。200 点まで。基板を反映していれば、範囲の真ん中の周囲で作った熱抵抗の行列を使う(配線の温度の 2 回目は入れない)。画面は解析タブの「自己発熱」の下の「周囲の温度を振る (最悪ケース)」(`schematic/ambient_ui.rs`: 開始・終了・刻み、表(部品・いちばん熱い・上限・上限に届く周囲・上昇)、定格電力の ⚠、動くところ、部品の温度と上限の点線のグラフ)。撮影用 `--section selfheat --ambient-sweep 開始 終了 刻み`。CLI `heatsweep FROM TO STEP`。サンプルで見えること: `regulator_heatsink` の U2 は周囲によらず 48 K 上がるので、上限 125 ℃(目安)に周囲 約 77 ℃ で届く(U1 は最初から超えている)。`bjt_self_heat` は、エミッタ抵抗の無い Q1 が温まると電流が増えて飽和に近づき、コレクタの抵抗 R3 が 0 ℃ で +2.7 K から 80 ℃ で +170 K、周囲 54 ℃ で上限 155 ℃ に届き、温度で下げた定格電力も超える。C1 は 10.06 → 2.91 V。エミッタ抵抗のある Q2 側はほとんど変わらない。試験 `ambient.rs` の 2 件、CLI の `heatsweep_finds_the_ambient_where_a_part_reaches_its_limit`。

## heat_tran.rs (温度の時間変化: Q1 と RS1 のような部品の熱)
`heat_tran(&Circuit, &[ThermalNode], &[ThermalLink], t_amb, &TranSettings)`: 過渡解析の電力(抵抗 `I²R`・ダイオード/BJT/MOSFET `I·V`。負の電力は0。ライブラリ部品は `self_heat` と同じく中の全部の素子の和、時刻ごと。`element_power` は 2 端子の素子を第1・第2の節点の間の電圧 × 電流で)を、部品ごとの熱の1段(熱容量 `cth` と周囲への熱抵抗 `θ`)に入れて温度の上昇 `u(t)` を出す。`C·du/dt = P − u/θ − Σ(u − u_相手)/θ_結合` を、過渡解析の時間点で後退オイラー(電力は区間の両端の平均)。`ThermalLink` は2つの部品の間の熱抵抗(基板の銅を通る熱。`couple=A:B:K/W`)。`cth = 0` の部品は電力に即座に追従する(定常値。短いパルスには高すぎる)。温度係数のある抵抗と、ダイオード・BJT・MOSFET は、**電力で重みを付けた平均の温度**(部品が電力を出している間の平均)で値・モデルを決め直して過渡解析をやり直す(最大8回、0.001 K で収束。歩幅は `self_heat` と同じ割線。熱は秒、回路はミリ秒で落ち着くので「ゆるい連成」)。半導体は `Circuit::at_temperatures(周囲, &[(素子名, 温度)])`(`temperature.rs`。`at_temperature` と同じ式を素子ごとの温度で)。1回目の(冷えた)実行は `HeatTran.cold` に残り、CLI の `moved` は、冷えた実行と最後の実行の節点電圧の差(部品の電力が半分以上ある最後の時刻での値)。平均の温度は、パルスの終わりの最高温度より低いので、半導体への戻りは控えめに出る。結果の `added_by_neighbours_k` は、結合を外したときとの差(相手から受けた熱。熱を逃がす側は負になる)。CLI は `heattran`、θ・cth・tc は `thermal REF theta= cth= tc=`(`Component.cth`)。
- 過渡熱抵抗の多段(候補 H3、2026-11-15): `ThermalNode.zth` に Foster の段 `[R K/W, τ s]`(部品の `Component.zth`、無ければライブラリの `PartRatings.zth`)。`stages_of` が段を (R, C = τ/R) にし、θ の残り(θ − ΣR、ケースから空気・基板)を熱容量 `cth` の 1 段として足す(zth が無ければ (θ, cth) の 1 段で、前と同じ)。`integrate` は段ごとに未知数を持ち、部品の上昇は段の和。部品どうしの結合の熱 (U_a − U_b)/θ は、その部品の全部の段から出て相手の全部の段に入る(Foster の段は物理の層ではないので近似)。`HeatTranPart.stages` に段の数。当てはめは `sch-core/zth.rs` の `fit_foster(点, 最大段数)` (2026-12-18 に sim-core から移した。部品の表 `part_lib::mosfet` が段を作るため。`sim_core` からも同じ名前で使える): 時定数を点の時間の範囲に対数で等間隔に置き、広がりと位置を格子で探し(各々で全部の部分集合の非負の最小二乗。相対誤差)、そのあと時定数を 1 つずつ掛け算で動かして詰める。部品作成フォームの定格に「過渡熱抵抗 (Zth、短いパルスの温度)」(曲線の点・「グラフから読む」(`graph_reader::Dest::Zth`、両対数)・「段に当てはめる」・段)。CLI は `thermal REF zth=R:τ,...`(`zth=0` で消す)と `zthfit=t:z,...`(当てはめて入れ、`fit` にずれと合計)、`heattran` の `heat_stages`。同梱の部品では PANJIT の 600 V の MOSFET (`part_lib::mosfet`) がデータシートの曲線から段を持つ。試験 `zth.rs`(3 段を曲線から 1 % で見つけ直す・点の不足)、`zth_stages_give_the_fast_rise_of_a_short_pulse`(式 `P·ΣR(1−e^(−t/τ))` と 3 % 以内、1 段では山が 2 割以上低い、θ の残りの段)、フォームの `the_zth_stages_and_the_temperature_limits_are_saved_and_read_back`、CLI の `heattran_warms_a_part_by_the_pulse_not_by_the_steady_state`。
- 最高温度の点検(候補 H4、2026-11-15): `ratings.rs` の `check_peak_temperatures` が、部品ごとの最高温度(周囲 + `rise_peak`)を上限と、平均の電力 `power_mean` を周囲温度で下げた定格と比べる(`check_temperatures` と同じ判定。`HeatTranPart.junctions` で接合のある部品の目安を選ぶ)。文に「いちばん熱いのは何秒」を足す。画面は「温度の時間変化」の表の「上限 ℃」(編集でき、目安には ?)・上昇(最大)の色・表の下の ⚠、グラフに上限に近い部品の上限を同じ色の点線で描く(縦の目盛りも上限まで広げる)。CLI `heattran` に `t_max_c`・`t_max_from`・`margin_at_peak_k`・`derated_power_w`・`temperature` と `temperature_problems`。撮影用の起動引数 `--ambient C`・`--heattran 部品 時間`(`--section selfheat` と)。試験 `the_peak_of_a_pulse_is_what_meets_the_limit`、CLI の `heattran_warms_a_part_by_the_pulse_not_by_the_steady_state`(30 ℃ の上限を山が一瞬超える)。
- 検算: パルス 1 s・0.25 W・100 K/W・0.05 J/K(τ=5 s)で 25(1−e^(−0.2)) = 4.53 K (`heat_tran.rs` のテスト)。短いパルスの上昇は、ほぼ `P·t / C` で、θ にはあまり依らない(熱容量が効く)。
- 資料にない数字は推測: Q1 の過渡の熱応答(NDT3055L のデータシート図 11 は画像で、数値を読めていない)、RS1 の熱容量、Q1-RS1 間の熱抵抗。画面は解析タブの「自己発熱」の下(`schematic/selfheat_tran.rs`)。

## coverage.rs (シミュレーションが知らないこと)
`model_coverage(&Schematic)` が全シートの部品を見て、`ModelCoverage` を返す: `ignored`(カスタム部品でモデルが無い。`from_schematic.rs` が回路に入れずに警告にするもの)・`generic`(基本のダイオード・LED・NPN。標準の値で計算している)・`caveats`(ライブラリのモデルの `limits`)・`test_sources`(`sim_only`)・`total`(記号とピンヘッダを除いた部品数)。抵抗・コンデンサ・コイルは理想の素子として数えない(ESR などは値の欄に書いた分だけ)。CLI は `coverage` と、`dc`/`tran`/`ac` の答えの `models`。画面は解析タブの「モデルの前提」(`schematic/coverage.rs`。`rev` ごとに計算し直す)と、モデルが無い部品があるときの解析タブの上の ⚠ の1行。マイクロオームメーターの回路(190 部品)では、モデル無し 2(SB1・UADC)・汎用 10(LED)・注意書き 56・試験用 7。テスト `coverage::tests`、CLI `coverage_lists_what_the_simulation_guesses_and_the_answers_carry_the_counts`。

## 発振回路の反転での空振りを減らす(2026-10-31)
マルチバイブレータ・ラッチの反転は「古い状態の近くに解が無い」瞬間で、そこでの素朴ニュートン反復は 150 回さまよって収束しない(周期でも這い寄りでもなく、成功する時も運)。`led_blinker` の過渡は 41 万回の線形解のうち 76% がこの空振りだった。2 つ直した(`tran.rs`):
- 反転を越えて最大の刻みで着地した刻みは、誤差の再判定で捨てない(`jumped`)。捨てても同じ着地を最大 12 回(`rejects` の上限)繰り返すだけだった。
- すでに最小刻みの 64 倍以下で失敗したら、4 回目を待たず最大の刻みをすぐ試す(`SNAP_EARLY`)。端の時刻は刻み幅の千分の一以下の精度で決まる。
結果: `led_blinker` 3.2 s → 0.8 s、`logic_blinker` 1.05 s → 0.34 s。端の時刻は旧版と最大 1 ms(刻みの半分)ずれるが、刻みを 1/10 にした基準との差は元から数 ms あり、同程度。片方だけでは遅い(着地を捨てない: 1.7 s、早く着地: 2.8 s)。
- (2026-11-12)最大の刻みで着地しても、反転はその刻みのどこかで起きている。そのまま採ると、端がその刻み全体に引かれ、後ろのデジタル入力にも刻みの長さだけ遅れて届いていた(配線を反映した総合デモで、555 の出力から 74HC04 の出力 `CLK` まで 10 µs 遅れる縁が 12 本中 6 本。配線なしは 7 ns)。着地したら、失敗した刻みとの間を対数で二分し、着地するいちばん短い刻みを探して採る(`JUMP_SEARCH` = 16 倍まで。失敗の解は 40 反復で打ち切る)。遅れは全部の縁で 10〜16 ns になり、`OSC` の縁は配線なしと 0.2 µs 以内でそろう。配線なしの総合デモ・`ne555_blinker` などジャンプしない回路の結果はビット単位で同じ。`led_blinker` は 14 926 → 14 510 点・0.63 → 0.60 秒。配線を反映した総合デモは 6 125 → 9 875 点・2.2 → 3.0 秒: 大きな後退オイラーの刻みが消していたリンギング(C1 の ESL の電流、555 のモデルの台形則の振動)を、刻みが追うようになったため。
- (2026-11-12)**反転の途中を小さな刻みで進む**(`tran.rs` の `CRAWL`・`CRAWL_CAP`): `led_blinker` は ngspice の 10 倍遅かった(0.60 秒と 0.058 秒)。反復の 65% が失敗した試行(1 回 300 反復 = 普通 150 + 線探索 150)で、反転 1 回に最大 64 回。トランジスタに接合容量がある反転は数 µs かけて連続に進み、`h_min` より小さい刻み(30〜120 ns)なら 3〜4 反復で解ける。ところが、小さい刻みが通るたびに次の刻みを `h_min` に引き上げて失敗し、最大の刻みへの跳び(`SNAP_EARLY`)も 8〜9 回失敗して、0.1 µs 進むのに約 2700 反復かかっていた。直し: 跳びが着地せず短い刻みが通ったら「反転の途中」として、(1) 次の刻みは前の 2 倍(`h_min` に引き上げない)、(2) 最初の試行は普通のニュートン法 20 反復まで(`newton_plain_capped`。通らなければ縮める)、(3) 跳びは 2 回目の失敗から(すぐには跳ばない)、(4) 刻みは後退オイラー。(4) が無いと、台形則が点ごとに符号の変わる振動を残し、誤差の判定が刻みを数 µs に数十 ms 留めて点数が 27 万に増えた。刻みが 64 `h_min` 以上で一度に通るか、跳びが着地したら終わる。結果: `led_blinker` 0.60 → 0.23 秒、14 510 → 5 558 点。端の時刻は旧版と 0.6 ms 以内(刻みは 2 ms)、周期は刻み 1/10・許容 1e-6 の基準と同じ 0.556 秒。同梱の他のサンプルは点数・時間とも変わらない(ベンチと全サンプルの過渡で確認)。代わりに、接合容量の無いトランジスタの合成テスト(`tests_blinker` の 3 つ。反転が一瞬)は約 2 倍遅くなった(0.63 → 1.25 秒など): 小さい刻みが「2 倍で失敗して半分で通る」を繰り返して反転に這い寄るだけで越えられず、跳びが 2 回目の失敗まで遅れる。這い寄りを 8 回続けたら状態を抜ける案は、`led_blinker` 自身にも 30 回ほどの這い寄りがあって 0.44 秒に戻ったので採らなかった。
- (同じ日)**反転の途中の再試行も短く**: 合成テストの遅れは、反転の途中で縮めたあとの再試行(普通の `newton`)が、普通の試行を 150 反復まで回して線探索で通っていた分だった(反復の約 2/3、34 万)。反転の途中は、跳び以外の 4 回目までの試行を全部 20 反復までの普通の試行にした(`CRAWL_CAP`)。合成テストは `astable…` 1.26 → 0.51 秒、`symmetric…` 2.36 → 0.57 秒、`slower…` 0.40 → 0.15 秒で、反転の途中の扱いを入れる前(0.63・1.07・0.31 秒)より速い。`led_blinker` は端の時刻・点数とも同じ(0.22 秒・5 558 点)、同梱の他のサンプルも点数・時間とも同じ。
試して効かなかったこと: 反復の進み具合(最良の誤差が更新されない回数)で早く切る — 成功する這い寄りと失敗が区別できない(最大の停滞幅は両方 100 前後)。

## impedance.rs (ネットから見たインピーダンス、2026-10-31)
`impedance_analysis(circuit, node, reference, remove, settings)`: 回路を複製し、`remove` の部品を外し、すべての電源の AC を切り(直流の値は残す。動作点は同じ)、`Ztest`(AC 1 A の電流源、基準→ネット)を足して `ac_analysis` を呼ぶ。Z = V(ネット) − V(基準)。小信号の部分は AC解析と完全に同じなので、BJT の容量・飽和するコイル・配線の抵抗(`from_schematic_with_layout`)もそのまま入る。電源ラインは `remove` なし(電源は短絡)、段の出力インピーダンスは負荷を、入力インピーダンスは信号源とその直列抵抗を `remove` で外してその先のネットを見る(V/I の比で割る方式にしなかったのは、電流の向きの約束を使う人に覚えさせないため)。
`z_extrema(freq, mag, min_db)` は |Z| の山(並列共振)と谷(直列共振)。隣の極値との差が両側とも `min_db`(画面・CLI は 3 dB)以上のものだけ。`character(phase)` は位相 ±45° で「コイル/コンデンサ/抵抗に見える」。CLI は `zout`、画面は解析タブの「インピーダンス」(`schematic/impedance.rs`。「回路図で選ぶ」は `noise_pick` の仕組みを `z_pick` で分けて共用)、サンプルは `rail_impedance.schjson`(ケーブル L1 100n + R1 50m の先に電解・10µ・100n のコンデンサ。山は 224 kHz、谷は 2 MHz)。

## poweron.rs (最初の電源投入のガイド、2026-11-18、候補 B1)

`power_on(circuit, heaters, &PowerOnSettings)`: 回路図の電源(`psrr::supply_sources` と同じ、部品の中ではない直流の電圧源で 0 V でないもの)のうち、DC 動作点で電力を**出している**ものごとに、出す電流 `nominal`(A)、正常なら流れる範囲 `min`〜`max`、電流制限の値 `limit`、効く部品 `parts`(その部品だけを端にしたときの変化)。電力を受け取る電源(充電されるセル)は電源に数えない。
- 範囲は `worst_case` の近道と同じ作り: 許容差のある部品(`worstcase::tolerance`。`tol_v` で電源自身も)とモデルのデータシートの min / max(`montecarlo::spread_swings`、`spreads`)を 1 つずつ両端に置いて解く(1 回の DC で全部の電源の電流が出るので、電源ごとに解き直さない)。電流を上げる向き・下げる向きにそろえた 2 つの角を電源ごとに実際に解く(`worst_case` の「1 回裏返す」は省いた。角の値と各部品単独の値の広い方を取る)。
- 自己発熱: 発熱する部品(`heaters_from_schematic`)があれば `self_heat` の温まった点の電流 `warm` を出し、冷たい点との差を、動いた側の端にだけ足す(冷たい角 + 温まりの差。温まりは許容差と独立とみなす近似)。
- 制限 `limit` = `nice_up(max × margin)`(既定 1.5 倍、1-1.2-1.5-2-2.5-3-4-5-6-8 の切り上げ)、下限 `LIMIT_FLOOR` = 10 mA(電源のつまみの細かさ)。電源を入れた瞬間はコンデンサの充電で制限に当たってよい(画面の手順に書いた)。
- 判定 `SupplyCurrent::judge(測った A)` → `Reading`: 制限の 95 % 以上(CC に入っている)か上の端の 2 倍超は `MuchHigh`(すぐ切る)、上の端超は `High`、下の端の 1/10 未満 `Nothing`、1/2 未満 `MuchLow`、下の端未満 `Low`、ほかは `Normal`。`Reading::causes()` は疑う所(日本語、上から順に。多い: ショート・向き違い・違う部品・極性・熱い部品、少ない: 付け忘れ・はんだ不良・IC が動いていない・値違い)。
- 範囲に入らないもの: モデルの無い部品(ファームで変わるマイコン、コネクタの先)。画面と CLI の注記に書いた。
- 動き続ける回路 (2026-11-19、使いやすさの点検 5 回目): 555 の点滅回路の DC 動作点は、タイマーが途中で止まった状態 (TH = 1/3 Vcc・出力 Low・LED 消灯) で、実物では流れない。`steady_stats` が過渡解析の後半の (時間平均・最小・最大) を出し、`runs_away_from_dc` (平均が 5 % 超ずれるか、10 % 超振れる。0 付近は floor) で DC と違えば、`PowerOn::apply_running` が電源の電流を後半の平均に置き換える: 範囲は平均との比で動かし (許容差の効きは同じくらいとみなす)、電流制限は後半の最大も覆う。元の DC の値は `SupplyCurrent::running` (`Running { mean, min, max, dc }`)。過渡解析を解くのは呼ぶ側 (画面は `SchEditor::running_tran`、CLI は `poweron tran=`)。
- 試験 `tests_poweron.rs`: 抵抗 2 本の角が厳密に 5/525・5/475 A、制限 20 mA、温まりが動いた側だけ広げる、充電されるセルを電源に数えない、電源が無いときのエラー、`nice_up`、判定の段。サンプル `power_on.schjson`(9 V → 1N4007 → 7805 → LED+330Ω と 1kΩ): 17.4 mA、16.0〜19.0 mA(いちばん効くのは 7805 の出力電圧の spread `U1:vout`、次に R1・R2 の 5 %)、制限 30 mA。

## battery.rs (電池の持ち時間、2026-11-18、候補 B2)

- 電池の部品 (`batteries`): ライブラリの電池 (`AA_ALKALINE`・`CR2032`・`LIION_18650` など) は、モデルの params に `capacity_mah` と `rint` を持ち、モデルの中のノード `soc` に残量 (1 = 満充電) を持つ。電池の電流は素子 `Bv` (`I(BT1.Bv)`、出している向きが負)。モデルの 1 つ目のピンが +、2 つ目が -。
- 平均の電流: 過渡解析の `from`〜`to` の台形の平均と最大 (`to <= from` なら後半の半分)。間欠の負荷 (眠る・起きる) は、区間を周期のちょうど整数倍にしないと平均がずれる (サンプルで、後半の 150 ms にパルスが 1 回しか入らず 4.3 mA と出た。2 周期の 100〜300 ms で 5.96 mA)。画面の欄のホバーにも書いた。
- 止まる残量: 条件 (ネットが `v_min` 以上) があれば、電池の残量を `with_charge` で変えて (モデルの `Bpull` が時刻 1 µs までと DC で残量を止めておく値 `1000*(V(soc)-1)` の 1 を書き換える) DC 動作点を解き、条件を割る残量を二分法で 18 回探す。満充電で割るときはエラー (「満充電でも届きません」)、残量 0 でも割らなければ電池の終わりまで。レギュレータのドロップアウト・マイコンの下限がここで効く。DC は平均の負荷 (パルスの最大ではない) なので、パルスで内部抵抗の降下が 20 mV を超えるときは「少し早く止まることがある」と注記。
- 持ち時間 = 容量 × (1 − 止まる残量) ÷ 平均の電流。容量は小さい電流での値で、大電流・低温・劣化・自己放電は入らない (注記)。
- サンプル `battery_life.schjson`: 18650 → MCP1700 → 3V3、負荷は 1 mA (眠る) と 100 ms ごとに 5 ms の 100 mA。平均 5.96 mA、3V3 ≥ 3.2 V で残り 4 % (電池 3.20 V) で止まり、約 17 日 (417 時間)。U1 を AMS1117-3.3 (ドロップアウト 1.1 V) にすると、満充電 4.2 V でも 3.1 V しか出ず 3.2 V の条件は「届きません」、3.0 V の条件でも残量が大きく残って止まる (テスト `the_sample_lasts_as_its_average_current_and_the_regulator_say`)。
- 画面は回路図の解析の「確かめる」の「電池の持ち時間」(`app/src/schematic/battery.rs`、区間と条件はシートの設定 `"battery"` に保存)、CLI は `battery`。

## worstcase.rs (最悪ケース解析、2026-10-31)
**部品のモデルのばらつき (2026-11-11、M2)**: モデルの文の `* spread <素子> <min> <max> <何か>` を `spice_in.rs` の `add_subckt_instance` が読み、`Circuit::spreads`(`Spread{element: "U1.Vos", lo, hi, what}`)に入れる。名前の無い素子・値を変えられない素子は `warnings`。`montecarlo.rs` の `Swing`(`Rel(tol)` = 許容差 / `Abs(lo, hi)` = 値そのものの範囲)と `swing_to`・`spread_swings` で、モンテカルロ(範囲の中で一様)・最悪ケース(両端。`WcPart.range`、`tol` は 0)・感度の一覧(上の端)が、許容差の部品と同じに扱う。名前は `U1:offset`(画面は `variation.rs` の `varied_name` で「U1 の入力オフセット電圧 (データシートの min〜max)」)。外すときは呼ぶ側が `spreads` を空にする(画面のチェック `mc_in.spread`、CLI の `spread=off`)。ほかの解析は `spreads` を使わない。テスト `tests_variation.rs` の `a_models_spread_moves_between_the_data_sheets_ends_in_the_variation_analyses`。 同梱のモデルが使う `<何か>`: `offset`・`vout`・`vref`・`ib+`・`ib-`・`iq`・`iadj` (2026-11-15 にバイアス電流・電源電流・ADJ の電流を足した。CLI のテスト `worst_moves_an_op_amps_bias_current_from_typ_to_max_through_a_high_source_resistance`)。
`worst_case(circuit, &WcSettings)`: 許容差のある部品(抵抗・コンデンサ・コイルと、`tol_v` があれば直流電源。名前に `.` を含む部品の中の寄生分は除く)を1つずつ上の端・下の端に動かして結果の変化を見る(`WcPart.low/high`)。結果を大きくする向きにそろえた回路(角、コーナー)を**実際に解いて** `max`、小さくする向きで `min`。部品が全部同じ向きに効くとは限らないので、角の中で各部品を反対の端に替えたものを並列に解き、良くなる部品を替える(1回だけ。全部いっぺんに替えて悪くなったら、いちばん良くなる1つだけ)。設計値の回路も取りうる回路なので `min ≤ nominal ≤ max` に丸める。参考値として、各部品の効きの足し算 `min_sum/max_sum` と、二乗和の平方根 `min_rss/max_rss`(部品が無関係にずれるなら現実的な範囲)。1つの端が収束しない部品は `unsolved` に入れ、その端の変化は 0 とみなす。測るものは `McMeasure`(DC電圧・カットオフ・ステップ応答)で、`montecarlo.rs` の `measure` を共有。`monte_carlo` は電源をばらつかせない(`McSettings` の作り方が多いので足していない)ので、画面のばらつき解析は `WcSettings::from(&McSettings)`(`tol_v` = 0)で最悪ケースを出す。CLI は `worst`(`tol_v=` で電源も)、画面はばらつき解析の窓の左に「最悪ケース」と、ヒストグラムの赤い線(起動引数 `--mc ノード [ac]`)。

**合格率と Cpk (2026-11-16、V2)**: `mcyield.rs` の `McResult::yield_report(lo, hi)` → `YieldReport`。`monte_carlo` は各回の部品の置き場所を `McResult.draws`(解けた回ごと、`varied` の順に -1 下端〜+1 上端)に残す。合格率は 解けなかった回も不合格に数えて `passed / runs`、その 95 % の幅は Wilson(300 回が全部合格でも 98.7 % 以上としか言えない)。σ は n−1。`cpk` = 平均から近いほうの限度まで / 3σ(片側だけならその側)、`cp` = 幅 / 6σ(両側のときだけ)、σ = 0 なら出さない。`expected_out` は平均と σ の正規分布で外れる割合(部品は一様に動かすので実際の裾は細く、安全側。`erfc` は Numerical Recipes の近似)。不合格の原因 `culprits` は、**上に外れた回と下に外れた回を分けて**(まとめると、上では R2 が大きく下では小さく、打ち消し合う)、その側の不合格の回の置き場所の平均 − 合格した回の平均(`shift`)。並びは |shift| × その側の不合格の割合 `share`。画面は `schematic/variation.rs` の `yield_section`(結果の左の「合格の範囲」、合格率・Cpk・Cp・外れる見込み・不合格の回路で寄っていた部品、ヒストグラムの橙の下限・上限の線)。範囲は `mc_in.lo`/`mc_in.hi`(保存しない)で、空のまま実行するとスペックの表の同じ点の行(DC電圧、カットオフのときは -3dB 点。`spec_table.rs` の `spec_limits_for`)から入る。「表から」ボタンも。CLI は `mc ... lo= hi=` の `yield`。テスト `mcyield.rs`・`tests_variation.rs` の `yield_of_a_divider_against_a_requirement`・`variation_tests.rs` の `a_variation_run_takes_its_limits_from_the_spec_table`・CLI の `mc_spreads_a_divider...`。撮影: `divider_tolerance.schjson --spec 0 MID 2.45 2.52 --mc MID`。

**検証 (2026-11-02、`tests_worstcase.rs`)**: 近道(各部品を単独で動かす → 押す向きの角 → 1回だけ裏返す)は厳密な探索ではない。2^n 個の角をすべて解いた真の最大・最小と比べた。手で選んだ DC・AC(カットオフ)・過渡(行き過ぎ量)の回路(分圧器・ブリッジ・はしご・RC・2段 RC・ウィーンブリッジ・RLC)は、すべて一致した。ランダムな抵抗回路では、許容差 ±5% は 2000 回路で取りこぼし 0、±30% は 2000 回路中 2 件 (最大で範囲の 0.12%)、±60% は 1000 回路中 11 件 (最大で範囲の 0.98%)。許容差の内側のランダムな点が端の角を超えた例はなかった (端だけを見る前提は崩れなかった)。時間のかかる統計は `cargo test -p sim-core stress_random -- --ignored --nocapture`。過渡の指標 (行き過ぎ量) は、計算が短くて最終値が落ち着いていないと、指標そのものが不安定になり、内側の点が上限を超える (最初の設定の tstop 5 ms は、減衰の遅い角で足りなかった)。

## sensitivity.rs (感度、2026-11-09)
`sensitivity(circuit, &SensSettings{output, measure, step})`: 値のある部品(抵抗・コンデンサ・コイル・直流の電圧源と電流源。名前に `.` を含むモデルの中の部品は除く)を1つずつ `1±step`(画面は 1%)倍して、`measure`(`McMeasure`、ばらつき・最悪ケースと共有)を解き直す。中心差分で `per_percent`(部品が 1% 大きいときの結果の変化、結果の単位)と `elasticity`(結果の相対変化 ÷ 部品の相対変化。種類の違う部品を同じものさしで比べる)。上げたときと下げたときの変化が 1/4 以上違えば `bent`(まっすぐ動かない)。DC電圧を測るときは、値で結果が変わらないコンデンサとコイルを並べない。許容差は使わない(最悪ケースの `WcPart` は許容差の幅での効き。こちらは「どの部品を精度のいいものにすべきか」を許容差を決める前に見る)。単位は `McMeasure::unit()`(ばらつき・最悪ケースと共通にした)。CLI の `sens` は、回路図の値の文字列を書き換える別の実装のまま(`V(a,b)`・`I(部品)` を測れる)。

## cmrr.rs (同相除去比、2026-11-16、V4)
差動アンプ・計装アンプの CMRR。`cmrr_input_sources(c)`: 入力を揺らせる電圧源(モデルの中でないもの。AC の値があるもの → 直流 0 のもの → 残りの順)。`cmrr(c, &CmrrSettings{plus, minus, output, ac})`: ほかの AC を外し(`psrr.rs` の `with_supply_ripple` と同じ形の `driven`)、+ 側を 0.5 V・0°、− 側を 0.5 V・180° で揺らして差動ゲイン `Ad(OUT)`、両方 1 V・0° で同相ゲイン `Acm(OUT)` の 2 回の AC 解析。`cmrr_db` = 20 log |Ad/Acm|、Acm が Ad の 1e-10 より小さければ `CMRR_CAP_DB`(200 dB。抵抗が完全にそろうと Acm はソルバの誤差だけ)。`as_ac_result` で AC の窓に `CMRR`(比を re に入れた信号。dB がそのまま CMRR)・Ad・Acm の 3 本、`summary` は `psrr_summary` に −CMRR を渡して作る。`cmrr_spread(c, s, freq, tol_r, runs, seed)`: モデルの外の抵抗を全部 ±tol_r の中で一様に(`montecarlo::uniform`、並列)、1 点の CMRR を `runs` 回。`values` は小さい順、`quantile`、1 本だけ +tol にしたときの `alone`(低い = 効く順)。同梱のオペアンプのモデルは CMRR を持たない(part-lib の説明に「扱わないもの」)ので、答えは抵抗だけで決まる。画面とCLIは注意を出す。検算: 利得 10・R4 だけ 1 % 高い → 60.9 dB(式 Acm = G(1+δ)/(1+G(1+δ)) − G/(1+G))、1 % の抵抗の最悪の目安 (1+G)/4t = 48.8 dB を下回らない。画面は `schematic/cmrr.rs`(解析タブ「雑音と揺れ」の「同相除去比 (CMRR)」、`AcView.cmrr_run`、アイコン `Icon::DiffAmp`、上の欄に CMRR の数値と抵抗のばらつき(「抵抗の誤差 %」、既定 1、いちばん低い周波数で 300 回))、撮影 `--cmrr <+|-> <-|-> <出力>`(`-` は自動)。CLI `cmrr NET F0 F1 [plus=] [minus=] [tol_r=1] [runs=300]`。テスト: `cmrr.rs` の 3 件、`schematic/cmrr.rs` の 2 件、CLI `cmrr_of_the_difference_amplifier_sample...`。サンプル `cmrr_diffamp.schjson`。**最初の実装は熱解析のコミット e4493ccb に入っている**(別のセッションが作業フォルダごと add したため)。

## psrr.rs (電源除去比、2026-11-09)
`supply_sources(c)`: 揺らせる電源(モデルの中でない、0 でない直流の電圧源)。`with_supply_ripple(c, source)`: その電源だけに `ac = (1, 0)` を付け、ほかの電圧源・電流源の AC を外した回路(名前は大文字小文字を区別しない。無ければエラー)。これを `ac_analysis` すると、各ノードの「1 V の揺れのうち届く分」が出る。`psrr_summary(freq, gain_db)`: 除去比(= −ゲイン dB)の、いちばん低い周波数での値・いちばん悪い周波数と値・100 Hz/1 k/10 k/100 k/1 M/10 MHz(範囲内だけ、対数で補間)。同梱の IC のモデル(LDO・オペアンプ)は多くが中で電源を見ないので、IC の分は実物よりよく出る(画面と CLI で注意を出す)。テストは RC フィルタ(角 159 Hz の上で 20 dB/デケード)と、信号源の AC が外れること。

**インピーダンス・ループゲイン・極と零の検証 (2026-11-02、`tests_accuracy_ac.rs`)**: 手計算の厳密な答えと比べた。①インピーダンス: R・L・C をランダムに直列・並列に組んだ 300 回路 (25500 点)。回路の尺度 (部品のインピーダンスの大きさ) に対する誤差は 1e-7 未満 (測定 9e-8)。インピーダンス自体に対する相対誤差は、共振の深い谷 (|Z| が 0.14 Ω まで落ちる所) で 2e-5 まで大きくなるが、引き算の桁落ちで、1e-6 を超えたのは 25500 点中 1 点。位相誤差 3e-5 度。理想コイルの並列 (直流でどちらも短絡) は `Singular` になる (SPICE と同じ。表示は「電圧源のループや並列接続…」)。試験では巻線抵抗 1 mΩ を直列に入れた。②ループゲイン: 2 つの極を持つループ (利得 3〜5e5、極の位置を 4 通り) を R1・R2 のどちらで切っても、厳密な T = A·H の式と相対誤差 2e-6 以内 (測定 2.0e-6)。位相余裕は 0.001 度、交差周波数は 1e-6 の相対誤差で厳密な値と一致 (位相余裕 0.213 度の場合も)。③極と零: 緩衝器でつないだ段の連鎖 (極・零の位置が分かる) で、極 1〜5・零 0〜4 の位置の誤差は 1e-8 以下、複素共役の極 (RLC) は実部・虚部とも 1e-3 以内 (測定は 4 桁以上一致)。限界: 応答がピークの 1e-9 (180 dB) より下がる所は当てはめが無視するため、そこにある上側の極・零は見つからない (極 16 Hz〜16 MHz の 5 段では、見える下側 3 極だけが正しく見つかり、残差 0.4% で「良い当てはめ」と出る)。極・零が 6 桁にわたって交互に並ぶ (ゲインがあまり下がらない) 5 極 4 零は、厳密に見つかる。まだしていないこと: 実物のオペアンプ (マクロモデル) でのループゲインの位相余裕、ngspice との突き合わせ。

**実物のオペアンプモデルでのループゲインの検証 (2026-11-02、`tests_loopgain_parts.rs`)**: 同梱の LM324・LM358・MCP6001・MCP6002・NE5532・TL072 で、ボルテージフォロワ・非反転増幅 (×10)・反転増幅 (×−10) を、出力の容量負荷なしと 10 nF ありで組み (36 通り)、`loop_gain` を使わない側の答えと比べた。①閉ループ応答の整合: 通常の AC 解析の閉ループ応答 H が、H = (H∞·T + H0)/(1+T) (H∞ は理想の増幅率、H0 は最初の増幅段 `Eop` のゲインを 0 にした同じ回路の AC 解析) と一致する。不一致は最大 3.3e-8 (ループが単一なら、この式は厳密に成り立つ)。(H0 を高い周波数の値で代用すると 1e-4〜1e-3 の差が出る。容量負荷があると H0 自体が周波数で変わるため。) ②LM358 のモデルは 1e5 の増幅・10 Hz の極・出力 50 Ω・入力 2 MΩ なので、フォロワのループゲインを手計算した (帰還抵抗 100 Ω〜47 kΩ、負荷容量 0〜1 µF の 5 通り)。誤差は最大 5.6e-6。**注意: 同梱の 6 モデルは同じひな形 (増幅 → 極 1 つ → 出力抵抗) の単極モデルで、無負荷のフォロワの位相余裕は 90 度になる。** 実物の部品は第 2 の極を持ち、余裕はもっと小さい。このモデルで出る位相余裕は、負荷 (出力抵抗と負荷容量) による分だけで、実物の値ではない。(10 nF の負荷で、NE5532 のフォロワは 10 度、TL072 は 13 度、LM358 は 32 度。)

**2026-11-11 の変更**: 同梱のオペアンプのモデルをデータシートの typ に合わせた (`docs/model-policy.md`、`docs/models/opamps.md`)。最初の増幅段は `Eop` (電圧) から `Bgm` (電流、`limit` でスルーレートを決める) に変わったので、①の「ループを殺す」は `Bgm` を 0 A の電流源に置き換える。②の LM358 の手計算は、モデルの文から gm・Rp・Cp を読む (`lm358_gain_stage`)。TL072 は第2の極を持つので、無負荷のフォロワの位相余裕は 56 度 (ほかは 90 度)。10 nF の負荷での余裕の上限を 35 → 45 度にした (LM358 の GBW が 1 → 0.7 MHz になり、負荷での落ち方が小さくなった)。

## ひずみ率 THD(spectrum.rs の `thd`、2026-10-31)
`thd(t, v, f0, t0, t1, max_harmonic)`: 窓を**ちょうど整数周期**に切り(`periods = floor((t1-t0)·f0)`)、1周期 2048 点に線形補間で取り直し、k·f0 でのフーリエ和をそのまま取る。FFT の窓関数(Hann)だと山が隣のビンにもれて振幅が 1.4 dB まで落ちるので、THD には使わない。この方式なら振幅 A の正弦波が A、その3次 1% が 1% に読め(テスト)、基本波以外が何も無ければ THD+N も THD に一致する。`f0` を省くと `estimate_frequency`(平均を下から上へ横切る点の最初〜最後の間隔。2% の幅のヒステリシス付き、3 回以上の横切りが要る)。`Thd.points_per_period` は元の波形の1周期あたりの点数で、40 未満なら画面・CLI が「刻みを小さく」と注意する(点を結ぶ直線そのものがひずみになる)。THD = √(2〜N次の振幅² の和) / 基本波、THD+N = √(交流分の実効値² − 基本波² / 2) / (基本波/√2)。CLI は `thd`(直前の `tran` の結果。範囲を省くと最初の 1/5 を除く)、画面は過渡解析の波形の左「ひずみ率 (THD)」(範囲はスペクトル表示中なら解析範囲、そうでなければ表示中の時間範囲。基本周波数の欄は空欄で自動)。サンプルは `amp_clipping.schjson`(`opamp_amp` の入力を `SIN(0 0.4 1k)` にして出力を頭打ちに。THD 約 16%、0.1V なら 0.000%)。

## スペックの最悪ケース(spec.rs、2026-10-31)
`SpecKind::DcVoltageWorst` / `AcCutoffWorst`(`is_worst()`)。解析の結果ではなく回路から `worst_case` を呼ぶ種類で、`evaluate_worst(spec, &WorstCase)` が「最小と最大の**両方**が範囲に入っていれば合格」と判定し、`note` に最悪ケースの範囲と、外れる側・量を書く(`value` は設計値)。`measure`(結果から読む関数)は、この種類にはエラーを返す。`SpecKind::ALL` の末尾に足したので、`--spec` の番号と保存済みのファイルは変わらない(`key` は `dc_voltage_worst` / `ac_cutoff_worst`)。画面は `schematic/spec_table.rs` の `worst_for_spec`(許容差は「温度とばらつき」の欄の R・C・L。回路図の署名・許容差・周波数・ノードが同じ間は `worst_spec_cache` に残す。毎フレーム解かない)、CLI は `spec dc_voltage_worst NET LO HI [tol_r= tol_c= tol_l= tol_v= f=]`。対象は両方ともノード名(AC のカットオフも `V(...)` ではなくネット名)。

## loopgain.rs (ループゲイン、注入法、2026-10-31)
`loop_gain(circuit, 部品, 向き, 設定)`: ループの途中の2端子の部品(抵抗・コンデンサ・コイル)の出力側の端(x)に新しいノード `Zbreak.m` を作って部品をそこへ付け替え、`Zbreak.m`(x)と元の入力側の端(y)の間に直列の電圧源 `Zbreak.V`(V(y)=V(x)+vt)、y に接地からの電流源 `Zbreak.I` を入れる。ほかの電源の AC は切る(直流は残すので動作点は同じ)。2回の AC 解析: 電圧注入(vt=1)で `Tv = −V(x)/V(y)`、電流注入(It=1、vt=0 なので直列の源が電流計)で `Ti = I_x/I_y`(I_x = −I_w、I_y = It + I_w、I_w = −I(Zbreak.V)。x→y の針金の電流)。**T = (Tv·Ti − 1)/(Tv + Ti + 2)**。導出: 切り口の Z 行列(z11 z12 / z21 z22)で Tv = (z11−z12)/(z22−z21)、Ti = (z22−z12)/(z11−z21) となり、1+T = det Z / (z11 + z22 − 2·z21)。片方の注入だけだと、両側のインピーダンスが違うとずれる(電圧注入は x 側が低い、電流注入は高いのが前提)。テスト(`loopgain.rs`)は制御電源のアンプで、解析解 `A·ZL/(Rp+ZL)·β` と 1e-6 で一致、切る場所を変えても同じ(1+T は切る場所によらない)、向きが逆だと小さい値(逆向きの伝わり)になる。`Auto` は両向きを試して最大の |T| が大きいほう(1 を超えないときは警告)。CLI は `loopgain PART F0 F1 [from=NET]`、画面は解析タブの「ループゲイン」(`schematic/loopgain.rs`。結果は AC の波形欄に信号 `T ループゲイン`(Tv・Ti も)として出し、余裕の表・カーソルはそのまま使う。`AcView.loop_run` で、自動再計算も `run_loop` に戻る)。サンプル `loop_cap_load.schjson`(`series_regulator` の出力に 10µF と 100Ω の負荷: 位相余裕 約 10°、元は約 90°。生成 `write_loop_cap_load_example`)。

## polezero.rs (極と零、2026-10-31)
`pole_zero(freq, h, max_poles, tolerance) -> PoleZero{poles, zeros, dc_gain, error, fitted}`: 周波数応答の標本に、実数係数の分数 N(s)/D(s) を当てはめ、N と D の根を零と極にする。`transfer_function(circuit, 出力, 入力, 設定, 次数, 許容)` は `ac_analysis` の V(出力)/V(入力)(入力なしなら V(出力) そのもの)にそれをかける。
- 当てはめは Sanathanan-Koerner の繰り返し(最大12回)。重みは 1/(|H|·|D|) で、相対誤差を最小にする(阻止域の -80 dB も通過域と同じ重さ)。未知数は a0..am と b1..bn(b0 = 1)。周波数は中央の周波数 w0 で割った `x = jω/w0` にして、単項式の大きさをそろえる。連立方程式は列を長さ1にそろえてから Householder の QR(法線方程式にしない)
- 次数: (零の数 m ≤ 極の数 n ≤ max_poles) を m+n の小さい順に試し、最大の相対誤差が `tolerance`(画面・CLI は 0.02)を下回った最初のものを採る。どれも届かなければ誤差が一番小さいものを返す(呼び出し側が `error` で「分数の式では表せない」と言う)。RC フィルタが「極1つ・零なし」になるのは、この順で一番小さい次数を採るから
- 根は Aberth-Ehrlich 法(多項式の実数係数、複素数の根は共役の片方だけ `pair=true` で並べる)。`Root::q()`・`damping()`・`right_half()`。零の位置は右半面なら位相だけが遅れる零(昇圧型電源など)
- 限界: 積分器(原点の極)は b0 = 1 に固定してあるので、ごく低い周波数の極として出る。時間遅れ(むだ時間)は分数の式にならない。6 桁を超える極の離れ方と 6 次を超える次数は、単項式の桁落ちで当てはめが荒れる(誤差が出るので分かる)
- テスト: 1極・極2つ+零・複素数の対(Q = 5)・右半面の零・点数不足。CLI は RC 2段の極の積 1/(R1C1R2C2)、サンプルは RLC の f0 = 1/(2π√LC) と Q = √(L/C)/R に合わせてある

## ナイキスト線図・ニコルス線図の印 (loopgain.rs、2026-11-18)
`stability_marks(freq, t) -> StabilityMarks{gain_cross, phase_cross, nearest}`(`LoopGain::marks()` も同じ): 0 dB と −180° の交点は `measure::stability_margins` と同じ周波数(ボード線図の余裕の表と食い違わない)にして、その周波数の T を標本の間で log f について直線で補間する。`nearest` は標本のうち −1 に最も近い点と距離 |1+T|(モジュラス余裕。0.5 以上が目安。`sensitivity_peak_db()` = −20 log|1+T| が感度の山)。`nyquist_squeeze(T)`: |T| > 1 の所だけ原点からの距離を 1 + log10|T| に縮める(向きは同じ)。単位円の内側・−1・余裕の印はふつうの図と同じ位置で、低い周波数の 10^5 倍のループゲインがあっても −1 の近くがつぶれない。`BreakDirection::from_net(回路, 部品, 出力側のネット)` は画面と CLI で同じ向きの決め方(空欄は Auto、どちらの端でもなければ 2 つのネット名を言うエラー)。試験(`loopgain.rs`): T = K/(1+s/ωp)^3 で、位相交点が √3·ωp・その点が −K/8、ゲイン交点が ωp·√(K^(2/3) − 1)、交点の角度から出した位相余裕が表の値と 0.05° 以内、K = 20 では位相交点が −1 より左。縮めた図の単位円と角度。

## rootlocus.rs (根軌跡、2026-11-18)
`root_locus(回路図, LocusSettings{refdes, values, output, input, ac, temp_c, max_poles, tolerance}) -> RootLocus{steps, failed, warnings}`: パラメータスイープ(`paramsweep.rs`)と同じく部品の値の文字の数字だけを差し替え(`with_number`、`ESR=` などは残る)、値ごとに `transfer_function`(極と零の当てはめ)を `par_map` で並列に回す。パラメータスイープの `param_sweep` は 1 本の信号の曲線を返す形なので、関数そのものは使わず仕組み(値の差し替え・並列・最初の値の `Invalid` は全体のエラー、ほかは `failed`)を合わせた。教科書の根軌跡(1 つのゲイン K に対する 1+K·G(s) の根)ではなく、どの部品でも、モデル入りの回路でも使える代わりに、各点は当てはめ(誤差 `error`、`tolerance` 以上の値の数を警告)。`LocusStep`: `pole_points()`(対の両方)・`unstable()`・`min_damping()`(対の −σ/|p|。右半面では負)。`RootLocus::branches()`: 隣の値の極を「大きさに対する距離」(|p−q|/max(|p|,|q|)、極は桁が違うため)の小さい順に貪欲に結び、1 を超えたら別の極とみなして新しい線にする(当てはめの次数が値で変わると線が切れる・始まる)。`first_unstable()`: 最初の値が安定のとき、右半面の極が初めて出る値。試験(`rootlocus.rs`): 直列 RLC(`rlc_poles.schjson`、R1 = 5〜200 Ω)で s = −R/2L ± √((R/2L)² − 1/LC) と 1〜2% 以内(63.2 Ω までは半径 1/√LC の円の上、そこから実軸で 2 つに分かれる)、線が 2 本で各 9 点。サレン・キー(`sallen_key_locus.schjson`、LM358)で減衰比 (3 − K)/2 = (2 − R3/10k)/2 と 0.03 以内(R3 = 5k・10k・15k)、R3 = 21 kΩ で初めて右半面(式は 20 kΩ)。CLI は `locus`、画面は解析タブの「根軌跡」(`schematic/rootlocus.rs`)。

## モーター (DC_MOTOR) と、その故障・連鎖故障 (2026-11-10)
- 部品は `part-lib/examples/DC_MOTOR.part.json` の副回路。電気: `RW`(巻線の抵抗)→ `LW`(巻線)→ `VS`(電流を測る 0V)→ `BE`(逆起電力 = Ke × 回転数)。機械は電気に置き換える: 回転数 = ピン `spd` の電圧(1V = 1000rpm = 104.72 rad/s)、トルク = 電流(1A = 1N·m)。`BT` が Kt × 巻線電流を `spd` に流し込み、慣性 J は `CJ`(J × 104.72 F)、摩擦 B は `RB`(1 / (B × 104.72) Ω)。負荷のトルクは、利用者が `spd` から電流源で引き出す(一定のトルク = 重りと同じなので、止まっているモーターを逆に回す。サンプルは負荷を 50ms から PULSE でかける)。Ke = Kt = 3mV/(rad/s)。
- 故障(`fault.rs`): `motor_inside(c, name)` が、`<部品>.LW`(兄弟に `RW` がある)を巻線、`<部品>.CJ`(兄弟に `BT`)を軸と見分ける。`breakable` はこの 2 つも返し、`faults_of(c, name)` が巻線 = 断線・レアショート 10/20/50%、軸 = ショート(= 軸のロック: 回転数 0 で逆起電力が消え、拘束電流が流れる)。`with_fault` は `faults_of` で確かめる。レアショートの巻線の抵抗は `winding_resistance`(`<名前>.DCR` か、モーターの `<部品>.RW`)。起こりやすさはどれも「ときどき」。名前は `describe_fault` が「モーターの軸がロック (回らない)」など。故障診断(`troubleshoot.rs`)も `faults_of` を使う。
- 定格(`ratings.rs` の `dissipation`): モーターは巻線の抵抗 `RW` の電力だけを熱とする(入る電力のほとんどは回転になる)。ヒントも専用。
- 連鎖故障(`chain.rs`): `overs` が、モーターの巻線の発熱 = 後半の平均の I(<部品>.LW)² × RW を、部品の `p_max`(無ければ 1.5W)と比べ、超えたら `Over.inside = (<部品>.LW, 断線)`(「巻線が焼けて断線」)。最初の段は、モーターの中の素子でも部品名と `describe_fault` の言葉で出す。壊す前から定格を超えていた部品は `ChainReport.already_over` に入れ、まとめに「連鎖から外した。起動の電流が入っているなら終了時間を長く」と出す(10ms では起動の突入電流が後半に入り、モーターが最初から外れる)。
- サンプル `motor_driver.schjson`(3V、AO3400A のローサイド、1N5819 のフライバック、ゲート 5ms から、負荷 1mN·m を 50ms から)。テスト `tests_isource.rs`(無負荷 約 8.6krpm → 負荷で 6.87krpm・0.447A、起動のピーク 1.3A 超。軸のロックで Q1 がショート → 巻線が焼ける。レアショート 50% で RW が半分)。記号は `glyphs.rs` の `motor`(M の丸、SPD は軸)。起動引数 `--fault <部品> <種類> chain` は `--tran` の時間を先に入れ、故障の節を開く。

## budget.rs (電源の予算表、2026-11-19、候補 N2)

DC 動作点から、電源のレールごとの予算を木の順 (親が先) に出す `power_budget(sch, circuit, dc, ambient) -> Vec<Rail>`。

- レール: GND でないネットで、− が GND の電圧源の + 側か、レギュレータの出力が駆動するもの。レギュレータは入力のピン (`IN`・`VIN`・`VI`) と出力のピン (`OUT`・`VOUT`・`VO` か `PowerOut`) があるライブラリ部品 (`regulator_pins`)。レギュレータの入力のネットがレールなら、それが親 (`parent`・`depth`)。
- 電流: `netcurrent::part_currents` (部品ごと・節点ごとに部品が節点に入れる電流。ライブラリ部品のモデルの素子はまとめて 1 部品) から、電源が出す電流 `amps` と、レールからとっている部品 `loads` (下のレールのレギュレータは `feeds_rail`)。
- レギュレータ: 入力の電圧と電流 `input`、熱 `heat_w` = Σ ピンの電圧 × 部品に入る電流 (0 未満は 0)、効率 = 出力の電力 ÷ 入力の電力、温度 `temp_c` = まわり + 熱 × θ (`own_theta`: 部品の θ → データシートの θJA → パッケージの目安)、上限 `t_max` (`temperature_limit`)。
- あと何 A (`headroom`): 定格 (`ratings.i_max`) − 電流、発熱 ((上限 − まわり)/θ − 今の熱) ÷ (入力 − 出力) (リニアとして)、親のレールの余裕 (リニアは出力の電流を入力からとる) の、いちばん小さいものと、それを決めたもの (`Limit`)。理想の電圧源は何も言わない (None)。
- `Rail::tight`: 余裕が、出せる最大 (今の電流 + 余裕) の 2 割未満、または温度が上限の 20 ℃ 手前を超える。
- 画面は回路図の解析の「確かめる」の「電源の予算表 (あと何 mA)」(`app/src/schematic/budget.rs`。表の行はレールを深さで字下げ、名前にマウスで負荷の一覧)、CLI は `budget [temp=25]`。
- テスト `budget::tests` (L78L05 の 9 V → 5 V で 50 mA と 80 mA、θ 600 K/W で発熱が決める)。サンプル `power_budget.schjson`。

## supplynoise.rs (電源の雑音の予算、2026-12-13、候補 O2)

負荷のネットから電源までの鎖を、最後の過渡解析の波形とノイズ解析で 1 枚の表に (`supply_noise(sch, circuit, tran, load, f_lo, f_hi, temp) -> SupplyNoise`)。

- 鎖 (`supply_chain`): 負荷から上へ幅優先で、− が GND の電圧源の + まで。段は 4 種 (`Stage`): 電源、DC-DC (SW・LX・SW1 のピンのネット → VIN・IN・PVIN・VCC のネット。後ろのコイルも同じ段 `coil` にまとめる。レギュレータの判定より先に見る: SW のピンが電源の出力の種類だと LDO に見える)、フィルタ (直列の 2 ピン: R・L・D、接頭辞が L・FB・R・D・F・FL のライブラリ部品。コンデンサは除く。向こう側から GND へのコンデンサを `caps` に)、レギュレータ (`budget::regulator_pins` の出力 → 入力)。
- リップル: 鎖のネットごとに `V(net)` の後ろ半分を `spectrum` (ハン窓)。帯の実効値 = √(Σ振幅²/2 ÷ 1.5) (ハン窓の電力の補正)、スイッチングの線 = fsw の ±3 本の最大、p-p = 最大 − 最小。fsw は SW のネットの `estimate_frequency`、無ければ帯のいちばん強い線。
- 自分の雑音: スイッチングの回路のまま動作点のノイズ解析をすると、LDO が働いていない点で解いてしまう (出力の雑音が入力と同じ、いちばん多いのが DC-DC の中のダイオード)。回路を写し、DC-DC の部品と後ろのコイルの素子 (名前が部品と同じか `部品.` で始まる) を外して、出力のネットの過渡の平均の電圧源 `V_部品` に置き換え、後ろのネットごとに `noise_analysis`。
- まとめ: 合計 = √(リップル² + 雑音²) (無関係として)。下げた dB = 20·log10(前の線 ÷ この線) (DC-DC の段は無し)。持ち上げ (`peaking`): 前のネットの振幅がその最大の 5 % 以上かつ 1e-7 以上の周波数で、ゲインが 2 dB を超えるいちばん大きいもの (LC の共振)。決め手 (`verdict`) は負荷でリップルと雑音のどちらが大きいか。段ごとの `hint` (10 dB 未満のフィルタ・共振のダンピング・LDO の PSRR と雑音)。
- 窓の後ろ半分が 1/f_lo より短ければ `notes` に。
- 画面は回路図の解析の「周波数と安定性」の「電源の雑音の予算 (DC-DC → フィルタ → LDO)」(`app/src/schematic/supply_noise_ui.rs`。負荷のネットはレギュレータの出力から選べる、帯は 10 Hz〜100 kHz・1 MHz・20 MHz。過渡解析が無いか古ければ先に実行)。起動引数 `--supply-noise V3 [帯 0〜2]`。CLI は `supplynoise LOAD [band=10-1Meg] [temp=27]`。
- テスト `supplynoise::tests` (R・L・C の鎖、100 kHz の正弦波を RC で下げて式の dB と ±1.5 dB)。サンプル `supply_noise_chain.schjson`。
- 落とし穴: TPS62933 のモデルはスイッチをオンにするのが周期の最初の 3.5 % (500 kHz で 70 ns) だけなので、刻み 0.1 µs だと飛び越して起動しないことがある (サンプルは 40 ns)。サンプルは UIC なしで `IC=` から始める (2026-12-13 までは UIC が `IC=` を捨てていたため。今は UIC でも同じく起動する)。

## filterres.rs (フィルタの共振の点検、2026-12-14、候補 O3)

電源の線の LC のフィルタ (コイル・フェライトビーズと、その先から GND へのコンデンサ) ごとに、共振の山・ダンピングの案・Middlebrook の条件 (`filter_resonance(sch, circuit, tran: Option) -> FilterReport`)。

- フィルタ (`find_filters`): `Kind::Inductor` か接頭辞 L・FB・FL の 2 ピンの部品で、両端が GND でない別のネット。DC-DC の SW のネットにつながるもの (コンバータ自身のコイル) は除く。向きは `supplynoise::supply_chain` で片側から電源へたどった 1 つ前がもう片側なら、そちらが入力。たどれなければコンデンサのある側が出力。出力に GND へのコンデンサが無ければ対象外。出力が VIN の DC-DC を `feeds` に。DCR=・ESR= の無い基本の L・C を `lossless` に (山が 20 dB 以上なら「値に書くと近くなる」と hint)。
- 回路: DC-DC (SW と VIN の名前のピンを持つライブラリ部品、`supplynoise::dcdc_pins`) の素子を外し、そのコイルの先のネットに過渡解析の後ろ半分の平均 (`spectrum::stats`、時間の重み付き) の電圧源。過渡解析が無ければ 0 V (note)。電源の AC はすべて切る。
- 伝達: 入力のネットと GND の間に電圧源があればそれに AC 1 V、無ければ 1 A の試験の電流を入れ、V(出力)/V(入力)。フィルタが入力と出力の唯一の道なら、入力を何が駆動していても同じ比になる。10 Hz〜100 MHz を 20 点/桁、山は 21 点の線形の掃引で 6 回まで狭めて探す (`zoom_max`。Q が 100 だと帯域は 1 % なので、対数の点では取りこぼす)。山 = 最大 ÷ 最初の点 (dB)、Q = 山の倍率 (0.5 以上)。
- Z0 = √(L/C): 出力インピーダンス (`impedance_analysis`) を f0/3 と 3·f0 で測り、損失が無ければ |Z(k·f0)| = Z0·k/|k²−1| なので両側の幾何平均。等価の L = Z0/ω0・C = 1/(ω0·Z0)。出力インピーダンスの山は f0/3〜3·f0 を 100 点/桁から狭める。山の高さ ÷ Q で Z0 を出すのはやめた (Q が高いと両方の山を取りこぼして合わない)。
- ダンピング (山 2 dB 以上のとき、2 通りを回路に足して測り直す): ① 出力から GND へ Cd = 4·C と Rd の直列。Rd = Z0·√((2+n)(4+3n)/(2n²(4+n))) = 0.61·Z0 (Erickson の、出力インピーダンスの山を最小にする値、n = 4)。そのときの出力インピーダンスの山は √((2+n)/2n)·Z0 = 0.87·Z0 (Erickson の本の式の √(2(2+n)/n) は 2 倍の定義なので注意。数値で確かめた)。伝達の山は 4〜5 dB 残る。② コイルに Z0 の抵抗を並列 (山 3 dB ほど、10·f0 の下げが 40 dB → 20 dB に)。
- Middlebrook: 出力が DC-DC の入力なら、過渡解析の後ろ半分の V(出力)·I(コイル) の平均を Pin、|Rin| = Vin²/Pin。余裕 = 20·log10(|Rin| ÷ 出力インピーダンスの山)、10 dB 以上で OK。①のダンピングでの余裕と、それでも足りなければ L はそのままで要る C (0.87·√(L/C') ≤ |Rin|/√10)。コイルの電流は `I(素子名)` の `Element::Inductor` (ライブラリのビーズは `部品.` で始まる最初のインダクタ)。
- 画面は回路図の解析の「周波数と安定性」の「フィルタの共振の点検 (LC・ビーズ)」(`app/src/schematic/filter_res_ui.rs`: 表・hint・押したフィルタの伝達を波形の窓に、いまの回路とダンピングの 2 本を重ねる。DC-DC があれば過渡解析を先に)。起動引数 `--filter-res`。CLI は `filterres`。
- テスト `filterres::tests` (10 µH・22 µF・100 Ω の f0・Z0・L・C、ダンピングの出力インピーダンス 0.87·Z0、損失の大きい LC は山なし、Middlebrook の式、時間の重みの Pin)、CLI `filterres_finds_the_lc_peak_and_a_damping_that_takes_it_down`、画面 `filter_res_ui::tests`。サンプル `input_filter_middlebrook.schjson` (過渡解析で発振するのを確かめた: 余裕 −0.2 dB で VIN が 10〜14 V、①を足すと余裕 31 dB で 12.01 V)。

## inrush.rs (突入電流、2026-11-19、候補 T3)

電源を入れた瞬間、空のコンデンサへ流れる電流を過渡解析で見る `inrush(sch, circuit, settings) -> Vec<Inrush>`。

- 電源: − が GND で値が直流の電圧源。それぞれに電源と配線の抵抗 `r_source` (既定 0.1 Ω) を直列に入れ (`{V}.src` の節点と `{V}.Rsrc`)、値を 0 V から `T_RISE` (1 µs) で上がる PWL にして、`uic` (全部 0 から) で `tstop` (既定 20 ms) まで解く。
- 結果: ピーク `peak` とその時刻、I²t (∫i² dt、ヒューズ・接点を温める量)、DC 動作点の電流 `steady`、続く時間 `surge_s` (|i| が 2·steady と 0.1·peak の大きい方を超えている最後の時刻)、終わりの電流 `end` (steady の半分未満なら `did_not_recover`: ヒューズが切れた・ラッチ)、通り道の部品 (ピンの電流の最大がピークの 5 % 以上) のピークと定格 `ratings.i_max` (`PartPeak::over`)、波形。
- 部品の電流は、素子の `I(...)` を部品ごと・節点ごとに足した (`netcurrent::terminals_of`) ものの、GND 以外の節点での最大の絶対値。
- `large`: ピーク > 1 A かつ steady の 10 倍超。そのとき勧める直列の抵抗 (NTC の冷えたときの値) = V ÷ 目標 − r_source、目標は通り道の定格の最小と 10·steady (1 A 以上) の小さい方 (`target`)。
- 画面は回路図の解析の「確かめる」の「突入電流 (電源を入れた瞬間)」(`app/src/schematic/inrush.rs`。2026-12-08 から結果は下の波形の窓 `WaveMode::Inrush`: 左に数字・部品の表 (名前は線の色)・NTC の目安、右に電源の電流 (白)・部品のピンの電流 (`PartPeak::wave`、時刻ごとのピンの電流の最大)・定格 (同じ色の薄い横の線)。最初はサージの 3 倍 (走らせた長さの 1 割以上) まで拡大して見せる。左のパネルは入力・ボタンと電源ごとのピークの 1 行)、CLI は `inrush [r=0.1] [tstop=20m]`。
- テスト `inrush::tests` (12 V・470 µF・100 Ω: 0.1 Ω でピーク 120 A・I²t = CV²/2R = 0.338 A²s、1 Ω で 1/10、NTC の目安 9.9 Ω)。サンプル `inrush.schjson`。

## misuse.rs (使う人の誤り、2026-12-08、候補 V14)

部品の故障でなく、使う人の誤りを回路に入れて部品の定格を点検する `check_misuse(sch, circuit, misuse, settings) -> MisuseReport`。

- 誤り `Misuse`: `Reverse(電源)` (値を −V に)・`Over(電源, V)` (値を V に)・`Short(ネット)` (GND へ 0.01 Ω、`SHORT_OHMS`)。`usual_misuses` は、電源 (`inrush::supplies`: − が GND の直流の電圧源) ごとに逆接続と次によく使う電圧 (`next_voltage`: 3.3 → 5 → 9 → 12 → 15 → 24 → 48、その上は 2 倍)、コネクタ (ピンヘッダか J・P・CN・CON・TB の部品) につながった GND・電源以外のネットごとにショート。
- 点検: 正しい回路と誤りを入れた回路の DC 動作点で `check_ratings` と `supply_pin_issues` を出し、正しいときに無かったか悪くなったものだけ (`assess_safety` と同じ)。`supply_pin_issues` は IC (トランジスタ・ダイオードでない部品) の電源ピン (種類が PowerIn、種類が無ければ名前 VCC・VDD・V+・VIN・IN) の、その IC の GND ピンからの電圧: −0.5 V より下は「逆向き」、`v_max` 超えは「最大を超え」。DC が解けなければ危険 (`unsolvable`)。
- ヒューズ (モデルの名前に FUSE を含む部品): 誤りを入れて電源を 0 V から上げる過渡解析 (`inrush::switched_on`、既定 1 秒) で、モデルの熱の節点 `V(F.x)` が終わりで 0.9 以上なら切れた (時刻は 0.95 を越えた所)。切れたヒューズは `Rf` を 1 TΩ にし、切れていないヒューズは熱の源 `F.Bq` を外して DC を解く: FUSE_1A のモデルは電流 0 でも「切れたまま」の状態 (ラッチ) を持ち、DC がそちらに落ちることがあるため (`fuses_whole`)。
- 結果: `level` (Safe・Caution・Danger)、`issues`、切れたヒューズと時刻、電源の電流の前後、`advice` (逆接続: 直列のショットキー・P チャネル MOSFET、高すぎる電源: ツェナー・TVS と抵抗かヒューズ・入力の範囲の広いレギュレータ、ショート: 直列の抵抗、ヒューズが無ければヒューズ)。
- 画面は回路図の解析の「確かめる」の「使う人の誤り (逆接続など)」(`app/src/schematic/misuse_ui.rs`。誤りごとの印、高すぎる電圧の欄、ボタンで別スレッド)、CLI は `misuse`、起動引数 `--misuse [--bg]`。
- サンプル `misuse_protection.schjson` (12 V → ヒューズ 1 A → 1N5819 → LM7805 → 5 V、LED、470 Ω を通して J1。生成は `write_misuse_example`): 3 つの誤りとも安全、VIN のショートでヒューズが 0.45 ms で切れ、D1 を短絡すると逆接続で LM7805 の IN に逆電圧 (テスト `misuse::tests`)。
- 残り: コネクタの差し違い (ピンの入れ替え)、電源がコネクタから来る基板 (電圧源が無い) の逆接続・過電圧。NE555 などのモデルは逆の電源で中のダイオードが流す大電流を持たないので、電流は小さく出る (逆電圧の指摘で見つける)。

## tran_ratings.rs (一瞬だけの定格の超え) と接点のばたつき (2026-12-11)

DC の `check_ratings` に出ない、コイルの逆起電力や接点のばたつき (チャタリング) のはね上がりを、過渡解析の波形の各時刻で見る `check_peaks(sch, circuit, tran) -> Vec<PeakIssue>` (`refdes`・`level`・`message`・`hint`・最初に超えた時刻 `t`・いちばん大きい時刻 `t_peak` (「見る」はここ)・別々に超えた回数 `count`・見る信号 `signal`)。
- 回路 (`Circuit`) は素子の端子の節を知るために要る (過渡の結果はネットの電圧と素子の電流だけ)。節 0 は 0 V、記録していない節 (見ている信号だけ残して解いた) の部品は飛ばす。
- 定格 (`PartRatings`) のある部品: 主の素子 (`ratings::main_element_names` と、ダイオードの部品 (`is_diode_part`: ダイオードの記号か A・K のピン) だけ `REF.D1`。レギュレータ・オペアンプのモデルの `D1` は振る舞いの節の間の補助で、2026-12-15 に ADP7142 が DC-DC モジュールのリップルで「逆電圧 3859 V」と出ていた) が MOSFET なら |Vd − Vs|、BJT なら |Vc − Ve|、ダイオードなら逆電圧 Vk − Va を `v_max` と (超えたら Over、8 割で Caution)。電流のピークを `i_max` と (4 倍で Over、超えたら Caution: 一瞬ならパルスの定格まで流せるので)。LED の逆電圧 5 V、`C_0…` のチップコンデンサ 16 V / 25 V は DC と同じ目安。
- IC (トランジスタ・ダイオードの部品でない `Custom`) のピン: 電源と GND のピンは `misuse::supply_pin` (名前と `PinKind::PowerIn`。`supply_pin_issues` と共有) で決め、各時刻の電源 = 電源のピンのいちばん高い電圧、GND = GND のピンのいちばん低い電圧。ほかのピン (NC・受動を除く) が GND − 0.5 V より下か電源 + 0.5 V より上に行ったら (`PIN_MARGIN`)、その部品のいちばんひどいピンを 1 行 (ほかの本数を添える)。モデルの入力には保護ダイオードが無いので、実物ならクランプされる電圧がそのまま出る: 電圧の大きさより「保護ダイオードに電流が流れ込む」ことを知らせる。
- 回数は、限度を下から上に越えた回数 (`peak_and_runs`)。信号は、部品のモデルの中の節 (`Q1.di`) なら、その部品のピンのネットでいちばん振れるもの (ドレイン)。1000 V 以上は「−1150」と書く。
- 接点の動き `sch_core::contact::ContactMotion` (`Component.contact`: 閉じる時刻 `at`・開く時刻 `release` (0 = 開かない)・ばたつく回数 `bounces`・時間 `span`)。`steps()` は 0/1 の PWL の角 (縁 `EDGE` = 0.1 µs)。動いたあと、ばたつき k 回目は (n + 1 − k) に比例した長さで、その 30 %〜70 % の間だけ元の側に戻る。ばたつきは次の動きの前 (間の 8 割) に収める。`from_schematic` の `move_contacts` が、部品のモデルの位置の電源 (`live_logic::switch_of`: `SW_PUSH` の `Vpress`、`SW_SLIDE` の `Vpos`) をこの PWL にする。時刻 0 は 0 V なので、DC・AC などは離した状態のまま。
- 画面は過渡解析の波形の窓の上の「一瞬だけ定格を超える部品」(`schematic/tran.rs` の `peak_lines`。`TranView.peaks` は `finish_tran` で回路を作り直して求める。「見る」でその時刻のあたりに拡大・測定カーソル A・その電圧を表示)。接点の欄は部品の設定 (`panel/properties.rs`、押しボタンとスライドスイッチだけ)。CLI は `tran` の `peaks` と `contact`。
- サンプル `chatter_kickback.schjson` (生成 `write_chatter_kickback_example`): 12 V → SW1 (1 ms で閉じ 6 ms で開き、4 回ばたつく) → L1 100 mH + R1 100 Ω、COIL を 15k / 10k で 74HC04 の 1A に。ダイオードが無いと、開くたびにコイルの電流が分圧の 25 kΩ に流れて COIL が約 −2.9 kV、IN が約 −1150 V、9 回。1N4007 をコイルに並べると消える (テスト `tran_ratings::tests`)。`flyback_coil` (2N7000、60 V) の Vds の超えも同じテストで見る。

### トランジスタの熱・部品の電力・停電の電源 (2026-12-18)

- `tran_power.rs`: `part_power(circuit, tr, refdes)` は部品の名前か `REF.*` の素子 (基板の配線の素子は除く) のうち、抵抗・スイッチ (a−b)、ダイオード (a−k)、MOSFET (d−s)、BJT (c−e、ベースの電力は入れない) の電圧×記録した電流の和を時刻ごとに (負は 0)。記録していない節や電流があれば `None`。`window(time, values, t0, t1)` は区間を切った台形の積分と、直線の区間の 2 乗の正確な積分 (`(a²+ab+b²)/3·Δt`)。
- 熱の段 `package_thermal(footprint, θJA, θJC, zth)`: 部品に Zth (接合部〜ケース) があれば、その段と θJA の残りの遅い 1 段 (τ = 30 s × 形の倍率)。無ければ θJA の 1 %・4 %・15 %・80 % を τ 0.1 ms・2 ms・50 ms・30 s (形の倍率: SOT-23 0.3、TO-92 0.5、DPAK 1、TO-220 2、TO-247 4、ほか 0.7) に置き、θJC が分かれば速い 2 段の和を θJC に合わせる。DPAK (90 K/W) で 100 µs のパルスに約 1 K/W。θJA・θJC は `selfheat` の `own_theta`・`theta_jc` (部品の値 → ライブラリの定格 → 形の電力の目安) から。
- `junction_temperature`: フォスターの段ごとに、刻みの両端の平均の電力で正確に指数で進める。始めは、始めの電力での定常の温度 (動作点はずっと続いていたとみなす)。周囲は `T_NOM_C`。
- `tran_ratings::check_peaks`: 主の素子が MOSFET か BJT の部品で、接合部の温度が最高温度 (部品の `t_max`、無ければ 150 °C) を超えれば `Over` (最初の時刻と回数)、25 °C 手前で上昇が 30 K を超えれば `Caution`。文に損失の最大・走った全体の熱・熱の段の出どころ。
- 画面: `finish_tran` が `transistor_power_signals` の `P(REF)` を結果の信号に足し、波形の窓は単位で 3 つの軸 (`unit_group`: V・A・W。`PlotState` の縦の範囲は 3 つ)。カーソル A と B の間の平均と、W なら熱 J、A なら電荷と I²t、V なら実効値 (`plot::cursor_report`)。
- CLI `tran`: `probe=` の `V(a,b)`・`P(part)` は走ったあとに作る信号 (`Derived`)。見ている信号だけ記録するときは、そのネットと部品の素子の信号も残す。`window=T0,T1`、W の信号には全体の `energy_j`。信号の `mean` を時間の重みの平均に直した (点の平均は刻みの集まる縁に偏る)。
- 停電の電源: `Waveform::Dip { wave, start, len, level }`。値の後ろの `DIP(始まり 長さ [残る割合])` (`sch_core::split_dip` が括弧の外の `DIP(` で分ける。SPICE の書き出しは注記にして波形だけ)。縁は 1 µs の直線、折れ点は縁の 4 つ。電源の窓 (`source_form.rs`) の「停電・瞬停を入れる」。
- サンプル `half_bridge_shoot_through.schjson` と `mains_outage.schjson` (`docs/code-notes/samples.md`)。テスト `tran_power::tests`・`waveform::tests::a_dip_cuts_the_wave_for_its_length`・`half_bridge_sample_overheats_its_mosfet_only_while_both_are_on`・`mains_outage_sample_sags_and_recovers`・CLI `tran_probes_between_two_nets_a_parts_power_and_a_window`・`source_form::tests::an_outage_is_kept_beside_the_wave`。

## meter.rs (テスターの電流・抵抗のレンジ、2026-11-19、候補 B6 ③)

ブレッドボードのテスターが使う。`resistance(circuit, red, black) -> Option<Ω>` は、モデルの外の電圧源を 0 A の電流源 (開放) に、電流源を 0 に替え、100 MΩ の入力抵抗と、黒 → 赤へ 100 µA (`OHM_TEST_A`) の電流源を足して DC を解き、2 V (`OHM_OPEN_V`) 未満なら V ÷ I、以上なら None (OL)。`current(circuit, red, black) -> Amps` は 2 本の棒の間に 0.1 Ω (`AMMETER_OHM`) を足して DC を解いた電流 (赤 → 黒)、同じネットは `SameNet`、10 A (`FUSE_A`) 超は `FuseBlown`。テスト `meter::tests`。

## sketch/ (Arduino のスケッチ、2026-11-19、候補 B6 ⑤)

`lex.rs` (字句: 数・名前・文字列・演算子、`//` `/* */` と `#include` を飛ばし、`#define` は名前を値に置き換える) → `parse.rs` (木: `int`・`long`・`float`・`bool` 系の変数と配列、関数、`if`・`while`・`do`・`for`・`break`・`continue`・`return`、算術・比較・論理・ビット・`?:`・キャスト。`switch`・`String`・`struct` は理由を出して断る) → `vm.rs` (スタック機械の命令に。変数は大域と局所の番号、型 int / float で代入のときにそろえる。整数の割り算は切り捨て) → `mod.rs` の `Machine`。`run(now, io)` は `delay` まで (または 1 回 20 万命令まで) 進めて止まり、`waiting_until` まで待つ。組み込み: `pinMode`・`digitalWrite` (入力に書くとプルアップ)・`digitalRead` (2.5 V で分ける)・`analogRead` (0〜1023、`analogRead(0)` は A0)・`analogWrite` (PWM のピン 3・5・6・9・10・11 はパルス `Drive::Pwm`: 490 Hz、D5・D6 は 980 Hz。0 と 255 は止まった Low と High。ほかのピンは 128 以上で High)・`delay`・`delayMicroseconds`・`millis`・`micros`・`Serial.begin/print/println` (小数は 2 桁、`HEX`・`BIN`・桁数)・`map`・`constrain`・`abs`・`min`・`max`・`random`。ピンは `Io` (`volts`・`drive`) で回路とやりとりする。誤りは行と日本語の理由 (`SketchError`)。命令の時間は 0 (delay の間だけ時間が進む)。テスト `sketch::tests`。

## audio.rs (音で聴く、2026-11-19、候補 B4)

- `to_wav(t, v, t0, t1, min_seconds)`: 過渡解析の信号の `[t0, t1]` を 44.1 kHz (`RATE`) に直線補間で並べ直し、平均 (直流) を引き、いちばん大きい振れが 0.5 (`PEAK`) になるように拡大し、`min_seconds` に届くまでくり返す (数 ms の範囲は短すぎて聞こえない)。両端に 5 ms のフェード (プツッと鳴らない)。返す `Sound` に WAV・秒・くり返しの回数・引いた中心・全振幅の電圧。変化しない信号・2 サンプル未満・30 秒超は理由を返す。シミュレーションの時間が音の時間 (1 kHz は 1 kHz)。
- `read_wav`: 8・16・24・32 ビットの PCM と 32 ビットの浮動小数点 (WAVE_FORMAT_EXTENSIBLE も)、ステレオは平均。`wav_points(path, amp, seconds)` は PWL の点。
- 電源の値 `WAV(ファイル [全振幅の電圧 1] [秒 1])` (`waveform.rs` の `parse_single`、空白のあるパスは "…" で囲む) で、音のファイルを入力の波形にする。PWL の角ごとに過渡解析が止まるので、44.1 kHz の 1 秒は 44100 の点。
- 画面は過渡解析の波形の表のタブ「音で聴く」(`app/src/schematic/audio_ui.rs`): 信号を選び、▶ 聴く (一度だけ鳴らす `breadboard::sound::play_clip`。WAV は鳴っている間 `CLIP` に持つ)・■ 止める・WAV で保存。撮影用 `--tran-tab 5`。
- サンプル `audio_filter.schjson` (`SIN(0 1 440) + SIN(0 0.5 4k)` → 1.5 kΩ・100 nF、fc ≈ 1.06 kHz)。テスト `the_filter_takes_the_whistle_out_of_the_sound` (出力の 4 kHz は入力の 35 % 未満、440 Hz は 80 % 以上)、`audio::tests`。

## leakage.rs (汚れの漏れの点検、2026-12-19)

基板の表面の漏れ (ほこり・塩分・虫・湿気) で、高い電圧のネットからトランジスタのゲート・ベースへ電気が入ると、10 kΩ で下げているだけのゲートが上がり、半分オンや上下の同時オンになる。四方弁の基板の修理の相談から (母線 280 V から下側のゲートへ 0.5 MΩ 以下で貫通)。

- `leak_check(sch, circuit, LeakSettings { tran, from, to })`: まず漏れのない過渡解析をして、`tran_ratings::check_peaks` の `Over` の指摘を「もともと」として数えない。出どころ (`from` が空なら `net_peaks` の最大の半分以上で 5 V 以上のネットの上から `MAX_SOURCES` = 4 個。ゲート・ベースのネットは出どころにしない: 上側のゲートは中点に乗っているだけ) と、行き先 (`control_nets`: 主素子が MOSFET・BJT の部品のゲート・ベースのネット。モデルの中の節なら、ゲート抵抗でつながる外のネット) の組ごとに、`LADDER` (10 MΩ〜1 kΩ の 13 段) を 1 kΩ から試し、壊れれば二分で「壊れる一番大きい抵抗」を探す (1 組 4〜5 回)。壊れる = もともと無い部品の `Over` の指摘 (接合部の温度・定格の 4 倍の電流・続く損失・小さいコンデンサの電圧)。小さい抵抗ほど害が大きい (単調) と仮定。組は `par_map_progress` で並べて解く。
- 速さ (2026-12-19): 1 回の過渡解析を `PIECES` = 8 に分けて解き (`TranRun::advance_to`・`drain`)、区切りごとに `check_peaks` を見て新しい `Over` が出たらそこで止める (ピーク・温度・定格の超えは後で取り消されない。続く損失 `tran_ratings::LASTING` は全部を解いてから)。組の探し (`Search`) は組ごとに別々に進め (遅い組に他の組を待たせない)、コアが組より多ければ 1 回に `per` = コア ÷ 組 の段を同時に解く (最初の回は 1 kΩ と間の段: 1 kΩ で壊れない組は 1 回で終わる)。写真の四方弁の基板 (G2 への 4 組、1.2 s) で 143 秒 → 97 秒 (デバッグ)。残りは漏れのない回路 (電源の LNK626 がずっとスイッチング、54 万点・37 秒) と、壊れないことを確かめる 1 段 (同じく重い) の 2 回で、これより短くはならない。区切って解くと刻みが区切りで少し変わる (答えは刻みの制御の精度で同じ)。試験 `the_rounds_find_the_largest_resistance_that_breaks` (どこで壊れ始めても 1〜8 段同時で同じ段、回数の上限)。
- 答え `LeakReport { paths (弱い順: しきい値の大きい順), baseline, peaks (ネットの最高電圧), drive_nets (ゲート抵抗の向こうの駆動側のネット `drive_nets`), gate_volts (ゲートごとに、そのソース・エミッタから見たオンにする向きの各ネットの最大電圧 `volts_from_reference`) }`。後ろの 3 つは基板の汚れの漏れの地図 (`pcb-core/surfleak.md`) の入力、`LeakPath { from, from_volts, to, part, threshold, finding, broken, failed_runs }`、`current()` = 出どころの電圧 ÷ しきい値。
- 画面は解析の「壊れたとき」の「汚れの漏れの点検 (ゲートへの漏れ)」(`app/src/schematic/leakage_ui.rs`: 計算する時間とボタン、行ごとに出どころ → 行き先・壊れ始める漏れ (470 kΩ 以上は赤)・壊れる部品。ホバーで漏れの電流と指摘の文)。CLI は `leak TSTOP [TSTEP] [from=] [to=] [uic]`。
- サンプル `gate_leak.schjson`、テスト `leakage::tests`・`leakage_ui::tests`・CLI `leak_finds_the_weak_gate_of_the_sample`。

- TVS (記号が `tvs`・`tvs_bi`、2027-01-02): VRWM を超えるのが仕事なので「逆電圧」の指摘は出さない。代わりに、部品の電力の山を定格の行「ピークパルス電力 PPK」(10/1000 µs) と比べる。幅 (半分の高さ) が 1 ms と違えば、データシートの図の傾きどおり √(1 ms / 幅) 倍する (1 µs まで)。行の無い ESD アレイは何も言わない。

## tran_ratings の続く損失 (2026-12-19)

- `lasting_heat(time, p, stages, ambient)`: 終わりの 1 割の平均の損失が 50 mW 以上で、その前半と後半が 2 割以内 (パルスの尾でなく続く損失) なら、段の熱抵抗の和 (θJA) で落ち着く温度。計算の終わりの温度より 10 °C 以上高いときだけ。`check_peaks` は過渡の温度の指摘が出なかったトランジスタにこれで「このまま続けば約 … °C」(最大 −25 °C で注意、最大を超えて `Over`)。半分オンのまま待機して数分で壊れるのを、短い計算でも見逃さない。テスト `a_loss_that_goes_on_past_the_run_is_carried_to_where_it_settles`。

## tran_thermal.rs (発熱を入れた過渡解析、2026-12-19)

- `transient_thermal(sch, circuit, settings, ambient)`: `thermal_parts` (主素子が MOSFET・BJT の部品と、その中のトランジスタの素子、`tran_power::package_thermal` の段) の損失 (`part_power`) を段に通し、接合部の温度を `TranRun::set_device_temperature` (`temperature::retemper` の規則でモデルを書き換え、履歴は残す) でモデルに戻す。`TranRun` を `CHUNKS` = 400 (速い段の 1/3 まで細かく、多くて 2 万) に分けて進め、片の中は片の初めの温度。接合部は周囲の温度から始める (動作点の損失をずっと続けた温度から始めると、短絡した部品が計算の前に何千度になる)。答えは普通の過渡の結果に `T(REF)` (°C)。
- 画面は過渡解析の欄の「発熱を入れる」(`SchEditor::tran_heat`。途中で止められない)、波形の窓は V・A・W・°C の 4 つの軸 (`unit_group`)。CLI は `tran ... heat=1`。
- テスト `tran_thermal::tests` (PJD1NA60A を 30 V・ゲート 10 V で 20 ms: 1.85 A → 1.36 A・約 100 °C、冷たいままの計算は 1.85 A のまま)・CLI `tran_with_heat_records_the_junction_temperature`。

## valuefit.rs (値を自動で合わせる、2026-12-26、候補 V1)

- `fit_values(sch, FitSettings { parts, goals, tran, ac, tol }, build)`: `goals` はスペックの表の行 (`Spec`)、`parts` は範囲と E 系列 (`Series`)。`build` は呼ぶ側が回路を作る関数 (基板の配線・温度・実測の条件を入れるため)。目標が読む解析だけを回す (DC・過渡・AC・最悪ケース)。
- 探し方: 値の対数を 0〜1 にした空間で、今の値と Halton の点 (部品 1 個で 15、n 個で 14n) を並列に試し、よい 2 点から Nelder–Mead (60n 回まで) を並列に。目標は谷がいくつもあったり、範囲の半分で測れなかったりするので、最初に広く見る。
- 外れの大きさ `goal_cost`: 範囲の真ん中 0、端 0.01、外は 0.01 + ln(1 + 外れ/幅)。測れないと 10。カットオフは比 (対数) で見る。目標に余りがあるときは今の値に近い所 (1e-4 の弱い引き)。
- 丸め: 部品ごとに両側の近い値 (n = 1〜5 で 2・4・2・1・1 個ずつ) の組を全部試す。1 個ずつ近い値にすると、分圧の比などが外れるため。丸めた値で測り直した合否を出す。
- 注意: 動かせるのは基本の R・C・L・直流の電源 (`movable`)。ライブラリの型番の部品は値がモデルに入っているので対象外。過渡の目標は 100〜300 回解くので、画面では `run_job` で裏に回す。

## antires.rs (バイパスコンデンサの反共振、2026-12-26、候補 AA7)

- `bypass_check(sch, circuit, dc, AntiresSettings { target 0.5 Ω, mount 1 nH })`: ネットごとに GND との間のコンデンサを 1 個ずつ、その素子だけ残した回路の `impedance_analysis` でインピーダンスにする (10 kHz〜200 MHz、`dc` の電圧をかけたまま: DC バイアスで減るセラミック)。ESR・ESL の無いものは `usual` の値、全部に `mount` を足す。並列にして `z_extrema` で山を見つける。
- Q = 山 × コイル側のサセプタンスの和 (山ではコイル側とコンデンサ側が等しい)。`coil`・`cap` はそれぞれいちばん大きい部品。
- 直し方 `remedies` は計算の上で試したもの: 小さい値を大きいほうにそろえる・小さい値を 3 倍の数・間の値 (10 倍以上離れているとき)・山のリアクタンスと同じ抵抗つきのコンデンサ。山が 3/4 未満になるものだけ、低い順。
- 基板の電源のベタと IC の中の容量は入っていない (S7 の PDN の仕事)。

## asbuilt.rs (実測の条件、2026-12-26、候補 L16)

- `AsBuilt { room_c, source_ohm, actual }.apply(circuit, sch)`: 実測値は、部品の値の素子 (基本の部品は同じ名前の素子だけ、ライブラリの部品はモデルの中の同じ種類の素子全部) を 実測 ÷ 公称 倍にする。電源の出力抵抗は `V1.rs` の節点と `V1.RS` の抵抗。部屋の温度は呼ぶ側が `at_temperature` で。
- 画面は「スペック」の下 (`schematic/bench_cond.rs`)、シートの `bench.conditions` に保存。入っている間は `SchEditor::base_circuit`・`room_circuit`・`sim_temp` が使い、`signature` にも入るので古い結果は薄くなる。故障の練習・パラメータスイープ (自分で回路を作る) と試作のタブには入らない。
- 確かめ: 評価基板 A の F2 の立ち上がりは、公称 0.586 ms → 50 Ω と C 101 nF で 0.612 ms (実測 0.61 ms)。

## settle.rs (落ち着くまで解いて測る・効率の曲線、2026-12-26、候補 V3・AA2)

- `settle(circuit, SettleSettings { tstep, uic, tol 1e-3, limit, loads }, watch)`: `TranRun` を、12 周期以上かつ経過時間の 5 % 以上の塊に分けて進め、塊ごとに整数周期の平均を取る。見るのは負荷のネットの電圧と、電源の電流 (SS のコンデンサなど、出力に関係なく動き続けるものは見ない)。続く 4 塊の幅と、一方向に動いているときの残り (等比級数) が `tol` 以下で終わり。電源の電流は細いパルスから読むので 3 倍、周期が不規則なときは 5 倍まで許す。
- 周期 `beat_of`: 振れのいちばん大きいコイルの電圧の、自分自身とのずれ (YIN)。縁を数えると、不連続モードの鳴りを数えてしまう。回路の中に周期のある電源 (PULSE・SIN) があれば、いちばん遅いその周期を使う。くり返しが見つからなければ不規則 (MC34063・軽負荷のパルス飛ばし) として、長い塊の平均で読む。
- 測定 `read`: 部品の電力 = 中の素子の 電圧 × 電流 の和 (制御電源も入れる。IC の損失 = ピンから入った分 − 出た分)。理想のコイル・コンデンサの分は損失にせず、溜めた分として扱う。溜めた分が入力の 0.2 % を超えていれば、測る長さを 16 倍まで延ばす。残り (スイッチの角の、刻みの誤差) は、切り替わる部品の損失に割り振る。
- 理想の電源に直接並べた理想のコンデンサ: 台形則で最初の電流が正負に振れたまま残り (MP1584 のサンプルで平均が数百 A)、電源の電流も読めなくなっていた。両端が理想の電源で決まるコンデンサ (`dc/build.rs` の `held_nodes`、`Ce::C` の `held`) は後退オイラーで解くように直した (2026-12-26)。電流は C·dv/dt だけになる。
- `efficiency_sweep`: 入力の電圧ごとに 1 回だけ立ち上げ (並列)、負荷を重いほうから `set_source`・`set_resistance` で変えて続ける。抵抗の負荷は、落ち着いた電圧で一度だけ合わせ直す。
- 実測 (release、1 コア): TPS62933 は 6 点で 27.6 秒 (1 点ずつ最初から解くと 82 秒)、LM2596 は 7.8 秒 (13.5 秒)。1 点ずつ解いた効率との差は 0.1 ポイント以内。長い過渡解析の出力の平均との差は LM2596・TPS62933 で 0.001 % 以内、MC34063 で 0.001 %、`buck_converter` で 0.06 %。刻みを 100n → 20n にしても LM2596 の効率は 0.01 ポイントしか動かない (200n は粗すぎて落ち着くのに 20 倍かかった)。
- データシートの効率との比べ (2026-12-26、損失を合わせたあと。モデルは `part-lib/fit-ics.md`): TPS62933 (5 V 出力) は 12 V から 0.1〜3 A で ±0.5 ポイント、24 V からは 1 A 以上で ±0.3、0.1〜0.3 A で 2 低い。MP1584 (3.3 V 出力) は 12 V で ±1、24 V で ±1.5。LM2596 (3 A) は 5 V・12 V 出力の 6 点で ±0.5、ただし 12 V → 5 V だけは 82.0 % (表の標準は 80 %)。軽い負荷でパルスを飛ばす点は、平均の揺れが残って「落ち着いていない」になることがある。
- 画面は `schematic/settle_ui.rs` (解析の「確かめる」)、止める (Esc) は `TranWatch`。起動引数 `--settle [負荷]`・`--efficiency 電流 [V1:9,12]`。サンプル `buck_losses`。計測は `settle_bench`・`sweep_bench` (`--ignored`)。
- 立ち上がりを飛ばす方法は 2026-12-26 に試して、やめた: ①1 周期の平均の動きから行き先を外挿 (RRE) は答えは合うが、解いた周期は TPS62933 399・LM2596 92・MP1584 1778 で、ふつうに解いて落ち着くまで (503・117・1378) と互角、`buck_converter` は 3000 周期で収束せず。②状態を 1 つずつ動かして 1 周期の応答を測るニュートン法 (PLECS の形) は、電流制限・ソフトスタートの頭打ちで行き来して収束しない。③まっすぐ上がる区間を同じ傾きで進めるのは、行き過ぎて戻らない。速い電流制御とラッチを持つ IC モデルが、直線と見なせないため。

## supplyplan.rs (電源の検証プラン、2026-12-26、候補 AA1)

- `supply_plan(circuit, PlanSettings { base, input, volts, full, short, short_for }, watch) -> PlanReport { runs }`: 入力の電圧ごとに 1 本の過渡解析 (`settle::Follower`) を、試験から試験へ続けて解く (並列)。順は、起動 (全負荷) → 全部・半分・1/10 の負荷 → 急増 → 急減 → 全負荷に戻して入力の急変 (いちばん低い入力の走りだけ、10 µs の縁) → 短絡 (`RSHORT.plan` を 1 GΩ → 20 mΩ、200 µs) → 外して復帰。解けない試験があれば、そこから先はやめて `errors` に書く。
- 測った値 (`Move`: 前後の電圧・いちばん低い / 高い所・戻る時間・コイルの電流・波形を間引いたもの) と合否を分けてある。`table(&PlanLimits)` が合否をつけるので、範囲を変えても解き直さない。基準の電圧は、書かなければ真ん中の入力・全負荷の値。戻る時間の幅は 1 % とリップルの大きいほう。
- 短絡は参考 (合否なし): 同梱の IC のモデルには、止まって再起動する保護 (ヒカップ) や短絡で周波数を下げる保護が無い。温度と部品のばらつき・ループゲインは入っていない。
- 時間 (1 台・3 本並列): LM2596 で 22 秒、TPS62933 で 64 秒。
- 画面 `schematic/supply_plan_ui.rs`、起動引数 `--supply-plan V1:9,12,24`、サンプル `supply_plan`。

## fra.rs (スイッチングしたままのループゲイン、2026-12-27、候補 AA4)

- `loop_gain_switching(circuit, FraSettings { base, part, dir, fmin, fmax, points, level }, watch) -> Fra { freq, t, spread, left_out, fsw, .. }`: `settle::Follower` で落ち着かせてから、分圧の上側の抵抗の出力側に電圧源を直列に入れ、`T = −V(出力側) / V(分圧側)` を読む。並列のフィードフォワードのコンデンサも一緒に切る。
- 全部の周波数を一度に入れる: 測る窓は、いちばん低い周波数の 1 周期で、スイッチングの周期の整数倍。各周波数は窓の中で整数の回数なので、互いにも、スイッチングのリップルにも混ざらない (フィルタが要らない)。位相は Schroeder の式で、山が重ならないようにする。
- 信号を半分にしてもう一度測り、差が `SPREAD` (1 + |T| の 15 %) を超えた点は外す。外す点が 1/6 を超えたら、信号を小さく・待ちを長くして、3 回まで測り直す。残りが 4 点未満なら「発振しているかもしれない」と断る。
- 確かめ: スイッチングしない回路で式と小信号の解析に 1 % 以内、100 kHz の電圧モードの降圧で平均化モデルの式に (0.3 + |T|) の 8 % 以内 (`fra::tests`)。実測との比べはまだ。
- 余裕は `measure::loop_margins` (`T` の符号は測って決まっているので、−150° から始まっても反転と見なさない。位相が途中で −180° を下回って戻る条件つき安定では、0 dB を切ったあとの交点でゲイン余裕を出す)。ふつうのループゲインも同じものを使う。
- 測れないとき: 落ち着かない・間隔がそろわない (間引き)・帰還の抵抗が無い (出力固定の IC は、FB への線に小さい抵抗を入れる)。
- 時間 (dev ビルド): LM2596 で 16 秒、TPS62933 で 22 秒。画面 `schematic/fra_ui.rs` (「ループゲイン」の欄。`has_switching_supply` ならはじめから入る)、起動引数 `--loop R2 - --loop-step 100n`、サンプル `loop_switching`。

## soa.rs (安全動作領域の点検、2026-12-26、候補 AA3)

- データ `sch-core/soa.rs`: `PartRatings::soa` = `SoaRating { curves: [{ t (0 = DC), points [V, A] }], tj, from }`。線は対数の軸で折れ線、最初の角より左は同じ電力 (オン抵抗の線の向こうには行けないので、オンのままの部品に指摘を出さない)、上は図のいちばん大きいパルス電流で頭打ち。`allowed(v, i, k)` がその場所に居てよい時間: 線と線の間は対数で補間、いちばん短い線の上は電流の 2 乗に反比例 (温まり方が時間の平方根)。`derate(T)` は (Tj − T) / (Tj − 25)。
- DC の線が無い図 (IR の図など) には `with_dc(p_max)` で、いちばん長いパルスの線を定格の電力まで下げたものを足す (`dc_from_power`)。
- `soa_check(sch, circuit, tran, 温度)`: 主素子 (MOSFET・BJT) の電圧と電流 (順方向だけ) から、`used` = ∫ dt / 許される時間。DC の線の中に、外にいたのと同じ長さだけ戻ったら 0 から数え直す。くり返しの平均の温度はこの点検では見ない (`tran_ratings` の接合部の温度)。`tran_ratings::check_peaks` も同じ計算を呼び、50 % 超で注意、100 % 超で `Over`。
- 読みは同梱の 79 品 (データシートの図を目で読んだもの。±10 % くらい)。`examples/` の部品は `ratings.soa` に、家族の部品は `part-lib/fitfams/soa.json` に型番ごとに 1 行 (`fitfam.rs` の `make` が入れる)。1 つの図を同じシリーズで使い、右端はその型番の耐圧で切る (BC857・BC858 は BC856 の図)。図が無いのは 2N3904・2N3906・PN2222A・BC547・BCP53・2N7002・SS8050 など (データシートに載っていない)。目盛りの数字が図の線とずれて印刷されているもの (2N7000・NDS7002A) は、十進の太い線で読んだ。IRF3205・IRF540N・IRFZ44N には θjc・θja・Tj 175 °C も足した。
- 部品の編集の「安全動作領域 (SOA)」(`part_form/tabs.rs` の `soa_ui`、`parse::soa`)。画面 `schematic/soa_ui.rs` (対数の図は自前で描く)、起動引数 `--soa`、サンプル `soa_slow_switch`。

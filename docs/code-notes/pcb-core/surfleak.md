# 汚れの漏れの地図 (`surfleak.rs`、2026-12-19)

回路図の「汚れの漏れの点検」(`sim_core::leakage`) は「どれだけの漏れ (抵抗) で回路が壊れるか」を出す。ここでは基板の形から「どこまで汚れると、その漏れが表面を伝って届くか」を出す。エアコンの四方弁の基板の相談 (母線 280 V から下のゲートへ 470 kΩ 以下で貫通) から。

## 計算
- 表面の層 (表と裏) を、表面の抵抗 ρs (Ω/□) の膜として解く。壊れたゲートの銅のまわり `MARGIN` = 6 mm を正方形の升 (多くて `MAX_CELLS` = 3 万、0.05 mm より小さくしない) に分け、升の中心が銅の中ならそのネット、外形の外と穴 (長穴も) は面なし。
- 銅の升は電圧を固定: 各ネットは、そのトランジスタのソース・エミッタから見た、オンにする向きの最大の電圧 (`LeakReport::gate_volts`、`leakage::volts_from_reference`。上側のゲートではソースの SW は 0、母線は母線−SW の最大、GND は 0)。リストにないネットは 0 V (漏れを受け止めるガード)。ゲートの銅は 0 V。駆動側でゲート抵抗の向こうのネット (`drive_nets`: ゲートに抵抗でつながり、GND・自分のソース・電圧源のどれでもないネット。オフの間は高いインピーダンス) はガードにせず、1 つの導体 (未知の電圧が 1 つ) にする。
- 隣どうしの正方形の升の間のコンダクタンスは升の大きさによらず 1/ρs なので、ρs = 1 で解いた電流 `current_at_1` (A) を ρs で割れば実際の電流。ヤコビの前処理つき共役勾配法 (`System`: 升ごとの隣と固定の銅を詰めた配列)。
- ゲートへの電流 = ゲートの升の隣の電圧の和。壊れ始める表面の抵抗 `rho_break` = `current_at_1` ÷ 壊れる電流 (`Victim::breaks_at`、点検のしきい値の抵抗での電流。複数の出どころで壊れたゲートは小さい方)。
- ネットごとの分け前は、ゲートを 1 V・ほかを 0 V にした解 (相反定理) で、各ネットの銅に流れ込む電流 × そのネットの電圧。いちばん多く入る升の辺が `at`、狭い隙間は形の最短距離 (`drc::geo::gap_point`)。
- 表と裏は並列に足す (スルーホールのパッドは両面)。ゲート × 面ごとに `par_map` で並べて解く。地図は電流密度 (電圧の勾配) を全部の地域の細かい升に載せ、いちばん多い所からの dB。
- `DIRT_LEVELS` (目安): きれい 1 TΩ/□・ほこり・湿気 10 GΩ/□・汚れ・結露 100 MΩ/□・水の膜・塩分・虫 1 MΩ/□。`VictimLeak::level` は、もう壊れるいちばんきれいな段。値は桁の目安 (レジスト・フラックスの残り・湿度・塩分で変わる)。

## ネットと電流を指定 (2026-12-19)
- 計器の入力のように「壊れる」ではなく「読みがずれる」ネットのため。`LeakInput::for_net(net, amps, waves)`: 守るネット 1 本と許せる漏れの電流 (A)、各ネットの過渡解析の波形 (`creepage::CreepInput`)。ほかのネットの銅の電圧は、そのネットとの差 |V − V(net)| の run の最大 (`Victim::volts` に入れる。守るネットの銅は 0 V)。波形のないネットは 0 V (同じ電位のガード)。入力と同じ電圧に駆動したガード (ドリブンガード) は差が 0 で漏れを入れない。部品の名前 (`part`) は空。
- 許せる電流 = 許せる読みのずれ ÷ 節のインピーダンス (1 µV ÷ 1 MΩ = 1 pA)。pA 級では `rho_break` が 1 TΩ/□ を超え、`level` は 0 (画面は「きれいでも超える」)。
- サンプル `meter_leak_bare.ccproj` (30 V を 9 MΩ と 1 MΩ で分けた AIN (0.9 MΩ) を MCP6001 のフォロワで受け、AVDD 5 V): 1 pA に 139 TΩ/□ (きれいな基板で 139 pA)、VIN 60 % (R1 自身の足どうし 0.8 mm)・GND 40 % (R2 の足どうし)。`meter_leak_guard.ccproj` (フォロワの出力 GRD のベタを両面に): 44 TΩ/□、VIN が消え GND (R2 の足どうし) 100 %。部品自身の足どうしの表面は部品と並列でガードで防げない (大きいサイズ・コーティング)。
- 画面: 汚れの漏れの段の上の切り替え「壊れたゲートから / ネットと電流を指定」(`NoiseView::leak_custom`・`leak_net`・`leak_amps`、`BoardEditor::custom_leak_input`、App は `SchEditor::creep_input` を渡す)。起動引数 `--leak-net NET AMPS`。CLI `board leakmap net=NET current=AMPS` (`tran` のあと)。試験 `surfleak::tests::a_net_and_a_current_given_by_hand`・アプリ `the_leak_map_for_a_given_net_and_current_shows_the_guard`・CLI `board_leakmap_for_a_given_net_and_current`。

## 分かったこと
- 280 V から 0.6 mA (470 kΩ) で壊れるゲートでも、隙間 1〜2 mm・向かい合う長さ数 mm なら壊れ始めるのは数 MΩ/□: ふつうのほこりや結露ではなく、水の膜・塩分・虫 (ふん・死骸) まで汚れたとき。DPAK (TO-252) の下側の MOSFET では、自分のドレインのタブがゲートの足のすぐ横にあり、漏れの 7 割がそこから入る。
- GND のベタやソースの線で囲むと、表面の道がさえぎられて 0 になる (ガード)。

## 画面・CLI・試験
- 画面: 基板の「③ 確認する」の「漏れの地図…」(「基板の地図」の窓の「汚れの漏れ」のタブ)(`app/src/board_editor/noiseview.rs` の `leak_results`、色はオリーブ〜麦わら色 `noise_color` の kind 2)。回路図の漏れの点検の結果の「基板で確かめる」(`LeakUi::to_board`) で基板のタブに移って計算する (`main.rs`)。入力は `SchEditor::leak_board_input`。起動引数 `--leak-map [TSTOP]`。
- CLI: `leak` の答えを覚え (`Session::last_leak`)、`board leakmap [map=file.csv]` (`cli/src/board/leakmap.rs`)。
- サンプル `gate_leak_board.ccproj` (ゲートを 100 kΩ で下げた `gate_leak` と自動配置・自動配線の基板: G2 7.7 MΩ/□・G1 4.3 MΩ/□ でどちらも水の膜で壊れる、G2 は SW (自分のタブ) が 69 %、G1 は HV が 96 %) と `gate_leak_guard.ccproj` (同じ基板に GND のベタを両面: どちらも届かない)。
- 試験: `surfleak::tests` (1 mm の隙間で 4 mm 向かい合う銅は 0.12〜0.25 □、隙間 2 倍で電流 1/1.5〜1/2.3、間の GND の線で 1 割未満、浮いたネットはガードにならない)、CLI `board_leakmap_finds_the_dirt_that_breaks_a_gate_and_a_guard_stops_it`、アプリ `noiseview::tests::the_leak_map_of_the_sample_board_shows_the_weak_gates`。

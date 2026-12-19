# 沿面距離の点検 (`creepage.rs`、2026-12-19)

電圧のかかる銅どうしの、基板の表面を伝う距離 (沿面距離) を、IEC 60664-1 の表 F.4 の距離と比べる。汚れと湿気で表面に電気が伝い、焦げた道 (トラッキング) ができて短絡するのを防ぐ点検。エアコンの四方弁の基板 (母線 280 V の MOSFET のゲートの足がドレインのタブから約 2 mm) から。汚れの漏れの地図 (`surfleak.md`) が「漏れの点検で壊れたゲート」だけを見るのに対し、こちらは回路図の電圧から全部の組を見る。

## 表
- `VOLTS` (10〜1000 V の 21 行) と `TABLE` (9 列): プリント基板の列 (汚れの程度 1・2、IIIb を除く)、汚れの程度 1、2 (材料 I・II・III)、3 (I・II・III)。値は IEC 60950-1 の表 2N と同じ (250 V の行 0.56・1.0・0.56・1.25・1.8・2.5・3.2・3.6・4.0 で照合)。行の間は直線で補う (規格が認めている)。10 V より下は 10 V の行、1000 V より上は比例 (`beyond_table`)。
- `CreepSettings { pollution (1〜3), material (I・II・IIIa・IIIb), printed, min_volts }`。既定は汚れの程度 2・IIIa (ふつうの FR-4)・基板の列なし・50 V。`printed` は汚れの程度 1・2 で IIIb でないときだけ効く。
- 溝の幅 `groove_mm`: 汚れの程度 1・2・3 で 0.25・1.0・1.5 mm。これより狭い溝 (スリット) は飛び越すとみなす。

## 計算
- 電圧: `CreepInput` (ネットごとの過渡解析の波形、`from_signals` で `V(net)` を取り GND は 0 V)。2 つのネットの間の電圧は |Va − Vb| のいちばん大きい値。規格は実効値の動作電圧だが、直流の母線では同じで、交流では大きめ (100 V のコンセントで 141 V) の安全側。
- 銅: `surfleak::outer_copper` (表と裏のパッド・配線・ビア・ベタの輪郭、ネットつき、穴と長穴) を漏れの地図と共有。内層は見ない (固い絶縁の中)。
- ネットの組ごとに、まず電圧の範囲の上限で振り落とし (`min_volts` 以下、または要る距離が基板の間隔のルール `min_clearance` 以下なら DRC に任せる)、残りを箱で間引いて形の最短距離。足りなければ、最短の 2 点を結ぶ線を横切る `groove_mm` 以上の穴・長穴の端を回る道 (`around_holes`、いちばん長くなる 1 つだけ。外形の切り欠きや 2 つ目の穴は追わない: 実際の道は測った値より長く、短くはならない)。
- 指摘 `CreepFinding { side, a, b, volts, need_mm, gap_mm, around_slot, at, same_part, beyond_table, both_sides }`。最短の 2 つの形が同じ部品のパッドなら `same_part` (形で決まる隙間: スリットかコーティング)。スルーホールで表と裏の同じ所なら 1 件にまとめて `both_sides`。`message` は原因と直し方 (離す・幅 `groove_mm` 以上のスリット・防湿コーティング = 汚れの程度 1)。並びは gap ÷ need の小さい順。`violations` で DRC の指摘の形に。
- 50 V 以下を見ないのは、表は 10 V でも距離を求めるが、汚れで焦げて短絡するのはコンセントや母線の電圧で、低い電圧のパッドの間隔は DRC の間隔で見ているため (12 V のゲートまわりが全部出てしまった)。

## 分かったこと
- 写真の四方弁の基板 (Q402 = PJD1NA60A、TO-252): ゲート G2 とタブ CN4 の 1.97 mm は、屋内で 2.81 mm、屋外 (汚れの程度 3) で 4.45 mm が要り足りない。基板の列 (1.27 mm) なら足りる。部品の形で決まるので、足とタブの間のスリットか防湿コーティング。
- `gate_leak_guard.ccproj` のように GND のベタで囲む (漏れのガード) と、ベタが高い電圧の銅に 0.3 mm まで寄り、沿面距離が足りなくなる。ガードのベタも 1.4 mm (100 V、屋内) 以上離す。

## 画面・CLI・試験
- 画面: 基板の「③ 確認する」の「沿面距離 (電圧から)…」で窓 (`app/src/board_editor/creepage.rs`)。置き場所 (防湿・乾燥 / 屋内 / 屋外・結露)・材料・基板用の列・見る電圧、「点検する」で App が回路図の過渡解析 (古ければ実行) から電圧を渡す (`SchEditor::creep_input`、`main.rs` の `take_creep_request`)。行ごとに面・ネット・電圧・今・要る・見る、指摘は DRC の一覧と基板の印にも (前の回の分は「の沿面距離」で外す)。起動引数 `--creepage [1|2|3]`。
- CLI: `tran` のあと `board creepage [pd=1|2|3] [group=I|II|IIIa|IIIb] [printed=1] [min_v=50]` (`cli/src/board/creepage.rs`)。
- サンプル: `gate_leak_board.ccproj` (100 V のコネクタ V1 の足どうしが 0.84 mm で 1.4 mm 要る・DRV1 と GND)、`gate_leak_guard.ccproj` (ガードのベタが寄りすぎ)。
- 試験: `creepage::tests` (表の列と行の間・基板の列が使えない場合・1000 V を超えると比例、2 mm の隙間に 280 V で 2.8 mm 要る・コーティングで足りる・1.2 mm の長穴で回り込む・0.5 mm は飛び越す・短い長穴は回っても足りない、50 V 以下は見ない・電圧のないネット・同じ部品のパッド・表と裏で 1 件)、CLI `board_creepage_finds_the_connector_pins_too_close_for_100_volts`、アプリ `creepage::tests::the_creepage_of_the_sample_board_finds_the_connector_pins`。

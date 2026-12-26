# ノイズと割れの点検 (`advice/`、2026-12-27、候補 AA9・AA12)

`advice::check(&Board, &AdviceSettings { v_cut }) -> Vec<Advice { topic, kind, what, why, fix, at }>`。発注は止めない (DRC に混ぜない)。`why` と `fix` は種類ごとに同じ文で、画面と報告書では種類ごとに 1 回だけ出す。

## ノイズ (`emc.rs`)

速いネット (`fast_nets`): ネットクラスの役割がスイッチング、立ち上がりが 5 ns 以下、名前 (CLK・SCK・MOSI・MISO・D+・SW・LX など)、`tline` で長すぎる配線。最後のものは立ち上がりが仮の値なので、切れ目の点検だけに使う。

| kind | 見る所 | しきい値 |
|---|---|---|
| `via_return` | 層を変えるビアのそばの GND のビアか貫通パッド (GND のベタが 2 層以上のときだけ) | 3 mm |
| `slit` | 配線の下のベタの切れ目。配線の両側へどこまで続くか | 短いほうが 6 mm 以上 |
| `plane_edge` | ベタの端に沿う長さ | 端から 1 mm 以内を 5 mm 以上 |
| `protection` | TVS・ESD の部品が、IC より後ろか、コネクタから遠い (直線の距離) | 15 mm |
| `crystal` | 水晶の下を通るほかのネット (間に GND のベタがあれば除く) | |
| `switching_area` | スイッチングのネットのベタの広さ | 60 mm² |

2 層の基板では配線どうしの交差でベタが必ず切れるので、短い切れ目は数えない。回り道の長さは直線で見た目安で、正しい長さは「ノイズの地図」。IC の電源と基準のベタの組み合わせ (Signal Supply) は見ていない。

## 割れ (`cracks.rs`)

| kind | 見る所 | しきい値 |
|---|---|---|
| `near_screw` | ネジ穴 (2.5 mm 以上、部品に属さない) の縁からセラミックコンデンサ | 5 mm |
| `edge_across` | 基板の端に直角に向いたセラミックコンデンサ | V カット 5 mm、削り出し 2 mm |
| `edge_near` | 端に平行でも近すぎるもの | 上の 0.4 倍 |
| `near_plug` | コネクタの足のそばの 1206 以上 | 3 mm |
| `large_chip` | 1808 以上のチップ | |
| `heavy` | 本体の短いほうが 12 mm 以上の C・L・T。ネジ穴までの距離も書く | 40 mm |

距離は、コンデンサのメーカーの実装の手引きでよく見る値から決めた目安で、特定の規格のものではない。0603 未満は見ない。

画面 `app/src/board_editor/advice_ui.rs` (基板の「③ 確認する」)、報告書の節 `advice`、起動引数 `--advice`、CLI `board advice`、サンプル `board_advice.ccproj`。

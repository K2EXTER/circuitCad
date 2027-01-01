# パッドと足の並び (ランド・向き・銅の隙間)

`docs/code-notes/part-lib.md` の話題の 1 つ。

## ランドと左右の向き

- 面実装のランドを PDF から (2026-12-05、候補 Q3): `SmdCase` (読んだ 1 ケース) → `smd_rules` で `SmdRule` に。同じ径のケース (D 6.3 × 5.8 と D8 6.3 × 7.7) は長さで分ける: 2 つの長さの真ん中、片方が分からなければ分かる方から 0.5 mm (表は短い順)。台座が分からなければ `base` 0 で、`make` は丸い本体を描き説明に台座を書かない。`smd_mismatches(series, read)` は手で書いた `smd` とデータシートの表の違い (「D8: a 1.8 → 2」・表に無いケース)。`smd_case(rules, d, l)` はフォームも使う。`ccad lineup` は読んだ表を `lands` に出し、シリーズに `smd` も `leads` も無ければそれを使い (`lands_from: "pdf"`)、あれば `lands_mismatch`。FK の PDF の表は同梱の `FK.elcap.json` と全部同じ (テスト `panasonic_fk_surface_mount`)。
- **LM2596 の TO-263-5 の足が左右逆だった** (2026-12-06〜30、alpha.14 まで): 部品の座標は y が上なのに、下向きのつもりで足を +y に置いていて、VIN と ON/OFF、OUTPUT と FEEDBACK が入れ替わっていた。onsemi の CASE 936A のランドにそろえ、`lands.json` に TO-263-5 を足した (`the_bundled_parts_fit_their_makers_lands` が見張る)。新しい形の部品を足すときは、`tools/land.py` の絵をデータシートの上面図と見比べる。

## パッドの銅の隙間の点検と、3D の行だけの書き込み (2026-12-16)
- `validate` の注意に「パッド a と b の銅の間が x mm しかありません」: `Footprint::tight_pads` (`pcb-core/footprints.rs`) が、違うピンのパッドどうしの銅の最短の距離を角まで (`drc::geo` の形と距離、四角の角・長円・角丸も) 測り、穴のある部品は 0.4 mm (`THRU_PAD_GAP`)、面実装は 0.15 mm (`SMD_PAD_GAP`) より狭い組を狭い順に。同じピンのパッドどうし (シールドの足が 2 つの MP など) は数えない。きっかけは MFS201N-21 の四角い 1 番ピンの角が固定の足に 0.17 mm まで寄っていたこと。同梱で引っかかったのは 3 つ: `USB_DEMO_TH` (パッド 1.7 → 1.55 に直した)・`WP154A4SUREQBFZGC` (1.27 mm 間隔に 1.15 mm のパッドで 0.12 mm)・`ADG2712_LGA-16` (角のパッドが重なる)。後の 2 つはデータシートのランドを見て直す (そのまま)。
- `with_model3d_text(text, mesh)` / `save_model3d(dir, part, mesh)`: 部品のファイルの `model3d` の値だけを差し替える (無ければ最後に 1 行で足す)。差し替えた結果を読み直して、3D 以外が元と同じときだけ使い、そうでなければ `save` で丸ごと書く。`ccad shape … write` はこれを使うので、手で並べた部品のファイルの順や既定の値が書き換わらない。試験 `writing_a_body_keeps_the_rest_of_the_file`。

## 部品だけで標準のルールを守るか (2027-01-02)
- 点検 `the_pads_of_every_bundled_part_keep_the_standard_rules` (`part-lib/src/tests.rs`): 同梱の部品 (`EXAMPLES` と `sources.rs` の全部) を 1 個ずつ何もない基板に置き、標準のルールの DRC で何も出ないこと。置いた人はパッドを直せないので。見つかったのは次の 4 つ
- TO-220-5 の 1 列 (LM1875T・LM2577T-ADJ): TI の図 (KC0005A) は 1.45 × 2 mm・穴 1.2 mm で、輪が 0.125 mm しかない。幅だけ 1.5 mm に広げた (輪 0.15、隣との間 0.2)
- RGB LED WP154A4SUREQBFZGC: 1.27 mm 間隔に、メーカーの勧める穴 0.9 mm では、輪 0.13・間隔 0.15・穴どうし 0.45 mm を守れない。足は 0.5 mm 角 (対角 0.71) なので、穴 0.8・パッド 1.1 mm にした
- ADG2712 (ランドは概算のまま): 角の隣り合う足のパッドが重なって短絡していた。角の 8 個だけ短くした
- USB4085-GF-A は、メーカーのランドのまま (輪 0.125 mm)。標準のルールでは DRC が出る

## USB Type-C の受け口 (2026-12-16)
- `TYPE-C-31-M-12` (HRO、LCSC C165948) と GCT の 6 個: `USB4105-GF-A`・`USB4110-GF-A` (16 ピンの面実装、4110 はシェルも面実装)・`USB4085-GF-A` (16 本の足を穴に、0.85 mm 間隔 × 2 列)・`USB4125-GF-A`・`USB4135-GF-A` (電源だけの 6 ピン)・`USB4115-03-C` (縦向き、24 ピン、USB 3.2)。
- パッドの位置と大きさは KiCad の `Connector_USB.pretty` の同じ名前のフットプリント (メーカーの推奨の値) を、y を上向きに直して写した。GCT は図面 (gct.co/files/drawings/usbNNNN.pdf) の Recommended PCB Layout と 1 つずつ見比べた。USB4085 だけ KiCad (φ0.7) と図面 (φ0.65) が違うので図面に合わせた。HRO はメーカーの PDF が取れず KiCad の値のまま (本体 8.94 × 7.3 × 3.21 mm も KiCad の外形と 3D から)。原点は本体の中心 (USB4085 は 2 列の足の中心で、本体は −y に 4.0 mm ずれる)。口は −y 向き。
- A 側と B 側の同じ役目のパッドを 1 本のピンにまとめた (番号はその中の最初): GND (A1・A12・B1・B12)・VBUS (A4・A9・B4・B9)・D+ (A6・B6)・D− (A7・B7)。A1 と B12 のように 1 つのランドを分け合うものは 1 つのパッド、離れたものは同じピンの 2 つのパッド (基板でラッツネストが出て、つなぐ線を引く)。CC1 (A5)・CC2 (B5)・SBU は別のピン。どれにも推奨の周辺部品に CC の 5.1 kΩ を 2 本 (`companions`)。
- 3D は `usb_c` のひな形 (`ccad shape usb_c part=… open=-2 height=… write`)。殻の長さ・幅・後ろの端 (`back`) は部品の `body` から (`with_body`)。USB4115 (縦) はひな形が無く、本体の箱のまま。
- GCT の 6 個は使い捨ての台本で KiCad のファイルから作った (同梱しない。直すときは JSON を直接)。試験 `the_usb_c_receptacles_are_clean_and_ask_for_their_cc_resistors` (部品の注意が無いこと (USB4085 のパッドの間 0.2 mm だけは注意)・CC の 2 本・GND のランドの数)。サンプル `usb_c_power`。

## 足の並びの向き (`winding_tests.rs`、2026-12-22)

- パッドの座標は上が +y。KiCad の下が +y の数字をそのまま写した部品が 90 個ほどあり、SOT-23 (組み込みの `SOT-23`・`SOT-23-3` と 19 個)・SOT-89・SOIC-8 の EP つき (ADP71xx・MP1584EN)・TB6612FNG・DRV8833・ADuM の 6 個・ROHM のデジタルトランジスタ 36 個・DB107 で足の並びが鏡になっていた (SOT-23 なら 1 番と 2 番が入れ替わる)。y の符号を直した。
- 点検 `small_outlines_are_numbered_counter_clockwise`: 小さい外形 (SOT・SOIC・…・DIP) のパッドを番号の順に結んだ多角形が、上から見て反時計回り (SOT-223・SOT-89 はタブが右のとき 1 番が上)。TO-252・TO-263 はタブが 2 番で順が変わるので見ない。L298N (Multiwatt15、前後にずれた 2 列) も外形の決まりが違うので見ていない。

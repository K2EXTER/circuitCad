# クレートの役割(詳しい版)

CLAUDE.md の表の元の文。各クレートの機能の幅が分かる。


| クレート | 役割 |
|---|---|
| `sch-core` | 回路図モデル (`Schematic`/`Component`/`Wire`/`Label`/`Kind`)、推奨の周辺部品を置く `companions.rs` (`Schematic::place_companions`: 部品の `CustomSymbol::companions` をピンの外側に縦に置き、ピンからの線と GND の記号か相手のピンへの線。同じピンの 2 つ目からは 3 升ずつ外へ)、ピンの電気的な種類 `pinkind.rs` (`PinKind`: 入力・出力・入出力・オープンドレイン・電源入力・電源出力・受動・NC、`guess` はデータシートの I/O の欄 → 名前。ERC は種類のあるピンで 出力どうし・入力だけのネット・つないだ NC を指摘し、電源ピンの点検にも使う)、ネット抽出 `netlist.rs` (`extract`, `net_at`, `erc` — 指摘は `Problem{message,at,hint,severity}`、hintに原因と直し方を書く)、SPICE出力 `spice.rs`、ngspice方言 `ngspice.rs`、基板で入れ替えたピンを回路図へ戻す `backannotate.rs`、バス(`D[0..7]` のラベルと太い線。ネットの名前にはならず、点検だけ)`bus.rs`、書き込み用ピンがヘッダに出ているかの点検 `programming.rs`、設計レビューの点検 `review.rs`(下の「設計レビューの点検」)、階層(シートの記号と子シート。`flat()` の中で展開する。設計 `docs/hierarchy-design.md`)`hierarchy.rs`、複数の基板(E5)のつなぎの照合と全体の部品表 `system.rs`(下の「複数の基板」) |
| `sim-core` | GUI非依存のシミュレータ。`from_schematic.rs` で回路図→`Circuit` |
| `design-spec` | 設計の要件の表の型(`DesignSpec`: ネットの役割・近くに置く組・離す組・バイパスの対応・道筋の測定 `Measure`・承知した例外 `Waiver`)。回路図 `Schematic.requirements` と基板 `Board.place_groups`/`keep_apart` が同じ型を使う |
| `pcb-core` | 基板モデル `model.rs`、DRC、ラッツネスト、自動配線、Gerber/Excellon/BOM出力 |
| `part-lib` | 部品JSON (`*.part.json`: 記号+パッケージ+SPICEモデル)。`examples/` が同梱部品。`kicad.rs` はKiCadの `.kicad_sym`/`.kicad_mod` を `PartDef` に変換 (記号の絵は `kicad_art.rs` がピンの並びを合わせて `symbol_art` に)、`kicad_sch.rs` はKiCadの回路図 `.kicad_sch` から部品とネット(どのピンがつながるか)を取り出し、`kicad_import.rs` がそれを回路図に組み立てる(画面「KiCad の回路図を開く」・CLI `import_kicad`。詳細 `docs/code-notes/part-lib.md`)、`passive.rs` はチップ部品のテンプレート、`vendorzip.rs` はメーカーのSPICEモデルzip(村田など。自分でダウンロードしたもの)の索引、`diode.rs` はダイオードの IS/N/RS をグラフの点から決める計算、`thru_hole.rs` はリード付き部品の穴・パッド・ピッチの目安、`passive.rs` にはコイル・抵抗のインピーダンス当てはめと温度係数の当てはめも |
| `datasheet` | データシート(PDF)を開いてページを絵にし、語の位置と検索・見出し(日英)・型番と分類の候補を出す(純Rustの hayro。GUI非依存。`text.rs`=語・検索 / `headings.rs` / `suggest.rs` / `value.rs`=数字と単位の換算 / `pin_table.rs`=囲んだ表からピンと突き合わせ / `dimensions.rs`=図面ページの数字)。部品作成フォームの「データシート」窓が使う。設計と段階は `docs/datasheet-viewer-design.md` |
| `avr-sim` | 本物の AVR マイコンの命令 (W5 (b))。simavr (GPL-3.0-or-later、`simavr/`、`tools/vendor_simavr.py` で写して MSVC 向けに書き換え) を `cc` でビルドし、ELF を Rust で読んで ATmega328P で動かす。`Board::advance` (ボードの表 `NANO`・`MEGA`) が回路の電圧を入力に、ピンの出力 (High / Low か PWM のパルス) を返す。詳細 `docs/code-notes/avr-sim.md` |
| `bench-io` | 実機とケーブルで話す (N4、2026-12-08)。パソコンのシリアルポートの一覧 `ports()` (`serialport` クレート、既定の機能なし = Linux でも libudev が要らない)、つなぐ先 `Endpoint` (COM5 など = シリアル、IP・`tcp:` = LAN の SCPI のポート 5025)、1 本の接続 `Link` (読むスレッドが来た文字を渡す・`send`・`poll`・`read`)、行に切る `LineBuffer`、行から数を取る `reading` / `read_field` (`Field`: 最後の数・何番目の欄・「名前=値」の名前。単位と接頭語・SCPI の 9.9E37 と OL はレンジ超え)、計器のひな形 `PRESETS`。GUI に依存しない |
| `app` | egui のGUI。回路図エディタ・基板エディタ・波形表示 |
| `web` | ブラウザ版 (B9 の骨組み)。sch-core・sim-core・i18n だけを使う別の egui の画面。記号は app と同じ `sch-core/symbol_shapes.rs`・`glyphs.rs`。詳細 `docs/code-notes/web.md` |
| `cli` | `ccad`: 画面なしの操作窓口。1行1コマンドのスクリプトで、名前ベースの回路作成・ERC・解析・基板・製造データを実行し、答えを1行1個のJSONで返す (AIエージェント・自動化向け。`ccad mcp` で MCP サーバーにもなる。使い方 `docs/cli.md`、詳細 `docs/code-notes/cli.md`) |

## 複数の基板 (E5、2026-11-16)
- `sch-core/src/system.rs`: `BoardLink{a, b: LinkEnd{design, refdes}, pairs}`(ピンの組。空なら同じ番号どうし、短いほうのコネクタまで)。`check(&[(名前, &Schematic)], &links) -> Vec<Finding{severity, link, pins, message, hint}>`: 基板・部品が無い(誤り)、ピンの数が違う(注意)、ピンごとに両側のネットの名前(`pin_nets`: `extract` のネット。名前の無い 1 ピンだけのネットは「つながっていない」)を比べる: 片側だけつながる(注意)、名前の無いネット `N$` は照合できないとまとめて 1 件(注意)、名前が同じなら良し、電源と GND(`role`: GND・0・VSS・AGND… と VCC・VDD・VIN・VBAT・+5V・3V3… の名前で見分ける)なら誤り、相手の別のピンにこちらの名前があれば「入れ替わっていませんか」(誤り)、ほかは名前が違う(注意)。`system_bom(&designs, &copies) -> Vec<BomRow>`: 電源の記号とシミュレーション専用を除いた部品を、部品名(ライブラリ部品の名前、基本部品は `Kind::label`)・値・フットプリントで数え、基板ごとの部品番号と、作る枚数を掛けた合計。`bom_csv`: UTF-8 の BOM つき、基板ごとの列。試験は 4 本(名前の見分け、ピンごとの照合の各場合、無い部品と大きさの違い、部品表)。
- アプリ `project.rs`: 形式 2(`version: 2`、`designs: [{name, copies, schematic, board}]`、`active`、`links`)。基板 1 枚でつなぎが無ければ形式 1 のまま書く(`save_system`。サンプルや古い版と同じ)。`Project` の `schematic`〜`settings` は開いている基板、ほかは `System{names, copies, active, parked: Vec<Option<Design>>, links}`(開いている基板の `parked` は `None`)。`parse` は形式 1 を基板 1 枚の `System` にする。
- アプリ `multiboard.rs`: `App.system`・`system_dirty`(しまった基板に未保存の変更)・`boards`(窓)。`switch_board` はいまの基板を `current_design` でしまい、次を `adopt` で開く(元に戻す履歴はそこから)。`add_board`(空の回路図と 50 × 40 mm の基板)、`remove_board`(その基板のつなぎも消す)、`rename_board`(つなぎの名前も直す)。窓「基板どうしのつなぎ」(「ファイル → 基板どうしのつなぎ… (複数の基板)」): 基板の一覧(開く・作る枚数・名前・外す)、基板を足す、つなぎの一覧と消す、つなぎを足す(両端の基板とコネクタのコンボ: J・P・CN・X・K と数字の部品番号とピンヘッダ。ピンの組「1-1 2-2 3-4」)、照合の結果(毎フレーム。誤りは赤、注意は橙、ヒントはホバー)、「全体の部品表 (CSV) を保存…」。メニューバーに基板が 2 枚以上なら「基板: 名前」のコンボ。`files.rs` の保存は `save_system`、読み込みで `System` を受け取る、未保存の判定に `system_dirty`。サンプル `docs/examples/multiboard_i2c.ccproj`(メニュー「サンプル回路を開く」の最後、撮影用 `--multiboard-sample`)。
- CLI `project check FILE` / `project bom FILE OUT`(`cli/src/projectcmd.rs`。セッションの回路図・基板は変えない)。
- **段 ②(3D で重ねる、2026-11-16)**: `pcb-core/src/stack.rs`。`Place{m: 符号つきの置換行列 [[i8;3];3](行列式 +1: z のまわりの 90° と、y のまわりに裏返す), offset}`(`new`・`apply`・`apply_box`・`then`・`inverse`・`is_over`)。軸がそろったままなので、箱は箱のまま、STEP の置き方はふつうの軸の置き方になる。`mate(A, A のコネクタ, B, B のコネクタ, ピンの組, すき間, 向かい合わせ)`: 両方のコネクタのピン(同じ名前のパッドの中心)を組にし、4 つの回転(向かい合わせなら裏返してから)それぞれで、組のピンの重心が合うように動かし、いちばんずれの小さい回転を採る(`Mated{place, worst, pins}`)。B の裏の面を A の表 + すき間に(向かい合わせなら B の表の面を)。`connector_height`(すき間の既定: A のコネクタの 3D の高さ)。`clashes(&[(名前, &Board, Place)])`: 基板ごとの 3D の箱(部品の箱・メッシュの外形・基板そのもの)を置いて、別の基板どうしの重なり(0.05 mm より浅い接触は数えない)。`board_mesh`: 基板を `step_out::write` で STEP にして `step::read_step` で読み戻した 1 つのメッシュ(穴・丸い部品・色つき)、`placed_mesh`。`step_out::write_system(名前, &[(名前, &Board, Place)])`: 基板ごとに 1 つの製品(その基板のすべての立体)を、`Place` の置き方で(`write` と共通の `write_assembly`、子ごとに原点・z 軸・x 軸)。試験: 置き方の合成と逆、縦と横のヘッダのピンが重なる回転、番号が逆のヘッダは半回転で合う、向かい合わせのすき間、近すぎるとぶつかり離せばぶつからない、メッシュにして置いても体積が同じ、システムの STEP を読み戻すと 2 枚分の大きさと体積。
- 窓のタブ(2026-12-27、`multiboard.rs` の `BoardsTab`): つなぎ(基板の一覧・つなぎ・照合)/ 3D での置き方(重ねる・ケーブル・線の表・ぶつかり)/ 全体の計算(DC・過渡・AC)/ 書き出し(部品表・回路図・STEP・ケーブルの図と表)。知らせの行はどのタブでも下に出る。起動引数 `--boards N`、ケーブルのサンプルは「3D での置き方」で開く。
- アプリ: `System.places: Vec<Option<Place>>`(形式 2 の基板ごとの `place`。`None` は 3D にまだ置いていない)。窓のつなぎごとに「3D で重ねる」(`stack_link`: 1 枚目がまだ置かれていなければ原点に、2 枚目を 1 枚目の置き方 ∘ `mate` に。ずれが 0.2 mm を超えれば誤りとして知らせる。すき間 0 は 1 枚目のコネクタの高さ、「向かい合わせ」)、「3D で全体を見る」、「全体の STEP を保存…」、重ねた基板どうしのぶつかりの一行。`refresh_stack`: 開いている基板の置き方の逆 ∘ ほかの基板の置き方で、ほかの基板のメッシュを 3D の窓へ(`BoardEditor::set_view3d_others` → `Scene.others`、CPU と GPU の両方で、部品番号なし = 選べない)とぶつかりを計算し直す。切り替え・読み込み・サンプルを開くときにも。サンプル `multiboard_i2c.ccproj` は、部品を取り込んで手で置き(main 40 × 30、sensor 20 × 15)、センサー基板をメイン基板のヘッダの上 8.5 mm(ヘッダの高さ)に重ねてある。撮影用 `--multiboard-sample --3d`。CLI `project step FILE OUT`(置いた基板の STEP とぶつかり)。SolidCraft で開いて、エラー 0、基板 2 つの部品の組に分かれ、重なった位置に出た。
- **段 ③(全体のシミュレーション、2026-11-16)**: `sch-core/system.rs` の `merge(&designs, &links) -> (Schematic, Vec<LinkProbe>)`: 基板ごとの `flat()` を横に並べ(前の基板の右へ 60 単位)、部品番号の後ろに基板の名前(`R1_main`。名前の英数字だけ、無ければ `B2`)、ネットの名前の前に基板の名前(`main.SDA`。ラベルと電源記号の値。GND と 0 はすべての基板で 1 つ)。つなぎのピンの組ごとに、シミュレーション専用の 0 V の電源 `VLINK<つなぎ>_<ピン>` を、すべての基板の右の列に置き、+ を A 側のネット、− を B 側のネットの名前に(名前の無いネットは、コネクタのピンに `main.J1-3` のラベルを付けてその名前で)。両側が GND のピンは電源を置かない(同じ 1 つのネット: 置くと解けない)。両側が同じ 2 つのネットのピン(+5V が 2 本など)は 1 つの電源を共有する(並べた 0 V の電源は解けない。`shared` に本数、電流はその合計)。次の電源はピンの幅 + 6 だけ下に(ピンどうしが重なると別のつなぎがつながる)。`sim-core/system.rs` の `system_dc` が `from_schematic` と `dc_op` で解き、ピンごとに両側の電圧と、電源の電流(+ に入る向き = A から B へ)を返す(`PinReading`)。アプリの窓に「全体をシミュレーション (DC)」(ピン・両側のネット・電圧・電流の表、共有なら「N ピンの合計」)と「全体の回路図を保存…」(つないだ 1 枚の `.schjson`。開けば過渡・AC も全体で)。撮影用 `--multiboard-sample --system-dc`。CLI `project dc` / `project merge`。サンプルはメイン基板に 5 V の電源 V1(シミュレーション専用)、センサー基板に 1 kΩ の負荷 R1 を足し、J1 の 1 番を 5 mA が流れる。試験: 5 V と 5 mA、つながなければ電流なし、名前の無いネットのピン、同じ電源の 2 本のピンは合計、部品番号の付け方、サンプルの 5 mA。
- **ネットの名前の対応と番号の鏡(2026-11-22)**: `BoardLink.aliases`(A 側の名前と B 側の名前の組。空なら `.ccproj` に書かない)。照合は `same_signal`(同じ名前か、対応に並んだ組。大文字小文字は見ない)で比べ、入れ替わりの判定もそれで見る。`Finding.fix`(`Fix::Alias(a, b)` = 名前が違うだけの注意、`Fix::Pairs(..)` = 逆順のピンの組)。鏡: ピンの組を書いていない同じピン数のつなぎで、そのままでは名前の付いたピンのどれかが合わず、`mirrored_pairs`(A の 1 番目と B の最後 …)にすると名前の付いた組 2 本以上がすべて合うとき、ピンごとの指摘の代わりに誤りを 1 つ(「番号が逆に並んでいませんか」)出す。2 列のコネクタ(両端の部品のフットプリントの名前に `2x`。番号はジグザグ: 1 と 2 が並び、3 と 4 が次)は `Mirror` の 3 通りを順に試す: `Reversed`(180° 回した。1 ↔ 2n)、`RowsSwapped`(列の入れ替え。1 ↔ 2、`i ^ 1`)、`EndToEnd`(前後逆。1 ↔ 2n−1、2 ↔ 2n)。1 列では `Reversed` だけ(隣どうしの入れ違いを鏡と言わない)。「番号を逆に」と `project mirror` は `next_mirror` で、同じ番号どうし → 当てはまる鏡を順に → 同じ番号どうしと回る。窓: 指摘の横に「同じ信号にする」「直す」、つなぎの行に「番号を逆に」(もう一度で同じ番号どうしに戻す、`mirror_link`)、対応があれば「同じ信号: main.SDA = sensor.I2C_DATA」と「対応を消す」。CLI: `project check` の指摘に `fix`(する命令 `command` も)、`project alias FILE K A B` と `project mirror FILE K` はファイルのつなぎ K(1 から)だけを書き換える(`edit_link`)。撮影用 `FILE.ccproj --boards`(窓を開く)。試験: 名前の違う SDA に `Fix::Alias`、対応を足すと指摘 0、対応した名前で入れ替わりも見つかる、逆順のヘッダで誤り 1 つと `Fix::Pairs`、それを入れると指摘 0、ばらばらの入れ違いは鏡と言わない。
- **切り替えで元に戻す履歴を残す(2026-11-22)**: `App.histories`(基板の名前 → 回路図と基板の Undo・Redo の段、`multiboard::Histories`)。`switch_board` と `add_board` は今の基板の段を `park_history`(`SchEditor::take_history` は先に今の変更を 1 段にしてから取り出す、`BoardEditor::take_history`)でしまい、開く基板の段を `put_history` で戻す。`rename_board` は鍵を付け替え、`remove_board` は消し、プロジェクトを開く・サンプルを開くと空にする。ファイルには書かない。試験 `undo_steps_stay_with_their_board`。
- **ケーブルでつなぐ基板の置き方(2026-11-22)**: `pcb-core/stack.rs` の `beside(a, ra, b, rb, gap) -> Beside { place, distance, cable }`: A のコネクタのパッドの中心に最も近い A の外形の辺の外へ、B の向かい合う辺が `gap` mm 離れるように、同じ高さ(z = 0)に置く。4 通りの回し方のうち、B のコネクタが B の A に向く辺に最も近いものを選び、辺に沿う向きはコネクタの中心どうしをそろえる。`distance` はコネクタの上の点(`connector_point`: パッドの中心、基板の上面 + 部品の高さ)どうしの距離、`cable` は `distance × 1.2 + 20` を 10 mm 単位に切り上げ(20 mm は差し込む曲がりの分)。`cable_mesh(p, q)` は上へ 5 mm・x・y・下への 4 本の 2 mm 角の箱(灰色)で、3D の窓に描くだけ(STEP には出さない)。つなぎに `BoardLink.cable: Option<f64>`(「3D で重ねる」で `None` に戻す)。窓: つなぎの行に「ケーブルでつなぐ」、3D の行に「ケーブルのとき: 間隔」(既定 20 mm)、つなぎの下に「ケーブル N mm でつなぐ」。`refresh_stack` がケーブルのあるつなぎごとに `cable_mesh` を `others` に足す。3D の窓のカメラは、ほかの基板とケーブルの範囲も入れて合わせる(`view3d/camera.rs`、横に並べた基板が画面の外に出ていた)。CLI `project cable FILE K [gap=20]`(ファイルの `place` とつなぎの `cable` を書く)。試験 `a_board_is_laid_beside_the_other_for_a_cable`(A の右の辺から 20 mm、コネクタが一直線、反対側にコネクタのある B は半回転、ケーブルの箱は閉じて外向き)。サンプルの写しで: main の J1 は左の辺に近いので sensor は左へ 30 mm、半回転、コネクタの間 40 mm、ケーブル 70 mm、ぶつかり 0。
- **全体の過渡と AC を窓に(2026-11-22)**: `sim-core/system.rs` の `system_tran(&designs, &links, tstop)`(刻みは `auto_tstep`、残す信号はピンの `V(A 側)` と `I(VLINK…)` だけ)と `system_ac(.., fstart, fstop)`(1 デケード 20 点。どの基板にも AC の信号源が無ければ、すべて 0 になるので誤りにする)。両側が GND のピンは出さない(`merged_circuit` で落とす)。返すのはピンごとの `PinWave { v, i }` / `PinAc { db, phase }`。アプリの窓は DC の表の下に「期間」と「全体の過渡解析」、「開始〜終了の周波数」と「全体の AC 解析」(空欄は 10 ms・10 Hz〜1 MHz)、ピンの名前を色で並べた行と、上下 2 段のグラフ(過渡: 電圧と A から B への電流、AC: dB と位相。`plot::draw_group`、x は共有)。`App::run_system_wave`、撮影用 `--multiboard-sample --system-tran` / `--system-ac`。CLI `project tran FILE tstop=…`(ピンごとの電圧の終わり・最小・最大、電流の終わりとピーク)と `project ac FILE fstart=… fstop=…`(始めと終わりの dB、3 dB 落ちる最初の周波数)。サンプルはメイン基板に I2C のクロックの代わり(シミュレーション専用の 100 kHz の `PULSE` をダイオード越しに SCL へ: 下げるだけのオープンドレイン)、センサー基板の SCL にケーブルと入力の容量 C2 200 pF(シミュレーション専用)を足し、SCL がプルアップの 4.7 kΩ × 200 pF でゆっくり上がるのが見える。サンプルを開くと期間は 20 µs。試験: 2 枚にまたがる RC で、過渡は 1 τ で 5·(1 − 1/e) と電流、AC は全部の点で式と 0.01 dB 以内、AC の信号源が無ければ誤り。サンプルの SCL が下がって 1 µs 後に約 3.5 V。
- **ケーブル・ハーネスの図(E11、2026-11-23)**: `sch-core/harness.rs`。`BoardLink.colors`(A 側のピンと色の鍵の組。手で選んだ色だけ、空なら書かない)。`harnesses(&designs, &links, &copies) -> Vec<Harness>`: `cable` の長さがあるつなぎだけ、順に `W1`・`W2` …。線は `pin_pairs` の組のうちどちらかの側にネットがあるもの(両端が 2 列で IDC のフラットケーブルなら全部のピン)。色の既定 `default_colors`: GND 黒、電源は 1 つ目のネットが赤・次が橙・その次が茶、信号はネットごとに黄・緑・青・白・紫・灰・茶の順(同じネットは同じ色)、フラットケーブルは 1 番が赤でほかは灰。手で選んだ色が勝つ(`chosen`)。相手の部品 `mating(footprint, 部品名, ピン数)`: `jst_xh`・`xh-` は XHP-n + SXH-001T-P0.6 (AWG24)、`jst_ph` は PHR-n + SPH-002T-P0.5S (AWG28)、`2x` のヘッダ・IDC・ボックスは IDC ソケット 2×n/2(コンタクトなし、AWG28)、ソケットはオスのコンタクト、ヘッダ (と空のフットプリント) はデュポンのハウジング 1×n + メスのコンタクト (AWG26)、ほかは「相手のハウジング」で `known: false`(窓は橙、図は赤で「型番はデータシートで」)。線の太さは両端の細いほう。本数は 2 枚の基板の作る枚数の多いほう。`harness_csv`(1 線 1 行、BOM つき)、`harness_svg`(ケーブルごとに両端の箱: A は線の順、B はピン番号の順に並べるので、交差するケーブルは線が交わる。黒い縁の上に色の線、間に長さの矢印、箱の下に相手の部品、右に線の表)、`harness_bom`(ハウジング・コンタクト(線の数 × 両端)・電線を色ごと、フラットケーブルは 1 本、長さは `BomRow.note` に合計。同じ行はまとめる)。`BomRow.note` と CSV の「メモ」の列を足した。アプリ: 窓のつなぎの「ケーブル N mm でつなぐ」の行に「線の表」(`BoardsWindow.wires_of`、`wire_table`: 線・両端のピン・信号・色の見本とコンボ(「信号で決める」と 10 色)・本数と AWG・両端の相手)、下に「ケーブルの図 (SVG) を保存…」「線の表 (CSV) を保存…」(ケーブルが無ければ押せない理由)、全体の部品表にケーブルの行。サンプル `multiboard_cable.ccproj`(「サンプル回路を開く」の最後、撮影用 `--cable-sample`、線の表を開いた状態)。CLI `project harness FILE OUT.svg|csv`・`project color FILE LINK PIN COLOR`、`project bom` にもケーブル。試験: 4 線のケーブルの色・相手・部品表・CSV・SVG、交差・フラットケーブル・JST XH・分からない相手、サンプル。
- **作っていて分かったこと**: 段 ① のサンプルは、ヘッダの 3 番のラベルの線が 4 番のピンを通っていて、両方の基板で SDA と SCL がつながっていた(試験用のラベルの付け方の、ピンの向きの決め方のせい)。照合は両側の名前を比べるので、同じ間違いが両方の基板にあると通ってしまう。全体のシミュレーションで、2 つの 0 V の電源が並んで解けなくなって見つかった。サンプルのヘッダのラベルを右に出すようにし、テストはヘッダの 4 本のピンが別々のネットにあることも見る。
- 残り: ネットの名前の対応表。ヘッダとソケットで番号が鏡になる場合の既定。基板ごとの元に戻す履歴を切り替えで残す。ケーブルでつなぐ基板の置き方(今は重ねるだけ)。ネットの名前の対応表(SDA と I2C_SDA を同じとみなす)。コネクタの「相手の向き」(ヘッダとソケットで番号が鏡になる)の既定。基板ごとの元に戻す履歴を切り替えで残す。

## 設計レビューの点検 (N1、2026-11-19)

`sch-core/src/review.rs` の `review_problems` を `erc_all` が呼ぶ。つながりは正しいが「付けるべき部品が無い」失敗を、今の ERC と同じ `Problem` で出す。部品が何かは部品のデータ(`companions`・glyph・`ratings`・ピンの種類)で決め、名前で推し量らない。

- **推奨の周辺部品** (`CustomSymbol::companions`): 同じ (ピン, つなぎ先, 種類) の行をまとめ、ピンのネットとつなぎ先 (GND か部品のピンのネット) の間に、その種類 (R・C・L。基本素子か、ライブラリ部品の glyph) の 2 端子の部品があるかを見る。無ければ注意「U1 の推奨のコンデンサがありません: CIN (330n、ピン1 (IN) と GND の間)」。コンデンサは合計が推奨の合計の 0.5 倍 (`TOO_SMALL`) 未満で「小さすぎます」。ピンがつなぎ先に直接つながっている (リセットを VCC に直結) なら何も言わない。ピンが未接続なら言わない (未接続の指摘がある)。リセットのプルアップは `R` の companion (`RRST 10k RESET → VCC のピン`) で表す。
- **水晶の負荷容量**: glyph `crystal` で `ratings.load_pf` のある部品。両端 (GND でないピン 2 本) のどちらかに IC (glyph の無いライブラリ部品) がつながるときだけ見る (水晶だけの AC 解析の練習は除く)。両端から GND へのコンデンサ C1・C2 で CL = C1·C2/(C1+C2) + 浮遊容量 5 pF (`STRAY_PF`)、水晶の CL から 25 % (`LOAD_TOLERANCE`) 外れたら注意。目安の値は E12 に丸めた 2·(CL − 5 pF)(CL 18 pF → 27 pF)。片側だけ・両方無しも注意。
- **IC の出力に直接の LED**: LED の片端が `PinKind::Output`/`Bidir` のピンのネット、もう片端が GND か電源 (電源記号・電源入力のピン・電圧源・レギュレータの出力)。電源から直接の LED は前からの ERC (`netlist.rs`) が言う。
- **電源の入口の保護** (`Severity::Info`、新設): コネクタ (`Header` か、J・P・CN の部品番号のライブラリ部品) のピンが電源のネット (電源記号の名前か、IC の電源入力がつながる) にあり、ほかに電圧源・レギュレータの出力が無く、ネットにダイオード (glyph diode・zener・schottky・tvs、または SPICE の D) も MOSFET も無いとき、コネクタごとに 1 回。情報は一覧の最後 (`erc` で並べ替え)、画面は青の ℹ。
- 同梱部品のデータ (2026-11-19 に足した): レギュレータ AMS1117 (10µ / 22µ タンタル)・78xx (0.33µ / 0.1µ)・L78L05 (同)・LM317 (0.1µ / 1µ)・MCP1700 (1µ / 1µ)、マイコン ATmega328P・ATmega2560・ATtiny85 のリセットのプルアップ 10k と VCC のバイパス 100n、水晶 XTAL_12MHz・16MHz の CL 18 pF。部品作成のフォームの定格の欄に「負荷容量 CL [pF] (水晶)」(`rt_load`)。
- サンプルは、ライブラリ部品を回路図に埋め込んだ時の形で持つので、上のデータを足す前に作ったサンプルの部品には companions が無い (点検も出ない)。`regulator_heatsink.schjson` は作り直した。
- **低ノイズの部品の選び方** (2026-12-14、候補 O4、`noise_pins`): 出力のピン (`PowerOut` か OUT・VOUT・VO) のある部品 (レギュレータ・電圧基準。フリップフロップの SET は除く) の、雑音を決めるピン (`NOISE_PINS`: SET・NR・NR/SS・SS/NR・NR/FB・TRIM/NR・BYP・CBYP・FILT・CNR) のネットにつながったコンデンサを、部品のデータで分ける (`dielectric`): `ratings` の「温度特性」(か「誘電体」) が X・Y・Z + 数字 + 文字 (X5R・X7R・Y5V。EIA の 2・3 種) なら高誘電率 → 警告 (圧電の鳴きと DC バイアス。フィルム PPS・PEN か C0G を勧める)、glyph `electrolytic` か `ratings.life`・`ripple` があれば電解 → 警告 (漏れ電流がずれとゆっくりした揺れに)、C0G・NP0・CH などは何も言わない、種類の分からないもの (基本のコンデンサ) は情報。コンデンサが 1 つも無ければ情報。抵抗の種類 (厚膜の電流雑音) は部品のデータに無いので見ない。電圧基準の後ろの RC のフィルタの電解も、部品が電圧基準だと分かるデータが無いので見ない。
- テスト `review::tests` (レギュレータ・リセット・水晶・LED と入口・雑音を決めるピンのコンデンサとサンプル `low_noise_parts`)。
- 起動引数 `--erc` で ERC (と設計レビュー) を走らせた画面になる (撮影用、`app/args/sheet.rs`)。

## 選んだ部品の役割 (B11、2026-11-19)

`sch-core/src/roles.rs` の `roles_of(sch, refdes, volts)` が、選んだ部品がまわりと組んでいる役割 (`Role`: 名前・一緒に組む部品・計算した値・理由の文) を返す。部品の種類は基本素子の `Kind` か、ライブラリ部品の glyph (resistor・capacitor・electrolytic・led・opamp) で見分ける (名前では推し量らない)。電圧は `volts` (画面は DC の結果が今の回路のものならそれ、無ければ `fixed_volts`: GND・− が GND の直流の電圧源の +・5V / 3V3 / +12V のような名前の電源記号)。

- **LED の電流制限** (抵抗・LED のどちらを選んでも): 抵抗と LED が 2 つだけでつながる点があるとき。電流 = (V(抵抗の外の端) − VF 2 V − V(LED の外の端)) ÷ R。
- **分圧**: 選んだ抵抗の片端が固定の電圧 (電源か GND)、もう片端 X が固定でなく、X から別の固定の電圧へ抵抗がちょうど 1 本。X の電圧。X にほかに何がつながっていても (負荷) よい。
- **RC ローパスフィルタ** (抵抗・コンデンサのどちらでも): 抵抗の片端からコンデンサが GND か電源へ。fc = 1 ÷ (2πRC)。IC の電源ピンのある点のコンデンサ (パスコン) は除く。
- **プルアップ / プルダウン**: 電源か GND から、入力 (ピンの種類 Input・Bidir・OpenDrain、RESET、スイッチの部品) のある点へ、ほかに抵抗の無い 1 本。押したときの電流。
- **バイパスコンデンサ** (1.1 µF 以下で IC の電源ピンのある電源の線) / **電源の平滑** (それより大きい)、**結合コンデンサ** (どちらの端も電源・GND でない。後ろの抵抗との fc)。
- **オペアンプ** (glyph opamp、ピンの名前が …IN-・…IN+・…OUT の組ごと): OUT と IN- が同じ点ならボルテージフォロワ、OUT → IN- の抵抗 Rf と IN- からのもう 1 本 Rg: Rg の先が GND (か、+ 入力が GND でない電源) なら非反転 1 + Rf/Rg、そうでなければ反転 −Rf/Rg。抵抗を選ぶと「帰還の抵抗」とその利得。
- 電源の線の見分けで、レギュレータの OUT は電源だが、オペアンプの OUT は信号 (`is_regulator`: IN のピンもある部品)。最初は OUT という名前だけで見て、オペアンプの帰還の抵抗を「分圧」と言っていた。
- 画面は `app/src/schematic/roles_ui.rs`: 部品を 1 つだけ選んだとき、その右 (場所が無ければ左) に吹き出し。役割ごとに名前 (青)・値・一緒の部品・理由、最後に値の出どころ (DC の結果か電源の値)。「×」でその部品の分を閉じる (ほかを選べばまた出る)。計算は回路図の変更・部品・DC の有無が同じ間は使い回す (`RolesCache`)。動かしながら見るモードと複数選択では出さない。
- テスト `roles::tests` (分圧 2.50 V・RC 1.59 kHz・LED 9.09 mA・非反転 11 倍・プルアップ 500 µA)。

- 推奨の周辺部品の置き方 (`sch-core/companions.rs`、2026-11-24、候補 Q5): 端が部品のピンでないネット (`net:VOUT`) なら、そこにその名前のラベル。ネットから吊る部品は、右の側の列の外の列に立てる。左右のピンの部品は 1 つずつ別の列で、下のピンの部品ほど本体の近く (上のピンからの線がその上を通る。前は同じピンの数で列を決めていて、隣のピンの部品が重なり、降圧のコイルの先が GND とつながった)。相手のピンへは、線で戻さず、そのピンと部品の端の両方に「U1_SW」のようなラベルを置く (線で戻すと、ほかの部品の端の上を通ってつながった)。設計レビュー (`review.rs`) も `net:` の端を名前のネットで調べ、回路がその名前を使っていなければ、ピンの側に種類の合う部品があれば足りるとする。テスト `a_bucks_coil_and_output_parts_hang_on_the_output_net`・`a_bucks_coil_to_its_output_net_is_checked`。

## ファイルの地図 (CLAUDE.md から移した元の文、2026-12-15)

CLAUDE.md のクレートの表にあった、ファイルごとの説明。CLAUDE.md には話題ごとの短い行だけ残してある。ファイルを足したら、ここに 1 行足す。

### `sch-core`

- 回路図モデル(`Schematic`/`Component`/`Wire`/`Label`/`Kind`)
- ネット抽出と ERC `netlist.rs`(指摘は `Problem{message,at,hint,severity}`、hintに原因と直し方)
- SPICE出力 `spice.rs`・`ngspice.rs`(デジタルセルは `ngspice_digital.rs` で XSPICE に)
- `backannotate.rs`
- `bus.rs`
- `programming.rs`
- 階層 `hierarchy.rs`(`docs/hierarchy-design.md`)、選んだ部分を子シートにする `child_sheet.rs`
- ピンの電気的な種類 `pinkind.rs`(ERC が使う)
- 推奨の周辺部品を置く `companions.rs`
- ロジックのレベルの照合 `logic_levels.rs` (設計レビューの一部、2026-12-26、候補 AA14)。データシートの値の表は `logic_levels.json` (部品名の頭で引く。ピンごとに VIH・VIL・耐える電圧・1 本の電流・オープンドレイン)。部品を足すときは 1 行。電圧は図だけから読む (直流の電源・`3V3` のような名前・固定のレギュレータの「出力電圧」・ボードの電源のピン) ので、分からないネットには何も言わない。ピンの向きは `PinKind`、無ければモデルの `Y`・`S` の行から。マイコンのピンは出力かどうか分からないので、High が足りないと言うのは入力だけのピンに対してだけ。I²C の容量は IC のピン 1 本 10 pF と配線 20 pF の見積もり
- 設計レビューの点検 (推奨の部品の付け忘れ・水晶の負荷容量・出力に直接の LED・電源の入口・雑音を決めるピンのコンデンサの種類) `review.rs`
- 選んだ部品の役割 (分圧・RC・LED の抵抗・プルアップ・パスコン・帰還。画面は `schematic/roles_ui.rs`) `roles.rs`
- 複数の基板のつなぎの照合と全体の部品表 `system.rs`
- ケーブルの線の表・配線図・部品 (E11) `harness.rs`
- ブレッドボードの穴と自動の並べ方と照合 `breadboard.rs`
- 手で組むときの部品の付け方 (IC ソケット・変換基板・リード部品に替える) `mount.rs`
- 区画の案 (つながりの少ない所で分ける) `section_plan.rs`
- ストリップ基板の並べ方を手で直す `strip_edit.rs`
- 印刷用の図 `strip_print.rs`
- 区画ごとに組む順 `build_order.rs`
- ファームのピン定義の書き出しと照合 `pindefs.rs`
- ファームのビルドと書き込み (外部のツールを呼ぶ。W4) `firmware.rs`
- 回路図を整える (信号は左から右・電源は上・GND は下) `tidy.rs`
- 引いた線を整える `wire_join.rs` (`Schematic::join_wires`。回路図エディタの `add_wire` が引くたびに呼ぶ): 新しい線が通る行と列の線を重なりと端のつながりで 1 本ずつにまとめ (斜めの線は同じ線の写しだけ消す)、途中に何かがつながる線をそこで切る (つなぎ目は線の端・ピン・ラベル・ポート)。ネットは変わらない (線の上の点はもともとつながるので)。新しい線の行と列のほかは、新しい線の端が途中に乗った線だけを切り、離れた線には触れない。何も変わらなければ線の順番と向きもそのまま。試験: T 字で切れる・交差は切れない・重なりが 1 本に・ピンでは分かれたまま・全部のサンプルの線を 1 本ずつ引き直してもネットが同じ。エディタの試験 `drawing_a_wire_cuts_the_one_it_joins_and_drops_overlaps`
- 記号の線と円 (app と web が描く) `symbol_shapes.rs`・ライブラリ部品の標準の記号 `glyphs.rs`・部品作成フォームで自分で描いた記号の絵 `symbol_art.rs`(`CustomSymbol::art`。線・四角・円・円弧・角と円弧の図形 `Poly`・文字、角の直し方 `grips`・`set_grip`・`insert_corner`・`remove_corner`・`set_side_arc`、箱とピン名を消す・箱の最小の大きさ。絵があると `body_glyph`・`overlay_glyph` は None、配置はいつも箱の形 (`layout`)、`art_body` が箱・足・絵の線、`sym_extents` は絵まで広げる)
- 過渡熱抵抗の曲線を Foster の段に `zth.rs` (`fit_foster`・`zth_at`。sim-core が再公開し、part-lib の MOSFET の表も使う)
- ユニバーサル基板専用の並べ方 (部品を近くに・裏の線を縦横に・表の線で飛ぶ) `perfboard.rs`(試す流れと選び方。`perfboard/` に部品の形 `shape`・要件 `wants`・置き方 `place`・二次配置法 + SimPL の広げ方 `simpl`・焼きなまし `anneal`・裏のチップ `back`・川 `river`・配線 `route`・引いたあと 1 ネットずつ引き直して短く `reroute`・並べたあとの線 (面・自動配線・足した部品) `wires`・先に固定する部品 `lock`)
- 電線の区間ごとの電流 (動く点。画面は `app/flow_dots.rs`) `flow.rs`
- スイッチの接点の動き (閉じる・開く・ばたつき。過渡解析で。CLI `contact`) `contact.rs`
- 描いた等価回路を `.subckt` に `model_sheet.rs`、逆にモデルの文を図に `model_read.rs`

### `part-lib`

- 部品JSON(`*.part.json`)
- EasyEDA の記号とフットプリントを読む `easyeda.rs`、部品のモデルを図にする・端子とユニット `model_draw.rs`
- `examples/` が同梱部品。メーカーのシリーズ(値ごとの部品に展開。`series.rs`、`series/*.series.json`)。1 冊の型番違い(電圧・パッケージ)を版ごとの部品に展開する `variants.rs`。電解コンデンサを型番の一覧の表とシリーズの共通の表(`elcaps/*.elcap.json`)から作る `elcap.rs`(`ccad lineup`)。日本電産 MFS のスライドスイッチ 13 個を 1 行ずつの表から作る `slide.rs`
- パワーインダクタを同じく(`coils/*.coil.json`)作る `coil.rs`
- ツェナーダイオードを同じく(`zeners/*.zener.json`)作る `zener.rs`
- フェライトビーズを値ごとの曲線の表 (`beads/*.bead.json`、村田 BLM18PG・BLM18AG) から作る `bead.rs`
- タンタルコンデンサをデータシートの表を写した `tantalums/*.tant.json` から作る `tantalum.rs`
- フィルムコンデンサを表 `films/*.film.json` から作る `film.rs` (WIMA MKS2・MKP-X2・MKP-Y2・KEMET R76)
- バリスタを表 `varistors/*.var.json` から作る `varistor.rs` (Bourns MOV-10D・MOV-14D)
- 定電流ダイオードを表 `crds/*.crd.json` から作る `crd.rs` (SEMITEC E シリーズ)
- リレーを表 `relays/*.relay.json` から作る `relay.rs`、水晶とセラロックを表 `crystals/*.xtal.json` から作る `crystal.rs`
- チップの NTC を表 `ntcs/*.ntc.json` から作る `ntc.rs`、値の多いビーズのシリーズ `beads/MMZ1608.drums.json` (`bead.rs` の `drums`)
- シャント形の電圧基準 LM4040 `shuntref.rs`、リセット IC MAX809 `supervisor.rs`
- 書き換えられるメモリの素子 `CellKind::Ram` は `sim-core/dc/digital.rs`、I²C の EEPROM は `avr-sim/c/i2c_parts.c`、I²C の DAC・ADC・入出力の増設・時計は `avr-sim/c/i2c_chips.c`
- 集合抵抗 `rarray.rs` (Bourns 4600X) と電気二重層コンデンサ `edlc.rs` (KEMET FT)
- 足つきの積層セラミック (村田 RDE・KEMET Goldmax) を `leadcaps/*.leadcap.json` から作る `leadcap.rs`
- 積層セラミック (村田 GRM の E6、DC バイアスつき) を `mlccs/*.mlcc.json` から作る `mlcc.rs`(`ccad mlcc`)
- 復帰形ヒューズ (PTC。Bel Fuse 0ZC□ の面実装 7 シリーズと村田 PRG18BC・PRG21AR・PRG21BC) を `ptcs/*.ptc.json` から作る `ptc.rs`
- 切れたら戻らないヒューズ (Bourns SF-0603S-M・SF-1206F・SF-1206S、Bel Fuse 5SF・5ST) を `fuses/*.fuse.json` から作る `fuse.rs`
- 条件から部品を選ぶ `choose.rs` (種類ごとの欄・合う順・列の値での絞り込み。画面は `app/schematic/choose_ui.rs`、CLI `ccad choose`)
- 電解・タンタル・セラミックの表の行をシリーズごとの耐圧・容量・大きさの家族にする `capfamily.rs`(起動時に部品に。部品一覧で 1 行)(KEMET T491。定格の `polar` で DC の定格の点検が使う電圧を見る)。絶縁型 DC-DC モジュール (村田 MEJ2) をセレクションガイドの表と図(`isodcdc/*.isodcdc.json`)から作る `isodcdc.rs`(`ccad fit …isodcdc.json`)。KiCad の記号・フットプリント・回路図の取り込み(`kicad*.rs`)
- LTspice の回路図の取り込み(`ltspice*.rs`)
- データシートの読み(`fits/*.fit.json`)から等価モデルを当てはめる `fit/`(`ccad fit`。電圧基準 `reference.rs`・SET ピンの LDO `setldo.rs`・EN と SENSE ピンの LDO (ADP71xx) `regulator.rs` の `sense`・同期整流の降圧 `buck.rs`・ダイオード整流の電圧モードの降圧 `buck_vm.rs`・ゲートつき発振の DC-DC (MC34063A) `gated.rs`・RS-485 と CAN のトランシーバとアナログの切り替え (表の値だけ) `iface.rs`・チャージポンプ (ICL7660) `chargepump.rs`・オーディオアンプ (LM386) `audioamp.rs`・モータードライバ (H ブリッジ) `hbridge.rs`・トライアックとフォトトライアック `triac.rs` のひな形も。フェライトビーズとコモンモードチョークはインピーダンスの曲線から `emi.rs`)
- 置いた部品の写しをライブラリの今の版にする `placed.rs`(`ccad libsync`。`refresh_checked` は新しい記号の形でピンが線から外れるなら前の形のまま、それでも外れるなら更新しない)
- ROHM のデジタルトランジスタ (DTC・DTA の 023〜144 × 3 パッケージ) `digitr.rs`
- JST の基板用ヘッダ (XH・PH・VH・ZH・SH・EH・NH のトップ入りとサイド入り、極数ごと) をカタログの表から作る `jst.rs`
- 面実装の売れ筋 (ツェナー・整流・スイッチング・ブリッジ・小信号トランジスタ・MOSFET・チップ LED・静電気の保護・レギュレータ) を、読みの表 `fitfams/*.fam.json` と当てはめ済みの `*.parts.json` から出す `fitfam.rs`
- 部品の表の最小・最大 (`part_tables.json` とシリーズの分) を集める `tables.rs`、メーカーの推奨ランドの寸法 (`lands.json`) と比べる `lands.rs`、手を入れていない古い写しを見分ける `shipped.rs` (`shipped_fields.json`)
- 2.54 mm のピンヘッダとソケット・端子台・半固定抵抗を図面 1 枚ずつから極数・抵抗値ごとに作る `headers.rs`、IC ソケット・ボックスヘッダ・DIP スイッチ・ジャック・LCD・圧電・電池ホルダーの `shop_parts.rs`
- 足の並びが鏡でないかの点検 (上から見て反時計回り) `winding_tests.rs`
- 部品を 1 ファイル (`.ccpart`) で渡す `bundle.rs`
- チップ部品・ダイオード・リード付き部品の計算
- メーカーのSPICEモデルzipの索引

### `datasheet`

- データシート(PDF)の表示・検索・見出し・型番の候補・表からのピン突き合わせ・丸ごとの下書き `draft.rs`(パッケージ名・ピンの表・寸法表)・ピン配置の図 `pin_diagram.rs`・推奨ランドパターン `land.rs`・描かれたパッドと数字から読むランド `land_drawn.rs`(4 辺とタブは `land_sides.rs`)・許容損失の低減曲線 `derating.rs`・NTC の抵抗-温度表 `rt_table.rs`・面実装の電解コンデンサのケースごとのランド `case_land.rs`・絶対最大定格 `absmax.rs`・グラフの軸と点と曲線の読み `graph/`(軸と目盛り `mod.rs`・インクと太さと線の中心を画素より細かく `ink.rs`・列を横切る所 `crossings.rs`・1 回のクリック `trace.rs`・両端の指定 `between.rs`・なめらかな線を合わせる `fit.rs`・PDF の線・塗った輪郭から曲線を読む `vector.rs`(図の曲線の線 `plot_lines`))・図を丸ごと読む `plot_curves.rs`(`read_plot`: 枠・軸・格子・全部の曲線・名前・値。PDF が曲線を線で持てばその線のまま `read_plot_lines`)・読みの精度を PDF の線と比べる `accuracy.rs`(`ds accuracy`)・試験の絵 `testpic.rs`・破線を短い線の並びとして `dashes.rs`・図の曲線を全部一度に `curves.rs`(色の図は色ごとに `all_curves_by_colour`、切れ端をまとめて最適につなぐ `link_pieces`)・その曲線の名前を図の中のラベルと引き出し線から `curve_names.rs`(矢じり `arrow_tip`・引き出し線と曲線の 1 対 1 の割り当て `assign`・条件の並び順 `by_order`)・格子を絵から取り除く (曲線の横切る所は残す) `gridmask.rs`・図の見出しと何のグラフか `figures.rs`・目盛りを図の数字から `axes.rs`・欄の曲線を選んでたどる `pick.rs`・数字が絵の図を図の番号 (枠)・格子の値・凡例で読む `plot_read.rs`・絵の文字を Windows の OCR で `ocr.rs`・電気的特性の表の値 `spec_table.rs`・熱抵抗 (θJA・θJC・低減の行) `thermal.rs`・型番の一覧の表 (1 行 = 1 型番。電解コンデンサの値) `lineup.rs`・データシートの版と表の値の比べ `revision.rs`・村田の積層セラミックの Electrical Characteristics Data (絵の図を画素の字の表と色で) `murata.rs`・太陽誘電のスペックシート (図は線) `taiyo.rs`・TDK の積層セラミックのカタログの型番 (文字の色で NRND を除く) `tdk.rs`・製品ページの図を SVG で `svg.rs`・その中のビーズ・チョークのインピーダンスの図を目盛りと色から自動で `zf_chart.rs`・Unicode の無い字形の文字を OCR から決める `glyphs.rs`・推奨のコンデンサ (CIN = 1µF) `companions.rs`・番号の無いトランジスタ・MOSFET のピン (文・図の E・B・C や G・D・S の並び・よくある並び) `lead_pins.rs`・足の通る部品の穴の図 (PC Hole Layout) から穴の位置・径・番号 `holes.rs`・コマンドラインで調べる `examples/ds.rs`(`docs/datasheet-viewer-design.md`)

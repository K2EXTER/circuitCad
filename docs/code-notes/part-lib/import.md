# 取り込みと受け渡し (KiCad・LTspice・1 ファイルで渡す)

`docs/code-notes/part-lib.md` の話題の 1 つ。

## `bundle.rs` — 部品を 1 ファイルで渡す (2026-11-23、候補 Q11)
`write(def)` は部品の JSON に `model3d_src` の STEP の中身を base64 で入れた `.ccpart` の文 (STEP のパスはファイル名だけに)。`read(text, lib_dir)` は STEP を `lib_dir/step/` に書いて (同じ名前で中身が違えば `_2`) パスを向け、部品を返す。部品の JSON そのものも読む。base64 は自前 (依存を足さない)。アプリはライブラリの部品の「1 ファイルで書き出す…」(`schematic/library.rs` の `export_part_bundle`)、「部品を読み込む」と起動引数の `.ccpart` (`import_part_file`)。

## `kicad_art.rs` — KiCad の記号の絵 (2026-12-20)
`.kicad_sym` の `rectangle`・`polyline`・`bezier` (16 の点の線に)・`circle`・`arc` (始め・中ほど・終わり)・`text` と、旧形式 `.lib` の DRAW の `S`・`P`・`C`・`A`・`T` (mil) を `Raw` に読む (`graphics_sexpr`・`graphics_legacy`)。ユニット 0 と 1、形 0 と 1 だけ (ド・モルガンの形と 2 つ目以降のユニットは描かない)。ピンは長さつきで `ArtPin` に (`pins_sexpr`・`pins_legacy`)、ピンの名前を隠すか (`(pin_names hide)`・`(hide yes)`・DEF の 7 語目 N) も。`KicadSymbol::drawing` に入れ、`to_part` が `fit` で合わせる。
- このソフトのピンは箱の辺に 2 目盛りおきに中央寄せで並び、ピンの前の空き (`PinDef::gap`) と辺の最後の空き (`SymArt::tail`、このとき足した) だけで位置を変えられる。1 目盛り = 1.27 mm。`fit` は辺ごとにピンの先端の出っ張りがそろい、間が 2.54 mm の倍数かを見て、左右のピンから横の中心と箱の半分の幅 (`min_hw`)、上下のピンから縦の中心と半分の高さ (`min_hh`) を決め、辺の前後の空きを `SideFit::ends` で出す。片側だけのときは反対の辺のピンの真ん中を中心に。最後に、この箱で私たちの並べ方がピンを KiCad と同じ所に置くかを確かめ、だめなら None (箱のまま。注に「合わせられなかった」と書く)。
- 絵は同じだけずらして目盛りに直し (y を反転)、`no_box`。KiCad のピンが私たちのリード (2 目盛り) より長ければ、残りを線で描く。R・C・L の 2 本足 (いつもの記号) と、ユニットが複数の部品には使わない。
- 画面の「KiCadから取り込み」は記号の絵を見本で見せ、取り込むか箱かを 1 行で言う。「記号の形」で決まった記号を選ぶと絵は捨て、ピンの空きも 0 に (`with_glyph`)。`.kicad_sch` を開くときの部品も同じ絵になる。
- 試験 `kicad_art::tests` (ピンが 3 辺・空きのある IC、長いピンのトランジスタ、辺の上だけのピン、格子から外れたピン、円弧の向き、両方の形式の読み、`.kicad_sym` のトランジスタと `.lib` の IC を部品にしてピンが KiCad の所に来る)。実物のライブラリでは確かめていない (この PC に KiCad が無い)。

## `kicad.rs` のユニット (2026-11-23、候補 Q6)
`.kicad_sym` の小さな記号の名前「LM358_2_1」(ユニット 2・形 1) と `.lib` の X 行の 10 番目の語がピンのユニット。`unit_map`: KiCad のユニット 1・2 … を A・B … に、全部のユニットに共通 (0) と電源のピンだけのユニット (LM358 の 3) は A。同じ番号のピンは 1 回。`to_part` の注は「ユニット A〜B として取り込みました」。

## `kicad_sch.rs` — KiCad の回路図 (`.kicad_sch`) の読み取り(2026-11-08、第1段階)

`parse_schematic(text) -> KicadSch`。部品(`SchPart`: 参照名・値・`lib_id`・フットプリント・その他の欄・ピン)と、ネット(`SchNet`: 名前・つながるピン)を返す。絵は読まない(KiCad の記号とこのソフトの記号は形が違うので、部品は並べ直し、ネットラベルでつなぐ予定)。読まなかったもの(子シート・バス・定義のない記号・名前の違うラベルが同じ配線にあること)は `notes` に日本語で入る。

- 対応: ファイル形式 6〜9(`(kicad_sch ...)`)。記号の定義は、ファイルの中の `lib_symbols` から読む(`lib_name` があればそれ)。
- 接続の規則は KiCad と同じ: 配線は両端をつなぐ。配線の端・ピン・ラベル・ジャンクションが別の配線の**途中**にあれば、その配線につながる(T 字)。**ただ交差するだけの配線はつながらない**(交差の上にジャンクションがあればつながる)。ラベル(ローカル・グローバル・階層)と電源記号は、同じ名前なら1つのネット。名前は「電源記号 > グローバルラベル > ローカルラベル」の順で、同順位ならファイルの先頭のもの。名前のないネットは `N001`、`N002` …。
- 電源記号(`lib_symbols` の中に `(power)` がある記号、または参照名が `#` で始まるもの)は部品にせず、ピンのあるネットに名前を付けるだけ。`#FLG` は無視。
- 複数ユニットの部品(74HC00 の A〜D など)は、参照名が同じなら1つの部品にまとめ、ピンを全部持たせる。ユニットが 0 の副記号は全ユニット共通。スタイル 2 (ド・モルガン) のピンは読まない。
- ピンの位置: 記号の座標は y が上向き、シートは y が下向き。`place()` は「鏡像(`mirror x` は y を、`mirror y` は x を反転)→ 反時計回りに回転 → シートの座標へ(y を反転)」の順(KiCad は鏡像を先に掛ける)。座標はマイクロメートルの整数にして、同じ点かどうかを比べる。
- NC のバツ(`no_connect`)は、その位置にあるピンを `no_connects` に入れる。
- 検証: `ECL-OR.kicad_sch`(ngspice の例に付属)と、KiCad が書き出した `ECL-OR.cir` のネットが、ネットごとの部品の組み合わせで一致する(テスト `a_real_kicad_sheet_gives_the_nets_kicad_wrote`。この PC の `F:\Tools
gspice` にあるときだけ実行され、無ければ何もせず通る)。この実物は回転 0 度で、鏡像 y を含む。**回転 90〜270 度は実物で確かめていない**(自作のシートのテストで、KiCad の仕様から導いた位置と比べているだけ)。KiCad が入っている環境で `kicad-cli sch export netlist` と比べるのが確実。
- 大文字小文字: KiCad のネット名は区別する (`IN2` と `In2` は別のネット)。SPICE は区別しないので、`.cir` では同じに見える。ここでは別のまま。
## kicad_import.rs — `KicadSch` から `Schematic` を組み立てる(I1 第2段階)
- 入口は `import(&KicadSch) -> Imported{sch, notes, basic, custom}`。画面(ファイル → KiCad の回路図を開く… / 起動引数 `*.kicad_sch`)は `app/schematic/file.rs` の `load_kicad_sch`、CLI は `import_kicad FILE`。
- 絵は引き継がない。部品を CLI の `add` と同じ行詰めで並べ直し、つながりはピンの先端のネットラベルで表す(`net` コマンドと同じ)。ネット名 `GND`・`0` は `GND` にして接地記号を1つ置く。
- 基本の部品に変えるもの(`basic_kind`): `R`/`R_Small`/`R_US`、`C`/`C_Small`、`L`/`L_Small`、`D`/`D_Small`/`D_Schottky`/`D_Zener`、`LED`、`Q_NPN*`(ピン名 B/C/E)、`VDC`/`VSIN`/`VPULSE`(`Sim.Type`・`Sim.Params` から `5`・`SIN(...)`・`PULSE(...)` の値にする。パラメータが足りないものは推測せず、記号から作った部品にする)。ダイオードの KiCad のピン1=K・2=A。値の `4k7`→`4.7k`、`2R2`→`2.2`。
- それ以外は `kicad::to_part(sym, None)` の記号(ピン番号はそのまま)。モデルは付かないので `coverage` に「モデルなし」と出る。取り込みの案内にも参照名を並べる。
- フットプリントは、同じ名前か `_NNNNMetric` を外した名前(`R_0805_2012Metric`→`R_0805`)がこのソフトにあれば付ける。なければ案内に出す。DNP は `dnp` (実装しない) にし、`Manufacturer`・`MPN` などの欄はメーカーの型番に入れる。
- 参照名が `?` や重複のものは新しい名前にして案内に出す。
- 検証: 自作の分圧回路 `docs/examples/kicad-divider.kicad_sch`(9 V→4.5 V。`ccad` でも通る)と、実物 `ECL-OR.kicad_sch`(ネットごとの部品が KiCad と一致)。
- 未対応: 上の3つ以外の電源(EXP・PWL など。電流源は IDC・ISIN・IPULSE を 2026-11-09 から取り込む)、極性つきコンデンサの極性の記号(`C_Polarized`・`CP` は普通のコンデンサになり、案内に「ピン1が+」と出る)、`Spice_Model` 欄、子シート(第1段階の案内)。

## ltspice.rs / ltspice_import.rs / ltspice_expr.rs — LTspice の回路図 (`.asc`) の取り込み(2026-11-09、候補 J17)
- 入口は `ltspice_import::import_file(path, lib) -> Imported`(`Imported.directives` に SPICE の指示)。画面は「ファイル → LTspice の回路図を開く…」/ 起動引数 `*.asc`(`--dc` `--tran` `--ac` は取り込んだ設定で実行)で `app/schematic/file.rs` の `load_ltspice`、CLI は `import_ltspice FILE`。並べ直し・ネットのラベル・GND 記号は KiCad と共通(`kicad_import.rs` の `place_in_row`・`label_nets`)。
- 読み取り(`ltspice.rs`): 文字コードは UTF-16(印あり・なし)・UTF-8・Latin-1(古い版の `µ`)を見分ける(`decode`)。`WIRE`・`FLAG`(`0` は GND)・`IOPIN`・`SYMBOL`・`SYMATTR`・`TEXT`(`!` で始まるものが指示、`
` で行が分かれ、`;` の行は捨てる)。ネットは、線の両端をつなぎ、線の途中に乗った点(線の端・ピン・旗)もつなぐ(交差だけではつながない)。同じ名前の旗は 1 つのネット。`jumper` は部品ではなく、両端をつなぐ線として扱う。
- 記号の向き(`place`): `R90` は (x, y)→(−y, x)、`M` は回したあと左右反転(`M90` は (y, x))。LTspice 付属の例(Educational の 82 個)で、基本の部品のピン 2654 本のうち、どこにもつながらないのは 9 本(わざと開けたもの)まで確かめた(テスト `ltspices_own_examples_have_their_pins_on_wires`。LTspice が入っていないと何もしない)。
- 記号のピン: `.asy` を、`.asc` と同じフォルダ → `ltspice_symbol_dirs()`(`%LOCALAPPDATA%\LTspice\lib\sym`、`Documents\LTspiceXVII` など)の順に探す。名前が `OpAmps\LT1001` でも `LT1001` だけでも見つかるよう、下のフォルダまで索引を作る(`symbol_index`、LTspice と同じ)。基本の記号(res・cap・ind・diode・zener・schottky・led・voltage・current・npn・pnp・nmos・pmos)は内蔵(`builtin_symbol`)なので、LTspice がなくても読める。
- 値(`ltspice_import.rs`): `µ`→`u`、`""`→空、`{式}` は `.param`/`.params`(後ろで決まる値も使えるよう、決まらなくなるまで繰り返す。`.step param` は最初の値)から計算して数にする(`ltspice_expr.rs`: SPICE の接尾辞、`+ - * / ** ^`、`pi`、`sqrt` などの関数、`mc(x,tol)` は x、`4k7` は 4.7k)。電源は `SINE(...)`→`SIN(...)`(7 つ目の周期数は捨てる)、`AC 1` だけなら `0 AC 1`、`Value2` を後ろに足す。コンデンサの `Rser`/`Lser`/`IC` は `ESR=`/`ESL=`/`IC=`、コイルの `Rser` は `DCR=`。コイルに `Rser` が無ければ `DCR=1m`(LTspice の既定。これが無いと、電源とコイルのループが解けない)。定格(`V=` `Irms=` など)は捨て、それ以外の未対応の設定は案内に出す。
- 部品の決め方: res/cap/ind/voltage は基本の部品。それ以外は、値か記号の名前がライブラリの部品名と同じならその部品(ピンは名前で突き合わせ、ダイオードの `+`/`-` は A/K)。無ければ diode 類→基本のダイオード、led→LED、npn→基本の NPN、pnp・nmos・pmos は 2N3906・2N7000・AO3401A で代用(案内)。式・制御の電源(e・g・f・h・bv・bi)は取り込まず案内。電流源(current)は `Kind::ISource` に(ピンを入れ替える。向きは `app/analysis.md` の「電流源と負荷の急変」)。それ以外は `.asy` のピンから記号を作る(`kicad::to_part`、モデルなし)。同じ案内は部品をまとめて 1 行にする。
- 解析の指示(`analyses`): `.tran Tstop` / `.tran Tstep Tstop [Tstart [dTmax]] [uic]`(刻みは dTmax か Tstep、0 なら自動)と `.ac dec|oct|lin N f0 f1`(oct は ×3.32、lin は 50 点/デケード)を画面の欄に入れる。`.model`・`.lib`・`.include`・`K` などは案内に出して使わない。
- 検証: 付属の Educational 82 個のうち 76 個が取り込んで `dc` まで通る(通らないのは、音声ファイルの電源・非線形のコア・パルス発生器の記号・プローブ専用の電源・GND が IC の中にしかないもの)。全 4385 個が落ちずに読めることを `every_ltspice_example_reads_without_a_panic`(`--ignored`、約 1 分)で確かめた。サンプル `docs/examples/ltspice-rc.asc`(RC ローパス、`.param R=1.5k`、`.ac`)は画面のテスト `an_ltspice_sheet_opens_with_its_analysis_and_simulates` で -3dB点 1.06 kHz まで確かめる。
- データシートとの比べの表(`model_checks.rs`、`model_checks.json` を埋め込む): 部品の名前ごとに、測ったモデルの文の指紋(FNV-1a。行の前後の空白と空行は無視)・出典・行(項目・データシート・比べた相手 `target`・条件・モデル・差・`tested`)。書くのは cli のテスト `opamp_models.rs` `regulator_models.rs` の `write_*`(`tests/common/checks.rs`)。`for_model(name, text)` は指紋が合うときだけ返す。`bundled_origin(name, text)` は、出どころの欄が無い写し(回路図・ユーザーのライブラリ)に、同じモデルの同梱の部品の `sim.origin` を返す。出どころの記録が無い同梱の部品は `UNRECORDED` に並べる(テスト `every_bundled_model_says_where_it_comes_from_or_is_listed_as_unrecorded`)。モデルの出どころ `sim.origin` は sch-core の `ModelOrigin`(`OriginKind`)。部品作成フォームは、モデルの文が記録したときと同じ間だけ `origin` を残す(`PartForm::sim_origin`)。
- 同梱部品の入れ替え(`lib.rs` の `install_examples`): `.bundled` に記録した部品は二度と上書きしない。例外は1回きりの段で、鍵を `.bundled` に残す(`+model`・`+limits`・`+ratings`・`+shops` など)。モデルを作り直した部品は `+model-<同梱のモデルの指紋>`(`rebuilt_key`。作り直すたびに1回ずつ。2026-11 の版は `+model2026-11` で記録していた): ユーザーのファイルのモデルの文が `legacy_models.json`(6 部品の前の版のモデルと説明文。git の履歴から集めた)のどれかと同じときだけ、`sim` を新しい版に替え、説明文は前の版と同じときだけ替え、データシートのリンクは空のときだけ入れる(`with_rebuilt_model`)。ほかの欄はユーザーのまま。テスト `op_amps_with_an_earlier_bundled_model_get_the_data_sheet_model`。モデルを作り直したら、コミットの前に `python tools/collect_legacy_models.py` を回す(HEAD とモデルが違う同梱の部品について、git の履歴の前の版のモデルと説明文をこのファイルに足す。`--since REV`・部品名の指定・`--check` もある)。名前の付け替えは追わない(git の付け替えの検出が、似た部品から写した新しい部品を同じファイルとみなすため。同梱の部品のファイルは一度も名前を変えていない)。

## KiCad の自由な形のパッド (2027-01-01)

- `kicad_pad.rs`: 穴のない `custom`・`trapezoid`・`chamfer` のある `roundrect`・90° 刻みでない角度の `rect`/`roundrect`/`oval` を、多角形のパッド (`polypad`) に。前は四角に置き換えるか、角度や角の落としを捨てていた。
- `custom` は、つなぎの形 (`anchor`) と `primitives`(`gr_poly`・`gr_line`・`gr_arc`・`gr_circle`・`gr_rect`、線は太さごと)を `polypad::joined` で 1 つに合わせる。離れた塊は同じ番号のパッドを塊の数だけ。中の抜きは埋めて、`warnings` に書く。座標はファイルでは下が +、ここでは上が +。
- `trapezoid` の `rect_delta` の 2 つの数字は x・y の順で、KiCad の `PAD_SHAPE::TRAPEZOID` の角の式のとおり。
- 穴のあるパッドは前のとおり四角にして注意を書く。
- 試験: `kicad_pad.rs` の中 (L 字と回転・太い線と円・離れた塊・輪・台形・角の落とし・45°)。

## KiCad のフットプリントだけから部品 (2026-12-16)

- `kicad.rs` の `symbol_from_footprint(fp) -> (KicadSymbol, KicadFootprint)`: 記号の無い `.kicad_mod` から、パッドの番号ごとに 1 本のピン (名前も番号、自然な順で A9 の次に A10) の記号を作る。接頭字は名前から (USB・Conn・Header… は J、SW・Switch は SW、ほかは U)。先に `footprint_alone` が、同じ位置に重なったパッドを 1 つにする: 同じ番号なら 1 つ、違う番号 (KiCad の USB-C の A1 と B12) は最初に出てきた番号にまとめ (重なりが鎖になっても最初の番号へ)、ピンの名前は「A1/B12」。まとめた番号と「ピンに名前を付けて」は部品の説明 (`warnings`) に入る。
- 読まない銅は黙って捨てずに知らせる (`kicad.rs` の `lost_copper`): 番号のない銅のパッド、銅の層に描いた線や図形 (アンテナ、はんだジャンパーのつなぎ目)。裏だけにある銅のパッド (`copper_sides`。「ThermalVias」の付いた形の裏の放熱パッド) は、表に番号つきのパッドがあるとき読まない (前は表のパッドになっていた)。番号つきでも銅の層のないもの (レジストやペーストの窓) は読まない。自由形状の中の `gr_curve` と KiCad 5 までの `gr_arc` (中心・始点・角度) も読む。2027-01-01 に公式ライブラリの 18 個 (ジャンパー・SOT-89・LFPAK56・X2SON・TISON など。リポジトリには入れていない) を、ファイルから別に計算した形と升目で比べて、輪郭が合うことを確かめた (差は四角のパッドの角の小さな丸みだけ)。円弧・曲線の入った番号つきのパッドは 18 個の中に無く、テストだけ。
- `KicadFootprint.body`: F.Fab の層の線・四角・多角形・弧・円の外接の四角 (中心と幅・高さ、y は上向き)。`to_part` が部品の本体の枠 (`body`) にする (記号つきの取り込みも)。高さは KiCad のフットプリントに無いので入れない。
- 画面: 回路図の「KiCadから取り込み」の窓のファイルの選択に `.kicad_mod` を足した (`schematic/kicad_import.rs`、`alone` のとき「ピンに名前を付けて、同じ名前をまとめる」の案内)。`--kicad-lib x.kicad_mod` でも開く。そのあとライブラリの「編集…」で名前を付け、「③ ピン」の「同じ名前をまとめる」(`app/partform.md`)。
- 試験: `a_kicad_footprint_alone_becomes_a_part` (重なった A1/B12 と 2 か所の A6・二重の S1・Fab の枠と庭 (CrtYd) の違い)。

## `easyeda.rs` — EasyEDA の記号とフットプリント (2027-01-02、候補 Q31)
Standard 版の「EasyEDA ソース」の JSON (形式は https://docs.easyeda.com/en/DocumentFormat/EasyEDA-Document-Format/ ) を `KicadSymbol`・`KicadFootprint` に直し、あとは KiCad と同じ道 (`kicad::to_part`・画面 `schematic/kicad_import.rs` の `easyeda` の印・CLI `part import`)。
- 1 行が `~` 区切り、座標の 1 目盛りは 10 mil。記号は `P` (ピン)・`R`・`E`・`PL`・`PG`・`PT`・`A`・`T`、フットプリントは `PAD`・`HOLE`・`TRACK`・`CIRCLE`・`ARC`。SVG のパスは自前で線に直す。
- `HOLE` の 3 つ目は半径として読む (公式の文は直径と書くが、KiCad の取り込みも半径で読む)。**EasyEDA から書き出した本物のファイルではまだ確かめていない** (試験は手で書いた `testdata/easyeda_*.json`)。
- 「.1」「.2」で終わる名前の記号は 1 つの部品のユニットにまとめる。LCSC の番号は `shops` に入る。出どころは `KicadSymbol::source`。
- Pro 版は断る。番号からの取得はしない (理由は `docs/integration-policy.md`)。

## `model_draw.rs` と `sch-core/model_read.rs` — モデルの文を図に (2027-01-02、候補 Q32)
`PartDef::model_drawing()` → `model_read::from_subckt`。素子を 1 つずつ `ModelSheet` の部品にし、ネットラベルでつないで `tidy`、最後に `in_columns` で画面の形の列に並べる (`tidy` は小さなまとまりを縦に積むため)。
- 断るもの: 中で別のモデルを呼ぶ `X`・結合 `K`・面積の倍率・別の基板の端子・同じ名前で別のノードのピン・「0」という名前のピン。理由は行ごとに出し、モデルはそのまま。
- ラベル「0」は、部品に GND のピンがあるときの SPICE の 0 番 (GND のピンとは別)。
- デジタルのセル (`Yname nand …`) は `MODEL_CELL`。値の中のノードは `#n` (ピンの番号)。
- 試験 `tests_model_read.rs`: 同梱のモデル約 1,000 個を図にしてまたモデルにし、ノードの名前の付け替えだけで同じ文になるかを見る。断るのは 30 個まで。

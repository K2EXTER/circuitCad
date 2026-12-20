# app: 画面を直す道具 (画面カタログ・ホットリロード・Figma からの流れ)

2026-12-17 に決めた方針: 画面はコードで書いたまま (egui)、「直す → すぐ見る」を速くする。見た目そのものは Figma で絵にしてから実装する。
画面をドラッグで並べ替える編集の窓 (並べ方をデータにする案) や、パネルを web の技術にする案 (Tauri・Slint) は採らなかった。
理由: コードを書くのは主に AI で、「コードを読まずにデザインできる」価値が小さい。世の中の流れも、ドラッグのデザイナーから
「コード + すぐ見える仕組み (SwiftUI のプレビュー・Flutter のホットリロード・Storybook)」へ移っている。

## 画面カタログ (`--catalog`、`catalog.rs`)

web の Storybook にあたる。決まった画面 (ファイルと起動の引数) を一覧からクリック 1 回で開く。

```
cargo run -p app -- --catalog              # 一覧だけ
cargo run -p app -- --catalog 過渡解析     # その画面を開いた状態で
powershell -File tools/shot.ps1 -AppArgs "--catalog 過渡解析" -Out x.png   # その画面を撮る
```

- 一覧は `docs/ui-catalog.tsv`。1 行 1 画面で `グループ<TAB>名前<TAB>説明<TAB>引数`。引数は起動の引数 (`args/`) と同じ、ファイルはリポジトリの根からの道。
  窓の「再読込」で読み直すので、画面を足すのにビルドは要らない。引数が無い行 (白紙) は 3 列でよい。
- クリックすると、起動と同じ手順で新しい `App` を作り (`App::launched`: 設定・学習の記録を読む)、その行の引数を `args::apply_args` で当て、
  今の `App` と入れ替える (カタログの窓の状態と、待っている `--screenshot` は引き継ぐ)。開いていた回路の変更は確認なしで捨てる (開発用だから)。
- 「もう一度」: いまの画面を最初から開き直す。コードを直した後 (ホットリロードの後) に、最初の状態から見直すため。
- 「枠を見る」: egui の `debug_on_hover`。マウスの下のウィジェットの枠・大きさ・作ったコードの場所。
- 「Style」: egui の Style の窓。色・余白・文字の大きさをその場で変えて試す。気に入った値は `theme.rs` に写す。画面を切り替えると
  `startup::apply_panel_theme` で戻る (`theme::keep_minus_signs` が毎フレーム文字の大きさを直すので、文字の大きさは効かないことがある)。
- 試験: `catalog::tests` が表のすべての行が読めて、名前のファイルがあることを確かめる (サンプルの名前を変えたら表も直す)。
- 新しい窓・パネルを作ったら、その窓を開く引数 (`args/`) と、この表の 1 行を足す。

## 画面を SVG に (Figma にレイヤーで入れる、`ui_svg.rs`)

```
powershell -File tools/shot.ps1 -AppArgs "--catalog 過渡解析 --ui-svg x.svg" -Out x.png   # PNG と同じフレームを SVG にも
```

カタログの「SVG」ボタン (保存先を聞く) か `--ui-svg FILE` (撮影と同じフレーム。`--screenshot` が無ければ同じ名前の .png も撮って閉じる)。
Figma にドラッグすると、四角・線・文字が動かせるレイヤーで入る。

- 中身: そのフレームで egui が描く図形 (`Context::graphics`)。フレームの最後 (`App::ui` で `frame` の後) に読む。
- まとまり: egui の層ごとに `<g>` (パネル 1・窓 2・前面・説明 …、描く順)。その中は**部品の入れ子** (`ui_svg/tree.rs`): コードの
  `ui.horizontal(|ui| …)` のような親子は、描き終わると egui の手元に残らない (図形は層ごとの平らな列) ので、書き出すフレームだけ
  egui の AccessKit (読み上げ用の部品の木) を入れて取る。`App::ui` は `ui_svg_now` が来たフレームで `enable_accesskit` して描き直しを頼み、
  次のフレームの最後に書いて `disable_accesskit` する (読み上げソフトが AccessKit を使っている最中なら、それも切れる)。木は egui がフレームを
  閉じたあとでしか外に渡さないので、`accesskit_node_builder` で根 (`accesskit_root_id`) から子をたどる (子の NodeId は egui の Id の数そのもの。
  `Id::from_high_entropy_bits` で戻す)。部品の四角と層は `read_response`。図形はその層の部品のうち、図形を囲むいちばん内側のものに入れ、
  部品ごとに `<g id="ボタン: 計算 (幅×高さ)">` (役は日本語: 組・ボタン・チェックボックス・文字・入力欄・選択 …、AccessKit に名前の無い部品
  (アプリが自分で描くもの) は中の最初の文字で `部品: 抵抗`)。自分の図形が無く子が 1 つだけの組は省く (横並び・縦並びが積み重ならない)。
  中の順は描く順 (子の組はその最初の図形の所)。2026-12-19 に設定の窓で: パネル → 上の列 → タブの組 → ボタン、窓 → タブの列 → ボタン、
  ファイルのタブの「チェックボックス: 前回開いていた…」と、97 の組になった。
  木が取れないとき (AccessKit が入らなかった) は前の形: 同じクリップの四角が続く所ごとに `<g id="区画 N (幅×高さ)">`。
- 文字は `<text>` (グリフの文字そのもの・行の基準線の位置・節の色と大きさ、フォントは BIZ UDGothic)。Figma で文字として直せる。
- 画像 (テクスチャのメッシュ) と 3D (paint callback) は灰色の四角。色つきのメッシュ (グラデーション・塗り) は 1 つの path (最初の頂点の色)。
- クリップの外の図形は書かない。クリップにかかる図形は `clipPath` で切る。
- 確かめ方: Edge で SVG を開いて PNG と並べる (`msedge --headless=new --screenshot=out.png --window-size=1920,1009 file:///…/x.svg`)。
  2026-12-17 に過渡解析の画面で、本物の画面とほぼ見分けがつかないことを見た (28 の区画、文字 188 か所)。
- 残り: Figma のコンポーネントやオートレイアウトにはならない (位置の決まった図形の入れ子のグループ)。部品の外にはみ出す影や枠線は、
  外側の組に入ることがある。egui の `Grid` は木に出ないので、表の中身はその外の組に平らに並ぶ。

## 見た目の表と調査の窓 (`style/`、2026-12-19)

Figma を使わずに、動いているアプリの見た目を直す道具。ビルドし直さない。

- **見た目の表** (`assets/ui.css`、読み取りは `style/sheet.rs`): CSS に似せた小さな形。`:root { accent: #1a5a82; row-gap: 5; }` が画面全体のトークン (`:root.light`・`:root.dark` は明るい・暗いパネルのときだけ上に重なる)、`種類#名前.クラス` を空白で並べたセレクタが部品と範囲 (`panel#schematic button.primary { fill: …; }`、`>` は空白と同じ・どの深さの先祖でもよい、`a, b` は 2 つの行)。強さは名前・クラス・種類の数、同じなら後の行 (CSS と同じ)。値は `#rgb`・`#rrggbb(aa)`・`rgb()`・`rgba()`・`gray(段)` (`theme::gray`、明るいパネルで折り返す)・数・「横 縦」・`var(名前)`。宣言ごとに値の場所 (バイトの範囲) を持ち、書き戻しはその場所だけを置き換える (`set_value`・`add_declaration`)。読めない所は「N 行目: …」で、そこは前の値のまま。
- **トークン → 画面** (`style/mod.rs`): `theme::apply` の間・角・地の色と、意味の色 `theme::error()` などが、表にトークンがあればその値、無ければ `theme.rs` に書いた値。同梱の表 (`include_str!`) は `theme.rs` と同じ値で、試験 `the_built_in_sheet_matches_the_theme` が確かめる (どちらかを変えたらもう一方も)。`const` の所の定数 (`theme::ACCENT` など) とキャンバスの色は表に従わない。
- **ライブ反映** (`style::tick`、毎フレーム・0.5 秒おき): 読む表は `--style FILE`、無ければソースの `crates/app/assets/ui.css` (開発の手元)、無ければアプリのデータのフォルダの `ui.css` (調査の窓が作る)。更新時刻が変わったら読み、`startup::apply_panel_theme` で全部の窓の Style を作り直し、状態の行に「見た目の表を読み直しました」。
- **影の DOM** (`style/dom.rs`): コードが `style::dom::scope(ui, "panel#schematic", |ui| …)` で範囲に印を付ける。印は egui の `UiStackInfo` のタグ (`ccad-style`) なので、フレームをまたいで何も持たない。範囲は `ui.stack()` を上にたどって先祖の列 (印の無い egui の窓・パネル・スクロール・折りたたみも `window`・`panel`・`scroll`・`section` として入る) を作り、当てはまる宣言を自分の `Style` に入れる (子が受け継ぐ。`background` などがあれば `Frame` で囲む)。印: 左・上・下のパネル (`panel#menu`・`#status`・`#schematic`・`#wave`・`#board`・`#proto`・`#bench`)、`widgets.rs` の `button.primary` (幅いっぱいは `.wide`)・`heading`・`section`・`segment`・`tabs`・`well`・`card`。`widgets.rs` の印の関数は `#[track_caller]` で、調査の窓のコードの行は呼んだ側になる。部品に効く値は `style::PROPERTIES` の表 (color・fill・hover-fill・active-fill・border・rounding・padding・gap・min-height・indent・font-size、範囲の枠は background・box-padding・box-rounding・box-border)。
- **調査の窓** (`style/inspect.rs`、F12・Ctrl+Shift+C で選ぶ): 開いている間だけ `dom::RECORD` が入り、各範囲の先祖の列・四角・呼んだコードの行を記録する。「画面から選ぶ」でマウスの下のいちばん小さい範囲に枠と名前、クリックで選ぶ。選んだ部品の場所 (セレクタ)・コードの行 (写せる)・当てはまる行 (弱い順、効いていない値は取り消し線)、色はボタン・数はドラッグ・文字は欄で変えると、すぐ表に書いて全部の窓に効く。「値を足す」は性質と効かせる場所 (その種類全部・名前の付いた先祖の中・いまの場所そのもの) を選び、同じセレクタの行があればそこに、無ければ表の最後に新しい行。「画面全体 (:root)」のタブはトークン。起動の引数 `--inspect [セレクタ]` で開いて選んだ状態に、`--inspect-pick X Y` でその点のものを選んだ状態に (撮影用)。
- **印の無い部品も選べる** (2026-12-19): 開いている間は AccessKit を入れ (前から入っていたら閉じても切らない。読み上げソフトのため)、選んでいる間はフレームの終わり (`Inspector::end_frame`、`App::ui` から) に egui の全部の部品の四角 (`this_pass.widgets`) と、AccessKit の役と文字を読む。役の無い的 (部品の一覧のタイル・キャンバス) もクリックかドラッグを受けるなら「クリックできる所」。選ぶのは、その点にあるものがある中でいちばん上の層 (`memory.layer_ids()` の順。窓はパネルより上) の、いちばん小さい四角。印の無い部品は、同じ層でそれを囲むいちばん小さい範囲と組にして出し、当てはまる行・コードの行・足す値はその範囲のもの (表の部品の行は印の付いた範囲にしか効かないため。窓にもそう書く)。選んだものは窓を開いている間、枠で示す。
- **パネルの色の直書きを減らした** (2026-12-19): パネルの文字に直接書いていた緑・橙・赤・灰 (約 30 か所: 基板のネットの窓・層・要件、部品作成のピンの取り込み・3D、仕様の表、値の計算 …) を意味の色 `theme::ok()`・`warn()`・`error()` と `ui.visuals().weak_text_color()` に (表の `ok`・`warn`・`error`・`weak-text` が効き、明るいパネルでも読める)。折りたたみの帯の 4 つの段とカードの縁は `widgets.rs` の `section_fill`・`card_border` でトークン `section-fill`・`section-hover-fill`・`section-open-fill`・`section-open-hover-fill`・`card-border`。残した直書き: キャンバスの色 (試作の絵・グラフ・基板。キャンバスの色の表 `canvas_theme.rs` の担当)、シートの親・子の色 (`sheets_ui.rs`)、ブロックの上の白 (`blocks_ui.rs`)。
- **文言を窓から直す** (`style/text.rs`、2026-12-19): 選んだ部品に文字があれば (AccessKit の名前) 窓の「文字」で書き換えられる。表の横の `ui-text.tsv` に「コードの文<TAB>出す文」(改行は `\n`) を書き、`i18n::set_overrides` ですぐ出す (`tr`・`tr_ctx`・`tr_dyn`・`trf!` が先に見る。日本語の画面だけ、英語は訳の表のまま)。ファイルは表と同じく 0.5 秒おきに見て読み直す。画面の文字から元の文は `i18n::original_of`。数を埋めた文 (`trf!` の値が変わる文) や組み立てた文は元の文と合わないので変わらない (窓のホバーで説明)。試したらコードに入れる: `python tools/apply_ui_text.py` (`--dry-run` で見るだけ) が crates/*/src の文字列リテラルがちょうど元の文のものと、英訳の表 `crates/i18n/en/*.tsv` の鍵を書き換え、入れた行を消す (コードに見つからない行は名前を出して残す)。`crates/app/assets/ui-text.tsv` は .gitignore。
- **余白を見る** (`style/aids.rs` の `gaps`・`draw_gaps`): 窓の「余白を見る」で、選んだものから左右上下のいちばん近い部品 (同じ行・列にかかるもの) か範囲の縁までを橙の線と数 (画面の点) で、範囲の縁を橙の枠、中のほかの部品を青で描く。「間」の行は、その範囲で使われている間 (`dom::Gaps`: `scope` が宣言を入れたあとの `ui.spacing()`。部品どうし・ボタンの中・高さ・字下げ)。起動の引数 `--inspect-gaps`。
- **読みにくい色の印** (`aids::hard_to_read`・`rule_contrast`): 「画面全体」のタブの上に、パネルの文字の色 (text・weak-text・ok・warn・error・info・highlight) と地 (panel-fill・window-fill、text はボタンの地 widget-fill とも) の組で 4.5:1 (WCAG 1.4.3) を下回るものを並べ、関わるトークンの行に ▲。選んだ部品の行では、`color` はその範囲の `background` (無ければ窓かパネルの地) と、`fill` はその上の文字と比べて ▲。同梱の表は全部の組が 4.5:1 以上 (試験)。
- **前後を比べる** (`tools/style_compare.py`): 画面カタログ (`docs/ui-catalog.tsv`) の画面を、前の表 (既定は HEAD の ui.css、`--base-rev`・`--base FILE`) と後の表 (既定は手元の ui.css、`--new`) で `--style` を付けて撮り、違う画面ごとに前・後・違い (赤) の PNG と、並べた `changed.png` を書く (`--only 名前,…`・`--out`・`--no-build`)。違いがあれば前の表でもう一度撮り、2 回で違う画素 (電流の点など勝手に動くもの) は除く。同じ表どうしで 0 画面になることを確かめた。このため起動時の最初の読み込みは、読めない所が無ければ状態の行に何も出さない (`style::tick`)。
- **ホバーの説明を選ぶ** (2026-12-19): Ctrl+Shift+X は覆いを出さずにマウスの下のものを選ぶ (`pick_at` と同じ道)。ホバーの説明が出ていればそれを先に選ぶ (説明はマウスの横に開くので、マウスの下には無い: `inspect::tooltip`、Tooltip の層のいちばん長い文字)。説明の文もその場で書き換えられる (`on_hover_text(i18n::tr(…))` の文)。
- **窓を題名で** (`sheet::window_id`): egui は窓の場所 (Area) の id を題名から作る (`Id::new(title.text())`) ので、`window#設定` は題名「設定」の窓に当たる (表の名前のまま、または英語の画面ではその訳と比べる)。コードに印は要らない。`dom::chain` の `window` は `area` (層の id) を持ち、調査の窓は部品を読むときに題名の文字の id が層の id と同じものを題名として出す。窓の中で印の付いた範囲が無い部品も、場所は `window#題名`。
- **親の値を受け継ぐ** (`dom::scope`): 印の無い egui の親 (窓・スクロールなど) に当たる行の値は、いちばん近い印の付いた親より下にある範囲が、自分の値の前に自分の `Style` に入れる (CSS の受け継ぎと同じ。親の枠は描かない)。`window#設定 { fill: … }` は、その窓の中の印の付いた所 (主なボタン・見出し・区切りなど) とその中に効く。印の無いふつうの部品だけの窓には効かない (egui の窓の `Style` に外から入れる口が無い)。
- **元に戻す** (調査の窓の「元に戻す」「やり直す」、窓の上で Ctrl+Z・Ctrl+Y): この窓で表を変える前の文を積み、0.8 秒以内の続けた変更 (ドラッグ) は 1 つ。戻すとその文をファイルに書く (エディタで直した分も戻る)。新しく変えるとやり直しは消える。
- **文字の大きさと幅のトークン**: `font-size`・`small-font-size`・`heading-font-size` (14・12・18) は `theme::set_text_sizes` が `readable_size` でマイナスの消える大きさを避けて入れる (`keep_minus_signs` は画面の拡大率か表 (`style::generation`) が変わったとき、`startup::install_japanese_font` も同じ関数)。`panel-width` (400、280〜720) は左のパネルの幅と、パネルの横に開く窓の位置 (`main::panel_width`)。
- **形を変える** (2026-12-19): 見た目でなく形の値が 5 つ。`collapsible: true` は `dom::scope` が中身を開け閉めの帯 (区切りと同じ `widgets::section_band`) に入れる (題は `title`、無ければ範囲の名前、最初に開くかは `open`、開け閉めの id は範囲の列とコードの行から)。`display: none` は中身を見えず場所も取らずクリックもできない子 (`UiBuilder::invisible`、親のカーソルを進めない `new_child`) で走らせる。閉じた帯の中身も同じ (呼んだ側は中身の返す値を待っているので、走らせないわけにいかない)。`open` は区切り (`section_header_marked`) の最初に開くかも上書き (egui が開け閉めを覚えた後は効かない)。`accordion: true` の範囲の中の区切りは 1 つだけ開く (`dom::accordion` が近い先祖の id、そのグループで開いているものの id を egui の一時データに、最初に開いていたものが持ち、開いたものが取る)。帯の題の左パネルの「基本の部品」「ライブラリ部品」(`band_header`) は開け閉めを呼んだ側が持つので、アコーディオンに入らない。印の無い部品の固まりは包めない (どこまでが固まりかはコードの印でしか分からない)。並び順を変えるのもできない。サンプルは `docs/examples/ui/accordion.css` (`--style` で)。
- **親子でない範囲を 1 つの折りたたみに** (2026-12-20): `fold-group: "名前"`。同じ名前を書いた範囲 (`group#parts, group#forms { fold-group: "部品"; }`) は開け閉めの状態を 1 つ持つ (id は名前から。`dom::scope`)。その回 (pass) で最初に描かれた範囲 (`first_of_group`、回の番号を egui の一時データに) が帯 (`section_band`) を出し、題は `title` か組の名前、最初に開くかは `open`。後の範囲は帯なしで、組が閉じていれば `hidden` で走らせる。帯は区切りと同じなので `accordion: true` の中ではほかの区切りと 1 つだけ開く。組にしても描く場所はコードのまま (寄せない)、間にある組でないものは残る、枠は最初の範囲だけを囲む。印の無い部品は組にできない。試験 `scopes_of_a_fold_group_open_and_close_together`。
- **選んだ部品の設定の見出しごとの印** (2026-12-20): `schematic/panel/properties.rs` の見出し (`part_heading`) を、見出しと中身を受け取る `part_group` にした。7 つのまとまりが、選んだ部品の設定の帯 `band#props` (解析のタブでは `band#props_analyze`。`group#props` は配線やラベルを選んだときの範囲で、部品のときはこれではない: 2026-12-20 に書き方の間違いを直した) の中の `group#shape` (ヘッダの形)・`group#pin_names`・`group#shops` (買える店の型番)・`group#contact` (接点の動き)・`group#nc` (使わないピン)・`group#board_model`・`group#sub_values` になる。`collapsible: true` にすると帯の題は見出しの文 (`dom::scope_titled`: `title` が無いときの題をコードが渡す)、中の見出しと (?) は出さない。印を付ける前後で、スイッチ・ヘッダ・抵抗を選んだ画面のパネルは 1 画素も変わらない。 同梱の表 `assets/ui.css` は `group#shops` と `group#nc` を折りたたみにして閉じておく (2026-12-20。毎回は使わないので。NC の題の (数) は閉じても見える)。
- **形のプルダウン** (2026-12-20): 調査の窓の「値を足す」は 場所 → 形 → 名前 → 値 の順。「形」は そのまま・折りたたみ (開いて始まる)・折りたたみ (閉じて始まる)・隠す の 4 つ (`sheet::Shape`) で、いまの形は選んだ場所に効いている値から読む (`Shape::of`)。選ぶと `sheet::set_shape` が場所の行の `collapsible`・`open`・`display` をまとめて書く・変える・消す (行が無ければ作り、空になれば行ごと消す)。区切り (`section`) には出さない (`open` だけで開け閉めする)。もっと広い行が形を決めているときは、場所の行を消しても形は残る。試験 `a_shape_is_written_read_back_and_taken_out`。
- **範囲の木をたどる** (2026-12-20、Slint のアウトラインに当たるもの): 調査の窓の「場所」は列の 1 つ 1 つがリンクで、印の付いた先祖を押すとその範囲を選ぶ (`ancestor_node`: 同じ列の範囲がいくつも描かれているときは、いまの場所を囲むもの)。印の無い egui の親 (`panel`・`scroll`) は文字のまま。「中」の行は、すぐ中にある印の付いた範囲 (`child_nodes`: 間にほかの印が無いもの、画面の上から順、24 個まで) のリンク。リンクにカーソルを置くと、その範囲を画面に橙の枠で示す。画面でクリックできない範囲 (空・閉じた帯のすぐ外・ほかの部品に覆われた所) もここから選べる。試験 `a_scope_leads_to_the_one_around_it_and_the_ones_in_it`。
- **値の式** (2026-12-20、Slint のバインディングの小さい形): 値の中の `calc(…)` を `sheet::resolve` が数にする (`Calc`: 数・`8px`・`var(名前)` (トークンの最初の数。トークン自身が式でもよい)・`+ - * /`・かっこ・前の `-`)。「横 縦」の片方にも書ける (`padding: calc(var(item-gap) * 2) 3`)。計算できない式 (知らないトークン・自分を指すトークン・0 で割る) はそのまま残り、数として読めないのでその値は使われない。トークンを 1 つ変えると、それを使う式の値が全部ついてくる。調査の窓でドラッグして数を変えると、式は数に置き換わる。試験 `a_calc_is_worked_out_from_the_tokens`。
- **動きの時間** (2026-12-20、Slint の `animate` の小さい形): トークン `animation-time` (ms、既定 200 = egui の 0.2 秒、0〜2000)。`theme::apply` が `Style::animation_time` に入れ、区切りの開け閉め・ボタンの色の変わり方・窓の出入りがこの時間になる。0 で動きなし。画面全体で 1 つ (egui が開け閉めの時間を画面全体の値から取るので、範囲ごとには変えられない)。
- **部品の形の選び分け** (2026-12-20): `as: dropdown`。1 つを選ぶ切り替えの列 (`widgets::segment_bar`、`segment`) とタブ (`tab_bar`、`tabs`) を、表がプルダウン (`ComboBox`) に変える (`as_dropdown` が範囲の自分の値を読む)。列は呼んだ側に選択肢ごとの `Response` を返す作りなので、プルダウンでも同じ数を返す: 開いた一覧の行がそれで (クリックが選択、呼んだ側の説明もそこに出る)、閉じている間は画面に無い場所の応答 (クリックされない)。選べない選択肢は薄い文字で、理由はホバーに。押して何かをする列 (`segment_row`・アイコンつきの `segment_row_icons`) は変えない (選ぶものでないので)。アイコンはプルダウンには出ない。調査の窓の「形」にも「プルダウン」(`Shape::Dropdown`、`segment` と `tabs` を選んだときだけ)。試験 `the_sheet_turns_a_choice_bar_and_tabs_into_pull_downs`。
- **状態ごとの値** (2026-12-20、Slint の `states` の小さい形): セレクタに `:状態` を書ける (`sheet::Compound.states`、`El.states`。詳しさはクラスと同じに数える)。状態は 3 つ: `:open`・`:closed` は区切り (`section_header_marked` が開け閉めの状態を読んで `section:open` と印を付ける)・帯 (`band_header`、`band#id:open`)・表が折りたたみにした範囲 (`dom::scope_at` が形を決めたあと状態を足して、行を当て直す)、`:disabled` は押せない範囲 (`ui.is_enabled()` が偽の所の印の付いた範囲全部)。先祖の状態も書ける (`band#props:open button`)。帯の色は `band-fill`・`band-hover-fill` (その範囲の自分の値。`widgets::section_fill_in`、無ければトークン `section-fill` など)。`fill` にしなかったのは、`fill` が中のボタンの色でもあるため。開け閉めの id とアコーディオンの id は状態を除いた列 (`dom::chain_key`、`El::plain`) から作る (状態で id が変わると開け閉めを忘れる)。調査の窓: 場所に状態が出て、「値を足す」の場所は 状態なし → 状態つき の順に並ぶ。選んだあとで状態が変わっても、出ている行は選んだときのまま (選び直すと変わる)。試験 `a_state_rule_applies_only_in_that_state`・`a_fold_and_a_disabled_scope_take_the_rules_of_their_state`。
- **レイアウトの値** (2026-12-20、Slint のレイアウトの小さい形): 印の付いた範囲の並べ方を 7 つの値で (`dom::Lay`)。`direction: row / row-wrap / column` は中身を `ui.horizontal`・`horizontal_wrapped`・`vertical` に入れる、`align: left / center / right` は縦の中身のそろえ方 (`Layout::top_down`。これだけ書くと範囲は縦になる)、`width`・`min-width`・`max-width` は範囲の幅 (`set_width` など)、`space-before`・`space-after` は範囲の前後のすき間 (親の側で空ける: 枠や帯の外。縦に並ぶ所では上下、横に並ぶ所では左右)。何も書かなければコードの並べ方のまま。枠 (`background`) があるときは枠の中に効く。限界: 向きを変えても中身の部品は自分の幅を持ったまま (全部の幅を取る入力欄や表は、横にしても 1 つで行を使う)、表 (`Grid`) の列は変えられない、`align` は幅いっぱいの部品には見た目の差が出ない。試験 `the_sheet_lays_a_scope_out`。
- **並びの順** (2026-12-20): `order: 数`。同じ親の `Ui` の中に縦に並んだ、`order` を書いた範囲どうしを小さい順に見せる (`dom::ordered`)。egui はコードの順に描くので、あとから動かすことはしない: コードが作る場所 (k 番目の場所) はそのままにして、それぞれの範囲が自分の順位の場所に自分を描く (`new_child`)。k 番目の場所の高さは、k 番目に見せる範囲の前の回の高さ。前の回の `order`・高さ・場所の上端と高さを親の id ごとに egui の一時データに持ち (`OrderGroup`)、自分より後の場所の上端は「間の場所の新しい高さ + 前の回にその間にあったもの」から出す。そのため大きさや順が変わった直後の 1 回はずれて、次の回で落ち着く (再描画を頼む)。最初の回と、範囲の顔ぶれが前の回と違う間は、コードの場所に描く。`order` を書いていない範囲と、間にある区切り線などは元の場所のまま (場所と場所の間に残る)。横に並ぶ所では効かない。名前の無い範囲 (解析の区切り `section` など) は 1 つずつ指せないので順を変えられない。表に `order` が 1 つも無ければ何も調べない。試験 `the_sheet_orders_the_scopes_of_a_column`。
- **調査の窓をエディタの横の欄の形に** (2026-12-20、VS Code のアウトラインとプロパティに似せた。浮いた窓のまま): 上から 「画面から選ぶ」と「値を探す」→「アウトライン」→「選んだもの」→「プロパティ」→「当てはまる行」。**アウトライン**は前の回の印の付いた範囲の木 (`inspect::tree`: 同じ層で、列が自分の列の頭で、画面で自分を囲む範囲のうち一番近いもの。子は画面の上から順)。行を押すと選び、カーソルを置くと画面に橙の枠、矢印で開け閉め。選び直すと、そこまでの道を 1 回だけ開いてその行まで巻く (`revealed`)。同じ列の範囲がいくつもあるときは何番目かで id を分ける。窓の中の範囲は `window#題名 body` と出る。**選んだもの**は場所 (文字)・コードの行・間・余白を見る・文言。前の「場所」と「中」のリンクは木に替えた。**プロパティ**は表が書ける値を全部、種類ごとの折りたたみに並べる (`GROUPS`: 形・色・間と大きさ・並べ方)。行は 名前 (表がここに値を出していれば太字)・変える部品といまの値 (表に無ければ、効いている値を薄く、無ければ例)・出どころ (その行のセレクタ / 先祖 / トークン (押すと「画面全体」) / 既定)・「×」。変えると、値を出している行があればその行を、無ければ「書く先」(場所の選び方: 種類全部・状態つき・名前の付いた先祖の中・その場所だけ) の行に書く。「形」の先頭は形のプルダウン (collapsible・open・display・as をまとめて)。**値を探す**は名前か説明で行を絞り、当たった組を開く。**当てはまる行**は表の行をそのまま (ほかの行に負けている値も。最初は閉じている)。前の「いまの値」と「値を足す」は無くした (プロパティの行が両方を兼ねる)。試験 `a_scope_leads_to_the_one_around_it_and_the_ones_in_it` (木と行の名前)・`every_property_has_its_row` (書ける値は全部どこかの組か形にある)。
- **印の一覧** (2026-12-19 に広げた)。共通の部品 (`widgets.rs`): `button.primary`(`.wide`)・`button.close`・`button.pick`・`heading`・`section`・`band#id` (`band_header` の id: `basic`・`library`・`props_analyze` など)・`segment`・`tabs`・`well`・`card`・`warnings`・`body` (窓の中身、`widgets::window_body`)。場所: `panel#menu` の中の `toolbar`、`panel#status` の中の `hint`、回路図の左パネルの `head`・`tools`・`group#props`・`group#parts`・`group#forms`・`group#erc`・`group#analyses`、基板の左パネルの `tools`・`group#props`。窓は 49 個の中身を `window_body` で包んだ (`egui::Window::new(…).show(ctx, |ui| crate::widgets::window_body(ui, |ui| { … }))`。新しい窓もこの形で)。これで `window#設定 { color: … }` は窓の中の全部に、`window#設定 body button { … }` のようにも書ける。題名でなく自分の id を付けた窓 (`.id(…)`、15 個) は題名では当たらない (`body` の印はあるので `window body` では当たる)。中身が空の範囲は場所を取らない (`dom::scope` がすき間を 1 つ戻す。何も選んでいないときの `group#props`)。前後の確かめ: 印を付ける前と後のビルドで画面カタログの全画面を撮り比べた。
- **値を消す** (2026-12-20): 値の行の「×」(`sheet::remove_declaration`)。`名前: 値;` を表から取り、その行にほかが無ければ行ごと、行の最後の 1 つなら行 (`セレクタ { }`) ごと消す。同じ行のコメントやほかの値は残す。消すと、もっと広く当てはまる行の値か既定に戻る。「元に戻す」で戻せる。トークンの行にもある。ボタンの文字に ↶ ↷ は使わない (同梱のフォントに無く □ になる)。
- **いまの値** (2026-12-20): 選んだ場所でいま実際に効いている値の欄 (ブラウザの開発ツールの Computed)。`style::computed` が範囲の `Style` から `apply_declarations` の逆向きに 11 個 (color・fill・hover-fill・active-fill・border・rounding・padding・gap・min-height・indent・font-size) を表の書き方で読み、記録中の `dom::scope` が `Node.now` に持つ (印の付いた範囲に入っていないものは、画面全体の `Style`)。出どころは `style::origin`: その場所の行 → 先祖の行 (受け継ぎ) → `:root` のトークン (`TOKEN_OF`、押すと「画面全体」のタブ) → コードの既定。「この値から」は下の「値を足す」に名前といまの値を入れる。出どころは表から決めるので、コードがその場で変えた値 (パネルの頭の行の間など) はトークンの名前が出ても数が違うことがある。調査の窓の高さは中身に合わせ (`resizable([true, false])`、スクロールは `min_scrolled_height` で中身まで広げる。前は覚えた高さのままで下が切れた)。
- **列を揃える・色の見本** (2026-12-20): 行の値 (`decl_row`)・いまの値・値を足すは、どれも同じ間 (`GRID_GAP`) の `egui::Grid` (行の値は 名前・変える部品・文字・×、足すは 名前・場所・値 の 3 行)。足す値も `edit_value` で変える (色はピッカー、数はドラッグ、true / false はチェック)。名前を変えると値はその種類の例に戻る。色のときは「表の色…」で表の色のトークンの見本 (`palette`) が開き、選ぶと `var(名前)` と書く (トークンを変えると一緒に変わる)。
- まだ: ブラウザ版 (`crates/web`) は同じ表を読んでいない。

## ホットリロード (subsecond) — 試して見送り (2026-12-17)

`dx serve --hot-patch` (dioxus-cli 0.7.12、dioxus-devtools 0.7.10) で試した。**差し込みまでは届いたが、差し込んだ直後にアプリが落ちる。**
差し込みの用意も 37〜40 秒かかり、普段の `cargo build -p app` (1 行直して 18 秒) より遅い。速さの得が無いので使わない。
画面を直したら普通にビルドして `--catalog 名前` で同じ画面から開く (「もう一度」でも最初から開き直せる)。

越えた所 (またやるときのため):
1. `.cargo/config.toml` のリンカ `rust-lld.exe` を dx がそのまま呼ぶと `-flavor link` が付かずに落ちる → リンカは `lld-link.exe`
   (rustup の `lib/rustlib/x86_64-pc-windows-msvc/bin/gcc-ld/lld-link.exe`) にする。MSVC の `link.exe` は差し込みの DLL で
   `LNK2016 '_tls_index'` になる (dx の作る差し込みは lld 前提)。Git Bash では `link` が coreutils の別物になる。
2. dx は差し込みのリンクを空の環境で走らせるので `LIB` が無く `kernel32.lib` が見つからない (dx の issue 4911)。`LIB` を入れ直す
   .cmd をリンカにして、`CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER` で渡した。link のエラーは stdout に出て dx は読まないので、その .cmd でファイルに残した。
3. `app` の `build.rs` のアイコンの資源は dx の資源と重なるので、`hotpatch` の機能のときは付けない。
4. ここまでで差し込みは成功 (`Hot-patching: catalog.rs took 37165ms`) したが、次のフレームで `thread 'main' has overflowed its stack`。
   スタックを 16 MB にしても同じなので終わらない再帰 (差し込みの DLL の中のスタックの見張り `__chkstk` か TLS の解決が怪しい)。ここで止めた。
- 依存を丸ごと別に (`target/x86_64-pc-windows-msvc/desktop-dev/`) ビルドするので、`target/` が 16 GB 増えた。
- 試しのコード (`hotpatch` の機能・`dioxus-devtools`・`build.rs` と `main.rs` の切り替え) は外し、dx のビルド (`target/x86_64-pc-windows-msvc`・`target/dx`) は消した。
  またやるなら、毎フレームを `dioxus_devtools::subsecond::call(|| self.frame(ui, frame))` で包み、起動時に `connect_subsecond()` を呼ぶ形だった。

## Figma からの流れ

1. 使う人が Figma (や手描き・別のアプリのスクリーンショット) で、直したい画面の絵を作る。今の画面はカタログから `tools/shot.ps1 -AppArgs "--catalog 名前"` で撮り、
   Figma に貼って上から描くと早い。
2. 絵を PNG で書き出して `docs/design/<日付>-<話題>.png` に置くか、会話に貼る。色・余白の数字が決まっていれば絵に書き込む (Figma の Inspect の値)。
3. 実装する側 (AI) は絵とカタログの同じ画面を並べて見て、`theme.rs` (色・余白・文字の大きさ = デザイントークン) で済む所はそこで、並べ方は窓のコードで直す。
4. 直した後にカタログの同じ画面を撮り、絵と並べて比べる。合わない所を言葉で返してもらい、繰り返す。

Figma の色や余白を新しく決めたら、ばらばらの数字を書かずに `theme.rs` の名前つきの値にする (`ui-rules.md` の決まり)。

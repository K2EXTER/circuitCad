# app 詳細メモ (`crates/app/src`) — 目次

詳しいメモは話題ごとのファイルに分けてある。目的に近いファイルだけ読む。

| ファイル | 内容 |
|---|---|
| `app/basics.md` | 開発用の検算・描画と波形・学習パスと操作ガイド・プロジェクトと未保存の確認 |
| `app/board.md` | 基板エディタ・3D ビュー・ネットの窓・描画の軽さ |
| `app/partform.md` | 部品作成フォーム・ライブラリ・電源値フォーム |
| `app/schematic.md` | 回路図エディタ・各解析の画面・階層とシート・レッスン・ERC まわり |
| `app/analysis.md` | 解析の窓と回路図の機能(インピーダンス・最悪ケース・極と零・バス・連動など) |
| `app/breadboard.md` | 試作のタブの目次とタブの方針。中身は `app/proto/` に: ブレッドボード `breadboard.md`・Arduino のスケッチ `sketch.md`・ストリップ基板とユニバーサル基板の共通 `strip-common.md`・ストリップ基板 `stripboard.md`・ユニバーサル基板 `perfboard.md`・試して見送った案 `perfboard-tried.md` |
| `app/bench-tab.md` | 実機のタブ(B12。組み立て → 電源投入 → 測る → 合否 → 修理 の手順と、光る基板の配置図。今の窓の中身を埋め込む)と、印刷用の組み立て表(B3、`pcb-core/assembly_sheet.rs`) |
| `app/live-logic.md` | デジタル回路を動かしながら見る(回路図に重ねる学習のモード・スイッチの部品・続きから解く仕組みの使い方) |
| `app/guide-cat.md` | 何を作る? の案内 (作るもの → 確かめる解析・レッスン・チャレンジ) と右下の猫 (話す決まり・描き方) |
| `app/dev-catalog.md` | 画面を直す道具: 画面カタログ (`--catalog`、`docs/ui-catalog.tsv`)・ホットリロード・Figma からの流れ |
| `app/ui-rules.md` | 見た目の決まり(文字の大きさ・色・ボタン・窓の位置・左パネル) |
| `app/files.md` | ファイルごとの一覧(CLAUDE.md の地図の元の文) |

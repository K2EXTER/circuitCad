# part-lib のメモ (`crates/part-lib/src`) — 目次

詳しいメモは話題ごとのファイルに分けてある。目的に近いファイルだけ読む。書き足すときも、話題の合うファイルへ (1 つの種類の仕組みは `tables.md` か `fit*.md`、一度にたくさん足したときの記録は `batches.md`)。

| ファイル | 内容 |
|---|---|
| `part-lib/import.md` | 取り込みと受け渡し (KiCad・LTspice・1 ファイルで渡す) |
| `part-lib/series.md` | シリーズ・型番違い・ドラム・当てはめ済みの家族 |
| `part-lib/capacitors.md` | コンデンサを表から作る (電解・積層セラミック・タンタル・フィルム) |
| `part-lib/tables.md` | ほかの部品を表から作る (種類ごとの `src/*.rs`) |
| `part-lib/fit.md` | `fit/`: データシートの読みから等価モデル (仕組みと、ダイオード・トランジスタ・FET・光の部品) |
| `part-lib/fit-ics.md` | `fit/`: IC のひな形 (基準電圧・レギュレータ・DC-DC・モータードライバ・トライアックほか) |
| `part-lib/batches.md` | 部品をまとめて足したときの記録 |
| `part-lib/pads.md` | パッドと足の並び (ランド・向き・銅の隙間) |

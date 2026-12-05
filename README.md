# circuitCad

**[English](README.en.md) | 日本語**

**回路図を描いて、動かして、ブレッドボードで試して、基板を発注し、届いた基板に電源を入れるまで。電子回路を学びながら、1本の無料のアプリで。**

![ボリュームで LED の明るさを変える回路で、DC 解析、ブレッドボードで電源を入れてボリュームを回す、基板の取り込み・自動配線・DRC、3D 表示、実機のタブの組み立てと電源投入までを、実際に操作して見せる録画 (約80秒)](docs/images/demo-live.gif)

[**⬇ Windows 版をダウンロード**](https://github.com/K2EXTER/circuitCad/releases) (アルファ版・インストール不要。zip を展開して `circuitCad.exe` を起動) · [紹介ページ](https://k2exter.github.io/circuitCad/) · [ブラウザで一部を試す](https://k2exter.github.io/circuitCad/try/)

画面は作る順に **回路図 → 試作 → 基板 → 実機** の 4 つのタブです。日本語と英語に対応しています。

## できること

- **回路図の上でシミュレーション。** 電圧は配線の色、電流は矢印で出ます。DC・過渡・AC・ノイズ・スイープ・モンテカルロ・ループゲイン・自己発熱など。
- **ブレッドボードで先に試す。** 「試作」のタブが部品をブレッドボード・ストリップ基板・ユニバーサル基板に並べ、回路図と照合し、電源を入れると動かします。
- **Arduino を回路と一緒に動かす。** スケッチはコードでもブロックでも書けます (シリアルモニタつき)。
- **基板を設計して発注する。** 自動配線・押しのけ配線・ベタ・DRC・3D、JLCPCB / PCBWay / OSH Park のルールでの発注前チェック、Gerber・ドリル・BOM・部品位置。
- **届いた基板を立ち上げる。** はんだ付けの順、安全な電流制限での最初の電源投入、測定と合否、修理。
- **学びながら進める。** 結果を予想してから確かめるレッスンと学習パス、すべてのボタンのホバー説明、直し方つきのエラー。
- **スクリプトや AI から使う。** コマンドの `ccad` (MCP サーバーにもなる) で、回路を作り・点検し・解析して、答えを JSON で返します ([docs/cli.md](docs/cli.md))。

全部の機能は [docs/features.md](docs/features.md) にあります。

| 試作 | 実機 |
|---|---|
| ![回路図の部品をブレッドボードに差して電源を入れ、LED が光っている試作のタブ](docs/images/prototype.png) | ![最初の電源投入の手順と、正常なら流れる電流の範囲を出した実機のタブ](docs/images/bench.png) |

| 基板 (部品41個・手で配線) | 3D |
|---|---|
| ![部品41個の総合デモを手で配線した基板エディタの画面](docs/images/board.png) | ![同じ基板の3D表示](docs/images/view3d.png) |

## 実物で確かめた

LDO・RC フィルタ・ダイオード 3 本の小さな評価基板を circuitCad で設計し、JLCPCB に発注して手はんだで組み、測りました。

| | 予想 | 実測 |
|---|---|---|
| 3.3 V の出力 | 3.299 V | 3.319 V (規格の範囲内) |
| RC フィルタの −3 dB | 699 Hz (部品の許容差で 647〜758 Hz) | 約 691 Hz |
| ダイオードの順方向電圧 | | モデルより 8〜23 mV 高い (直し中) |

シミュレーションは CI で ngspice とも比べています ([精度のページ](docs/accuracy.md))。測定器を自作する [Ladder Lab](https://github.com/K2EXTER/ladder-lab) で実際に使っています。

## 5分で試す

1. [リリース](https://github.com/K2EXTER/circuitCad/releases)の zip を展開して `circuitCad.exe` を起動します (SmartScreen が出たら「詳細情報 → 実行」)。
2. **ファイル → サンプル回路を開く →「12V から 5V を作って LED を光らせる」**。
3. 左パネルの「解析」タブで **DC動作点を解析**。
4. 抵抗を選び、**自動で再計算** をオンにして値を動かします。
5. **学ぶ → 学習パス** でレッスンへ。

## 制限

- **いまは Windows が中心です。** Linux 版の zip も付きますが、WSL2 で確かめただけです。macOS は CI でビルドが通るだけで、起動した人はいません。
- **実物の基板は 1 枚 (2 層・部品 18 個) だけです。** 初めての発注は少量で、発注先のガーバービューアでも確かめてください。
- **モデルは簡易です。** 実物とずれることがあります。必ずデータシートで確かめ、安全にかかわる設計の根拠にしないでください。設計・発注は自己責任です。
- **画面と文章は直している途中です。** 分かりにくい所を Issue で教えてください。

## 作り方

コードと英語の文章のほとんどは Claude (Claude Code) が書いています。作者は動かして確かめ、何を作るかを決めています。経緯は [Zenn の記事](https://zenn.dev/k2exter/articles/d54c59e62156c3)に。

ソースからは [Rust](https://www.rust-lang.org/) で `cargo run -p app --release`。コードの地図は [CLAUDE.md](CLAUDE.md)。バグ報告・提案・部品の追加は歓迎です ([CONTRIBUTING.md](CONTRIBUTING.md))。支援は GitHub Sponsors (リポジトリの **Sponsor** ボタン) で受け付けています。

## ライセンス

[AGPL-3.0-or-later](LICENSE-AGPL)。Copyright (C) 2026 K2EXTER。改変したものを配る・ネットワーク越しのサービスとして使わせるときは、そのソースも同じライセンスで公開してください。`v0.1.0-alpha.7` までは `MIT OR Apache-2.0` でした ([legacy-licenses/](legacy-licenses/))。同梱の BIZ UDゴシックは SIL OFL 1.1、Rust のクレートは [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt) にあります。

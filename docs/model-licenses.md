# メーカーの SPICE モデルを同梱してよいか (各社の条件の調べ)

2026-12-05 に調べた。`docs/model-policy.md` の「メーカーの利用条件が明示的に許す場合だけ、その条件の範囲で」の、メーカーごとの答え。きっかけは、BetterSPICE がメーカーのモデル 16 万件をインストーラに入れて配っていること (README で「各モデルはメーカーの条件のまま」と書くだけ)。

> 法律の専門家の判断ではない。同梱を始める前と、配る範囲を広げる前に、そのメーカーの今の条文を読み直す。条件は予告なく変わる。

## 結論

- **はっきり許しているのは ADI だけ**だった。ADI 自身のモデルは、配るソフトに入れてよい (中身は変えない)。
- **Diodes Incorporated** のファイルの頭の文は「研究と設計の目的で、この注意書きごとそのまま写してよい」。同梱を許すとも読めるが、配ることを名指ししていないので、使う前に Diodes に聞く。
- ほかは、禁止しているか、使うことだけを許して配ることに触れていない。**書いていないことは許されていない** (著作権の決まりでは、許しが無ければ写して配れない) として扱う。
- 「GPL」などの札が付いたモデル集 (KiCad-Spice-Library) も、モデルそのものの許しにはならない (下)。

## メーカーごとの表

| メーカー | 同梱 | 根拠 (どこの何という文か) |
|---|---|---|
| **Analog Devices (ADI)** | **可 (条件付き)** | SPICE モデルの使用許諾 https://www.analog.com/en/license/spice-models.html : 「配る・売るソフトに ADI の SPICE モデルのコピーを入れてよい」。変えてよいのは、注釈を足すことと、自分のソフトで動くように名前の書き方を変えることだけ (性能・働きに効く変更は不可)。**第三者が作ったモデル (ADI のライブラリに入っているもの) は再配布不可**。モデル単体を社外に売る・貸す・許諾することは不可 |
| Diodes Incorporated (旧 Zetex を含む) | 要確認 (許す方に読める) | モデルのファイルの頭: 研究と設計の目的で無料で出しており、その目的に限り「この注意書きを含めてそのまま使い、写してよい」。ほかの権利は留保 |
| Texas Instruments | 不可 | ti.com の利用条件 (Online Terms of Use) 4 条: TI のサービスのどの部分も、書面の同意なしに複製・改変・配布・販売などをしない。PSpice for TI の部品も同様 (再現と表示を禁じる) |
| ROHM | 不可 | SPICE モデルの使用許諾 (https://micro.rohm.com/en/spice-models のダウンロード時): 売る・貸す・再配布・許諾は「誰に対しても」不可。社内で使うためのコピーだけ可。改変したものの権利は ROHM に属する |
| Wolfspeed | 不可 | モデルの利用条件 (https://go.wolfspeed.com/all-models): 自分の組織の外へ配ってはならない (個人なら自分だけ) |
| Infineon | 不可 | モデルの頭の利用条件 3 条: モデルに含まれる考え・情報を秘密として扱い、書面の合意なしに第三者へ開示しない。使うのはシミュレーションと試験だけ |
| Bourns | 不可 | SPICE モデルの使用許諾 (モデルのファイルの頭): 許しているのは使うことと、自分の用途への改変だけ。改変したものは配れない。3E「Bourns のサイトから直接落としたモデルだけを使う」ので、同梱したものを使う人はこの条件を満たせない |
| Würth Elektronik | 不可 | GitHub の LTspice-Library の `License_Terms_LTspice_Library.pdf` 1.1.1: 落として自分の機器に保存してよい、「それ以上の権利は与えない」。シミュレーションのデータは手を加えずに使う |
| Murata | 不可 | SimSurfing のダウンロードの条件 (フェライトビーズのページで確認): データの著作権は村田にあり、事前の同意なしに再配布・複製しない。用途は特性の確認と回路シミュレーション。コンデンサ・インダクタのページも同じ形と思われるが、全文は未確認 |
| TDK | 不可 | 取る前に利用条件への同意が要る (2026-11 に調べた。`docs/candidates.md` の P6) |
| KYOCERA AVX (京セラ) | 不可 | サイトの利用条件 (Conditions of Use – Website、2017-07-17。2026-12-14 に読んだ): 商用の目的での複製・改変・二次的な著作物・配布は書面の許可が要る。データシートなどは非商用・作り変えない・ネットワークに置かない条件でだけ。ダウンロードのソフトは付いてくる許諾の範囲で、別の場所に写して配り直すのは禁止。SPICE の ZIP は特殊品 (LICC・LGA・IDC・バリスタ・フィルタなど 12 本) だけで、ふつうの積層セラミックは SpiCat (SpiMLCC) の 1 型番ずつ。SpiCAT の等価回路の値・図の点は使わない。データシートの数値 (容量の表) だけから独自に作った等価モデルは同梱する (2026-12-15、KGM の X7R。`mlccs/KGM.mlcc.json`): 各部品の説明と注意書きに「KYOCERA と京セラは京セラ株式会社の登録商標」「京セラの公式の提供物・保証の対象ではない」と、SpiCAT のモデルを取り込む案内を書く。README にも商標の文 |
| Nexperia | 不可と見る | サイトの利用条件 (https://nexperia.com/about/terms-and-policies/terms-of-use): サイトのソフトは使う人のためだけのもので、それ以上の複製・再配布は、別の許諾が無い限り明示的に禁止。モデルのファイルを名指ししてはいないが、許す文は見つからない |
| onsemi (旧 Fairchild を含む) | 不可と見る | BSS138 のモデルのファイルに許諾の文が無い。サイトの利用条件の本文は今回読めなかった。許しが無いので配れない |
| Vishay | 不可と見る | モデルのファイルの頭: 「Copyright 2020 Vishay、All rights reserved」だけ。設計の資料の一般の注意書きは「Vishay の製品を使う用途の開発に使ってよい」 |
| STMicroelectronics | 未確認 | SPICE モデル専用の許諾が見つからない (ソフトの SLA は別物)。モデルのダウンロードのページの条件を読む |
| EPC (GaN) | 未確認 | モデルのページの条件は今回読めなかった |
| Microchip (SiC) | 未確認 | 許諾への同意の後にモデルを出す形。条文は未確認 |
| Toshiba・NXP・Renesas・KEMET・Panasonic・Nichicon・Coilcraft・Littelfuse | 未確認 | 今回は調べていない |

## モデル集の扱い

- **KiCad-Spice-Library** (https://github.com/kicad-spice-library/KiCad-Spice-Library): リポジトリの札は GPL-3.0 だが、README に「`Models` の中のファイルの許諾は持っていない。GPL3 は `Scripts` のフォルダだけ」とある。中身は各社のモデルを集めたものなので、上の表のメーカーの条件がそのまま効く。**ここから取って同梱しない**。
- **LTspice に付いてくるモデル**は、ADI の SPICE モデルの許諾ではなく、LTspice の使用許諾の対象と読める (`docs/model-policy.md` 2 節: 改変・派生物の作成を禁止)。ADI のモデルを同梱するときは、**ADI の製品ページから落としたもの** (上の許諾が表示されるもの) を使い、LTspice の lib から取らない。暗号化されたもの (LTspice 専用) は読めないので対象外。

## ADI のモデルを同梱するときの決まり (同梱を始めるとき)

1. ADI の製品ページから落とした、暗号化されていない `.cir` / `.lib` だけ。ファイルの頭の版と日付を残す。
2. 中身は変えない。足してよいのは注釈だけ。ngspice で動かすための書き換え (名前の書き方) が要るときは、元のファイルと書き換えの差を記録し、働きを変えないことを確かめる。
3. 第三者が作ったモデル (ファイルの頭が ADI でないもの) は入れない。
4. 部品の JSON に「出どころ: ADI の SPICE モデル (ADI の許諾で同梱)」と、許諾のページの URL を書く。画面の出どころの表示 (`model-policy.md` 4 節) にも出す。
5. circuitCad 本体は AGPL だが、モデルのファイルは ADI の条件のまま別の物として配る (AGPL をかけない)。`THIRD_PARTY_LICENSES.txt` に ADI の許諾の全文を入れる。
6. 同梱するのは、使い道のある数十〜数百点 (サンプル回路や学習で使うオペアンプ・電圧基準・LDO など) で十分。数で張り合わない。

## 出典 (2026-12-05 に読んだ)

- ADI: https://www.analog.com/en/license/spice-models.html (アプリのブラウザで全文を読んだ)
- TI: https://www.ti.com/legal/terms-conditions/terms-of-use.html 4 条
- ROHM: https://micro.rohm.com/en/spice-models
- Wolfspeed: https://go.wolfspeed.com/all-models
- Infineon: モデルのファイルの頭の Terms of Use (フォーラムに貼られた写しで読んだ: https://forum.qorvo.com/uploads/short-url/8kuZLcuYVVZMWkk1a0kiazbCoQo.txt 。最新版はモデルのファイルで確かめる)
- Bourns: https://bourns.com/engineering/SMCJ/SPICE_SMCJxxxA.txt の頭
- Würth: https://github.com/WurthElektronik/LTspice-Library の `License_Terms_LTspice_Library.pdf`
- Murata: https://www.murata.com/tool/data/spicedata/netlist-ferritebead
- Nexperia: https://nexperia.com/about/terms-and-policies/terms-of-use
- onsemi: https://www.onsemi.com/pub/Collateral/BSS138.LIB
- Diodes: https://www.diodes.com/productcollection/spicemodels/8321/Super+Barrier+Rectifier+%28SBR%29.spice.txt の頭
- Vishay: https://www.vishay.com/docs/98374/p_xmc7k24ca.txt の頭
- KiCad-Spice-Library: README の License の節

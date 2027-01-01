# 面実装の売れ筋 (データシートごとのシリーズ)

[同梱のライブラリ部品](../library.md) の一部。

## 面実装の売れ筋 (データシートごとのシリーズ、2026-12-22)

JLCPCB の基本部品と秋月の売れ筋から選んだ部品 (`docs/part-coverage.md`)。どれもデータシートの曲線と表から作ったモデルつきで、読んだ点とのずれは `docs/models/fitted_families.md`。ドラムのあるものは、部品一覧で 1 行になる。

<!-- fitfam.rs: ここから write_fitted_families が書く -->

| 種類 | 部品名 | パッケージ | 説明 |
|---|---|---|---|
| ツェナーダイオード (370 mW) | BZT52C2V0 〜 BZT52C51 (34 個) | SOD-123 | Diodes Inc.。VZ (2〜51 V)。 |
| 整流ダイオード (1 A) | S1A 〜 S1M (7 個) | SMA (DO-214AC) | Vishay。VRRM (50〜1000 V)。ピン1=K 2=A。 |
| 超高速の整流ダイオード (1 A) | US1A 〜 US1M (7 個) | SMA | Diodes Inc.。VRRM (50〜1000 V)。ピン1=K 2=A。 |
| 超高速の整流ダイオード (1 A、15 ns) | ES1A 〜 ES1D (4 個) | SMA (DO-214AC) | Vishay。VRRM (50〜200 V)。ピン1=K 2=A。 |
| ブリッジダイオード (0.5 A) | MB2S 〜 MB6S (3 個) | MBS (TO-269AA) | Vishay。VRRM (200〜600 V)。ピン1=+ 2=- 3=AC2 4=AC1。 |
| スイッチングダイオード | 1N4148W | SOD-123 | 面実装の小信号スイッチングダイオード 100 V 300 mA。 |
| スイッチングダイオード | 1N4148WS | SOD-323FL | 面実装の小信号スイッチングダイオード 75 V 150 mA。 |
| スイッチングダイオード | BAS16 | SOT-23 | 小信号スイッチングダイオード 100 V 200 mA。ピン1=A 2=NC 3=K。 |
| スイッチングダイオード | BAV99 | SOT-23 | 小信号スイッチングダイオード 2 個の直列 100 V 215 mA。ピン1=A 2=K 3=MID。 |
| スイッチングダイオード | BAV70 | SOT-23 | 小信号スイッチングダイオード 2 個、カソード共通 100 V 200 mA。ピン1=A1 2=A2 3=K。 |
| スイッチングダイオード | BAW56 | SOT-23 | 小信号スイッチングダイオード 2 個、アノード共通 70 V 200 mA。ピン1=K1 2=K2 3=A。 |
| 高耐圧の小信号ダイオード (200 mA) | BAS19 〜 BAS21 (3 個) | SOT-23 | onsemi。VR (120〜250 V)。ピン1=A 2=NC 3=K。 |
| NPN トランジスタ (100 mA) | BC848A 〜 BC846C (11 個) | SOT-23 | onsemi。VCEO (30〜65 V)・hFE (110〜800)。ピン1=B 2=E 3=C。 |
| PNP トランジスタ (100 mA) | BC858A 〜 BC856B (8 個) | SOT-23 | onsemi。VCEO (−30〜−65 V)・hFE (125〜800)。ピン1=B 2=E 3=C。 |
| NPN トランジスタ (500 mA) | BC817-16 〜 BC817-40 (3 個) | SOT-23 | onsemi。hFE (100〜600)。ピン1=B 2=E 3=C。 |
| PNP トランジスタ (500 mA) | BC807-16 〜 BC807-40 (3 個) | SOT-23 | onsemi。hFE (100〜600)。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBT2222A | SOT-23 | NPN トランジスタ 40 V 600 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBT2907A | SOT-23 | PNP トランジスタ −60 V −600 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBT4401 | SOT-23 | NPN トランジスタ 40 V 600 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBT4403 | SOT-23 | PNP トランジスタ −40 V −600 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBT5550 | SOT-23 | 耐圧の高い NPN トランジスタ 140 V 600 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBT5551 | SOT-23 | 耐圧の高い NPN トランジスタ 160 V 600 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBT5401 | SOT-23 | 耐圧の高い PNP トランジスタ −150 V −500 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBTA05 | SOT-23 | NPN トランジスタ 60 V 500 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBTA06 | SOT-23 | NPN トランジスタ 80 V 500 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBTA55 | SOT-23 | PNP トランジスタ −60 V −500 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBTA56 | SOT-23 | PNP トランジスタ −80 V −500 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBTA42 | SOT-23 | 高耐圧の NPN トランジスタ 300 V 500 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBTA43 | SOT-23 | 高耐圧の NPN トランジスタ 200 V 500 mA。ピン1=B 2=E 3=C。 |
| MOSFET | 2N7002 | SOT-23 | N チャネル MOSFET 60 V 115 mA。ピン1=G 2=S 3=D。 |
| MOSFET | BSS123 | SOT-23 | N チャネル MOSFET 100 V 170 mA。ピン1=G 2=S 3=D。 |
| MOSFET | BSS84 | SOT-23 | P チャネル MOSFET −50 V −130 mA。ピン1=G 2=S 3=D。 |
| MOSFET | SI2302CDS | SOT-23 | N チャネル MOSFET 20 V 2.6 A。ピン1=G 2=S 3=D。 |
| MOSFET | DMG2302UK | SOT-23 | N チャネル MOSFET 20 V 2.8 A。ピン1=G 2=S 3=D。 |
| MOSFET | DMG2305UX | SOT-23 | P チャネル MOSFET −20 V −4.2 A。ピン1=G 2=S 3=D。 |
| MOSFET | AO3407A | SOT-23 | P チャネル MOSFET −30 V −4.3 A。ピン1=G 2=S 3=D。 |
| MOSFET | AO3415A | SOT-23 | P チャネル MOSFET −20 V −5 A。ピン1=G 2=S 3=D。 |
| ツェナーダイオード (200 mW) | BZT52C2V0S 〜 BZT52C39S (31 個) | SOD-323 | Diodes Inc.。VZ (2〜39 V)。 |
| ツェナーダイオード (250 mW) | BZX84C2V4 〜 BZX84C75 (37 個) | SOT-23 | onsemi。VZ (2.4〜75 V)。ピン1=A 2=NC 3=K。 |
| TVS ダイオード (片方向、200 W) | SMF5V0A 〜 SMF58A (32 個) | SMF (DO-219AB) | Vishay。VRWM (5〜58 V)。 |
| ショットキーバリアダイオード (5 A) | B520C 〜 B560C (5 個) | SMC | Diodes Inc.。VRRM (20〜60 V)。ピン1=K 2=A。 |
| ショットキー | 1N5819HW | SOD-123 | 面実装のショットキーバリアダイオード 40 V 1 A。 |
| ショットキー | BAT54S | SOT-23 | 小信号ショットキーダイオード 2 個の直列 30 V 200 mA。ピン1=A 2=K 3=MID。 |
| ショットキー | BAT54C | SOT-23 | 小信号ショットキーダイオード 2 個、カソード共通 30 V 200 mA。ピン1=A1 2=A2 3=K。 |
| ショットキー | BAT54A | SOT-23 | 小信号ショットキーダイオード 2 個、アノード共通 30 V 200 mA。ピン1=K1 2=K2 3=A。 |
| ショットキー | BAS40 | SOT-23 | 小信号ショットキーダイオード 40 V 120 mA。ピン1=A 2=NC 3=K。 |
| ショットキー | BAS70 | SOT-23 | 小信号ショットキーダイオード 70 V 70 mA。ピン1=A 2=NC 3=K。 |
| 高速の整流ダイオード (1 A) | RS1A 〜 RS1M (7 個) | SMA | Diodes Inc.。VRRM (50〜1000 V)。ピン1=K 2=A。 |
| 整流ダイオード (1.5 A) | S2A 〜 S2M (7 個) | SMB | Diodes Inc.。VRRM (50〜1000 V)。ピン1=K 2=A。 |
| 整流ダイオード | MB10S | TO-269AA | 面実装のブリッジダイオード 1000 V 0.8 A。ピン1=+ 2=- 3=AC2 4=AC1。 |
| NPN トランジスタ (1 A) | BCP56 〜 BCP56-16 (3 個) | SOT-223 | onsemi。hFE (40〜250)。ピン1=B 2=C 3=E。 |
| PNP トランジスタ (1 A) | BCP53 〜 BCP53-16 (3 個) | SOT-223 | onsemi。hFE (40〜250)。ピン1=B 2=C 3=E。 |
| トランジスタ | SS8050 | TO-92 | NPN トランジスタ 25 V 1.5 A。ピン1=E 2=B 3=C。 |
| トランジスタ | SS8550 | TO-92 | PNP トランジスタ −25 V −1.5 A。ピン1=E 2=B 3=C。 |
| MOSFET | AO3402 | SOT-23 | N チャネル MOSFET 30 V 4 A。ピン1=G 2=S 3=D。 |
| MOSFET | AO3414 | SOT-23 | N チャネル MOSFET 20 V 3 A。ピン1=G 2=S 3=D。 |
| MOSFET | AO3416 | SOT-23 | N チャネル MOSFET 20 V 6.5 A。ピン1=G 2=S 3=D。 |
| MOSFET | DMG2301L | SOT-23 | P チャネル MOSFET −20 V −3 A。ピン1=G 2=S 3=D。 |
| LED (色ちがい) | APT1608SURCK 〜 APT1608QBC-D (8 個) | 0603 (1.6×0.8 mm) | Kingbright。色 (赤〜青)。 |
| LED (色ちがい) | APT2012SURCK 〜 APT2012QBC-D (6 個) | 0805 (2.0×1.25 mm) | Kingbright。色 (赤〜青)。 |
| 整流ダイオード (3 A) | S3A 〜 S3M (7 個) | SMC | Diodes Inc.。VRRM (50〜1000 V)。ピン1=K 2=A。 |
| 整流ダイオード (1 A) | S1AFL 〜 S1MFL (6 個) | SOD-123FL | onsemi。VRRM (50〜1000 V)。 |
| ショットキー | BAS40-04 | SOT-23 | 小信号ショットキーダイオード 2 個の直列 40 V 120 mA。ピン1=A 2=K 3=MID。 |
| ショットキー | BAS40-06 | SOT-23 | 小信号ショットキーダイオード 2 個、アノード共通 40 V 120 mA。ピン1=K1 2=K2 3=A。 |
| 整流ダイオード | ABS10A | SOPA-4 | 平たい面実装のブリッジダイオード 1000 V 1 A。ピン1=+ 2=- 3=AC2 4=AC1。 |
| ツェナーダイオード (300 mW) | MM3Z2V4 〜 MM3Z75V (37 個) | SOD-323 | onsemi。VZ (2.4〜75 V)。 |
| ツェナーダイオード (500 mW) | MM5Z2V4 〜 MM5Z75V (37 個) | SOD-523 | onsemi。VZ (2.4〜75 V)。 |
| 静電気の保護 (1 本、片方向) | CDSOD323-T03 〜 CDSOD323-T24 (7 個) | SOD-323 | Bourns。VRWM (3.3〜24 V)。 |
| 静電気の保護 (1 本、双方向) | CDSOD323-T03C 〜 CDSOD323-T24C (7 個) | SOD-323 | Bourns。VRWM (3.3〜24 V)。 |
| 保護 | CDSOT23-SM712 | SOT-23 | RS-485 の 2 本の線を静電気とサージから守る。ピン1=IO1 2=IO2 3=GND。 |
| 保護 | CDSOT23-T24CAN | SOT-23 | CAN の 2 本の線を静電気とサージから守る。ピン1=IO1 2=IO2 3=GND。 |
| トランジスタ | MMBTA92 | SOT-23 | 高耐圧の PNP トランジスタ −300 V −500 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | MMBTA93 | SOT-23 | 高耐圧の PNP トランジスタ −200 V −500 mA。ピン1=B 2=E 3=C。 |
| トランジスタ | SS9012 | TO-92 | PNP トランジスタ −20 V −500 mA。ピン1=E 2=B 3=C。 |
| トランジスタ | SS9014 | TO-92 | 低雑音の NPN トランジスタ 45 V 100 mA。ピン1=E 2=B 3=C。 |
| トランジスタ | SS9018 | TO-92 | 高周波の NPN トランジスタ 15 V 50 mA。ピン1=E 2=B 3=C。 |
| LDO レギュレータ (1 A) | AMS1117-1.5 〜 AMS1117-2.85 (4 個) | SOT-223 | Advanced Monolithic Systems。出力 (1.5〜5 V)。AMS1117-3.3・AMS1117-5.0 も同じドラム。ピン1=GND 2=OUT 3=IN。 |
| LDO レギュレータ (1 A) | NCP1117ST15 〜 NCP1117ST12 (7 個) | SOT-223 | onsemi。出力 (1.5〜12 V)。ピン1=GND 2=OUT 3=IN。 |
| LDO レギュレータ (600 mA、EN つき) | AP2112K-1.2 〜 AP2112K-3.3 (5 個) | SOT-23-5 | Diodes Inc.。出力 (1.2〜3.3 V)。ピン1=IN 2=GND 3=EN 4=NC 5=OUT。 |
| 三端子レギュレータ (100 mA) | MC78L05 〜 MC78L24 (7 個) | TO-92 | onsemi。出力 (5〜24 V)。ピン1=OUT 2=GND 3=IN。 |
| レギュレータ | MC78L05ACH | SOT-89 | MC78L05 の面実装版。ピン1=OUT 2=GND 3=IN。 |
| 三端子レギュレータ (500 mA) | MC78M05 〜 MC78M18 (6 個) | DPAK (TO-252) | onsemi。出力 (5〜18 V)。ピン1=IN 2=GND 3=OUT。 |
| LDO レギュレータ (0.8 A) | LD1117V18 〜 LD1117V50 (3 個) | TO-220 | STMicroelectronics。出力 (1.8〜5 V)。ピン1=GND 2=OUT 3=IN。 |
| LDO レギュレータ (0.8 A) | LD1117S18 〜 LD1117S50 (4 個) | SOT-223 | STMicroelectronics。出力 (1.8〜5 V)。ピン1=GND 2=OUT 3=IN。 |
| ツェナーダイオード (500 mW、足つき) | BZX55C2V4 〜 BZX55C75 (37 個) | DO-35 | Vishay。VZ (2.4〜75 V)。 |
| ショットキーバリアダイオード (5 A、足つき) | SB520 〜 SB560 (5 個) | DO-201AD | Vishay。VRRM (20〜60 V)。 |
| NPN パワートランジスタ (3 A) | TIP31A 〜 TIP31C (3 個) | TO-220 | onsemi。VCEO (60〜100 V)。ピン1=B 2=C 3=E。 |
| PNP パワートランジスタ (3 A) | TIP32A 〜 TIP32C (3 個) | TO-220 | onsemi。VCEO (60〜100 V)。ピン1=B 2=C 3=E。 |
| NPN パワートランジスタ (6 A) | TIP41B 〜 TIP41C (2 個) | TO-220 | onsemi。VCEO (80〜100 V)。ピン1=B 2=C 3=E。 |
| PNP パワートランジスタ (6 A) | TIP42A 〜 TIP42C (2 個) | TO-220 | onsemi。VCEO (60〜100 V)。ピン1=B 2=C 3=E。 |
| LED (色ちがい、足つき) | WP710A10ID 〜 WP710A10QBC-D (4 個) | 3 mm (T-1) | Kingbright。色 (赤・黄・緑・青)。 |
| 整流ダイオード (5 A) | S5A 〜 S5M (7 個) | SMC | Vishay。VRRM (50〜1000 V)。ピン1=K 2=A。 |
| ショットキー | SS510 | SMC | 面実装のショットキーバリアダイオード 100 V 5 A。ピン1=K 2=A。 |
| ブリッジダイオード (8 A、足つき) | GBU8A 〜 GBU8M (7 個) | GBU | Vishay。VRRM (50〜1000 V)。ピン1=+ 2=AC1 3=AC2 4=-。 |
| トランジスタ | BCX5616Q | SOT-89 | 中くらいの電力の NPN トランジスタ 80 V 1 A、hFE 100〜250。ピン1=B 2=C 3=E。 |
| トランジスタ | BCX5316Q | SOT-89 | 中くらいの電力の PNP トランジスタ −80 V −1 A、hFE 100〜250。ピン1=B 2=C 3=E。 |
| トランジスタ | 2N5550 | TO-92 | 高い電圧に耐える NPN トランジスタ 140 V 600 mA。ピン1=E 2=B 3=C。 |
| トランジスタ | 2N5401 | TO-92 | 高い電圧に耐える PNP トランジスタ −150 V −600 mA。ピン1=E 2=B 3=C。 |
| トランジスタ | MPSA42 | TO-92 | とても高い電圧に耐える NPN トランジスタ 300 V 500 mA。ピン1=E 2=B 3=C。 |
| トランジスタ | MPSA43 | TO-92 | とても高い電圧に耐える NPN トランジスタ 200 V 500 mA。ピン1=E 2=B 3=C。 |
| トランジスタ | 2N3055 | TO-3 | 金属の缶の大きいパワートランジスタ NPN 60 V 15 A。ピン1=B 2=E 3=C。 |
| トランジスタ | MJ2955 | TO-3 | 金属の缶の大きいパワートランジスタ PNP −60 V −15 A。ピン1=B 2=E 3=C。 |
| トランジスタ | MJE340 | TO-126-3 | 高い電圧に耐える NPN トランジスタ 300 V 0.5 A。ピン1=E 2=C 3=B。 |
| MOSFET | BS170P | TO-92 | N チャネル MOSFET 60 V 270 mA。ピン1=S 2=G 3=D。 |
| LED | TSAL6200 | LED | 赤外線の LED 5 mm TSAL6200。 |
| MOSFET | IRF530N | TO-220-3 | N チャネル パワーMOSFET 100 V 17 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRF640N | TO-220-3 | N チャネル パワーMOSFET 200 V 18 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRF3710 | TO-220-3 | N チャネル パワーMOSFET 100 V 57 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRF1404 | TO-220-3 | N チャネル パワーMOSFET 40 V 202 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRFB4110 | TO-220-3 | N チャネル パワーMOSFET 100 V 120 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRL540N | TO-220-3 | N チャネル パワーMOSFET 100 V 36 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRLZ34N | TO-220-3 | N チャネル パワーMOSFET 55 V 30 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRLB3034 | TO-220-3 | N チャネル パワーMOSFET 40 V 195 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRLB8743 | TO-220-3 | N チャネル パワーMOSFET 30 V 78 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRF740 | TO-220-3 | N チャネル パワーMOSFET 400 V 10 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRF840 | TO-220-3 | N チャネル パワーMOSFET 500 V 8 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRF5305 | TO-220-3 | P チャネル パワーMOSFET −55 V −31 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRF4905 | TO-220-3 | P チャネル パワーMOSFET −55 V −74 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRF9530N | TO-220-3 | P チャネル パワーMOSFET −100 V −14 A。ピン1=G 2=D 3=S。 |
| MOSFET | IRF9Z34N | TO-220-3 | P チャネル パワーMOSFET −55 V −19 A。ピン1=G 2=D 3=S。 |
| MOSFET | FQP30N06L | TO-220-3 | N チャネル パワーMOSFET 60 V 32 A、ロジックレベル。ピン1=G 2=D 3=S。 |
| MOSFET | FQP27P06 | TO-220-3 | P チャネル パワーMOSFET −60 V −27 A。ピン1=G 2=D 3=S。 |
| 超高速の整流ダイオード (3 A、足つき) | UF5400 〜 UF5408 (9 個) | DO-201AD | Vishay。VRRM (50〜1000 V)。 |
| ツェナーダイオード (5 W、足つき) | 1N5333B 〜 1N5388B (52 個) | リード (CASE 017AA) | onsemi。VZ (3.3〜200 V)。 |
| ショットキーバリアダイオード (1 A、足つき) | SB110 〜 SB160 (6 個) | DO-41 | Vishay。VRRM (10〜60 V)。 |
| ショットキーバリアダイオード (10 A、TO-220) | MBR1045 〜 MBR10100 (4 個) | TO-220AC | Vishay。VRRM (45〜100 V)。ピン1=K 2=A。 |
| ショットキー 2 個入り (10 A × 2、TO-220) | MBR2045CT 〜 MBR20100CT (4 個) | TO-220AB | onsemi。VRRM (45〜100 V)。ピン1=A1 2=K 3=A2。 |
| 超高速の整流ダイオード (1 A、足つき) | MUR110 〜 MUR160 (4 個) | DO-41 | onsemi。VRRM (100〜600 V)。 |
| 超高速の整流ダイオード (4 A、足つき) | MUR410 〜 MUR460 (5 個) | DO-201AD | onsemi。VRRM (100〜600 V)。 |
| 超高速の整流ダイオード (8 A、TO-220) | MUR810 〜 MUR860 (5 個) | TO-220AC | onsemi。VRRM (100〜600 V)。ピン1=K 3=A。 |
| 超高速の整流ダイオード 2 個入り (8 A × 2、TO-220) | MUR1620CT 〜 MUR1660CT (3 個) | TO-220AB | onsemi。VRRM (200〜600 V)。ピン1=A1 2=K 3=A2。 |
| ブリッジダイオード (25 A、放熱器にねじ止め) | 26MB20A 〜 26MB120A (6 個) | D-34 (28.5 mm 角) | Vishay。VRRM (200〜1200 V)。ピン1=+ 2=AC1 3=AC2 4=-。 |
| ブリッジダイオード (35 A、放熱器にねじ止め) | 36MB20A 〜 36MB120A (6 個) | D-34 (28.5 mm 角) | Vishay。VRRM (200〜1200 V)。ピン1=+ 2=AC1 3=AC2 4=-。 |
| 三端子レギュレータ (1.5 A、TO-220) | MC7808 〜 MC7824 (4 個) | TO-220 | onsemi。出力 (5〜24 V)。LM7805・LM7809・LM7812 も同じドラム。ピン1=IN 2=GND 3=OUT。 |
| 低消費の LDO (250 mA、面実装) | MCP1700T-1202E/TT 〜 MCP1700T-5002E/TT (6 個) | SOT-23 | Microchip。出力 (1.2〜5 V)。MCP1700-3302 も同じドラム。ピン1=GND 2=VOUT 3=VIN。 |
| 低消費の LDO (250 mA、足つき) | MCP1700-1202E/TO 〜 MCP1700-5002E/TO (7 個) | TO-92 | Microchip。出力 (1.2〜5 V)。ピン1=GND 2=VIN 3=VOUT。 |
| 低消費の LDO (250 mA、入力 13.2 V まで、足つき) | MCP1702-1202E/TO 〜 MCP1702-4002E/TO (7 個) | TO-92 | Microchip。出力 (1.2〜5 V)。MCP1702-3302E/TO・MCP1702-5002E/TO も同じドラム。ピン1=GND 2=VIN 3=VOUT。 |
| LDO レギュレータ (500 mA、EN つき) | TLV75512PDBVR 〜 TLV75533PDBVR (6 個) | SOT-23-5 | Texas Instruments。出力 (1.2〜3.3 V)。ピン1=IN 2=GND 3=EN 4=NC 5=OUT。 |

<!-- fitfam.rs: ここまで -->

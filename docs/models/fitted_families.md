# データシートごとに当てはめたシリーズの部品 (`part-lib/fitfam.rs`)

`cargo test --release -p part-lib write_fitted_families -- --ignored` が書く。読みは `crates/part-lib/fitfams/*.fam.json`。ずれは、読んだ点に対するモデルの差の最大 (電圧は mV、ほかは %)。「比べるだけ」の値 (当てはめに使わない) は入れていない。

## bzt52c

出典: Diodes Inc. BZT52C2V0〜BZT52C51 データシート (DS18004 Rev. 38-2, 2017-10)

| 部品 | ずれの最大 |
|---|---|
| BZT52C2V0 | VZ 0.0 %・ZZT 12.7 %・VF 0.0 mV |
| BZT52C2V4 | VZ 0.0 %・ZZT 6.0 %・VF 0.0 mV |
| BZT52C2V7 | VZ 0.0 %・ZZT 3.7 %・VF 0.0 mV |
| BZT52C3V0 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C3V3 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C3V6 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C3V9 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C4V3 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C4V7 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C5V1 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C5V6 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C6V2 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C6V8 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C7V5 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C8V2 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C9V1 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C10 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C11 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C12 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C13 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C15 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C16 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C18 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C20 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C22 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C24 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C27 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C30 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C33 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C36 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C39 | VZ 0.0 %・ZZT 0.0 %・ZZK 12.2 %・VF 0.0 mV |
| BZT52C43 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C47 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C51 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |

## rectifiers_s1

出典: Vishay S1A〜S1M データシート (Document Number 88711, Revision 07-May-2024)

| 部品 | ずれの最大 |
|---|---|
| S1A | VF 14.6 mV・CJ 14.7 % |
| S1B | VF 14.6 mV・CJ 14.7 % |
| S1D | VF 14.6 mV・CJ 14.7 % |
| S1G | VF 14.6 mV・CJ 14.7 % |
| S1J | VF 14.6 mV・CJ 14.7 % |
| S1K | VF 14.6 mV・CJ 14.7 % |
| S1M | VF 14.6 mV・CJ 14.7 % |

## rectifiers_us1

出典: Diodes Inc. US1A〜US1M データシート (DS16008 Rev. 11-2, 2014-12)

| 部品 | ずれの最大 |
|---|---|
| US1A | VF 43.9 mV・CJ 0.0 % |
| US1B | VF 43.9 mV・CJ 0.0 % |
| US1D | VF 43.9 mV・CJ 0.0 % |
| US1G | VF 37.9 mV・CJ 0.0 % |
| US1J | VF 21.0 mV・CJ 0.0 % |
| US1K | VF 21.0 mV・CJ 0.0 % |
| US1M | VF 21.0 mV・CJ 0.0 % |

## rectifiers_es1

出典: Vishay ES1A〜ES1D データシート (Document Number 88586, Revision 01-Apr-2020)

| 部品 | ずれの最大 |
|---|---|
| ES1A | VF 19.3 mV・CJ 17.1 % |
| ES1B | VF 19.3 mV・CJ 17.1 % |
| ES1C | VF 19.3 mV・CJ 17.1 % |
| ES1D | VF 19.3 mV・CJ 17.1 % |

## bridges_mbs

出典: Vishay MB2S・MB4S・MB6S データシート (Document Number 88661, Revision 31-Oct-2025)

| 部品 | ずれの最大 |
|---|---|
| MB2S | VF 1.6 mV・CJ 2.6 % |
| MB4S | VF 1.6 mV・CJ 2.6 % |
| MB6S | VF 1.6 mV・CJ 2.6 % |

## switching

出典: Diodes Inc. BAV16W / 1N4148W データシート (DS30086 Rev. 32-2, 2026-10)

| 部品 | ずれの最大 |
|---|---|
| 1N4148W | VF 9.1 mV・CJ 27.7 % |
| 1N4148WS | VF 4.3 mV・CJ 20.9 % |
| BAS16 | VF 6.4 mV・CJ 11.1 % |
| BAV99 | VF 5.5 mV・CJ 10.1 % |
| BAV70 | VF 4.5 mV・CJ 11.4 % |
| BAW56 | VF 1.8 mV・CJ 2.0 % |

## bas19

出典: onsemi BAS19L〜BAS21L データシート (BAS19LT1/D Rev. 22, 2026-09)

| 部品 | ずれの最大 |
|---|---|
| BAS19 | VF 2.9 mV・CJ 9.8 % |
| BAS20 | VF 2.9 mV・CJ 9.8 % |
| BAS21 | VF 2.9 mV・CJ 9.8 % |

## bc846

出典: onsemi BC846AL〜BC850CL データシート (BC846ALT1/D Rev. 21, 2026-09)

| 部品 | ずれの最大 |
|---|---|
| BC846A | hFE 1.8 %・VBE 3.9 mV・VBE(sat) 13.1 mV・VCE(sat) 11.8 mV・Cibo 3.1 %・Cobo 2.7 % |
| BC846B | hFE 3.5 %・VBE 29.9 mV・VBE(sat) 18.3 mV・VCE(sat) 15.5 mV・Cibo 2.4 %・Cobo 2.7 % |
| BC846C | hFE 5.3 %・VBE 22.8 mV・VBE(sat) 21.0 mV・VCE(sat) 11.0 mV・Cibo 3.1 %・Cobo 2.7 % |
| BC847A | hFE 1.8 %・VBE 3.9 mV・VBE(sat) 13.1 mV・VCE(sat) 11.8 mV・Cibo 3.1 %・Cobo 2.7 % |
| BC847B | hFE 3.0 %・VBE 8.2 mV・VBE(sat) 13.9 mV・VCE(sat) 12.6 mV・Cibo 3.1 %・Cobo 2.7 % |
| BC847C | hFE 5.3 %・VBE 22.8 mV・VBE(sat) 21.0 mV・VCE(sat) 11.0 mV・Cibo 3.1 %・Cobo 2.7 % |
| BC848A | hFE 1.8 %・VBE 3.9 mV・VBE(sat) 13.1 mV・VCE(sat) 11.8 mV・Cibo 3.1 %・Cobo 2.7 % |
| BC848B | hFE 3.0 %・VBE 8.2 mV・VBE(sat) 13.9 mV・VCE(sat) 12.6 mV・Cibo 3.1 %・Cobo 2.7 % |
| BC848C | hFE 5.3 %・VBE 22.8 mV・VBE(sat) 21.0 mV・VCE(sat) 11.0 mV・Cibo 3.1 %・Cobo 2.7 % |
| BC849B | hFE 3.0 %・VBE 8.2 mV・VBE(sat) 13.9 mV・VCE(sat) 12.6 mV・Cibo 3.1 %・Cobo 2.7 % |
| BC849C | hFE 5.3 %・VBE 22.8 mV・VBE(sat) 21.0 mV・VCE(sat) 11.0 mV・Cibo 3.1 %・Cobo 2.7 % |

## bc856

出典: onsemi BC856AL〜BC859CL データシート (BC856ALT1/D Rev. 18, 2026-11)

| 部品 | ずれの最大 |
|---|---|
| BC856A | hFE 5.3 %・VBE 28.7 mV・VBE(sat) 18.0 mV・VCE(sat) 26.2 mV・Cibo 3.0 %・Cobo 14.1 % |
| BC856B | hFE 5.2 %・VBE 28.6 mV・VBE(sat) 18.0 mV・VCE(sat) 26.2 mV・Cibo 3.0 %・Cobo 14.1 % |
| BC857A | hFE 11.4 %・VBE 6.6 mV・VBE(sat) 15.5 mV・VCE(sat) 8.5 mV・Cibo 0.4 %・Cobo 9.8 % |
| BC857B | hFE 9.8 %・VBE 6.8 mV・VBE(sat) 15.9 mV・VCE(sat) 9.2 mV・Cibo 0.4 %・Cobo 9.8 % |
| BC857C | hFE 10.0 %・VBE 6.7 mV・VBE(sat) 16.3 mV・VCE(sat) 8.7 mV・Cibo 0.4 %・Cobo 9.8 % |
| BC858A | hFE 11.4 %・VBE 6.6 mV・VBE(sat) 15.5 mV・VCE(sat) 8.5 mV・Cibo 0.4 %・Cobo 9.8 % |
| BC858B | hFE 9.8 %・VBE 6.8 mV・VBE(sat) 15.9 mV・VCE(sat) 9.2 mV・Cibo 0.4 %・Cobo 9.8 % |
| BC858C | hFE 10.0 %・VBE 6.7 mV・VBE(sat) 16.3 mV・VCE(sat) 8.7 mV・Cibo 0.4 %・Cobo 9.8 % |

## bc817

出典: onsemi BC817-16L・-25L・-40L データシート (BC817-16LT1/D Rev. 19, 2026-09)

| 部品 | ずれの最大 |
|---|---|
| BC817-16 | hFE 13.9 %・VBE 4.4 mV・VBE(sat) 15.3 mV・VCE(sat) 5.5 mV・Cibo 1.1 %・Cobo 9.3 % |
| BC817-25 | hFE 3.5 %・VBE 10.2 mV・VBE(sat) 14.7 mV・VCE(sat) 3.6 mV・Cibo 1.1 %・Cobo 9.3 % |
| BC817-40 | hFE 12.2 %・VBE 4.3 mV・VBE(sat) 19.0 mV・VCE(sat) 2.1 mV・Cibo 1.1 %・Cobo 9.3 % |

## bc807

出典: onsemi BC807-16L・-25L・-40L データシート (BC807-16LT1/D Rev. 18, 2026-11)

| 部品 | ずれの最大 |
|---|---|
| BC807-16 | hFE 2.2 %・VBE 3.9 mV・VBE(sat) 15.0 mV・VCE(sat) 2.7 mV・Cibo 1.5 %・Cobo 0.8 % |
| BC807-25 | hFE 4.9 %・VBE 8.3 mV・VBE(sat) 12.3 mV・VCE(sat) 3.8 mV・Cibo 2.0 %・Cobo 1.5 % |
| BC807-40 | hFE 2.5 %・VBE 2.5 mV・VBE(sat) 18.2 mV・VCE(sat) 3.5 mV・Cibo 2.5 %・Cobo 1.3 % |

## transistors

出典: onsemi MMBT2222AL データシート (MMBT2222LT1/D Rev. 13, 2026-09)

| 部品 | ずれの最大 |
|---|---|
| MMBT2222A | hFE 3.4 %・VBE 3.7 mV・VBE(sat) 21.9 mV・VCE(sat) 14.7 mV・Cibo 1.3 %・Cobo 4.4 % |
| MMBT2907A | hFE 5.2 %・VBE 7.5 mV・VBE(sat) 16.6 mV・VCE(sat) 31.7 mV・Cibo 0.8 %・Cobo 6.4 % |
| MMBT4401 | hFE 9.4 %・VBE 4.1 mV・VBE(sat) 16.7 mV・VCE(sat) 13.6 mV・Cibo 1.3 %・Cobo 7.8 % |
| MMBT4403 | hFE 3.1 %・VBE 2.6 mV・VBE(sat) 18.0 mV・VCE(sat) 6.0 mV・Cibo 0.9 %・Cobo 6.9 % |
| MMBT5550 | hFE 5.1 %・VBE 7.1 mV・VBE(sat) 8.8 mV・VCE(sat) 12.0 mV・Cibo 0.5 %・Cobo 2.1 % |
| MMBT5551 | hFE 5.1 %・VBE 7.1 mV・VBE(sat) 8.8 mV・VCE(sat) 12.0 mV・Cibo 0.5 %・Cobo 2.1 % |
| MMBT5401 | hFE 5.1 %・VBE 5.9 mV・VBE(sat) 12.1 mV・VCE(sat) 22.6 mV・Cibo 1.8 %・Cobo 6.7 % |
| MMBTA05 | hFE 5.6 %・VBE 5.8 mV・VBE(sat) 21.4 mV・VCE(sat) 13.6 mV・Cibo 0.5 %・Cobo 5.4 % |
| MMBTA06 | hFE 5.6 %・VBE 5.8 mV・VBE(sat) 21.4 mV・VCE(sat) 13.6 mV・Cibo 0.5 %・Cobo 5.4 % |
| MMBTA55 | hFE 15.5 %・VBE 4.3 mV・VBE(sat) 17.9 mV・VCE(sat) 4.6 mV・Cibo 0.8 %・Cobo 14.2 % |
| MMBTA56 | hFE 15.5 %・VBE 4.3 mV・VBE(sat) 17.9 mV・VCE(sat) 4.6 mV・Cibo 0.8 %・Cobo 14.2 % |
| MMBTA42 | hFE 0.4 %・VBE 8.9 mV・VBE(sat) 12.8 mV・VCE(sat) 31.1 mV・Cibo 0.8 %・Cobo 8.8 % |
| MMBTA43 | hFE 0.4 %・VBE 8.9 mV・VBE(sat) 12.8 mV・VCE(sat) 31.1 mV・Cibo 0.8 %・Cobo 8.8 % |

## mosfets

出典: onsemi 2N7002L データシート (2N7002L/D Rev. 11, 2024-06)

| 部品 | ずれの最大 |
|---|---|
| 2N7002 | ID 21.2 %・RDS(on) 23.5 %・Ciss 0.0 %・Crss 0.0 % |
| BSS123 | ID 3.0 %・RDS(on) 2.3 %・Ciss 0.0 %・Crss 0.0 %・VSD 4.7 mV |
| BSS84 | ID 1.9 %・RDS(on) 1.5 %・Ciss 0.0 %・Crss 0.0 %・VSD 134.4 mV |
| SI2302CDS | ID 4.9 %・RDS(on) 2.5 %・Ciss 0.0 %・Crss 0.0 %・VSD 23.1 mV |
| DMG2302UK | ID 10.2 %・RDS(on) 0.8 %・Ciss 0.0 %・Crss 0.0 %・VSD 24.0 mV |
| DMG2305UX | ID 8.2 %・RDS(on) 3.1 %・Ciss 0.0 %・Crss 0.0 %・VSD 24.8 mV |
| AO3407A | VGS(th) 0.0 mV・RDS(on) 0.0 %・Ciss 0.0 %・Crss 0.0 %・VSD 0.5 mV |
| AO3415A | VGS(th) 0.0 mV・RDS(on) 0.8 %・Ciss 0.0 %・Crss 0.0 % |

## bzt52cs

出典: Diodes Inc. BZT52C2V0S〜BZT52C39S データシート (DS30093 Rev. 20-2, 2017-02)

| 部品 | ずれの最大 |
|---|---|
| BZT52C2V0S | VZ 0.0 %・ZZT 12.7 %・VF 0.0 mV |
| BZT52C2V4S | VZ 0.0 %・ZZT 6.0 %・VF 0.0 mV |
| BZT52C2V7S | VZ 0.0 %・ZZT 3.7 %・VF 0.0 mV |
| BZT52C3V0S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C3V3S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C3V6S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C3V9S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C4V3S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C4V7S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C5V1S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C5V6S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C6V2S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C6V8S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C7V5S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C8V2S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C9V1S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C10S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C11S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C12S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C13S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C15S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C16S | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C18S | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C20S | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C22S | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C24S | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C27S | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C30S | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C33S | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C36S | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZT52C39S | VZ 0.0 %・ZZT 0.0 %・ZZK 12.2 %・VF 0.0 mV |

## bzx84c

出典: onsemi BZX84C シリーズ データシート (BZX84C2V4LT1/D)

| 部品 | ずれの最大 |
|---|---|
| BZX84C2V4 | VZ 0.0 %・ZZT 6.0 %・VF 0.0 mV |
| BZX84C2V7 | VZ 0.0 %・ZZT 3.7 %・VF 0.0 mV |
| BZX84C3V0 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C3V3 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C3V6 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C3V9 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C4V3 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C4V7 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C5V1 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C5V6 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C6V2 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C6V8 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C7V5 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C8V2 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C9V1 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C10 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C11 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C12 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C13 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C15 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C16 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZX84C18 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZX84C20 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZX84C22 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZX84C24 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZX84C27 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZX84C30 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZX84C33 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX84C36 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZX84C39 | VZ 0.0 %・ZZT 0.0 %・ZZK 12.2 %・VF 0.0 mV |
| BZX84C43 | VZ 0.0 %・ZZT 0.0 %・ZZK 26.1 %・VF 0.0 mV |
| BZX84C47 | VZ 0.0 %・ZZT 0.0 %・ZZK 47.4 %・VF 0.0 mV |
| BZX84C51 | VZ 0.0 %・ZZT 0.0 %・ZZK 48.2 %・VF 0.0 mV |
| BZX84C56 | VZ 0.0 %・ZZT 0.0 %・ZZK 58.3 %・VF 0.0 mV |
| BZX84C62 | VZ 0.0 %・ZZT 0.0 %・ZZK 62.9 %・VF 0.0 mV |
| BZX84C68 | VZ 0.0 %・ZZT 0.0 %・ZZK 75.3 %・VF 0.0 mV |
| BZX84C75 | VZ 0.0 %・ZZT 0.0 %・ZZK 78.6 %・VF 0.0 mV |

## smf

出典: Vishay SMF5V0A〜SMF58A データシート (Document Number 85881, Rev. 2.4, 04-Jul-2023)

| 部品 | ずれの最大 |
|---|---|
| SMF5V0A | VBR 0.6 mV・VC 0.0 mV |
| SMF6V0A | VBR 1.4 mV・VC 0.0 mV |
| SMF6V5A | VBR 1.7 mV・VC 0.0 mV |
| SMF7V0A | VBR 2.1 mV・VC 0.0 mV |
| SMF7V5A | VBR 0.2 mV・VC 0.0 mV |
| SMF8V0A | VBR 0.3 mV・VC 0.0 mV |
| SMF8V5A | VBR 0.3 mV・VC 0.0 mV |
| SMF9V0A | VBR 0.3 mV・VC 0.0 mV |
| SMF10A | VBR 0.4 mV・VC 0.0 mV |
| SMF11A | VBR 0.4 mV・VC 0.0 mV |
| SMF12A | VBR 0.5 mV・VC 0.0 mV |
| SMF13A | VBR 0.6 mV・VC 0.0 mV |
| SMF14A | VBR 0.7 mV・VC 0.0 mV |
| SMF15A | VBR 0.7 mV・VC 0.0 mV |
| SMF16A | VBR 0.8 mV・VC 0.0 mV |
| SMF17A | VBR 1.0 mV・VC 0.0 mV |
| SMF18A | VBR 1.1 mV・VC 0.0 mV |
| SMF20A | VBR 1.3 mV・VC 0.0 mV |
| SMF22A | VBR 1.6 mV・VC 0.0 mV |
| SMF24A | VBR 1.9 mV・VC 0.0 mV |
| SMF26A | VBR 2.2 mV・VC 0.0 mV |
| SMF28A | VBR 2.6 mV・VC 0.0 mV |
| SMF30A | VBR 3.0 mV・VC 0.0 mV |
| SMF33A | VBR 3.5 mV・VC 0.0 mV |
| SMF36A | VBR 4.3 mV・VC 0.0 mV |
| SMF40A | VBR 5.2 mV・VC 0.0 mV |
| SMF43A | VBR 6.0 mV・VC 0.0 mV |
| SMF45A | VBR 6.6 mV・VC 0.0 mV |
| SMF48A | VBR 7.5 mV・VC 0.0 mV |
| SMF51A | VBR 8.7 mV・VC 0.0 mV |
| SMF54A | VBR 10.2 mV・VC 0.0 mV |
| SMF58A | VBR 12.0 mV・VC 0.0 mV |

## b5x0c

出典: Diodes Inc. B520C〜B560C データシート (DS13012 Rev. 19-2, 2026-10)

| 部品 | ずれの最大 |
|---|---|
| B520C | VF 26.0 mV・CJ 4.0 % |
| B530C | VF 26.0 mV・CJ 4.0 % |
| B540C | VF 26.0 mV・CJ 4.0 % |
| B550C | VF 36.4 mV・CJ 4.2 % |
| B560C | VF 36.4 mV・CJ 4.2 % |

## schottky_small

出典: Diodes Inc. 1N5819HW データシート (DS30217 Rev. 23-2, 2026-10)

| 部品 | ずれの最大 |
|---|---|
| 1N5819HW | VF 16.7 mV・CJ 7.7 % |
| BAT54S | VF 6.9 mV・CJ 5.7 % |
| BAT54C | VF 6.9 mV・CJ 5.7 % |
| BAT54A | VF 6.9 mV・CJ 5.7 % |
| BAS40 | VF 9.4 mV・CJ 5.0 % |
| BAS70 | VF 63.9 mV・CJ 5.1 % |

## rectifiers_rs1

出典: Diodes Inc. RS1A/B〜RS1M/B データシート (DS15002 Rev. 15-2, 2019-02)

| 部品 | ずれの最大 |
|---|---|
| RS1A | VF 57.6 mV・CJ 0.0 % |
| RS1B | VF 57.6 mV・CJ 0.0 % |
| RS1D | VF 57.6 mV・CJ 0.0 % |
| RS1G | VF 57.6 mV・CJ 0.0 % |
| RS1J | VF 57.6 mV・CJ 0.0 % |
| RS1K | VF 57.6 mV・CJ 0.0 % |
| RS1M | VF 57.6 mV・CJ 0.0 % |

## rectifiers_s2

出典: Diodes Inc. S2A/A〜S2M/A データシート (DS16004 Rev. 14-2, 2010-09)

| 部品 | ずれの最大 |
|---|---|
| S2A | VF 4.6 mV・CJ 0.0 % |
| S2B | VF 4.6 mV・CJ 0.0 % |
| S2D | VF 4.6 mV・CJ 0.0 % |
| S2G | VF 4.6 mV・CJ 0.0 % |
| S2J | VF 4.6 mV・CJ 0.0 % |
| S2K | VF 4.6 mV・CJ 0.0 % |
| S2M | VF 4.6 mV・CJ 0.0 % |

## bridge_mb10s

出典: Diodes Inc. MB10S データシート (DS39045 Rev. 3-2, 2017-03)

| 部品 | ずれの最大 |
|---|---|
| MB10S | VF 1.2 mV・CJ 4.8 % |

## bcp56

出典: onsemi BCP56 シリーズ データシート (BCP56T1/D Rev. 16, 2024-08)

| 部品 | ずれの最大 |
|---|---|
| BCP56 | hFE 12.8 %・VBE 8.8 mV・VBE(sat) 22.8 mV・VCE(sat) 8.3 mV・Cibo 1.0 %・Cobo 1.9 % |
| BCP56-10 | hFE 12.8 %・VBE 8.8 mV・VBE(sat) 22.8 mV・VCE(sat) 8.3 mV・Cibo 1.0 %・Cobo 1.9 % |
| BCP56-16 | hFE 12.8 %・VBE 8.8 mV・VBE(sat) 22.8 mV・VCE(sat) 8.3 mV・Cibo 1.0 %・Cobo 1.9 % |

## bcp53

出典: onsemi BCP53 シリーズ データシート (BCP53T1/D Rev. 15, 2025-11)

| 部品 | ずれの最大 |
|---|---|
| BCP53 | hFE 4.2 %・VBE 16.7 mV・VBE(sat) 18.2 mV・VCE(sat) 27.0 mV・Cibo 1.1 %・Cobo 9.1 % |
| BCP53-10 | hFE 2.3 %・VBE 17.5 mV・VBE(sat) 18.0 mV・VCE(sat) 27.8 mV・Cibo 1.1 %・Cobo 6.3 % |
| BCP53-16 | hFE 3.4 %・VBE 12.1 mV・VBE(sat) 29.9 mV・VCE(sat) 28.4 mV・Cibo 1.2 %・Cobo 7.3 % |

## ss8050

出典: onsemi SS8050 データシート (SS8050/D Rev. 2, 2022-02)

| 部品 | ずれの最大 |
|---|---|
| SS8050 | hFE 4.5 %・VBE 2.7 mV・VBE(sat) 25.2 mV・VCE(sat) 11.8 mV・Cobo 2.0 % |
| SS8550 | hFE 8.9 %・VBE 11.6 mV・VBE(sat) 17.2 mV・VCE(sat) 20.4 mV・Cobo 0.0 % |

## mosfets2

出典: Alpha & Omega AO3402 データシート (Rev. 6.1, 2023-12)

| 部品 | ずれの最大 |
|---|---|
| AO3402 | VGS(th) 0.0 mV・RDS(on) 1.8 %・Ciss 0.0 %・Crss 0.0 %・VSD 12.0 mV |
| AO3414 | VGS(th) 0.0 mV・RDS(on) 0.6 %・Ciss 0.0 %・Crss 0.0 %・VSD 16.4 mV |
| AO3416 | VGS(th) 0.0 mV・RDS(on) 0.9 %・Ciss 0.0 %・Crss 0.0 %・VSD 4.3 mV |
| DMG2301L | ID 4.3 %・RDS(on) 3.3 %・Ciss 0.0 %・Crss 0.0 %・VSD 28.7 mV |

## led_0603

出典: Kingbright APT1608EC データシート (DSAD0924 Rev V.18A, 02/19/2022)

| 部品 | ずれの最大 |
|---|---|
| APT1608EC | VF 39.0 mV・CJ 0.0 % |
| APT1608SURCK | VF 36.2 mV・CJ 0.0 % |
| APT1608SECK | VF 33.5 mV・CJ 0.0 % |
| APT1608SYCK | VF 28.9 mV・CJ 0.0 % |
| APT1608SGC | VF 9.4 mV・CJ 0.0 % |
| APT1608CGCK | VF 24.2 mV・CJ 0.0 % |
| APT1608ZGC | VF 125.7 mV・CJ 0.0 % |
| APT1608QBC-D | VF 62.1 mV |

## led_0805

出典: Kingbright APT2012EC データシート (DSAD0943 Rev V.13A, 09/08/2021)

| 部品 | ずれの最大 |
|---|---|
| APT2012EC | VF 42.9 mV・CJ 0.0 % |
| APT2012SURCK | VF 30.0 mV |
| APT2012SECK | VF 33.4 mV |
| APT2012SYCK | VF 28.9 mV |
| APT2012CGCK | VF 24.1 mV |
| APT2012QBC-D | VF 59.0 mV |

## s3

出典: Diodes Inc. S3A/B〜S3M/B データシート (DS16005 Rev. 18-2, 2014-03)

| 部品 | ずれの最大 |
|---|---|
| S3A | VF 12.9 mV・CJ 0.0 % |
| S3B | VF 12.9 mV・CJ 0.0 % |
| S3D | VF 12.9 mV・CJ 0.0 % |
| S3G | VF 12.9 mV・CJ 0.0 % |
| S3J | VF 12.9 mV・CJ 0.0 % |
| S3K | VF 12.9 mV・CJ 0.0 % |
| S3M | VF 12.9 mV・CJ 0.0 % |

## s1mfl

出典: onsemi S1AFL〜S1MFL データシート (S1MFL/D Rev. 8, 2025-04)

| 部品 | ずれの最大 |
|---|---|
| S1AFL | VF 6.8 mV・CJ 3.9 % |
| S1BFL | VF 6.8 mV・CJ 3.9 % |
| S1DFL | VF 6.8 mV・CJ 3.9 % |
| S1GFL | VF 6.8 mV・CJ 3.9 % |
| S1JFL | VF 6.8 mV・CJ 3.9 % |
| S1MFL | VF 6.8 mV・CJ 3.9 % |

## bas40

出典: onsemi BAS40-04LT1G データシート (BAS40-04LT1/D Rev. 15, 2026-09)

| 部品 | ずれの最大 |
|---|---|
| BAS40-04 | VF 9.4 mV・CJ 5.0 % |
| BAS40-06 | VF 9.4 mV・CJ 5.0 % |

## bridge_abs10a

出典: Diodes Inc. ABS10A データシート (DS39083 Rev. 2-2, 2017-03)

| 部品 | ずれの最大 |
|---|---|
| ABS10A | VF 15.3 mV・CJ 0.7 % |

## mm3z

出典: onsemi MM3ZxxxT1G シリーズ データシート (MM3Z2V4T1/D Rev. 15, 2026-02)

| 部品 | ずれの最大 |
|---|---|
| MM3Z2V4 | VZ 0.0 %・ZZT 6.0 %・ZZK 44.2 %・VF 0.0 mV |
| MM3Z2V7 | VZ 0.0 %・ZZT 3.7 %・ZZK 41.9 %・VF 0.0 mV |
| MM3Z3V0 | VZ 0.0 %・ZZT 0.1 %・ZZK 38.2 %・VF 0.0 mV |
| MM3Z3V3 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM3Z3V6 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM3Z3V9 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM3Z4V3 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM3Z4V7 | VZ 0.0 %・ZZT 0.0 %・ZZK 9.4 %・VF 0.0 mV |
| MM3Z5V1 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z5V6 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z6V2 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z6V8 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM3Z7V5 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM3Z8V2 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM3Z9V1 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM3Z10V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z11V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z12V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z13V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z15V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z16V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z18V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z20V | VZ 0.0 %・ZZT 0.0 %・ZZK 68.6 %・VF 0.0 mV |
| MM3Z22V | VZ 0.0 %・ZZT 0.0 %・ZZK 68.6 %・VF 0.0 mV |
| MM3Z24V | VZ 0.0 %・ZZT 0.0 %・ZZK 165.5 %・VF 0.0 mV |
| MM3Z27V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z30V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z33V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z36V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM3Z39V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z43V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM3Z47V | VZ 0.0 %・ZZT 0.0 %・ZZK 10.6 %・VF 0.0 mV |
| MM3Z51V | VZ 0.0 %・ZZT 0.0 %・ZZK 18.6 %・VF 0.0 mV |
| MM3Z56V | VZ 0.0 %・ZZT 0.0 %・ZZK 34.6 %・VF 0.0 mV |
| MM3Z62V | VZ 0.0 %・ZZT 0.0 %・ZZK 46.6 %・VF 0.0 mV |
| MM3Z68V | VZ 0.0 %・ZZT 0.0 %・ZZK 66.6 %・VF 0.0 mV |
| MM3Z75V | VZ 0.0 %・ZZT 0.0 %・ZZK 78.6 %・VF 0.0 mV |

## mm5z

出典: onsemi MM5ZxxxT1G シリーズ データシート (MM5Z2V4T1/D Rev. 19, 2025-04)

| 部品 | ずれの最大 |
|---|---|
| MM5Z2V4 | VZ 0.0 %・ZZT 6.0 %・VF 0.0 mV |
| MM5Z2V7 | VZ 0.0 %・ZZT 3.7 %・VF 0.0 mV |
| MM5Z3V0 | VZ 0.0 %・ZZT 0.1 %・VF 0.0 mV |
| MM5Z3V3 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z3V6 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z3V9 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z4V3 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z4V7 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z5V1 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z5V6 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM5Z6V2 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z6V8 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z7V5 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z8V2 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z9V1 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z10V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z11V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z12V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM5Z13V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM5Z15V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM5Z16V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM5Z18V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| MM5Z20V | VZ 0.0 %・ZZT 0.0 %・ZZK 5.5 %・VF 0.0 mV |
| MM5Z22V | VZ 0.0 %・ZZT 0.0 %・ZZK 5.5 %・VF 0.0 mV |
| MM5Z24V | VZ 0.0 %・ZZT 0.0 %・ZZK 50.4 %・VF 0.0 mV |
| MM5Z27V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z30V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z33V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z36V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z39V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z43V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z47V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z51V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z56V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z62V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z68V | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| MM5Z75V | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |

## esd

出典: Bourns CDSOD323-TxxC シリーズ データシート (表は 2 ページにわたる Electrical & Thermal Characteristics)

| 部品 | ずれの最大 |
|---|---|
| CDSOD323-T03 | VBR 0.7 mV・VC 0.0 mV |
| CDSOD323-T05 | VBR 0.6 mV・VC 0.0 mV |
| CDSOD323-T08 | VBR 0.5 mV・VC 0.0 mV |
| CDSOD323-T12 | VBR 1.2 mV・VC 0.0 mV |
| CDSOD323-T15 | VBR 1.3 mV・VC 0.0 mV |
| CDSOD323-T18 | VBR 2.8 mV・VC 0.0 mV |
| CDSOD323-T24 | VBR 4.3 mV・VC 0.0 mV |

## esd_bi

出典: Bourns CDSOD323-TxxC シリーズ データシート (表は 2 ページにわたる Electrical & Thermal Characteristics)

| 部品 | ずれの最大 |
|---|---|
| CDSOD323-T03C | VBR 0.7 mV・VC 0.0 mV |
| CDSOD323-T05C | VBR 0.6 mV・VC 0.0 mV |
| CDSOD323-T08C | VBR 0.5 mV・VC 0.0 mV |
| CDSOD323-T12C | VBR 1.2 mV・VC 0.0 mV |
| CDSOD323-T15C | VBR 1.3 mV・VC 0.0 mV |
| CDSOD323-T18C | VBR 2.8 mV・VC 0.0 mV |
| CDSOD323-T24C | VBR 4.3 mV・VC 0.0 mV |

## sm712

出典: Bourns CDSOT23-SM712 データシート

| 部品 | ずれの最大 |
|---|---|
| CDSOT23-SM712 | VBR 0.6 mV・VC 0.0 mV |
| CDSOT23-T24CAN | VBR 1.5 mV・VC 0.0 mV |

## mmbta92

出典: onsemi MMBTA92L・MMBTA93L データシート (MMBTA92LT1/D Rev. 13, 2026-11)

| 部品 | ずれの最大 |
|---|---|
| MMBTA92 | hFE 1.7 %・VBE 13.5 mV・VBE(sat) 14.4 mV・VCE(sat) 11.4 mV・Cibo 0.5 %・Cobo 20.3 % |
| MMBTA93 | hFE 1.7 %・VBE 13.5 mV・VBE(sat) 14.4 mV・VCE(sat) 11.4 mV・Cibo 0.5 %・Cobo 20.3 % |

## ss9012

出典: onsemi (Fairchild) SS9012 データシート (Rev. A4, 2002-11)

| 部品 | ずれの最大 |
|---|---|
| SS9012 | hFE 6.5 %・VBE 0.6 mV・VBE(sat) 14.4 mV・VCE(sat) 4.1 mV |
| SS9014 | hFE 1.0 %・VBE 1.0 mV・VBE(sat) 28.4 mV・VCE(sat) 4.1 mV・Cobo 0.0 % |
| SS9018 | hFE 9.2 %・VBE(sat) 19.9 mV・VCE(sat) 15.0 mV・Cobo 0.4 % |

## ams1117

出典: Advanced Monolithic Systems AMS1117 データシートの ELECTRICAL CHARACTERISTICS。25 °C

| 部品 | ずれの最大 |
|---|---|
| AMS1117-1.5 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| AMS1117-1.8 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| AMS1117-2.5 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| AMS1117-2.85 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

## ncp1117

出典: onsemi NCP1117 データシート (NCP1117/D Rev. 31, 2021-08) の ELECTRICAL CHARACTERISTICS。25 °C

| 部品 | ずれの最大 |
|---|---|
| NCP1117ST15 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| NCP1117ST18 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| NCP1117ST20 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| NCP1117ST25 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| NCP1117ST33 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| NCP1117ST50 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| NCP1117ST12 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

## ap2112

出典: Diodes Inc. AP2112 データシート (DS39724 Rev. 2-2, 2017-06)。25 °C

| 部品 | ずれの最大 |
|---|---|
| AP2112K-1.2 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| AP2112K-1.8 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| AP2112K-2.5 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| AP2112K-2.6 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| AP2112K-3.3 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

## mc78l

出典: onsemi MC78L00A シリーズ データシート (MC78L00A/D Rev. 21, 2025-07)。25 °C

| 部品 | ずれの最大 |
|---|---|
| MC78L05 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC78L08 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC78L09 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC78L12 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC78L15 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC78L18 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC78L24 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

## mc78l_sot89

出典: onsemi MC78L00A シリーズ データシート (MC78L00A/D Rev. 21, 2025-07)。25 °C

| 部品 | ずれの最大 |
|---|---|
| MC78L05ACH | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

## mc78m

出典: onsemi MC78M00 シリーズ データシート (MC78M00/D Rev. 29, 2021-11)。25 °C

| 部品 | ずれの最大 |
|---|---|
| MC78M05 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC78M08 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC78M09 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC78M12 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC78M15 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC78M18 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

## ld1117v

出典: STMicroelectronics LD1117 データシート (DocID2572 Rev 38, 2025-01) の電気的特性の表。25 °C

| 部品 | ずれの最大 |
|---|---|
| LD1117V18 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| LD1117V33 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| LD1117V50 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

## ld1117s

出典: STMicroelectronics LD1117 データシート (DocID2572 Rev 38, 2025-01) の電気的特性の表。25 °C

| 部品 | ずれの最大 |
|---|---|
| LD1117S18 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| LD1117S25 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| LD1117S33 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| LD1117S50 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

## bzx55c

出典: Vishay BZX55-Series データシート (Document Number 85604, Rev. 2.0, 2024-11)

| 部品 | ずれの最大 |
|---|---|
| BZX55C2V4 | VZ 0.0 %・ZZT 24.0 %・VF 0.0 mV |
| BZX55C2V7 | VZ 0.0 %・ZZT 30.9 %・VF 0.0 mV |
| BZX55C3V0 | VZ 0.0 %・ZZT 29.1 %・VF 0.0 mV |
| BZX55C3V3 | VZ 0.0 %・ZZT 25.9 %・VF 0.0 mV |
| BZX55C3V6 | VZ 0.0 %・ZZT 16.9 %・VF 0.0 mV |
| BZX55C3V9 | VZ 0.0 %・ZZT 7.9 %・VF 0.0 mV |
| BZX55C4V3 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C4V7 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C5V1 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C5V6 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C6V2 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C6V8 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C7V5 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C8V2 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C9V1 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZX55C10 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZX55C11 | VZ 0.0 %・ZZT 0.0 %・ZZK 15.4 %・VF 0.0 mV |
| BZX55C12 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZX55C13 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.7 %・VF 0.0 mV |
| BZX55C15 | VZ 0.0 %・ZZT 0.0 %・ZZK 18.9 %・VF 0.0 mV |
| BZX55C16 | VZ 0.0 %・ZZT 0.0 %・ZZK 6.3 %・VF 0.0 mV |
| BZX55C18 | VZ 0.0 %・ZZT 0.0 %・ZZK 35.7 %・VF 0.0 mV |
| BZX55C20 | VZ 0.0 %・ZZT 0.0 %・ZZK 16.3 %・VF 0.0 mV |
| BZX55C22 | VZ 0.0 %・ZZT 0.0 %・ZZK 16.3 %・VF 0.0 mV |
| BZX55C24 | VZ 0.0 %・ZZT 0.0 %・ZZK 73.1 %・VF 0.0 mV |
| BZX55C27 | VZ 0.0 %・ZZT 0.0 %・ZZK 73.1 %・VF 0.0 mV |
| BZX55C30 | VZ 0.0 %・ZZT 0.0 %・ZZK 73.1 %・VF 0.0 mV |
| BZX55C33 | VZ 0.0 %・ZZT 0.0 %・ZZK 73.1 %・VF 0.0 mV |
| BZX55C36 | VZ 0.0 %・ZZT 0.0 %・ZZK 73.1 %・VF 0.0 mV |
| BZX55C39 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C43 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C47 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C51 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C56 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C62 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZX55C68 | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| BZX55C75 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |

## sb5x0

出典: Vishay SB520〜SB560 データシート (Document Number 88721, 19-Oct-09)

| 部品 | ずれの最大 |
|---|---|
| SB520 | VF 10.6 mV・CJ 2.4 % |
| SB530 | VF 10.6 mV・CJ 2.4 % |
| SB540 | VF 10.6 mV・CJ 2.4 % |
| SB550 | VF 58.3 mV・CJ 2.9 % |
| SB560 | VF 58.3 mV・CJ 2.9 % |

## tip31

出典: onsemi TIP31A〜TIP32C データシート (TIP31A/D Rev. 17, 2024-06)

| 部品 | ずれの最大 |
|---|---|
| TIP31A | hFE 4.5 %・VBE 13.4 mV・VBE(sat) 8.0 mV・VCE(sat) 23.7 mV・Cibo 0.4 %・Cobo 1.0 % |
| TIP31B | hFE 4.5 %・VBE 13.4 mV・VBE(sat) 8.0 mV・VCE(sat) 23.7 mV・Cibo 0.4 %・Cobo 1.0 % |
| TIP31C | hFE 4.5 %・VBE 13.4 mV・VBE(sat) 8.0 mV・VCE(sat) 23.7 mV・Cibo 0.4 %・Cobo 1.0 % |

## tip32

出典: onsemi TIP31A〜TIP32C データシート (TIP31A/D Rev. 17, 2024-06)

| 部品 | ずれの最大 |
|---|---|
| TIP32A | hFE 4.5 %・VBE 13.4 mV・VBE(sat) 8.0 mV・VCE(sat) 23.7 mV・Cibo 0.4 %・Cobo 1.0 % |
| TIP32B | hFE 4.5 %・VBE 13.4 mV・VBE(sat) 8.0 mV・VCE(sat) 23.7 mV・Cibo 0.4 %・Cobo 1.0 % |
| TIP32C | hFE 4.5 %・VBE 13.4 mV・VBE(sat) 8.0 mV・VCE(sat) 23.7 mV・Cibo 0.4 %・Cobo 1.0 % |

## tip41

出典: onsemi TIP41B〜TIP42C データシート (TIP41A/D Rev. 12, 2024-06)

| 部品 | ずれの最大 |
|---|---|
| TIP41B | hFE 14.4 %・VBE 7.7 mV・VBE(sat) 12.1 mV・VCE(sat) 32.6 mV・Cibo 0.4 %・Cobo 0.4 % |
| TIP41C | hFE 14.4 %・VBE 7.7 mV・VBE(sat) 12.1 mV・VCE(sat) 32.6 mV・Cibo 0.4 %・Cobo 0.4 % |

## tip42

出典: onsemi TIP41B〜TIP42C データシート (TIP41A/D Rev. 12, 2024-06)

| 部品 | ずれの最大 |
|---|---|
| TIP42A | hFE 14.4 %・VBE 7.7 mV・VBE(sat) 12.1 mV・VCE(sat) 32.6 mV・Cibo 0.4 %・Cobo 0.4 % |
| TIP42C | hFE 14.4 %・VBE 7.7 mV・VBE(sat) 12.1 mV・VCE(sat) 32.6 mV・Cibo 0.4 %・Cobo 0.4 % |

## led_3mm

出典: Kingbright WP710A10ID データシート (DSAL0505 Rev V.12A, 08/11/2023)

| 部品 | ずれの最大 |
|---|---|
| WP710A10ID | VF 33.9 mV・CJ 0.0 % |
| WP710A10SYD | VF 31.4 mV・CJ 0.0 % |
| WP710A10SGD | VF 13.2 mV・CJ 0.0 % |
| WP710A10QBC-D | VF 52.7 mV |

## s5

出典: Vishay S5A〜S5M データシート (Document Number 88931, Revision 21-May-2024)

| 部品 | ずれの最大 |
|---|---|
| S5A | VF 2.0 mV・CJ 1.0 % |
| S5B | VF 2.0 mV・CJ 1.0 % |
| S5D | VF 2.0 mV・CJ 1.0 % |
| S5G | VF 2.0 mV・CJ 1.0 % |
| S5J | VF 2.0 mV・CJ 1.0 % |
| S5K | VF 2.0 mV・CJ 1.0 % |
| S5M | VF 2.0 mV・CJ 1.0 % |

## ss510

出典: Rectron SS510 データシート (REV O, 2016-08)

| 部品 | ずれの最大 |
|---|---|
| SS510 | VF 26.4 mV・CJ 23.1 % |

## gbu8

出典: Vishay GBU8A〜GBU8M データシート (Document Number 88616, Revision 10-Jul-2020)

| 部品 | ずれの最大 |
|---|---|
| GBU8A | VF 24.1 mV・CJ 0.8 % |
| GBU8B | VF 24.1 mV・CJ 0.8 % |
| GBU8D | VF 24.1 mV・CJ 0.8 % |
| GBU8G | VF 24.1 mV・CJ 0.8 % |
| GBU8J | VF 24.1 mV・CJ 0.8 % |
| GBU8K | VF 24.1 mV・CJ 0.8 % |
| GBU8M | VF 24.1 mV・CJ 0.8 % |

## bcx5x

出典: Diodes Inc. BCX5616Q データシート (DS37024 Rev. 4-2, 2026-03)

| 部品 | ずれの最大 |
|---|---|
| BCX5616Q | hFE 5.4 %・VBE 4.6 mV・VBE(sat) 17.8 mV・VCE(sat) 6.3 mV・Cibo 0.5 %・Cobo 2.4 % |
| BCX5316Q | hFE 2.3 %・VBE 7.1 mV・VBE(sat) 17.6 mV・VCE(sat) 6.9 mV・Cibo 0.9 %・Cobo 7.2 % |

## th_bjt

出典: onsemi (Fairchild) 2N5550 データシート (Rev. 1.4, 2015-02)

| 部品 | ずれの最大 |
|---|---|
| 2N5550 | hFE 4.3 %・VBE 3.9 mV・VBE(sat) 5.4 mV・VCE(sat) 5.1 mV・Cibo 0.3 %・Cobo 1.9 % |
| 2N5401 | hFE 17.2 %・VBE 22.8 mV・VBE(sat) 29.0 mV・VCE(sat) 3.7 mV・Cobo 0.6 % |
| MPSA42 | hFE 2.5 %・VBE 12.7 mV・VBE(sat) 5.7 mV・VCE(sat) 14.4 mV・Cibo 0.4 %・Cobo 8.9 % |
| MPSA43 | hFE 2.5 %・VBE 12.7 mV・VBE(sat) 5.7 mV・VCE(sat) 14.4 mV・Cibo 0.4 %・Cobo 8.9 % |
| 2N3055 | hFE 16.6 %・VBE 7.5 mV・VBE(sat) 11.5 mV・VCE(sat) 8.5 mV |
| MJ2955 | hFE 2.0 %・VBE 17.5 mV・VBE(sat) 39.6 mV・VCE(sat) 44.1 mV |
| MJE340 | hFE 1.4 %・VBE 5.0 mV・VBE(sat) 2.6 mV・VCE(sat) 4.8 mV |

## bs170

出典: Diodes Inc. BS170P データシート (DS37978 Rev. 1-2, 2015-05)

| 部品 | ずれの最大 |
|---|---|
| BS170P | VGS(th) 0.0 mV・RDS(on) 0.0 %・Ciss 0.0 %・Crss 0.0 % |

## ir_led

出典: Vishay TSAL6200 データシート (Document Number 81010, Rev. 2.4, 2014-03)

| 部品 | ずれの最大 |
|---|---|
| TSAL6200 | VF 3.7 mV・CJ 0.0 % |

## mosfets_to220

出典: Infineon IRF530NPbF データシート (Rev. 2.1, 2026-07-17)

| 部品 | ずれの最大 |
|---|---|
| IRF530N | ID 3.9 %・RDS(on) 0.0 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.5 %・VSD 1.5 mV |
| IRF640N | ID 8.5 %・RDS(on) 0.0 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.6 %・VSD 2.6 mV |
| IRF3710 | ID 2.6 %・RDS(on) 0.0 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.9 %・VSD 2.2 mV |
| IRF1404 | ID 10.4 %・RDS(on) 4.2 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.4 %・VSD 5.6 mV |
| IRFB4110 | ID 0.0 %・RDS(on) 0.0 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.5 %・VSD 8.5 mV |
| IRL540N | ID 14.3 %・RDS(on) 7.2 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.5 %・VSD 2.1 mV |
| IRLZ34N | ID 6.8 %・RDS(on) 2.7 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.4 %・VSD 0.3 mV |
| IRLB3034 | ID 4.3 %・RDS(on) 9.1 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.1 %・VSD 6.3 mV |
| IRLB8743 | ID 16.4 %・RDS(on) 4.1 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.1 %・VSD 1.4 mV |
| IRF740 | ID 2.1 %・RDS(on) 3.3 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.5 %・VSD 6.3 mV |
| IRF840 | ID 4.5 %・RDS(on) 0.4 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.8 %・VSD 0.3 mV |
| IRF5305 | ID 2.7 %・RDS(on) 4.3 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.5 %・VSD 0.2 mV |
| IRF4905 | ID 3.9 %・RDS(on) 2.1 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.3 %・VSD 2.4 mV |
| IRF9530N | ID 2.3 %・RDS(on) 0.9 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.5 %・VSD 5.9 mV |
| IRF9Z34N | ID 5.2 %・RDS(on) 3.1 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.5 %・VSD 4.2 mV |
| FQP30N06L | ID 9.3 %・RDS(on) 8.8 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.1 %・VSD 0.0 mV |
| FQP27P06 | ID 6.2 %・RDS(on) 0.0 %・Ciss 0.0 %・Crss 0.0 %・RDS(on) の温度 0.0 %・VSD 90.1 mV |

## uf540x

出典: Vishay UF5400〜UF5408 データシート (Document Number 88756, Revision 31-Mar-2022)

| 部品 | ずれの最大 |
|---|---|
| UF5400 | VF 7.5 mV・CJ 0.5 % |
| UF5401 | VF 7.5 mV・CJ 0.5 % |
| UF5402 | VF 7.5 mV・CJ 0.5 % |
| UF5403 | VF 7.5 mV・CJ 0.5 % |
| UF5404 | VF 7.5 mV・CJ 0.5 % |
| UF5405 | VF 31.1 mV・CJ 1.0 % |
| UF5406 | VF 31.1 mV・CJ 1.0 % |
| UF5407 | VF 31.1 mV・CJ 1.0 % |
| UF5408 | VF 31.1 mV・CJ 1.0 % |

## 1n53xxb

出典: onsemi 1N53 Series データシート (1N5333B/D Rev. 19, 2024-07)

| 部品 | ずれの最大 |
|---|---|
| 1N5333B | VZ 0.0 %・ZZT 53.7 %・ZZK 27.7 %・VF 0.0 mV |
| 1N5334B | VZ 0.0 %・ZZT 39.8 %・ZZK 38.5 %・VF 0.0 mV |
| 1N5335B | VZ 0.0 %・ZZT 20.5 %・ZZK 38.3 %・VF 0.0 mV |
| 1N5336B | VZ 0.0 %・ZZT 16.3 %・ZZK 39.2 %・VF 0.0 mV |
| 1N5337B | VZ 0.0 %・ZZT 5.9 %・ZZK 27.5 %・VF 0.0 mV |
| 1N5338B | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| 1N5339B | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| 1N5340B | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| 1N5341B | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| 1N5342B | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| 1N5343B | VZ 0.0 %・ZZT 0.0 %・ZZK 12.1 %・VF 0.0 mV |
| 1N5344B | VZ 0.0 %・ZZT 0.0 %・ZZK 0.0 %・VF 0.0 mV |
| 1N5345B | VZ 0.0 %・ZZT 0.0 %・ZZK 3.2 %・VF 0.0 mV |
| 1N5346B | VZ 0.0 %・ZZT 0.0 %・ZZK 37.6 %・VF 0.0 mV |
| 1N5347B | VZ 0.0 %・ZZT 0.0 %・ZZK 37.6 %・VF 0.0 mV |
| 1N5348B | VZ 0.0 %・ZZT 0.0 %・ZZK 87.6 %・VF 0.0 mV |
| 1N5349B | VZ 0.0 %・ZZT 0.0 %・ZZK 50.2 %・VF 0.0 mV |
| 1N5350B | VZ 0.0 %・ZZT 0.0 %・ZZK 87.8 %・VF 0.0 mV |
| 1N5351B | VZ 0.0 %・ZZT 0.0 %・ZZK 150.4 %・VF 0.0 mV |
| 1N5352B | VZ 0.0 %・ZZT 0.0 %・ZZK 88.0 %・VF 0.0 mV |
| 1N5353B | VZ 0.0 %・ZZT 0.0 %・ZZK 88.0 %・VF 0.0 mV |
| 1N5354B | VZ 0.0 %・ZZT 0.0 %・ZZK 75.5 %・VF 0.0 mV |
| 1N5355B | VZ 0.0 %・ZZT 0.0 %・ZZK 63.0 %・VF 0.0 mV |
| 1N5356B | VZ 0.0 %・ZZT 0.0 %・ZZK 106.4 %・VF 0.0 mV |
| 1N5357B | VZ 0.0 %・ZZT 0.0 %・ZZK 106.4 %・VF 0.0 mV |
| 1N5358B | VZ 0.0 %・ZZT 0.0 %・ZZK 92.3 %・VF 0.0 mV |
| 1N5359B | VZ 0.0 %・ZZT 0.0 %・ZZK 44.2 %・VF 0.0 mV |
| 1N5360B | VZ 0.0 %・ZZT 0.0 %・ZZK 53.8 %・VF 0.0 mV |
| 1N5361B | VZ 0.0 %・ZZT 0.0 %・ZZK 82.7 %・VF 0.0 mV |
| 1N5362B | VZ 0.0 %・ZZT 0.0 %・ZZK 107.1 %・VF 0.0 mV |
| 1N5363B | VZ 0.0 %・ZZT 0.0 %・ZZK 111.1 %・VF 0.0 mV |
| 1N5364B | VZ 0.0 %・ZZT 0.0 %・ZZK 150.3 %・VF 0.0 mV |
| 1N5365B | VZ 0.0 %・ZZT 0.0 %・ZZK 94.9 %・VF 0.0 mV |
| 1N5366B | VZ 0.0 %・ZZT 0.0 %・ZZK 136.3 %・VF 0.0 mV |
| 1N5367B | VZ 0.0 %・ZZT 0.0 %・ZZK 206.2 %・VF 0.0 mV |
| 1N5368B | VZ 0.0 %・ZZT 0.0 %・ZZK 190.4 %・VF 0.0 mV |
| 1N5369B | VZ 0.0 %・ZZT 0.0 %・ZZK 186.9 %・VF 0.0 mV |
| 1N5370B | VZ 0.0 %・ZZT 0.0 %・ZZK 145.7 %・VF 0.0 mV |
| 1N5371B | VZ 0.0 %・ZZT 0.0 %・ZZK 125.2 %・VF 0.0 mV |
| 1N5372B | VZ 0.0 %・ZZT 0.0 %・ZZK 107.0 %・VF 0.0 mV |
| 1N5373B | VZ 0.0 %・ZZT 0.0 %・ZZK 73.6 %・VF 0.0 mV |
| 1N5374B | VZ 0.0 %・ZZT 0.0 %・ZZK 43.2 %・VF 0.0 mV |
| 1N5375B | VZ 0.0 %・ZZT 0.0 %・ZZK 34.2 %・VF 0.0 mV |
| 1N5377B | VZ 0.0 %・ZZT 0.0 %・ZZK 46.9 %・VF 0.0 mV |
| 1N5378B | VZ 0.0 %・ZZT 0.0 %・ZZK 34.1 %・VF 0.0 mV |
| 1N5380B | VZ 0.0 %・ZZT 0.0 %・ZZK 47.3 %・VF 0.0 mV |
| 1N5381B | VZ 0.0 %・ZZT 0.0 %・ZZK 51.5 %・VF 0.0 mV |
| 1N5383B | VZ 0.0 %・ZZT 0.0 %・ZZK 75.7 %・VF 0.0 mV |
| 1N5384B | VZ 0.0 %・ZZT 0.0 %・ZZK 69.4 %・VF 0.0 mV |
| 1N5386B | VZ 0.0 %・ZZT 0.0 %・ZZK 22.7 %・VF 0.0 mV |
| 1N5387B | VZ 0.0 %・ZZT 0.0 %・ZZK 21.5 %・VF 0.0 mV |
| 1N5388B | VZ 0.0 %・ZZT 0.0 %・ZZK 29.6 %・VF 0.0 mV |

## sb1x0

出典: Vishay SB110〜SB160 データシート (Document Number 88715, Revision 05-May-17)

| 部品 | ずれの最大 |
|---|---|
| SB110 | VF 15.9 mV・CJ 4.6 % |
| SB120 | VF 15.9 mV・CJ 4.6 % |
| SB130 | VF 15.9 mV・CJ 4.6 % |
| SB140 | VF 15.9 mV・CJ 4.6 % |
| SB150 | VF 15.4 mV・CJ 2.0 % |
| SB160 | VF 15.4 mV・CJ 2.0 % |

## mbr10

出典: Vishay MBR10xx データシート (Document Number 88669, Revision 01-Apr-2026)

| 部品 | ずれの最大 |
|---|---|
| MBR1045 | VF 27.4 mV・CJ 6.3 % |
| MBR1060 | VF 24.8 mV・CJ 8.5 % |
| MBR1090 | VF 42.3 mV・CJ 19.1 % |
| MBR10100 | VF 42.3 mV・CJ 19.1 % |

## mbr20ct

出典: onsemi MBR2045CT データシート (MBR2045CT/D Rev. 13, 2020-07)

| 部品 | ずれの最大 |
|---|---|
| MBR2045CT | VF 27.8 mV・CJ 3.6 % |
| MBR2080CT | VF 38.7 mV |
| MBR2090CT | VF 38.7 mV |
| MBR20100CT | VF 38.7 mV |

## mur1

出典: onsemi MUR120 シリーズ データシート (MUR120/D Rev. 13, 2025-09)

| 部品 | ずれの最大 |
|---|---|
| MUR110 | VF 7.4 mV・CJ 5.4 % |
| MUR120 | VF 7.4 mV・CJ 5.4 % |
| MUR140 | VF 11.0 mV・CJ 8.2 % |
| MUR160 | VF 11.0 mV・CJ 8.2 % |

## mur4

出典: onsemi MUR420 シリーズ データシート (MUR420/D Rev. 17, 2025-10)

| 部品 | ずれの最大 |
|---|---|
| MUR410 | VF 2.4 mV・CJ 2.2 % |
| MUR415 | VF 2.4 mV・CJ 2.2 % |
| MUR420 | VF 2.4 mV・CJ 2.2 % |
| MUR440 | VF 7.0 mV・CJ 6.7 % |
| MUR460 | VF 7.0 mV・CJ 6.7 % |

## mur8

出典: onsemi MUR820 シリーズ データシート (MUR820/D Rev. 14, 2025-01)

| 部品 | ずれの最大 |
|---|---|
| MUR810 | VF 3.7 mV・CJ 3.0 % |
| MUR815 | VF 3.7 mV・CJ 3.0 % |
| MUR820 | VF 3.7 mV・CJ 3.0 % |
| MUR840 | VF 47.2 mV・CJ 3.0 % |
| MUR860 | VF 80.4 mV・CJ 3.0 % |

## mur16ct

出典: onsemi MUR1620CT シリーズ データシート (MUR1620CT/D Rev. 9, 2025-01)

| 部品 | ずれの最大 |
|---|---|
| MUR1620CT | VF 2.7 mV・CJ 0.6 % |
| MUR1640CT | VF 50.0 mV・CJ 0.6 % |
| MUR1660CT | VF 87.9 mV・CJ 0.6 % |

## bridge_26mb

出典: Vishay VS-MB シリーズ データシート (Document Number 93563, Revision 15-Jan-2019)

| 部品 | ずれの最大 |
|---|---|
| 26MB20A | VF 6.9 mV |
| 26MB40A | VF 6.9 mV |
| 26MB60A | VF 6.9 mV |
| 26MB80A | VF 6.9 mV |
| 26MB100A | VF 6.9 mV |
| 26MB120A | VF 6.9 mV |

## bridge_36mb

出典: Vishay VS-MB シリーズ データシート (Document Number 93563, Revision 15-Jan-2019)

| 部品 | ずれの最大 |
|---|---|
| 36MB20A | VF 24.8 mV |
| 36MB40A | VF 24.8 mV |
| 36MB60A | VF 24.8 mV |
| 36MB80A | VF 24.8 mV |
| 36MB100A | VF 24.8 mV |
| 36MB120A | VF 24.8 mV |

## mc78xx

出典: onsemi MC7800 シリーズ データシート (MC7800/D Rev. 29, 2021-11) の MC78xxC の表。25 °C

| 部品 | ずれの最大 |
|---|---|
| MC7808 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC7815 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC7818 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MC7824 | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

## mcp1700

出典: Microchip MCP1700 データシート (DS20001826E, 2018)

| 部品 | ずれの最大 |
|---|---|
| MCP1700T-1202E/TT | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1700T-1802E/TT | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1700T-2502E/TT | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1700T-2802E/TT | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1700T-3002E/TT | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1700T-5002E/TT | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

## mcp1700_to92

出典: Microchip MCP1700 データシート (DS20001826E, 2018)

| 部品 | ずれの最大 |
|---|---|
| MCP1700-1202E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1700-1802E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1700-2502E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1700-2802E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1700-3002E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1700-3302E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1700-5002E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

## mcp1702_to92

出典: Microchip MCP1702 データシート (DS22008E, 2010)

| 部品 | ずれの最大 |
|---|---|
| MCP1702-1202E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1702-1502E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1702-1802E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1702-2502E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1702-2802E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1702-3002E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| MCP1702-4002E/TO | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

## tlv755p

出典: TI TLV755P データシート (SBVS320D, 2024-09)。25 °C

| 部品 | ずれの最大 |
|---|---|
| TLV75512PDBVR | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| TLV75518PDBVR | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| TLV75525PDBVR | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| TLV75528PDBVR | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| TLV75530PDBVR | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |
| TLV75533PDBVR | 表の代表値そのもの (`sim-core/tests_fitfam.rs` が確かめる) |

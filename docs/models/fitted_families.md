# データシートごとに当てはめたシリーズの部品 (`part-lib/fitfam.rs`)

`cargo test --release -p part-lib write_fitted_families -- --ignored` が書く。読みは `crates/part-lib/fitfams/*.fam.json`。ずれは、読んだ点に対するモデルの差の最大 (電圧は mV、ほかは %)。「比べるだけ」の値 (当てはめに使わない) は入れていない。

## bzt52c

出典: Diodes Inc. BZT52C2V0〜BZT52C51 データシート (DS18004 Rev. 38-2, 2017-10)

| 部品 | ずれの最大 |
|---|---|
| BZT52C2V0 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C2V4 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
| BZT52C2V7 | VZ 0.0 %・ZZT 0.0 %・VF 0.0 mV |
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

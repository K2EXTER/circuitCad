# 同梱のモータードライバのモデルとデータシートの比べ

`crates/cli/tests/integration/motor_models.rs` が作る表(`cargo test -p cli --test integration -- --ignored write_motor_model_report`)。方針は `docs/model-policy.md`、モデルを作るのは `ccad fit`(`kind: hbridge`、読みは `crates/part-lib/fits/` にある)。

- モデルの値は、ブリッジ A を正転 (OUT1 = H、OUT2 = L) にして、OUT1 から GND へ・電源から OUT2 へ電流を流し、circuitCad の動作点で測ったスイッチの電圧降下と電源の電流。
- TB6612FNG の表は上と下の飽和電圧の和 Vsat(U+L) だけなので、上と下を別々に測って足す。待機の電流は表の最大値 (モデルはそれに合わせた)。
- 合格の幅は ±5 %。
- 真理値表・スリープ・低電圧の停止・電流のチョッピング (DRV8833) は `crates/sim-core/src/tests_parts_power.rs` が過渡解析で確かめる。

## DRV8833

データシート: TI DRV8833 データシート SLVSAR1E (2015-07 改訂) の 7.5 節の表 (TA = 25 °C の typ) と表 2・表 3

| 項目 | 条件 | データシート | モデル | 差 |
|---|---|---|---|---|
| 上側のオン抵抗 RDS(ON) | VM = 5 V、IO = 500 mA (表 7.5) | 200 mΩ | 200 mΩ | +0.0 % |
| 下側のオン抵抗 RDS(ON) | VM = 5 V、IO = 500 mA (表 7.5) | 160 mΩ | 160 mΩ | +0.0 % |
| 動作中の電源電流 IVM | VM = 5 V、入力 0 V (表 7.5) | 1.700 mA | 1.700 mA | -0.0 % |
| スリープの電源電流 IVMQ | VM = 5 V、nSLEEP = 0 V (表 7.5) | 1.600 µA | 1.601 µA | +0.1 % |

## L298N

データシート: ST L298 データシート DS0218 Rev 5 の表 5 (VS = 42 V、VSS = 5 V、Tj = 25 °C の typ) と表 3

| 項目 | 条件 | データシート | モデル | 差 |
|---|---|---|---|---|
| 上側の飽和電圧 VCEsat(H) | IL = 1 A (表 5) | 1.350 V | 1.351 V | +0.1 % |
| 上側の飽和電圧 VCEsat(H) | IL = 2 A (表 5) | 2.000 V | 2.002 V | +0.1 % |
| 下側の飽和電圧 VCEsat(L) | IL = 1 A (表 5) | 1.200 V | 1.201 V | +0.1 % |
| 下側の飽和電圧 VCEsat(L) | IL = 2 A (表 5) | 1.700 V | 1.702 V | +0.1 % |
| VS の電流 IS | Ven = H、Vi = L (表 5) | 13.0 mA | 13.0 mA | +0.0 % |
| VSS の電流 ISS | Ven = H、Vi = L (表 5) | 24.0 mA | 24.0 mA | -0.0 % |

## TB6612FNG

データシート: 東芝 TB6612FNG データシート (2026-05-13 版) の電気的特性の表 (Ta = 25 °C、Vcc = 3 V、VM = 5 V の typ) と H-SW の制御の表

| 項目 | 条件 | データシート | モデル | 差 |
|---|---|---|---|---|
| 出力の飽和電圧 Vsat(U+L) | VM = 5 V、IO = 1 A (電気的特性) | 0.500 V | 0.500 V | +0.0 % |
| 出力の飽和電圧 Vsat(U+L) | VM = 5 V、IO = 0.3 A (電気的特性) | 0.150 V | 0.150 V | +0.0 % |
| Vcc の電流 ICC | Vcc = 3 V、STBY = Vcc (電気的特性) | 1.100 mA | 1.095 mA | -0.5 % |
| 待機の VM の電流 IM(STB) | VM = 5 V、STBY = 0 V (最大) | 1.000 µA | 1.001 µA | +0.1 % |

# 同梱のトライアックとフォトトライアックカプラのモデルとデータシートの比べ

`crates/cli/tests/integration/triac_models.rs` が作る表(`cargo test -p cli --test integration -- --ignored write_triac_model_report`)。方針は `docs/model-policy.md`、モデルを作るのは `ccad fit`(`kind: triac`、読みは `crates/part-lib/fits/` にある)。

- モデルの値は、ゲートに 20 mA (MOC3021M は LED に 20 mA) 流して点けたまま、MT2 から MT1 へ電流を流して circuitCad の動作点で測った電圧。
- 合格の幅は ±5 %。図と表で値の違うものは、図に合わせ、表の値は比べるだけ。
- 点く・消える (トリガー・保持電流・交流のゼロで消える) は `crates/sim-core/src/tests_parts_power.rs` が過渡解析で確かめる。

## BT136-600E

データシート: WeEn BT136-600E データシート (2018-03-14) の表 6 (Tj = 25 °C の typ) と図 10

| 項目 | 条件・図や表 | データシート | モデル | 差 |
|---|---|---|---|---|
| オンの電圧 VT | IT = 5 A (表 6) | 1.400 V | 1.406 V | +0.4 % |
| オンの電圧 VT | IT = 2 A (図 10 の 25 °C max から) | 1.220 V | 1.223 V | +0.2 % |
| ゲートトリガ電圧 VGT | IG = IGT 2.5 mA (表 6) | 0.700 V | 0.700 V | +0.1 % |

## MOC3021M

データシート: onsemi MOC3010M〜MOC3023M データシート MOC3023M/D の電気的特性の表 (TA = 25 °C の typ) と図 2・図 3

| 項目 | 条件・図や表 | データシート | モデル | 差 |
|---|---|---|---|---|
| オンの電圧 VTM | ITM = 100 mA (表) | 1.800 V | 1.801 V | +0.1 % |
| オンの電圧 VTM | ITM = 600 mA (図 3) | 2.940 V | 2.942 V | +0.1 % |
| LED の順電圧 VF | IF = 1 mA (図 2) | 1.070 V | 1.071 V | +0.1 % |
| LED の順電圧 VF | IF = 10 mA (図 2) | 1.200 V | 1.201 V | +0.1 % |
| LED の順電圧 VF (比べるだけ) | IF = 10 mA (表の typ) | 1.150 V | 1.201 V | +4.4 % |
| LED の順電圧 VF | IF = 100 mA (図 2) | 1.590 V | 1.591 V | +0.1 % |

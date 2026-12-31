# avr-sim (本物の AVR の命令、W5 (b)、2026-11-26)

`crates/avr-sim`: simavr (GPL-3.0-or-later) を入れて、arduino-cli・avr-gcc がビルドしたプログラムを ATmega328P の本物の命令で動かす。試作のタブでの使い方は `docs/code-notes/app/proto/sketch.md` の「本物のマイコンの命令で動かす」。

## クレートの中身

- **`simavr/`**: simavr の `sim/` (gdb・ELF・DWARF・コマンドの本体・USB を除く) と、ATmega328 のコア (`cores/sim_mega328.c`・`sim_megax8.*`・`sim_core_declare.h`・`cores/avr/iom328p.h`) と ATmega2560 のコア (`sim_mega2560.*`・`cores/avr/iom2560.h`・`iomxx0_1.h`、W5 ③)。
  - `COPYING` と、写した版の `VERSION` も入れてある。
  - 写すのは `python tools/vendor_simavr.py <simavr を clone したフォルダ>`。MSVC 向けの書き換え (下の表) もこれが当てる。手で直さない。
  - simavr の不具合の直しも、このスクリプトの `FIXES` が当てる (上流で直ったら消す。合わなくなったら止まる)。
    - ADC の変換時間 (2026-11-26): `current_prescale` が `uint8_t` だった。Arduino の分周 128 × 2 = 256 が 0 にあふれ、変換の終わりが標本と同時 (16 µs) になっていた。しかも終わりは標本の遅れの 11 倍あと、という数え方だった。
    - 直しでは、`current_prescale` に ADC の 1 クロック (CPU のクロック数) を持たせる。標本は 2 クロック (1 回目は 14) あと、終わりは 11 クロックあと。合わせて 13 クロック・1 回目 25 クロックで、データシートどおり (104 µs・200 µs)。上流に報告した: https://github.com/buserror/simavr/issues/609 (2026-11-26)。
- **`shim/`**: MSVC のときだけ使う代わりのヘッダ。
  - `msvc_first.h`: `/FI` で全部の前に読ませる。`__attribute__`・`__sync_synchronize`・`strsep` の宣言。
  - `gcc_first.h`: GCC・Clang (Linux・macOS) で `-include` で全部の前に読ませる。写しの可変長の配列は MSVC の `_alloca` に書き換えてあるので、`alloca` に読み替えるだけ (2026-11-26 に CI の Linux・macOS がこれで落ちていた)。
  - `unistd.h`・`sys/time.h`・`strings.h`。
- **`c/`**:
  - Makefile が作るはずの `sim_core_config.h`・`sim_core_decl.h` (コアは mega328 と mega2560)。
  - gdb の代わり `gdb_stub.c`。
  - MSVC だけで使う `posix_shim.c` (`strsep`・`clock_gettime`)。
  - Rust への窓口 `glue.c` (`ccavr_*`)。
- **`glue.c` の中身**:
  - 作るとき (`ccavr_new`):
    - ポート A〜L (I を除く 11 個) の 88 本のピンの変化を、記録に入れる通知を付ける (`on_pin`。チップに無いポートは IRQ が無いので飛ばす)。`ccavr_ports` も 11 個のポートの PORT・DDR・PIN を返す。
    - UART0 の出力の通知を付ける (`on_byte`)。
    - UART の「コンソールに出す」と「待つ間 usleep」を切る。
    - `avr->sleep` を何もしない関数にする (SLEEP 命令で実時間を待たない)。
  - ピンの変化の記録: simavr はタイマーの比較出力を、値に `AVR_IOPORT_OUTPUT` (0x100) を足して知らせる。これを `timer` の印にして、値は下の 8 ビットで読む。
  - 回路からの入力: `ccavr_set_pin` で入れる。自分で上げた入力は、記録に入れない (`driving`)。
- **`src/lib.rs`**:
  - `read_elf`: ELF32 の読み込み用のセグメントを、置く番地へ。0x810000 からは EEPROM、0x800000 からの RAM は捨てる。
  - `Avr`: `run_to`・`ports`・`set_pin`・`set_adc`・`send`・`take_events`・`take_serial`・`stopped`。
  - `Board::send_text`: シリアルモニタの文を待ち行列に入れ、1 ms ごとに 8 バイト (`BYTES_PER_STEP`) ずつチップに渡す (simavr の UART は 64 バイトしか持たない)。
  - `BoardDef` (ボード: チップの名前・クロック・電源と、Arduino のピン番号 → ポートとビットの表・A0 の番号): `NANO` (D0〜D13・A0〜A7。A6・A7 は ADC だけ) と `MEGA` (D0〜D53・A0〜A15。表は Arduino の pins_arduino.h の mega のとおり)、`UNO` (2026-12-06。チップは Nano と同じ ATmega328P で D0〜D13・A0〜A5)。
  - `Board::advance(t, volts)` (`Board::new(&NANO か &MEGA, image)`):
    1. 入力のピンに、回路の電圧 (電源の半分より上で High) を入れる。A0〜A7 は ADC にも入れる。
    2. `t` まで回す。
    3. 出力のピンは、終わりの値 `PinOut::Out` か、100 Hz 以上で続いて切り替わっていれば (20 Hz 以上でも、短いほうの幅が 5 ms より短い細いパルスなら: サーボの 50 Hz・0.5〜2.4 ms は 1 ms の刻みでは取りこぼす。`NARROW_S`) 最後の 1 周期の `PinOut::Pwm { duty, hz }` を返す (`Edges`: ピンごとの最後の立ち上がり・立ち下がり)。
    4. タイマーが握るピンは、タイマーの変化だけで数える。simavr はポートへの書き込みも、そのピンに知らせてくるため。
    5. 入力は `Input`、ポートのビットが 1 の入力は `Pullup`。
- **試験** (`tests/nano.rs`): `tests/firmware/check.c` を avr-gcc でビルドした `check.elf` を入れてある。試験に avr-gcc は要らない。作り直すのは `build.sh`。
  - ELF とその EEPROM の読み。
  - D13 の反転、D2 → D11 の追従、A0 → D12、D9 のタイマーの PWM (25 %)、D4 のプルアップ。
  - シリアルの `ee=42` と `a0=409`、受けた文字を送り返す。60 文字の行 (`Board::send_text`) もそのまま返る。
  - `adc_time.elf` (`adc_time.c`): ADC の変換時間が 200 µs (1 回目)・104 µs (2 回目から)。
  - `mega.elf` (`mega.c`、ATmega2560): Mega のピン番号で、D13 (PB7) の反転・D2 (PE4) → D22 (PA0)・A8 (ADC8、MUX5) → D53 (PB0)・D11 (OC1A) の PWM・シリアル。
  - `servo.elf` (`servo.ino`、Arduino の Servo 1.3.0 を arduino-cli で入れてビルド。試験 `tests/servo.rs`): D9 に 20 ms ごと、0° で 544 µs・90° で 1472 µs・180° で 2400 µs のパルス (タイマー 1 の割り込みでポートに書く)。回路には 50 Hz のパルスのまま渡る。
  - `libs.elf` (`libs.ino`、arduino-cli で `arduino-cli compile -b arduino:avr:nano --output-dir …` してできた ELF を写した。試験は `tests/libs.rs`): Arduino の AVR のコアに付いてくるライブラリ。EEPROM (書いて読む)・SPI (MISO の 5 V を 0xFF で読む)・Wire (相手のいないアドレスに 2 = アドレスに応答なし。止まらない)・SoftwareSerial (D7 に 9600 bps で "soft"。ピンの変化を試験が読み解く)・`attachInterrupt` (D2 を 2 回押して 2)・`tone(8, 1000)` (D8 が 1 kHz の PWM として出る)・`millis`。
- **SPI** (W5 ⑤、2026-11-26): simavr の SPI はバイトだけを動かし、ピン (SCK・MOSI) は動かさない。相手がいないと、送ったバイトが SPDR に残る (MISO と MOSI をつないだのと同じ)。glue は、マスターが 1 バイト送り終えたとき (`SPI_IRQ_OUTPUT`) に、MISO のピン (328 は PB4、2560 は PB3) のレベルを 8 ビット分 (0xFF か 0x00) として返す (`SPI_IRQ_INPUT`)。回路の側に SPI の部品のモデルは無いので、それ以上は読めない。SCK・MOSI のピンが回路の中で動かないのも残り (D13 の LED が SPI の間に点かない)。
- **I²C の相手の部品** (W5 ⑤、2026-11-26、`c/i2c_parts.c`): simavr の TWI は、バスの出来事を通知で出す (START とアドレスの 8 ビット・書いた 1 バイト・読む 1 バイト・STOP)。相手は、その通知の中で入力の IRQ に答えを返す (アドレスと書いたバイトには ACK、読むときはそのバイト)。答えなければ NACK になる。相手は Sensirion の **SHT3x** (ほかに下の EEPROM) (温湿度センサー、アドレス 0x44 / 0x45):
  - コマンド (データシート SHT3x-DIS の 4.3〜4.12): 単発の測定 0x2400・0x240B・0x2416 (測り終わりは typ の 12.5・4.5・2.5 ms のあと。それより前に読むアドレスには ACK しない)、クロックストレッチの 0x2C06・0x2C0D・0x2C10 (すぐ読める。本物は SCL を止めて待たせる)、周期の測定 0x20xx〜0x27xx と ART 0x2B32、取り出し 0xE000、止める 0x3093、ソフトリセット 0x30A2、ヒーター 0x306D / 0x3066 (温度を 3 ℃ 上げる)、ステータス 0xF32D (電源を入れたあとは 0x0010) と消す 0x3041、シリアル番号 0x3780 / 0x3682。
  - 結果は温度・CRC・湿度・CRC の 6 バイト (CRC-8、多項式 0x31、初めの値 0xFF)。T = −45 + 175·S/65535、RH = 100·S/65535。読んだ結果は消える (読み途中で止めても)。
  - ステータスのビット 6〜9: 古いデータシートでは予約だが、Sensirion の Arduino のドライバ (`SensirionI2cSht3x::blockingReadMeasurement`) は周期の測定でこれが 0 でなくなるのを待つ。周期の結果が取り出せるときはビット 6 を立てる。このドライバの 2 つの例 (周期・単発) が読めるのを確かめた (ライブラリは BSD なので、ELF はリポジトリに入れていない)。
  - Rust の窓口: `Avr::add_sht3x(addr)` と `set_sht3x(addr, present, temp_c, rh)` (`present` が false なら何にも答えない: 電源が無い・バスにいない)。1 つのチップに 8 個まで。
  - 試験: `tests/sht3x.rs` (`firmware/sht3x.ino` → `sht3x.elf`、Wire だけで読む。早すぎる読みは 0 バイト、ステータス 0x10、温度と湿度、居ない・アドレス違い・電源なしは「no sensor」)。
- **ATtiny85** (W5 ③、2026-11-26): simavr の `sim_tiny85.c`・`sim_tinyx5.*`・`iotn85.h` を写した (`vendor_simavr.py` の `CORES`)。ボードの表 `TINY85` (内蔵の 8 MHz・5 V、ピン 0〜5 = PB0〜PB5)。
- **I²C の EEPROM** (2026-12-31、`c/i2c_parts.c` の `eeprom_t`): 24 シリーズ。アドレスは 256 バイトまで 1 バイト、それより大きいと 2 バイト。データはページの中で折り返し、STOP で書いて 5 ms 応答しない。WP が High なら受け取るだけで書かない (すぐ次に答える)。24LC02B は 0x50〜0x57 の全部に答える (`any`)。Rust は `add_eeprom`・`set_eeprom`・`eeprom` (中身と書いた回数)。アプリは `breadboard/live.rs` の `I2cKind` (モデルの名前 `EEPROM_24LC256` などから) で SHT31 と同じ道を通し、中身は `Breadboard.eeproms` に残して次に電源を入れたときに渡す。試験 `tests/eeprom.rs` (`firmware/eeprom.ino`)。
- **I²C のレジスタの部品** (2026-12-31、`c/i2c_chips.c`): MCP4725・ADS1115・MCP23017・DS1307・DS3231。どれも「番地を書いてから読み書き」の形なので、1 つの `chip_t` に状態を持たせ、部品ごとの書く・読む・時間の関数だけ分けた。Rust は `add_chip`・`set_chip` (足が見る電圧や High/Low)・`chip_out` (足にすること)・`chip_mem` (電源なしで残るもの)。並びは `avr_sim::Chip` の説明。
  - 回路とのつなぎは `app/breadboard/live.rs` の `I2cSensor::sees` と `act`: 1 ms ごとに足の電圧を渡し、変わったときだけモデル (`I2C_MCP23017` など) の電圧源 `Vp…` と抵抗 `Rp…` を書き換える。部品を足すときは、C の `kind`・`Chip`・`I2cKind::of` と `pins` と `address`・モデルの 4 か所。
- **センサーと PWM** (2026-12-31、`c/i2c_sensors.c`): INA219・INA226・LM75B・BH1750・BME280・PCA9685。`i2c_chips.c` の既定の枝から `sensors_*` を呼ぶ。語のレジスタは `w16`、番地で並ぶものは `r8`。
  - BME280 は、決めた補正の係数で、データシートの式 (浮動小数) の逆を二分探索で解き、生の数を作る。スケッチは整数の式 (4.2.3) で戻せる (`sensors.ino`)。係数の湿度の分はよくある値を置いた。
  - 見るもの: 温度は「周りの温度」、湿度はつまみ (`power.rs`。BME280 があるときも出る)、気圧は 1013.25 hPa、明るさはピン LUX の電圧 (1 V = 1000 lx)、INA は IN+・IN− (・VBUS) の電圧。5 V で壊れる 2 つ (BME280・BH1750) は `I2cKind::vmax` を超えると答えない。DVI・CSB・VDDIO が High でないときも答えない。
  - PCA9685 の出力は `pulses` の電圧源と 30 Ω。`Live::pulses_on` が出力のネットを見るので、サーボも回る。ON の値 (始まりのずれ) は幅だけに効く。オープンドレインの PWM の High は VDD まで上がる (実物と違う)。
  - Arduino のボード (Nano・UNO・Mega) のモデルに 3V3 のピン (3.3 V・1 Ω、5V から流れる) を足した。3.3 V のセンサーをつなぐため。
  - 試験: `tests/sensors.rs` (`firmware/sensors.ino`)、回路と一緒は `live.rs` の `the_weather_sample_tells_the_room`・`the_ina219_sample_measures_its_load`・`the_pca9685_turns_its_servos` (サンプルのスケッチ `weather.ino`・`power_meter.ino`・`servo_board.ino`)。
  - TMP102・MCP3421 (2026-12-31): 同じ `i2c_sensors.c`。TMP102 は THIGH・TLOW・2 つの動き方・1 回だけの測定・13 ビット、MCP3421 は 12〜18 ビット・倍率・RDY。TMP102 も 5 V で壊れる側 (`vmax` 4 V)。MCP3421 の番地は 0x68 だけ (DS1307・DS3231 と同じ)。
  - ADS1015・TMP117・MCP9808・MCP23008・BMP280・VEML7700 (2026-12-31 の 3 回目): ADS1015 は `i2c_chips.c` の ADS1115 と同じ関数で、結果を 16 の倍数に丸め、速さの表だけ違う。MCP23008 は MCP23017 の A の側だけ (番地 0〜10 を偶数のレジスタに読み替える。出力の並びも同じで、INT は INTA の所)。BMP280 は BME280 から湿度を除き、`ctrl_meas` を書いたらすぐ始まる (休みの表の終わりの 2 つも違う)。VEML7700 だけは下のバイトが先。TMP117 の EEPROM と MCP9808 の誤差は扱わない。
- **足につなぐ部品** (`c/pin_parts.c`、`PinPart`): MCP3008・MAX7219・25LC256・23LC1024・DS18B20・DHT22・WS2812B・HC-SR04・HX711 (あとから MCP3202・3204・3208・4131・4921・4922)。回路とは 1 ms ごとにしか合わせないので、マイクロ秒の波形はここだけで、AVR のサイクルで動かす。
  - `line_t` が足 1 本: マイコンの DDR・PORT (`IOPORT_IRQ_DIRECTION_ALL`・`REG_PORT`)、部品の引き (−1・0・1)、回路の電圧 (`idle`) からレベルを決める。simavr は PORT・DDR を知らせたあとに自分で PIN を書き直すので、部品の値は 1 サイクル後のタイマー (`settle`) で入れる。1 本の線の部品は、マイコンが Low に引いた・放したことだけを聞く (部品どうしの Low を聞くと、返事をリセットと読み違える)。
  - SPI は 2 通り: `shiftOut` などで足が動けば 1 ビットずつ、SPI の回路なら simavr がバイトで知らせるので `pinparts_spi` が 8 ビットに分けて同じ関数を呼ぶ。部品は CLK の立ち上がりで読み、立ち下がりで出すので、モード 0 と 3 の両方で動く。
  - 部品の足は PWM として回路に渡さない (`Board::advance`)。クロックの速いパルスで回路の計算が止まらないように。
  - 回路とのつなぎは `app/breadboard/pin_parts.rs`: 通信の線は、2.2 kΩ までの抵抗 1 本を通して足を探す。WS2812B は DOUT → DIN をたどって 1 つの鎖、MAX7219 は DOUT で数珠つなぎ。**MAX7219 の走査は回路で解かない**: 1 秒に 800 回の切り替えを解くと実時間の 1000 倍、1 ms に 1 桁でも 40 倍かかった。SEG と DIG の間の LED (`Element::Diode`) を探し、平均の電流を `Live::currents` に直接入れ、合計だけを電源から引く。
  - MCP3204・3208 は MCP3008 と同じ読み方で 12 ビット (3204 は D2 を見ない)。MCP4921・4922 は 16 ビットを CS の立ち上がりで受け、LDAC が Low の間に出力へ移す。LDAC がマイコンにつながっていなければ、回路の電圧で決める (GND へつなぐのがふつう)。出力は `Vca`・`Vcb` (VREF の何倍か) と `Roa`・`Rob` (切ると 1 GΩ) で回路へ。
  - MCP3202 (2026-12-31 の 3 回目) は始まりのあと SGL・ODD・MSBF の 3 ビットで、MSBF が 0 なら下のビットからもう一度出す。MCP4131 は 8 ビット (上げ下げ) と 16 ビット (書く) の命令を続けて受ける。SDI と SDO が同じ足なので、読み返しには答えない。端と動く足の切り離し (TCON) は `Va`・`Vw`・`Vb`、段は `Vn` で回路へ。
  - 3 回目の 8 つの試験: `tests/third_parts.rs` (`firmware/third_parts.ino`)、回路と一緒は `live.rs` の `the_third_batch_meets_the_circuit` と `the_thermo_bar_follows_the_room` (サンプルのスケッチ `thermo_bar.ino`)。市販のライブラリではまだ確かめていない。
  - 試験: `tests/more_parts.rs` (`firmware/more_parts.ino`、TMP102 と MCP3421 も一緒)。市販のライブラリではまだ確かめていない。
  - 仮の値: WS2812B の 1 色 12 mA、HC-SR04 が何も聞こえないときの 38 ms (どちらもデータシートに無い)。DS18B20 の番号は部品番号から作る。
  - 試験: `tests/parts.rs` (`firmware/parts.ino`、9 種を 1 つのスケッチで)、回路と一緒は `live.rs` の `the_thermometer_shows_the_room` など 4 つ (サンプルのスケッチ)。
- **市販のライブラリでの確認** (2026-12-31、`tests/user_libs.rs`、ふだんは `ignored`): OneWire 2.3.8・DallasTemperature 4.1.0・DHT sensor library 1.4.7・Adafruit NeoPixel 1.16.0・LedControl 1.0.6・HX711 0.7.5・NewPing 1.9.7・Adafruit MCP3008 1.3.3・Adafruit BME280 2.3.0・BH1750 1.3.0・Adafruit PWM Servo Driver 3.0.3・RTClib 2.1.4 (DS3231) で、値が全部合った。部品の側の直しは要らなかった。NewPing は 1 cm を 57 µs と数えるので、データシートの 58 µs より 2 % 大きく読む。ライブラリの中身を含む ELF はリポジトリに入れない (作り方は試験の頭)。23LC1024・25LC256・INA219 と DS1307 は、ライブラリでは試していない。
  - 引き上げ (GPPU) を入れた直後に足を読むと、回路がまだ追いついておらず Low に見える。入れた時点で High とし、次に回路を見たときの値で上書きする。
  - 時計はスケッチが動いている間だけ進む。中身は EEPROM と同じ `Breadboard.eeproms` に残り、次に電源を入れたときに続きから。
  - 試験 `tests/chips.rs` (`chips.ino`: 5 つを Wire だけで読み書き。うるう年・世紀・12 時間表示・目覚まし・割り込み)、`live.rs` の 4 つ (サンプル 3 つと、DAC の電圧を ADC で測る)。
- **裸の ATmega328P** (2026-12-31): `sketch::Board::Mega328` (モデル `ATMEGA328P`)。チップとピン番号は UNO と同じで、電源は VCC・GND のピンから (ATtiny85 と同じ扱い)。
  - ADC のチャンネルが飛び飛び (ADC0〜3 = PB5・PB2・PB4・PB3) なので、`BoardDef::adc_of` にピンごとのチャンネルを持たせた (空なら今までどおり A0 から順)。
  - simavr の直し (`FIXES`): ATtiny85 のタイマー 1 は数えるだけ (NORMAL8) で、PWM1A (TCCR1)・PWM1B (GTCCR) の PWM が無く、ATTinyCore の `analogWrite(4, …)` (OC1B) が Low のままだった。PWM1A・PWM1B をモードのビットにして、どちらかで上限 255 の高速 PWM (ATTinyCore は OCR1C = 255 にする)。上流にはまだ報告していない。
  - UART が無いので、ATTinyCore の `Serial` は PB0 からソフトウェアで送る (`BoardDef::soft_tx`)。`Board` はそのピンの変化をためて、8N1 のフレームを各ビットの真ん中で読み、`serial` に足す (`SoftUart`)。開始のビットは真ん中でもまだ Low のときだけ (`Serial.begin` でピンを出力にした瞬間の Low をフレームと取らない)。速さはアプリがスケッチの `Serial.begin(…)` から読んで `set_soft_baud` で渡す (読めなければ 9600)。送るほう (シリアルモニタ → チップ) は無い。
  - 試験 `tests/tiny85.rs` (`firmware/tiny85.ino` → `tiny85.elf`、ATTinyCore 1.5.2 の `ATTinyCore:avr:attinyx5:chip=85,clock=8internal`): PB1 の反転、PB4 の 25 % の PWM、A1 (PB2) の 409 / 818、PB3 のプルアップ、シリアルの行。
- **細いパルス** (2026-11-26): 100 Hz より遅くても、20 Hz 以上で短いほうの幅が 5 ms より短ければパルスのまま渡す (`NARROW_MIN_HZ`・`NARROW_S`。サーボの 50 Hz・0.5〜2.4 ms)。

## はじめの試し (simavr を MSVC で通せるか)

候補 W5 (b)「本物のファームを動かす」で、最初に決めることになっていた「simavr を使うか、avr8js を手本に Rust で書くか」のための半日の試し。**結果: simavr の中心 (`simavr/sim/` と ATmega328 のコア) は、MSVC の `cl` で 11 行を書き換え、小さなヘッダ 4 つを足せば通り、arduino-cli でビルドしたスケッチがそのまま動く。simavr を使う道で進めてよい。**

### やったこと

- simavr: `github.com/buserror/simavr` の master (13d4ed3、2026-11-19) を浅く clone。GPL-3.0。リポジトリには入れていない (スクラッチで試しただけ)。
- `cc` クレート (1.x) で、MSVC (`C:\BuildTools2022` の cl 14.44) を使って静的ライブラリにした。Build Tools に clang-cl は入っていない。
- 入れたファイル: `sim/` の `sim_*.c` と `avr_*.c`、`cores/sim_mega328.c` と `cores/sim_megax8.c`。
- 外したファイル: `sim_gdb.c` (ソケット)、`sim_elf.c`・`sim_dwarf.c` (libelf)、`run_avr.c` (コマンドの本体)、`avr_usb.c`。

### MSVC で通すために変えたもの

| 何 | どう |
|---|---|
| `case A ... B:` (GCC の範囲) 8 か所 (`sim_hex.c`・`avr_acomp.c`・`avr_adc.c`・`avr_flash.c`) | `case` を並べる形に書き換え (スクリプトで機械的に) |
| `0b11` (2 進の数) 1 か所 (`avr_spi.c`) | 10 進に |
| `#define STATE(_f, args...)` (名前付きの可変引数) 1 か所 (`sim_core.c`、トレースを切ったときの空の定義) | `#define STATE(...)` |
| 可変長の配列 `char n[l + 10]` 2 か所 (`sim_io.c`・`sim_vcd_file.c`) | `char * n = _alloca(l + 10)` |
| `__attribute__((…))` 4 か所 | 全ファイルの前に読ませるヘッダ (`/FI`) で空に |
| `__sync_synchronize()` | 同じヘッダで `_ReadWriteBarrier()` に |
| `<unistd.h>` (`usleep`)・`<sys/time.h>` (`gettimeofday`)・`<strings.h>` (`ffs`) | 代わりのヘッダを置く (Windows の `Sleep`・`GetSystemTimeAsFileTime`・`_BitScanForward`) |
| `clock_gettime`・`strsep` | 小さな C ファイルで用意 (`QueryPerformanceCounter`) |
| `sim_core_config.h`・`sim_core_decl.h` (Makefile が作るもの) | 手で書く (`CONFIG_MEGA328 1`、`avr_kind[] = { &mega328, NULL }`) |
| gdb の関数 (`avr_gdb_init`・`avr_gdb_processor`・`avr_gdb_handle_watchpoints` …) | 何もしない関数を置く |

書き換えは合わせて 8 ファイル・11 行 (`git diff --ignore-cr-at-eol --stat`)。どれも動きを変えない書き換え。上流に MSVC 対応として出せる大きさ。

### 動かしたもの

C の小さな窓口 (`trial_new`・`trial_load`・`trial_run_until`・`trial_watch`・`trial_drive`・`trial_adc_mv`・`trial_uart`) を作り、Rust から呼んだ。内側では `avr_make_mcu_by_name`・`avr_loadcode`・`avr_run`・`avr_io_getirq` + `avr_irq_register_notify`・`avr_raise_irq` を使っている。

コードは ELF を `avr-objcopy -O binary -j .text -j .data` した .bin を `avr_loadcode` で読ませた。本番では ELF を Rust の側で読めば、libelf は要らない。

1. **avr-gcc の C** (`util/delay.h`、ポートを直接):
   - D13 が 0.1019 s ごとに反転した (10 回 / 1 s)。
   - D2 を 0.25 s で High にすると、D11 が 0.2505 s で追従した。
   - A0 を 0.6 s に 3 V にすると、D12 が 0.6007 s で High になった。
2. **arduino-cli でビルドしたスケッチ** (`arduino:avr:nano`。`tone(8, 1000)`・`EEPROM.read/write`・`Serial.print`・`analogRead(A0)`。どれも今の自前の読み方 `sim-core/sketch/` では動かない、または近似しかしないもの):
   - Serial の文が UART0 の出力から 1 文字ずつ取れた: `boot 255`、`A0=337` (1.65 V)、`A0=818` (4.0 V)。どちらも 5 V 基準の 1023 分の値どおり。
   - D8 は 1000.0 Hz。
   - 新しい EEPROM は 255 から始まる。

### 速さと大きさ

| | debug | release |
|---|---|---|
| 1 の C (16 MHz の 1 s 分) | 0.19 s (84 MHz 相当) | 0.11 s (150 MHz 相当) |
| 2 のスケッチ (UART・タイマーの割り込み込み) | 0.36 s | 0.18 s |

実時間の 5〜9 倍の速さで回る。回路の側と刻みをそろえても、実時間には十分間に合う。

exe の大きさは、試しのバイナリ全体で 283 KB (release)。simavr の分はその一部。

### 残っている気になる所

- 1 の D13 の周期は 1.019 ms × 100 だった。予想は 1.1 ms 前後 (ADC の 104 µs 込み)。原因は simavr の ADC の不具合で、上の `FIXES` で直した。
- コアは ATmega328 だけ試した。Mega (2560)・ATtiny も同じ作りなので通るはず。
- ライブラリ: コアに付いてくるもの (EEPROM・SPI・Wire・SoftwareSerial) は 2026-11-26 に試した (上の `libs.elf`)。Servo も 2026-11-26 に入れて試した (`servo.elf`)。
- CI: 書き換えの `_alloca` で Linux・macOS が落ちていた。`shim/gcc_first.h` で直した。

## 残り (候補表 W5)

- ほかのチップ: ATtiny85 は 2026-11-26 に足した。ATtiny13・ATtiny84 なども、コアのファイルを `vendor_simavr.py` の `CORES` に足し、`sim_core_config.h`・`sim_core_decl.h` に並べ、`BoardDef` を書く (Mega はこの形で 2026-11-26 に足した)。
- ライブラリ: Servo は 2026-11-26 に試した (上の `servo.elf`)。I²C の相手は SHT3x だけ (ほかのセンサー・EEPROM は、`i2c_parts.c` に同じ形で足す)。SPI の相手の部品は無い (MISO のレベルしか返らない)。SCK・MOSI・SDA・SCL のピンを回路の中で動かすこと。

//! "何を作る?" (the guide to what to check): the learner picks what the circuit is for (a power supply, a headphone amplifier, a
//! sensor read by an ADC ...), several at once, and gets the analyses to run in their order (each with why it matters for that
//! kind of circuit, ✓ once it has a result, a button that opens it), the lessons that teach it and the challenges to finish with.
//! The kinds the schematic shows (a regulator, an op-amp, a crystal, a motor ...) are picked when the window opens.
//!
//! What is checked for each kind is the table `MAKES`: a row per kind, so the guide grows by adding rows. The cat (`cat.rs`) uses
//! the same list to say what comes next.

use crate::learn::Progress;
use crate::schematic::SchEditor;
use eframe::egui;
use sch_core::{Component, Kind, Schematic};

/// A kind of circuit to make: what to check, in order, and what to learn.
pub struct Make {
    pub id: &'static str,
    pub title: &'static str,
    pub what: &'static str,
    /// (analysis key, why it matters here): `ANALYSIS_SECTIONS` keys, and `adcmeasure`, `live_logic`, `timelog`.
    pub checks: &'static [(&'static str, &'static str)],
    pub lessons: &'static [&'static str],
    pub challenges: &'static [&'static str],
    /// Whether the schematic looks like one (None: never guessed, only picked).
    pub seen: Option<fn(&Schematic) -> bool>,
}

pub const MAKES: &[Make] = &[
    Make {
        id: "power",
        title: "電源 (レギュレータ・DC-DC)",
        what: "決まった電圧を作る回路。三端子レギュレータ・LDO・ツェナー・スイッチングの DC-DC",
        checks: &[
            ("dc", "出力の電圧が狙いどおりか、入力との差 (落ちる電圧) が足りるか"),
            ("budget", "つなぐ回路の電流を足して、レギュレータの定格に収まるか"),
            ("tran", "負荷の電流が急に変わったとき、出力がどれだけ揺れるか"),
            ("loopgain", "帰還のある電源が、出力のコンデンサで発振しないか"),
            ("psrr", "入力の揺れ (リップル) が、出力にどれだけ漏れるか"),
            ("selfheat", "レギュレータ・ダイオードが熱くなりすぎないか (入力と出力の差 × 電流が熱になる)"),
            ("inrush", "電源を入れた瞬間に、コンデンサへ流れる電流が大きすぎないか"),
            ("misuse", "逆につないだ・高い電圧をつないだときに、壊れないか"),
        ],
        lessons: &["zener", "series_regulator", "regulator_78xx", "ldo", "tl431_ref", "buck", "protection", "ldo_vs_buck", "regulator_basics"],
        challenges: &["regulator_78xx", "series_regulator", "draw_psu"],
        seen: Some(|s| any(s, |c| matches!(glyph(c), "regulator" | "shunt_reg") || named(c, &["78", "79", "317", "1117", "LDO", "TPS6", "LM259", "MC34063", "LT30", "LT1", "REG"]))),
    },
    Make {
        id: "headphone",
        title: "オーディオ: ヘッドホンアンプ",
        what: "スマホや PC の音を、ヘッドホンを鳴らせる強さにする回路",
        checks: &[
            ("dc", "出力の DC がほぼ 0 V か (ずれていると、ヘッドホンに直流が流れる)。バイアスの電圧"),
            ("ac", "低い音から高い音まで (20 Hz〜20 kHz) 平らか。ゲインは何倍か"),
            ("tran", "大きな音でクリップしないか。過渡解析の表の「音で聴く」で、ひずみを耳で確かめる"),
            ("noise", "ヘッドホンで聞こえる「サー」という雑音 (S/N)"),
            ("psrr", "電源の揺れ (ハム・USB の雑音) が音に漏れないか"),
            ("loopgain", "ヘッドホンのケーブルの容量で、オペアンプが発振しないか"),
            ("selfheat", "出力の IC・トランジスタが熱くなりすぎないか"),
        ],
        lessons: &["opamp_noninv", "opamp_basics", "slew_rate", "noise", "phase_margin", "decoupling", "emitter_follower"],
        challenges: &["opamp_inv"],
        seen: Some(|s| any(s, |c| named(c, &["NJM4556", "4556", "TPA6", "MAX97", "LM4880", "AD8397", "TDA1308"]))),
    },
    Make {
        id: "poweramp",
        title: "オーディオ: パワーアンプ",
        what: "スピーカーを鳴らす回路。IC のアンプ (LM386・TDA)・トランジスタ・D 級",
        checks: &[
            ("dc", "出力の DC (スピーカーに直流を流さない)、バイアスの電流"),
            ("ac", "周波数特性とゲイン"),
            ("tran", "大きな音でクリップしないか、スピーカーに流れる電流の山。「音で聴く」でひずみを"),
            ("selfheat", "出力のトランジスタ・IC の発熱。放熱器が要るか"),
            ("budget", "電源が大きな音のときの電流を出せるか"),
            ("psrr", "電源のハムが音に漏れないか"),
            ("loopgain", "スピーカーの線のインダクタンスや容量で発振しないか"),
            ("inrush", "大きな平滑のコンデンサへの、電源を入れた瞬間の電流"),
        ],
        lessons: &["emitter_follower", "transistor", "speaker_basics", "heat", "rectifier", "phase_margin", "decoupling"],
        challenges: &["emitter_follower"],
        seen: Some(|s| any(s, |c| named(c, &["LM386", "TDA2", "TDA7", "PAM8", "TPA3", "LM1875", "LM3886"]) || glyph(c) == "buzzer")),
    },
    Make {
        id: "effector",
        title: "オーディオ: ギターのエフェクター",
        what: "ギターの音を変える回路。ブースター・オーバードライブ・ファズ・トーン",
        checks: &[
            ("dc", "バイアス (9 V の半分くらい) がそろっているか"),
            ("ac", "どの高さの音を強くするか (音色・帯域)"),
            ("tran", "ひずませ方とクリップの形。「音で聴く」で耳で比べる"),
            ("param", "つまみ (ゲイン・トーン) を回したときの変わり方"),
            ("noise", "ゲインを上げたときの雑音"),
            ("battery", "9 V の電池が何時間もつか"),
            ("misuse", "センターマイナスの AC アダプタを逆につないだら"),
        ],
        lessons: &["opamp_noninv", "diode_curve", "diode_basics", "rc_lowpass", "ac_phase", "noise", "protection"],
        challenges: &["opamp_inv"],
        seen: None,
    },
    Make {
        id: "preamp",
        title: "オーディオ: プリアンプ・トーンコントロール",
        what: "小さな音の信号を整える回路。マイクのアンプ・イコライザ・トーン",
        checks: &[
            ("ac", "音色 (どの周波数を上げ下げするか)・ゲイン"),
            ("noise", "小さな信号を扱うので、雑音がいちばん効く"),
            ("tran", "大きな入力でクリップしないか"),
            ("variation", "部品のばらつきで、左右の音がそろうか"),
            ("dc", "バイアスの電圧"),
        ],
        lessons: &["rc_lowpass", "ac_phase", "opamp_inv", "opamp_noninv", "noise", "poles"],
        challenges: &["rc_lowpass", "opamp_inv"],
        seen: None,
    },
    Make {
        id: "filter",
        title: "フィルタ",
        what: "いらない周波数を落とす回路。RC・LC・オペアンプのアクティブフィルタ",
        checks: &[
            ("ac", "カットオフの周波数と、落ち方の傾き"),
            ("polezero", "極と零から、Q (山の鋭さ) を数字で"),
            ("variation", "部品の誤差で、カットオフがどれだけずれるか"),
            ("tran", "四角い波を入れたときの、行き過ぎ・リンギング"),
        ],
        lessons: &["rc_lowpass", "ac_phase", "rlc", "poles"],
        challenges: &["rc_lowpass"],
        seen: None,
    },
    Make {
        id: "oscillator",
        title: "発振・タイマー (555・水晶)",
        what: "決まった周期の波を作る回路。点滅・ブザー・クロック",
        checks: &[
            ("tran", "周期と波の形。起動してから揃うまでの時間"),
            ("param", "抵抗・コンデンサの値で周期がどう変わるか"),
            ("variation", "温度と部品のばらつきで、周期がどれだけずれるか"),
            ("dc", "出力が流せる電流 (LED・ブザーをつなぐとき)"),
        ],
        lessons: &["ne555", "crystal", "crystal_load", "crystal_basics", "rlc", "capacitor"],
        challenges: &[],
        seen: Some(|s| any(s, |c| named(c, &["555", "556", "7555"]) || glyph(c) == "crystal")),
    },
    Make {
        id: "mcu",
        title: "マイコンのまわり (Arduino など)",
        what: "マイコンを動かすための電源・リセット・クロック・書き込み・ピンの先の部品",
        checks: &[
            ("budget", "マイコンとつないだ部品の電流を足して、電源・USB が足りるか"),
            ("dc", "ピンから流す電流 (LED など) が定格の中か、プルアップの電圧"),
            ("tran", "電源を入れてからリセットが解けるまでの時間"),
            ("inrush", "USB につないだ瞬間の電流 (パソコンが USB を止めないか)"),
            ("misuse", "コネクタに出たピンを GND にショートしたら"),
        ],
        lessons: &["reset", "pullup", "pin_led", "levels", "serial", "crystal_load", "decoupling", "usb_power", "mega_power"],
        challenges: &["draw_arduino"],
        seen: Some(|s| any(s, |c| c.custom.as_ref().is_some_and(|k| !k.programming.is_empty()) || named(c, &["ATMEGA", "ATTINY", "ESP32", "ESP8266", "RP2040", "STM32", "PIC1", "CH32"]))),
    },
    Make {
        id: "sensor",
        title: "センサーを読む (ADC)",
        what: "温度・光・電流などを電圧にして、マイコンや ADC で読む回路",
        checks: &[
            ("dc", "センサーの出力の電圧が、ADC の範囲に入っているか"),
            ("adcmeasure", "ADC で読んだとき、何桁まで止まって見えるか・誤差はどれだけか"),
            ("noise", "読みの揺れの元になる雑音"),
            ("variation", "温度と部品のばらつきで、読みがどれだけずれるか"),
            ("selfheat", "電流を流すセンサー・シャント抵抗が自分の熱で値を変えないか"),
        ],
        lessons: &["temp_sensors", "light_sensors", "current_sensors", "adc_input", "thermistor_basics", "hall_basics", "phototransistor_basics"],
        challenges: &[],
        seen: Some(|s| any(s, |c| matches!(glyph(c), "ldr" | "photodiode") || named(c, &["LM35", "TMP36", "NTC", "ACS7", "INA", "ADS1", "MCP3", "HX711", "DS18B20", "SHT"]))),
    },
    Make {
        id: "battery",
        title: "電池で動く機器",
        what: "乾電池・コイン電池・リチウムイオン電池で動く回路",
        checks: &[
            ("budget", "眠っているとき・動いているときの電流"),
            ("battery", "電池が何時間・何日もつか、何 V まで動くか"),
            ("misuse", "電池を逆に入れたら"),
            ("dc", "電池が減ったときにも動くか (電源の電圧を下げて)"),
        ],
        lessons: &["coin_cell", "battery_basics", "tp4056", "ldo", "protection"],
        challenges: &[],
        seen: Some(|s| any(s, |c| glyph(c) == "battery" || named(c, &["CR2032", "18650", "TP4056", "BATT"]))),
    },
    Make {
        id: "motor",
        title: "モーター・リレー・ソレノイドを動かす",
        what: "トランジスタ・MOSFET で、コイルのある重い負荷を入り切りする回路",
        checks: &[
            ("tran", "切った瞬間の逆起電力 (電圧の跳ね上がり) がトランジスタの定格を超えないか"),
            ("inrush", "動き始めの大きな電流"),
            ("selfheat", "トランジスタ・MOSFET の発熱 (オンの深さ・切り替えの速さ)"),
            ("dc", "ベース・ゲートの電圧と、オンのときに落ちる電圧"),
            ("misuse", "負荷の線を GND にショートしたら"),
        ],
        lessons: &["flyback", "relay_basics", "mosfet", "mosfet_basics", "switching_loss", "bjt_switch", "pnp_highside", "inductor"],
        challenges: &[],
        seen: Some(|s| any(s, |c| glyph(c) == "motor" || named(c, &["RELAY", "G5V", "G6K", "SRD", "ULN2", "L298", "DRV8", "TB6612"]))),
    },
    Make {
        id: "logic",
        title: "LED・スイッチ・ロジック",
        what: "LED を光らせる、ボタンを読む、ロジック IC で 0 と 1 を組み合わせる回路",
        checks: &[
            ("dc", "LED に流れる電流が狙いどおりか (明るさと寿命)"),
            ("selfheat", "電流を絞る抵抗の電力が定格の中か"),
            ("live_logic", "スイッチをクリックして、ロジックが思ったとおりに動くか"),
            ("tran", "ボタンのチャタリング・切り替わりの速さ"),
        ],
        lessons: &["led", "led_basics", "bjt_switch", "debounce", "logic_basics", "half_adder", "counter_live", "segment_basics"],
        challenges: &["led"],
        seen: Some(|s| any(s, |c| c.kind == Kind::Led || glyph(c).starts_with("gate_") || matches!(glyph(c), "counter" | "shift_reg" | "ff_d" | "seg7" | "led"))),
    },
    Make {
        id: "meter",
        title: "測定器 (テスター・電流計・温度計)",
        what: "電圧・抵抗・電流・温度を測って数字にする回路。何桁まで信じられるかが大事",
        checks: &[
            ("adcmeasure", "測る量ごとの読み・止まって見える桁・誤差の内訳"),
            ("noise", "読みの揺れの元"),
            ("variation", "温度係数と部品のばらつきで、どれだけずれるか"),
            ("selfheat", "シャントや分圧の抵抗が自分の熱で値を変えないか"),
            ("timelog", "作ったあと、実物の読みを長い時間記録してドリフトを見る"),
        ],
        lessons: &["divider", "adc_input", "current_sensors", "noise", "heat", "datasheet"],
        challenges: &[],
        seen: None,
    },
    Make {
        id: "learn",
        title: "学習・入門の回路",
        what: "オームの法則・分圧・LED など、しくみを確かめるための回路",
        checks: &[
            ("dc", "各点の電圧と電流。計算した値と合うか"),
            ("tran", "時間とともにどう変わるか"),
            ("ac", "周波数で何が変わるか"),
        ],
        lessons: &["intro_ohm", "intro_read", "basics_current", "basics_open", "divider", "led", "kirchhoff", "thevenin"],
        challenges: &["divider", "led", "zener"],
        seen: None,
    },
    Make {
        id: "repair",
        title: "実物が動かない (修理)",
        what: "作った・届いた回路が動かないときの原因探し",
        checks: &[
            ("dc", "正しく動いたときの各点の電圧 (実物と比べる基準)"),
            ("diagnose", "測った電圧から、壊れている部品の候補を探す"),
            ("fault", "どこが壊れると、どんな症状になるか"),
        ],
        lessons: &["debug_circuit", "repair_divider", "repair_zener", "repair_led", "repair_regulator"],
        challenges: &[],
        seen: None,
    },
];

/// The lesson that shows an analysis for the first time (offered beside it to a learner who has not done that lesson).
pub const FIRST_LESSON: &[(&str, &str)] = &[
    ("dc", "divider"),
    ("tran", "ne555"),
    ("ac", "rc_lowpass"),
    ("sweep", "diode_curve"),
    ("loopgain", "phase_margin"),
    ("polezero", "poles"),
    ("noise", "noise"),
    ("psrr", "regulator_basics"),
    ("variation", "divider"),
    ("selfheat", "heat"),
    ("misuse", "protection"),
    ("battery", "coin_cell"),
    ("inrush", "usb_power"),
    ("impedance", "decoupling"),
    ("diagnose", "debug_circuit"),
    ("fault", "coil_layer_short"),
    ("coverage", "equiv_model"),
    ("live_logic", "half_adder"),
    ("adcmeasure", "adc_input"),
];

/// Height of a page between the separators (a check, or the lessons, which scroll inside it), so the arrows stay put.
const PAGE_HEIGHT: f32 = 240.0;

fn glyph(c: &Component) -> &str {
    c.custom.as_ref().map_or("", |s| if s.glyph.is_empty() { s.inferred_glyph() } else { s.glyph.as_str() })
}

/// The part's name (a library part's) or value contains one of `words` (upper case).
fn named(c: &Component, words: &[&str]) -> bool {
    let name = c.custom.as_ref().map_or(String::new(), |s| s.name.to_uppercase());
    let value = c.value.to_uppercase();
    words.iter().any(|w| name.contains(w) || (c.kind == Kind::Custom && value.contains(w)))
}

fn any(s: &Schematic, f: impl Fn(&Component) -> bool) -> bool {
    s.components.iter().any(f)
}

pub fn make(id: &str) -> Option<&'static Make> {
    MAKES.iter().find(|m| m.id == id)
}

/// The kinds the schematic looks like.
pub fn seen_in(s: &Schematic) -> Vec<&'static str> {
    MAKES.iter().filter(|m| m.seen.is_some_and(|f| f(s))).map(|m| m.id).collect()
}

/// The checks of the picked kinds in one list, each analysis once (where it comes first), with the kind it came from.
pub fn checklist(picked: &[&'static str]) -> Vec<(&'static str, &'static str, &'static Make)> {
    let mut out: Vec<(&'static str, &'static str, &'static Make)> = vec![];
    for m in picked.iter().filter_map(|id| make(id)) {
        for (key, why) in m.checks {
            if !out.iter().any(|(k, ..)| k == key) {
                out.push((key, why, m));
            }
        }
    }
    out
}

/// The title of a check (an analysis, or one of the windows the guide also opens).
pub fn check_title(key: &str) -> String {
    match key {
        "adcmeasure" => i18n::tr("ADC で測る量の表").into(),
        "live_logic" => i18n::tr("デジタル回路を動かしながら見る").into(),
        "timelog" => i18n::tr("時間の記録 (実物の読み)").into(),
        k => crate::schematic::analysis_sections().iter().find(|(x, ..)| *x == k).map_or(k.to_string(), |(_, t, _)| i18n::tr(t).to_string()),
    }
}

/// What the guide asks the App to do.
#[derive(Clone, Debug, PartialEq)]
pub enum GuideAction {
    /// Open a check (an analysis section, or the guide's other windows).
    Open(&'static str),
    Lesson(&'static str),
    Challenge(&'static str),
}

/// The window's state.
#[derive(Default)]
pub struct GuideWindow {
    pub open: bool,
    /// The kinds picked (`Make::id`), in the order they were picked.
    pub picked: Vec<&'static str>,
    /// The kinds were guessed from the schematic since the window was last opened by hand (a new guess when it opens again).
    guessed: bool,
    /// Guess from the schematic when the window is next drawn (it was opened with nothing picked).
    guess_pending: bool,
    /// The page: `None` choosing what to make, `Some(i)` the i-th check, `Some(len)` the lessons and challenges.
    pub step: Option<usize>,
    /// Go to the first check without a result when the window is next drawn.
    jump_next: bool,
}

impl GuideWindow {
    /// Opens the window; with nothing picked yet, the kinds the schematic shows are picked.
    pub fn show_for(&mut self, s: &Schematic) {
        self.open = true;
        if self.picked.is_empty() {
            self.picked = seen_in(s);
            self.guessed = !self.picked.is_empty();
            self.step = None;
        } else {
            self.jump_next = true;
        }
    }

    /// Opens the window with these kinds picked (empty: guessed from the schematic when it is drawn; `--make`).
    pub fn open_with(&mut self, ids: &[&str]) {
        self.open = true;
        self.picked = ids.iter().filter_map(|i| make(i)).map(|m| m.id).collect();
        self.guess_pending = self.picked.is_empty();
        self.step = None;
        self.jump_next = !self.picked.is_empty();
    }

    /// Shows page `n` (0 the first check; past the checks, the lessons) instead of the first open one (`--make-step`).
    pub fn go_to(&mut self, n: usize) {
        self.step = Some(n);
        self.jump_next = false;
    }

    /// The page of the first check without a result (the last page when all are done).
    fn first_open_step(&self, sch: &SchEditor) -> usize {
        let list = checklist(&self.picked);
        list.iter().position(|(k, ..)| !sch.check_done(k)).unwrap_or(list.len())
    }

    /// The first check of the picked kinds that has no result yet (the cat's "next").
    pub fn next_check(&self, sch: &SchEditor) -> Option<(&'static str, &'static str)> {
        checklist(&self.picked).into_iter().find(|(k, ..)| !sch.check_done(k)).map(|(k, why, _)| (k, why))
    }

    pub fn window(&mut self, ctx: &egui::Context, sch: &SchEditor, progress: &Progress) -> Option<GuideAction> {
        if !self.open {
            return None;
        }
        let mut act = None;
        let mut open = true;
        let seen = seen_in(&sch.sch);
        if std::mem::take(&mut self.guess_pending) && self.picked.is_empty() {
            self.picked = seen.clone();
            self.guessed = !self.picked.is_empty();
        }
        if std::mem::take(&mut self.jump_next) && !self.picked.is_empty() {
            self.step = Some(self.first_open_step(sch));
        }
        let list = checklist(&self.picked);
        if self.picked.is_empty() {
            self.step = None;
        }
        if let Some(i) = self.step {
            self.step = Some(i.min(list.len()));
        }
        let shown = egui::Window::new(i18n::tr("何を作る? (確かめる順の案内)"))
            .id(egui::Id::new("guide_window"))
            .open(&mut open)
            .default_pos(crate::widgets::beside_panel())
            .resizable(false)
            .show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
                // one size for every page, so the arrows stay where they are
                ui.set_min_width(600.0);
                ui.set_max_width(600.0);
                match self.step {
                None => self.choose_page(ui, &seen, sch),
                Some(i) => {
                    self.steps_bar(ui, &list, sch);
                    ui.separator();
                    // one height for every page too, so the arrows below do not move up and down
                    ui.vertical(|ui| {
                        ui.set_min_height(PAGE_HEIGHT);
                        ui.set_max_height(PAGE_HEIGHT);
                        if let Some((key, why, m)) = list.get(i) {
                            act = act.take().or(self.check_page(ui, key, why, m, sch, progress));
                        } else {
                            act = act.take().or(self.learn_page(ui, progress));
                        }
                    });
                    ui.separator();
                    self.arrows(ui, i, list.len());
                }
                }
            }));
        // ← → turn the pages while the pointer is on the window (the canvas keeps its keys elsewhere)
        if let (Some(w), Some(i)) = (shown, self.step)
            && w.response.contains_pointer()
            && !ctx.egui_wants_keyboard_input()
        {
            let (left, right) = ctx.input(|inp| (inp.key_pressed(egui::Key::ArrowLeft), inp.key_pressed(egui::Key::ArrowRight)));
            if left {
                self.step = i.checked_sub(1);
            } else if right && i < list.len() {
                self.step = Some(i + 1);
            }
        }
        if !open {
            self.open = false;
            self.guessed = false;
        }
        act
    }

    /// The first page: what to make (any number), then "次へ".
    fn choose_page(&mut self, ui: &mut egui::Ui, seen: &[&'static str], sch: &SchEditor) {
        ui.label(egui::RichText::new(i18n::tr("何を作りますか? 押すと、確かめる解析を 1 つずつ案内し、最後に関連のレッスンとチャレンジを出します。いくつか合わせるとき (電源とマイコンとセンサー、など) は Ctrl を押しながら選んで「次へ」")).color(crate::learn::NOTE));
        ui.add_space(6.0);
        let mut go = false;
        egui::Grid::new("guide_makes").num_columns(2).spacing([6.0, 6.0]).show(ui, |ui| {
            for (n, m) in MAKES.iter().enumerate() {
                let on = self.picked.contains(&m.id);
                let mut text = i18n::tr(m.title).to_string();
                if seen.contains(&m.id) {
                    text += i18n::tr(" (回路図から)");
                }
                let b = egui::Button::selectable(on, text).min_size(egui::vec2(295.0, 28.0));
                let r = ui.add(b).on_hover_text(format!("{}
{}", i18n::tr(m.what), i18n::tr("押すと次へ。Ctrl を押しながらで、ほかと合わせて選ぶ・外す")));
                if r.clicked() {
                    go |= self.click_make(m.id, ui.input(|i| i.modifiers.command || i.modifiers.shift));
                }
                if n % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        if self.guessed {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(i18n::tr("回路図の部品から選んでおきました。このままなら「次へ」、違うときは作るものを押してください")).small().weak());
        }
        if go {
            self.step = Some(self.first_open_step(sch));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let why = self.picked.is_empty().then(|| i18n::tr("作るものを 1 つ以上選んでください"));
                if crate::widgets::primary_button(ui, why, i18n::tr("次へ ▶")).on_hover_text(i18n::tr("確かめる解析を 1 つずつ案内します (結果のある解析は飛ばして、まだのものから)")).clicked() {
                    self.step = Some(self.first_open_step(sch));
                }
            });
        });
    }

    /// A kind's button pressed: alone it is the one kind and the guide moves on (true); with Ctrl (`add`) it joins or
    /// leaves the others and the page stays.
    fn click_make(&mut self, id: &'static str, add: bool) -> bool {
        self.guessed = false;
        if !add {
            self.picked = vec![id];
            return true;
        }
        if self.picked.contains(&id) {
            self.picked.retain(|p| *p != id);
        } else {
            self.picked.push(id);
        }
        false
    }

    /// The row of steps: the kinds picked (a link back to the first page) and a dot per check (click to jump).
    fn steps_bar(&mut self, ui: &mut egui::Ui, list: &[(&'static str, &'static str, &'static Make)], sch: &SchEditor) {
        ui.horizontal_wrapped(|ui| {
            let kinds: Vec<String> = self.picked.iter().filter_map(|id| make(id)).map(|m| i18n::tr(m.title).to_string()).collect();
            ui.label(egui::RichText::new(kinds.join("・")).strong());
            if ui.small_button(i18n::tr("選び直す")).on_hover_text(i18n::tr("作るものを選ぶ最初の画面に戻ります")).clicked() {
                self.step = None;
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let cur = self.step.unwrap_or(0);
            for (i, (key, ..)) in list.iter().enumerate() {
                let done = sch.check_done(key);
                let (t, c) = if i == cur {
                    ("●", crate::theme::info())
                } else if done {
                    ("✓", crate::theme::ok())
                } else {
                    ("○", ui.visuals().weak_text_color())
                };
                let r = ui.add(egui::Label::new(egui::RichText::new(t).color(c)).sense(egui::Sense::click()));
                if r.on_hover_text(format!("{}. {}{}", i + 1, check_title(key), if done { i18n::tr(" (済み)") } else { "" })).clicked() {
                    self.step = Some(i);
                }
            }
            let last = list.len();
            let t = if cur == last { egui::RichText::new("★").color(crate::theme::info()) } else { egui::RichText::new("☆").weak() };
            if ui.add(egui::Label::new(t).sense(egui::Sense::click())).on_hover_text(i18n::tr("関連のレッスンとチャレンジ")).clicked() {
                self.step = Some(last);
            }
            let done = list.iter().filter(|(k, ..)| sch.check_done(k)).count();
            ui.add_space(8.0);
            ui.weak(i18n::trf!("{} / {} 済み", done, list.len()));
        });
    }

    /// One check: what it is, why, and the buttons to open it (and a first lesson).
    fn check_page(&self, ui: &mut egui::Ui, key: &'static str, why: &str, m: &Make, sch: &SchEditor, progress: &Progress) -> Option<GuideAction> {
        let mut act = None;
        let i = self.step.unwrap_or(0);
        ui.add_space(4.0);
        ui.label(egui::RichText::new(i18n::trf!("確かめる {}", i + 1)).small().weak());
        ui.heading(check_title(key));
        ui.add_space(4.0);
        ui.label(i18n::tr(why));
        if self.picked.len() > 1 {
            ui.label(egui::RichText::new(i18n::trf!("({} の確かめ)", i18n::tr(m.title))).small().weak());
        }
        ui.add_space(8.0);
        if sch.check_done(key) {
            ui.label(egui::RichText::new(i18n::tr("✓ 結果があります。見直すときは開いてください")).color(crate::theme::ok()));
        }
        ui.horizontal(|ui| {
            if crate::widgets::primary_button(ui, None, i18n::tr("開く")).on_hover_text(i18n::tr("この解析の欄を開きます。設定を確かめて実行してください")).clicked() {
                act = Some(GuideAction::Open(key));
            }
            if let Some((_, l)) = FIRST_LESSON.iter().find(|(k, _)| *k == key)
                && !progress.is_done(l)
                && let Some(t) = lesson_title(l)
                && ui.button(i18n::trf!("初めてならレッスン「{}」", i18n::tr(t))).on_hover_text(i18n::tr("この解析を、小さな回路で手順を追って体験します。いまの回路図は閉じます (保存していなければ、先に聞きます)")).clicked()
            {
                act = Some(GuideAction::Lesson(l));
            }
        });
        ui.add_space(8.0);
        act
    }

    /// The last page: the lessons and challenges of the kinds picked.
    fn learn_page(&self, ui: &mut egui::Ui, progress: &Progress) -> Option<GuideAction> {
        let mut act = None;
        let mut lessons: Vec<&'static str> = vec![];
        let mut challenges: Vec<&'static str> = vec![];
        for m in self.picked.iter().filter_map(|id| make(id)) {
            for l in m.lessons {
                if !lessons.contains(l) {
                    lessons.push(l);
                }
            }
            for c in m.challenges {
                if !challenges.contains(c) {
                    challenges.push(c);
                }
            }
        }
        ui.add_space(4.0);
        ui.heading(i18n::tr("関連のレッスンとチャレンジ"));
        egui::ScrollArea::vertical().max_height(ui.available_height()).auto_shrink([false, false]).show(ui, |ui| {
            let learned = lessons.iter().filter(|l| progress.is_done(l)).count();
            ui.strong(i18n::trf!("レッスン ({} / {} 済み)", learned, lessons.len()));
            ui.label(egui::RichText::new(i18n::tr("体験しておくと、回路の決め方と解析の見方が分かります。始めると、いまの回路図は閉じます (保存していなければ、先に聞きます)")).small().weak());
            for l in &lessons {
                let Some(t) = lesson_title(l) else { continue };
                ui.horizontal(|ui| {
                    let done = progress.is_done(l);
                    ui.label(if done { egui::RichText::new("✓").color(crate::theme::ok()) } else { egui::RichText::new("○").weak() });
                    if ui.link(i18n::tr(t)).on_hover_text(i18n::tr("このレッスンを始めます")).clicked() {
                        act = Some(GuideAction::Lesson(l));
                    }
                });
            }
            if !challenges.is_empty() {
                ui.add_space(8.0);
                ui.strong(i18n::tr("仕上げのチャレンジ"));
                ui.label(egui::RichText::new(i18n::tr("自分で回路を組んで、合否が出る課題です")).small().weak());
                for c in &challenges {
                    let Some(t) = crate::schematic::challenge_title(c) else { continue };
                    ui.horizontal(|ui| {
                        let done = progress.is_done(&crate::schematic::challenge_progress_key(c));
                        ui.label(if done { egui::RichText::new("✓").color(crate::theme::ok()) } else { egui::RichText::new("○").weak() });
                        if ui.link(i18n::tr(t)).on_hover_text(i18n::tr("このチャレンジを始めます")).clicked() {
                            act = Some(GuideAction::Challenge(c));
                        }
                    });
                }
            }
        });
        act
    }

    /// ◀ 戻る / 次へ ▶ at the bottom (the first check goes back to choosing).
    fn arrows(&mut self, ui: &mut egui::Ui, i: usize, last: usize) {
        ui.horizontal(|ui| {
            let back = if i == 0 { i18n::tr("◀ 選ぶ画面へ") } else { i18n::tr("◀ 戻る") };
            if ui.button(back).on_hover_text(i18n::tr("ひとつ前に戻ります (窓の上で ← キーでも)")).clicked() {
                self.step = i.checked_sub(1);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if i < last {
                    let next = if i + 1 == last { i18n::tr("レッスンへ ▶") } else { i18n::tr("次へ ▶") };
                    if crate::widgets::primary_button(ui, None, next).on_hover_text(i18n::tr("次の確かめに進みます (済んでいなくても進めます。窓の上で → キーでも)")).clicked() {
                        self.step = Some(i + 1);
                    }
                }
            });
        });
    }
}

fn lesson_title(id: &str) -> Option<&'static str> {
    let ids = crate::schematic::lesson_ids();
    let i = ids.iter().position(|l| *l == id)?;
    crate::schematic::lesson_titles().get(i).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every check is something the guide can open, every lesson and challenge exists, and each kind has checks.
    #[test]
    fn every_row_points_at_something_real() {
        let lessons = crate::schematic::lesson_ids();
        let keys: Vec<&str> = crate::schematic::analysis_sections().iter().map(|s| s.0).chain(["adcmeasure", "live_logic", "timelog"]).collect();
        for m in MAKES {
            assert!(!m.checks.is_empty(), "{}", m.id);
            for (k, _) in m.checks {
                assert!(keys.contains(k), "{}: check {k}", m.id);
            }
            for l in m.lessons {
                assert!(lessons.contains(l), "{}: lesson {l}", m.id);
            }
            for c in m.challenges {
                assert!(crate::schematic::challenge_title(c).is_some(), "{}: challenge {c}", m.id);
            }
        }
        for (k, l) in FIRST_LESSON {
            assert!(keys.contains(k) && lessons.contains(l), "{k} {l}");
        }
    }

    /// The kinds are guessed from the parts, and the checks of several kinds come once each, in order.
    #[test]
    fn kinds_are_seen_and_checks_merged() {
        let mut e = SchEditor::default();
        assert!(e.load_sample(include_str!("../../../docs/examples/ne555_blinker.schjson")));
        assert!(seen_in(&e.sch).contains(&"oscillator"), "{:?}", seen_in(&e.sch));
        let list = checklist(&["power", "mcu"]);
        assert_eq!(list[0].0, "dc");
        assert_eq!(list.iter().filter(|c| c.0 == "dc").count(), 1, "once");
        assert_eq!(list.iter().find(|c| c.0 == "budget").map(|c| c.2.id), Some("power"), "from the kind that names it first");
        assert!(checklist(&["filter", "mcu"]).iter().any(|c| c.0 == "budget" && c.2.id == "mcu"), "the second kind adds its own checks");
        let mut g = GuideWindow::default();
        g.show_for(&e.sch);
        assert_eq!(g.picked, vec!["oscillator", "logic"], "the 555 and its LED");
        assert_eq!(g.next_check(&e).map(|c| c.0), Some("tran"));
    }

    /// The window starts on choosing; "次へ" goes to the first check without a result, the arrows step through the
    /// checks to the lessons page and back to choosing, and the cat's "guide" reopens at the next open check.
    #[test]
    fn the_guide_goes_page_by_page() {
        let e = SchEditor::default();
        let p = Progress::default();
        let ctx = egui::Context::default();
        let mut g = GuideWindow::default();
        let draw = |g: &mut GuideWindow| {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                g.window(ui.ctx(), &e, &p);
            });
            out.textures_delta.clear();
        };
        g.show_for(&e.sch);
        draw(&mut g);
        assert_eq!(g.step, None, "an empty schematic: choose first");
        g.picked = vec!["filter"];
        assert_eq!(g.first_open_step(&e), 0);
        let n = checklist(&g.picked).len();
        g.go_to(n + 5);
        draw(&mut g);
        assert_eq!(g.step, Some(n), "past the end: the lessons page");
        g.open = false;
        g.show_for(&e.sch);
        draw(&mut g);
        assert_eq!(g.step, Some(0), "reopened at the first check without a result");
        g.open_with(&["power"]);
        draw(&mut g);
        assert_eq!((g.picked.clone(), g.step), (vec!["power"], Some(0)));
        // a click is the one kind and moves on; Ctrl+click adds or takes away and stays
        assert!(!g.click_make("mcu", true) && !g.click_make("sensor", true));
        assert_eq!(g.picked, vec!["power", "mcu", "sensor"]);
        assert!(!g.click_make("mcu", true));
        assert_eq!(g.picked, vec!["power", "sensor"]);
        assert!(g.click_make("filter", false));
        assert_eq!(g.picked, vec!["filter"]);
    }
}

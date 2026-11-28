//! Questions that ask for a guess before the learner does a step ("R2 を 30k にすると、MID の電圧は?"). The right answer is not written
//! down: it is the option whose number is nearest to what the simulation gives when the step is done, so a lesson whose numbers change
//! cannot go on telling the old answer (the tests check that every question has an option close to the real number).

use super::*;

pub(in crate::schematic) struct Prediction {
    /// The lesson, and the step (index) the question is asked on.
    pub lesson: &'static str,
    pub step: usize,
    pub question: &'static str,
    /// What the learner reads, and the number it means (in `unit`).
    pub options: &'static [(&'static str, f64)],
    /// The number the question is about, from the analysis on the screen.
    pub measure: fn(&SchEditor) -> Option<f64>,
    pub unit: &'static str,
    /// Why it is so.
    pub explain: &'static str,
}

/// What the learner guessed and how it turned out (kept in the running lesson).
#[derive(Clone, Debug)]
pub(in crate::schematic) struct Verdict {
    pub right: bool,
    pub chosen: usize,
    pub actual: f64,
}

impl Prediction {
    /// The option that is nearest to `value`.
    pub(in crate::schematic) fn nearest(&self, value: f64) -> usize {
        self.options.iter().enumerate().min_by(|a, b| (a.1 .1 - value).abs().total_cmp(&(b.1 .1 - value).abs())).map_or(0, |(i, _)| i)
    }

    pub(in crate::schematic) fn verdict(&self, chosen: usize, actual: f64) -> Verdict {
        Verdict { right: self.nearest(actual) == chosen, chosen, actual }
    }

    /// The number as the verdict writes it ("3.75V").
    pub(in crate::schematic) fn show(&self, v: f64) -> String {
        format!("{:.2}{}", v, self.unit)
    }
}

pub(in crate::schematic) fn for_step(lesson: &str, step: usize) -> Option<&'static Prediction> {
    PREDICTIONS.iter().find(|p| p.lesson == lesson && p.step == step)
}

fn node_v(e: &SchEditor, node: &str) -> Option<f64> {
    e.dc.as_ref()?.outcome.as_ref().ok()?.voltage(node)
}

/// The frequency where `signal` of the AC result has fallen 3 dB below its first point (between the two points around it, on a log scale).
fn cutoff_hz(e: &SchEditor, signal: &str) -> Option<f64> {
    let r = e.ac.as_ref()?.outcome.as_ref().ok()?;
    let db = r.signal(signal)?.db();
    let target = db.first()? - 3.0103;
    let i = (1..db.len()).find(|&i| db[i] <= target)?;
    let frac = (db[i - 1] - target) / (db[i - 1] - db[i]);
    Some((r.freq[i - 1].ln() + frac * (r.freq[i].ln() - r.freq[i - 1].ln())).exp())
}

/// How far the transient `signal` goes past its final value, in percent of the step.
fn overshoot_pct(e: &SchEditor, signal: &str) -> Option<f64> {
    let r = e.tran.as_ref()?.outcome.as_ref().ok()?;
    let sg = r.signals.iter().find(|s| s.name == signal)?;
    sim_core::step_metrics(&r.time, &sg.values).ok().map(|m| m.overshoot_pct)
}

pub(in crate::schematic) const PREDICTIONS: &[Prediction] = &[
    Prediction {
        lesson: "divider",
        step: 1,
        question: "いま R1 = R2 = 10k で、MID は 2.5V です。R2 だけを 30k にすると、MID の電圧はどうなると思いますか?",
        options: &[("2.5V のまま", 2.5), ("約 3.75V に上がる", 3.75), ("約 1.25V に下がる", 1.25), ("5V になる", 5.0)],
        measure: |e| node_v(e, "MID"),
        unit: "V",
        explain: "出力は 電源 × R2 ÷ (R1 + R2) です。R2 を大きくすると、R2 にかかる電圧の割合が増えます (5 × 30k ÷ 40k = 3.75V)。R2 をどれだけ大きくしても、電源の 5V は超えません。",
    },
    Prediction {
        lesson: "led",
        step: 1,
        question: "R1 を 330Ω から 100Ω に小さくすると、LED に流れる電流 (いま約 9mA) はどうなると思いますか?",
        options: &[("9mA のまま", 9.0), ("約 30mA (3 倍)", 30.0), ("約 3mA (1/3)", 3.0), ("約 90mA (10 倍)", 90.0)],
        measure: |e| Some(e.dc.as_ref()?.outcome.as_ref().ok()?.element("D1")?.current.abs() * 1e3),
        unit: "mA",
        explain: "電流は (電源 − LED の電圧) ÷ R1 です。LED の電圧は 2V ほどで、あまり変わりません。R1 を 1/3.3 にすると、電流はほぼ 3 倍になります (10 倍にはなりません。LED の電圧が、電流とともに少し上がるためです)。LED は 20mA あたりが定格の目安です。",
    },
    Prediction {
        lesson: "zener",
        step: 1,
        question: "負荷 R2 を 1kΩ から 100Ω (重い負荷) にすると、出力 VOUT (いま約 5.0V) はどうなると思いますか?",
        options: &[("5.0V のまま (ツェナーが支える)", 5.0), ("約 3.6V に下がる", 3.6), ("約 4.5V に下がる", 4.5), ("約 9V に上がる", 9.0)],
        measure: |e| node_v(e, "VOUT"),
        unit: "V",
        explain: "R1 (150Ω) と R2 (100Ω) で分けると、9V × 100 ÷ 250 = 3.6V です。ツェナーの電圧 (約 5.1V) に届かないので、ツェナーに電流が流れず、安定化が働きません。ツェナーは、負荷に流す電流のあとに、まだ余りがあるときだけ、電圧を支えます。",
    },
    Prediction {
        lesson: "emitter_follower",
        step: 1,
        question: "負荷 R2 を 220Ω から 47Ω (必要な電流は約 5 倍) にすると、出力 VOUT (いま約 4.2V) はどうなると思いますか?",
        options: &[("ほとんど変わらない (約 4.0V)", 4.0), ("約 3.5V に下がる", 3.5), ("約 2.2V (半分) に下がる", 2.2), ("約 0.7V に下がる", 0.7)],
        measure: |e| node_v(e, "VOUT"),
        unit: "V",
        explain: "トランジスタが、ベースに流れる小さな電流を 100 倍ほどにして、負荷へ流してくれます。ツェナーの電圧 (約 4.9V) からベース-エミッタ間の 0.7V ほどを引いた電圧のまま、ほとんど変わりません。ツェナーに負荷を直接つないだ前の回路 (重い負荷で崩れる) との違いです。",
    },
    Prediction {
        lesson: "coin_cell",
        step: 1,
        question: "R1 を 100Ω から 10Ω にして、LED に流れる電流を増やすと、電池の端子電圧 VBAT (いま約 2.86V) はどうなると思いますか?",
        options: &[("2.86V のまま", 2.86), ("約 2.5V に下がる", 2.5), ("約 1.5V に下がる", 1.5), ("約 3.0V に上がる", 3.0)],
        measure: |e| node_v(e, "VBAT"),
        unit: "V",
        explain: "電池には内部抵抗があります。電流が増えると、内部抵抗での電圧降下が増えて、端子の電圧が下がります。理想の電圧源 (内部抵抗 0) なら、電流を増やしても電圧は変わりません。これを小さくするのが、安定化電源の役目です。",
    },
    Prediction {
        lesson: "diode_curve",
        step: 2,
        question: "R1 を 150Ω から 1.5kΩ にして、D1 の電流を約 1/10 にすると、D1 のアノードの電圧 A1 (いま約 0.72V) はどうなると思いますか?",
        options: &[("0.72V のまま", 0.72), ("約 0.63V (少し下がる)", 0.63), ("約 0.07V (1/10 に下がる)", 0.07), ("0V になる", 0.0)],
        measure: |e| node_v(e, "A1"),
        unit: "V",
        explain: "ダイオードの電圧は、電流の対数に比例します。電流が 10 分の 1 になっても、電圧は 0.1V ほどしか下がりません (電流が 10 倍変わるごとに、約 0.06〜0.1V)。だから、ダイオードは「電流が変わっても、電圧がほぼ一定の部品」として使えます。",
    },
    Prediction {
        lesson: "phase_margin",
        step: 1,
        question: "出力の負荷の C1 を 10n から 1p にすると、位相余裕 (いま約 32°) はどうなると思いますか?",
        options: &[("32° のまま", 32.0), ("約 60° に増える", 60.0), ("約 90° に増える", 90.0), ("約 15° に減る", 15.0)],
        measure: |e| {
            let r = e.ac.as_ref()?.outcome.as_ref().ok()?;
            let sg = r.signal("V(OUT)")?;
            sim_core::stability_margins(&r.freq, &sg.db(), &sg.phase_deg())?.phase_margin
        },
        unit: "°",
        explain: "負荷の容量が出力抵抗と作る極が、0dB の周波数のずっと上へ動くので、位相が遅れるのはオペアンプ自身の 1 つの極だけです。極が 1 つだけなら、位相は最大でも 90° しか遅れず、余裕は約 90° になります。容量を付けると、2 つめの極が余裕を食います。",
    },
    Prediction {
        lesson: "noise",
        step: 1,
        question: "信号源の抵抗 R1 を 100k から 10k (1/10) にすると、入力換算の雑音 (いま約 41µV) はどうなると思いますか?",
        options: &[("41µV のまま", 41.0), ("約 13µV (1/√10)", 13.0), ("約 6.8µV (1/6)", 6.8), ("約 1µV (1/40)", 1.0)],
        measure: |e| Some(e.noise.as_ref()?.outcome.as_ref().ok()?.in_rms? * 1e6),
        unit: "µV",
        explain: "熱雑音だけなら、抵抗の 1/10 で雑音は 1/√10 (1/3.2) になります。ところが、ここでは、ベース電流のショット雑音が R1 を通って電圧になり、R1 に比例して効きます。R1 に比例する分と √R1 に比例する分が合わさって、1/6 ほどまで減ります。",
    },
    Prediction {
        lesson: "rc_lowpass",
        step: 1,
        question: "C1 を 159n から 10 倍の 1.59u にすると、カットオフ周波数 (いま約 1kHz) はどうなると思いますか?",
        options: &[("1kHz のまま", 1000.0), ("約 100Hz に下がる", 100.0), ("約 316Hz に下がる", 316.0), ("約 10kHz に上がる", 10000.0)],
        measure: |e| cutoff_hz(e, "V(N$2)"),
        unit: "Hz",
        explain: "カットオフは 1 ÷ (2π × R × C) です。C を 10 倍にすると、ちょうど 1/10 になります (316Hz は 10 倍の平方根で、よくある思い違いです)。コンデンサが大きいほど、低い周波数から信号を逃がします。",
    },
    Prediction {
        lesson: "rlc",
        step: 1,
        question: "R1 を 20Ω から 100Ω にすると、C1 の電圧の行き過ぎ (いま約 35%) はどうなると思いますか?",
        options: &[("35% のまま", 35.0), ("約 15% に減る", 15.0), ("0% (行き過ぎなし)", 0.0), ("約 70% に増える", 70.0)],
        measure: |e| overshoot_pct(e, "V(N$3)"),
        unit: "%",
        explain: "抵抗が大きいほど、振動のエネルギーを熱にして逃がします (ダンピング)。100Ω では抵抗が十分に大きく、振動が始まる前に落ち着いて、行き過ぎがなくなります。代わりに、立ち上がりはゆっくりになります。",
    },
    // the foundation lessons: each question is one of the ideas learners hold most often (the current is used up, only what is near the change
    // changes, the battery gives a fixed current, no current means no voltage), asked before the learner sees the answer
    Prediction {
        lesson: "basics_current",
        step: 1,
        question: "R1 を 1k から 3.3k にすると、R1 の後ろにある R2 の電流 (いま 2.5mA) はどうなると思いますか?",
        options: &[("2.5mA のまま (R2 は R1 の後ろなので変わらない)", 2.5), ("約 1.16mA (R1 と同じに減る)", 1.16), ("約 0.5mA (R1 で使われて、ほとんど残らない)", 0.5)],
        measure: |e| super::foundation::current_ma(e, "R2"),
        unit: "mA",
        explain: "直列の道では、電流はどこでも同じです。R1 が流れにくくなると、道全体の流れが減り、R2 の電流も R1 と同じ 5V ÷ (3.3k + 1k) ≒ 1.16mA になります。電流は部品で使われて減るものではありません。部品で使われる (熱になる) のは、電圧の差のぶんです。",
    },
    Prediction {
        lesson: "basics_current",
        step: 2,
        question: "R1 を 1k に戻し (R2 の電流は 2.5mA)、別の道の R3 を 10k から 1k にすると、R2 の電流はどうなると思いますか?",
        options: &[("2.5mA のまま", 2.5), ("約 1.25mA (電池の電流を R3 と分け合って減る)", 1.25), ("約 0.4mA (ほとんど R3 に取られる)", 0.4)],
        measure: |e| super::foundation::current_ma(e, "R2"),
        unit: "mA",
        explain: "電池が保つのは電圧 (5V) で、電流ではありません。R3 の道を流れやすくすると、電池はその分だけ多く電流を出し (2.5mA + 5mA = 7.5mA)、R1 と R2 の道には今までどおり 5V がかかって 2.5mA が流れます。決まった量の電流を分け合うのではありません。",
    },
    Prediction {
        lesson: "basics_open",
        step: 1,
        question: "R2 を 1G (10 億 Ω。電球が切れたのと同じ) にすると、MID の電圧 (いま 2.5V) はどうなると思いますか?",
        options: &[("0V (電流が流れないので、電圧も無い)", 0.0), ("2.5V のまま", 2.5), ("約 5V (電池の電圧がまるごと)", 5.0)],
        measure: |e| node_v(e, "MID"),
        unit: "V",
        explain: "電流がほとんど流れないので、R1 の両端の電圧は I × R でほぼ 0V です。だから MID は IN と同じ 5V になり、切れた R2 の両端に、電池の電圧がまるごとかかります。電流が流れていなくても、電圧 (2 点の高さの差) はあります。",
    },
    Prediction {
        lesson: "basics_open",
        step: 2,
        question: "R2 を 1k に戻し (R1 の電流は 2.5mA)、MID と GND の間の R3 を 1G から 1k にすると、R1 の電流はどうなると思いますか?",
        options: &[("2.5mA のまま (R3 は R1 から遠いので)", 2.5), ("約 3.3mA に増える", 3.33), ("約 1.7mA に減る (電流が R3 に分かれる)", 1.67)],
        measure: |e| super::foundation::current_ma(e, "R1"),
        unit: "mA",
        explain: "MID から下が、R2 と R3 の並列で 500Ω になり、回路全体の抵抗が 1.5kΩ に下がります。電池から出る電流は 5V ÷ 1.5kΩ ≒ 3.33mA に増え、それが全部 R1 を通ります。離れた所の変化も、回路全体に効きます。",
    },
    Prediction {
        lesson: "kirchhoff",
        step: 1,
        question: "R3 を 2k から 1k にすると、R1 を流れる電流 (いま 5.4mA) はどうなると思いますか?",
        options: &[("5.4mA のまま", 5.4), ("6mA に増える", 6.0), ("約 10.8mA (2 倍) に増える", 10.8), ("約 3.6mA に減る", 3.6)],
        measure: |e| super::foundation::current_ma(e, "R1"),
        unit: "mA",
        explain: "A から下が 1k と 1k の並列で 500Ω になり、全体は 1k + 500Ω = 1.5kΩ、R1 の電流は 9V ÷ 1.5kΩ = 6mA です。R3 だけが 2 倍流れやすくなっても、R1 があるので、全体の電流は 2 倍にはなりません。A で R2 と R3 に 3mA ずつ分かれ、和は 6mA (電流則) です。",
    },
    Prediction {
        lesson: "kirchhoff",
        step: 2,
        question: "V1 を 9V から 12V にすると、R1 の両端の電圧と A の電圧 (R2 の両端の電圧) を足した値は、どうなると思いますか?",
        options: &[("9V のまま", 9.0), ("12V (電池の電圧と同じ)", 12.0), ("約 16V (それぞれが増えて、もっと大きくなる)", 16.0)],
        measure: super::foundation::kirchhoff_loop_sum,
        unit: "V",
        explain: "電池 → R1 → R2 → 電池と 1 周すると、電池が上げた電圧と、部品が下げた電圧の和は等しくなります (電圧則)。電池を 12V にすると、R1 と R2 の電圧はそれぞれ増えますが、和はちょうど 12V です。",
    },
    Prediction {
        lesson: "thevenin",
        step: 1,
        question: "負荷 RL を 1G にして (外して) から、A の電圧 (いま約 3.33V) はどうなると思いますか?",
        options: &[("3.33V のまま", 3.33), ("5V に上がる", 5.0), ("10V (電池と同じ) に上がる", 10.0), ("0V になる", 0.0)],
        measure: |e| node_v(e, "A"),
        unit: "V",
        explain: "負荷を外すと、A から下は R2 (1k) だけになり、R1 と R2 で 10V を半分に分けて 5V です。これが開放電圧で、テブナンの等価回路の電池の電圧 VTH になります。R1 があるので、電池の 10V までは上がりません。",
    },
    Prediction {
        lesson: "thevenin",
        step: 2,
        question: "負荷 RL を 0.001Ω にして (ショートして) から、RL を流れる電流はどうなると思いますか?",
        options: &[("10mA", 10.0), ("20mA", 20.0), ("5mA", 5.0), ("とても大きい (数 A)", 2000.0)],
        measure: |e| super::foundation::current_ma(e, "RL"),
        unit: "mA",
        explain: "A をショートすると、R2 の両端は 0V で R2 には流れず、電池の 10V が R1 (1k) だけにかかって 10mA が流れ、それが全部 RL を通ります。これが短絡電流です。R1 が電流を制限するので、ショートしても大きな電流にはなりません。",
    },
    Prediction {
        lesson: "ac_sine",
        step: 1,
        question: "V2 (直流) を 10V にすると、山が 10V の交流で温まる R1 と比べて、R2 はどれだけ温まると思いますか? (R1 の平均の電力を 1 とした R2 の電力)",
        options: &[("同じ (1 倍)", 1.0), ("約 1.4 倍 (√2 倍)", 1.414), ("2 倍", 2.0), ("半分 (0.5 倍)", 0.5)],
        measure: super::ac_basics::heat_ratio,
        unit: "倍",
        explain: "電力は 電圧 × 電圧 ÷ 抵抗 なので、電圧の 2 乗の平均で決まります。直流の 10V はいつも 10V で 100mW (1kΩ)。山 10V の正弦波は 0V の近くにいる時間もあり、2 乗の平均は 山 × 山 ÷ 2 なので 50mW です。山が同じでも、直流は交流の 2 倍温めます。",
    },
    Prediction {
        lesson: "ac_phase",
        step: 1,
        question: "C1 を 159n から 1.59u (10 倍) にすると、OUT の山 (いま約 0.71V) はどうなると思いますか?",
        options: &[("約 0.71V のまま", 0.71), ("約 0.1V に下がる", 0.1), ("約 1V に上がる", 1.0), ("約 0.35V に下がる", 0.35)],
        measure: |e| super::ac_basics::settled_peak(e, "V(OUT)"),
        unit: "V",
        explain: "コンデンサのリアクタンスは Xc = 1 ÷ (2π f C) で、容量を 10 倍にすると 1/10 の 100Ω になります。全体のインピーダンスは √(1000² + 100²) ≒ 1kΩ で電流は約 1mA、C1 の両端は 1mA × 100Ω ≒ 0.1V です。",
    },
    Prediction {
        lesson: "ac_phase",
        step: 2,
        question: "C1 を 15.9n (はじめの 1/10) にすると、OUT の山はどうなると思いますか?",
        options: &[("ほぼ 1V (入力とほぼ同じ)", 1.0), ("約 0.71V のまま", 0.71), ("約 0.1V に下がる", 0.1), ("約 0.07V に下がる", 0.07)],
        measure: |e| super::ac_basics::settled_peak(e, "V(OUT)"),
        unit: "V",
        explain: "容量を 1/10 にすると、リアクタンスは 10 倍の 10kΩ です。全体のインピーダンス √(1000² + 10000²) ≒ 10.05kΩ のほとんどが C1 なので、入力の電圧のほとんど (約 0.995V) が C1 の両端に出ます。",
    },
];

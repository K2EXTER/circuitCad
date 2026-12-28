//! The lessons of AC basics (the foundation path's stage 4, before the rectifier): a sine wave, its period and frequency, and its RMS value
//! as the DC that heats a resistor as much (`ac_sine`); then the phase lag and the impedance of R and C in series (`ac_phase`). Both use
//! the transient run only, so the waves are seen as they are; the questions (`predict.rs`) read the numbers from the run.

use super::conditions::*;
use super::*;

/// The settled part of a transient signal (from `from` of the run to its end): (times, values).
fn tail<'a>(e: &'a SchEditor, name: &str, from: f64) -> Option<(&'a [f64], &'a [f64])> {
    let r = e.tran.as_ref()?.outcome.as_ref().ok()?;
    let s = r.signal(name)?;
    let t_end = *r.time.last()?;
    let i = r.time.iter().position(|t| *t >= t_end * from)?;
    Some((&r.time[i..], &s.values[i..]))
}

/// The mean of v² over the whole run (by the trapezoid rule), in V².
fn mean_square(e: &SchEditor, name: &str) -> Option<f64> {
    let (t, v) = tail(e, name, 0.0)?;
    let span = t.last()? - t.first()?;
    if span <= 0.0 {
        return None;
    }
    let area: f64 = t.windows(2).zip(v.windows(2)).map(|(t, v)| (t[1] - t[0]) * (v[0] * v[0] + v[1] * v[1]) / 2.0).sum();
    Some(area / span)
}

/// The heat in R2 (on the DC source) over the heat in R1 (on the sine), from the run: both resistors are 1 kΩ, so it is the ratio of the mean squares.
pub(in crate::schematic) fn heat_ratio(e: &SchEditor) -> Option<f64> {
    Some(mean_square(e, "V(DC)")? / mean_square(e, "V(AC)")?)
}

/// The peak of `name` in the last quarter of the run (after the start has died away), in volts.
pub(in crate::schematic) fn settled_peak(e: &SchEditor, name: &str) -> Option<f64> {
    let (_, v) = tail(e, name, 0.75)?;
    Some(v.iter().copied().fold(f64::MIN, f64::max))
}

/// How late the peak of OUT comes after a peak of IN, in the last quarter of the run, in seconds: the first peak of IN, then the highest
/// point of OUT in the `period` after it.
#[cfg(test)]
pub(in crate::schematic) fn peak_lag(e: &SchEditor, period: f64) -> Option<f64> {
    let (t, vin) = tail(e, "V(IN)", 0.75)?;
    let (_, vout) = tail(e, "V(OUT)", 0.75)?;
    let top = |v: &[f64], from: f64, to: f64| (0..v.len()).filter(|i| t[*i] >= from && t[*i] < to).max_by(|a, b| v[*a].total_cmp(&v[*b]));
    let a = top(vin, t[0], t[0] + period)?;
    let b = top(vout, t[a], t[a] + period)?;
    Some(t[b] - t[a])
}

pub(super) const AC_SINE: Lesson = Lesson {
    id: "ac_sine",
    title: "95. 交流の基礎 1: 正弦波・周期・実効値",
    goal: "交流の電圧が正弦波で行き来する様子を過渡解析で見て、山の高さ (最大値)・1 回の繰り返しの時間 (周期)・1 秒の回数 (周波数) を読みます。山が 10V の交流と同じだけ抵抗を温める直流の電圧 (実効値) を、予想してから確かめます",
    summary: "電池の電圧 (直流) はいつも同じ向き・同じ大きさですが、コンセントの電圧 (交流) は、+ と − を行き来します。形は正弦波 (サイン波) で、1 回の繰り返しにかかる時間を周期、1 秒に繰り返す回数を周波数 (Hz) といいます。周波数 = 1 ÷ 周期 で、50Hz なら周期は 20ms です (東日本は 50Hz、西日本は 60Hz)。交流の大きさの表し方はいくつかあります。山の高さが最大値、山から谷までが p-p (ピークツーピーク) です。もう 1 つが実効値で、「同じ抵抗を、同じだけ温める直流の電圧」です。交流は 0V の近くにいる時間があるので、山と同じ電圧の直流よりも温める力が弱く、正弦波の実効値は 最大値 ÷ √2 (約 0.707 倍) です。家のコンセントの 100V は実効値で、山は約 141V あります。テスタの交流のレンジが示すのも実効値です。この回路は、左が交流の電源 V1 (山 10V・50Hz) と電球の代わりの抵抗 R1 (1kΩ)、右が直流の電源 V2 (いまは 5V) と同じ抵抗 R2 (1kΩ) です。",
    limits: &[
        "電源は、ひずみのない理想の正弦波です。実物のコンセントの電圧は、たくさんの機器の電流で波の頭が少しつぶれていて、実効値と最大値の比も √2 から少しずれます。",
        "温める力は、過渡解析の 60ms (3 周期) の平均の電力で比べています。実物の電球は温まるのに時間がかかり、50Hz の交流では明るさがほとんど揺れずに見えますが、速く測ると 1 秒に 100 回 明るさが揺れています。",
        "抵抗は値が一定の理想の部品です。実物の電球は、温まると抵抗が大きくなるので、電力は電圧の 2 乗のとおりには増えません。それでも、同じ電球を同じだけ光らせる直流の電圧が実効値であることは変わりません。",
    ],
    real: &[
        "安全: コンセントの 100V は使いません。感電すると命にかかわります。実機では、低い電圧の交流 (信号発生器や、小さなトランスの出力) だけを使います。",
        "用意するもの: 信号発生器 (または 9V 以下の交流のアダプタ)、オシロスコープ、テスタ、抵抗 1kΩ。",
        "オシロで交流の波を見て、山の高さと周期を読み、周波数 = 1 ÷ 周期 を計算します。テスタの交流のレンジ (V~) の表示が、山 ÷ √2 になることを確かめます。",
        "安価なテスタは、正弦波でない波 (方形波など) では実効値を正しく示しません。「True RMS」と書かれたテスタは、どんな形でも実効値を示します。",
    ],
    circuit: include_str!("../../../../../docs/examples/ac_sine.schjson"),
    setup: |e| e.set_tran_settings("60m", "50u"),
    steps: &[
        Step {
            tab: PanelTab::Analyze,
            title: "過渡解析で、交流の波を見る",
            detail: "「過渡解析を実行」を押します。V(AC) は +10V と −10V の間を正弦波で行き来し、60ms の間に 3 回繰り返しています。1 回の時間 (周期) は 20ms、周波数は 1 ÷ 0.02s = 50Hz です。V(DC) は 5V のまま平らです。",
            done: tran_fresh,
        },
        Step {
            tab: PanelTab::Draw,
            title: "V2 を 10 にして (交流の山と同じ)、温める力を比べる",
            detail: "V2 を選び、値を 10 にして「過渡解析を実行」。R2 の電力は 10V × 10V ÷ 1kΩ = 100mW です。R1 の電力は、電圧が 0V から 10V まで変わるので、平均すると 50mW にしかなりません。山が同じ 10V でも、直流のほうが 2 倍温めます。",
            done: sine_dc_at_peak,
        },
        Step {
            tab: PanelTab::Draw,
            title: "V2 を 7.07 にして (山 ÷ √2)、同じ温め方にする",
            detail: "V2 の値を 7.07 にして「過渡解析を実行」。R2 の電力は 7.07 × 7.07 ÷ 1000 ≒ 50mW で、R1 の平均の電力と同じになります。山 10V の交流は、温める力では 7.07V の直流と同じです。この 7.07V が、この交流の実効値です。波形の下の表の「AC実効値」の行にも、V(AC) は 7.07V と出ています。家のコンセントの 100V も実効値で、山は 100 × √2 ≒ 141V です。",
            done: sine_dc_at_rms,
        },
    ],
};

fn sine_dc_at_peak(e: &SchEditor) -> bool {
    value_between(e, "V2", 9.5, 10.5) && tran_fresh(e)
}

fn sine_dc_at_rms(e: &SchEditor) -> bool {
    value_between(e, "V2", 6.8, 7.3) && tran_fresh(e)
}

pub(super) const AC_PHASE: Lesson = Lesson {
    id: "ac_phase",
    title: "96. 交流の基礎 2: 位相のずれとインピーダンス",
    goal: "抵抗とコンデンサの直列に交流を加えると、コンデンサの電圧が入力より小さく、遅れて出ること (位相のずれ) を過渡解析で見ます。コンデンサの「交流の通しにくさ」(リアクタンス) が容量と周波数で変わり、抵抗と合わせた通しにくさ (インピーダンス) が出力の大きさを決めることを、予想してから確かめます",
    summary: "抵抗は、電圧をかけたその瞬間に、電圧に比例した電流を流します。コンデンサは違い、電流は電圧の変わる速さに比例します。そのため、交流ではコンデンサの電圧の波が、電流の波より 1/4 周期 (90°) 遅れます。波のずれを角度で表したものが位相で、1 周期が 360° です。コンデンサの交流の通しにくさをリアクタンスといい、Xc = 1 ÷ (2π f C) [Ω] です。周波数 f が高いほど、容量 C が大きいほど、交流を通しやすく (Xc が小さく) なります。抵抗 R とコンデンサを直列にしたときの全体の通しにくさがインピーダンス Z で、R と Xc はずれた向きの量なので、単純な和でなく Z = √(R² + Xc²) です。この回路は、交流の電源 V1 (山 1V・1kHz) → R1 (1kΩ) → OUT → C1 (159nF) → GND です。1kHz での C1 のリアクタンスは 1 ÷ (2π × 1000 × 159n) ≒ 1kΩ で、R1 と同じです。Z = √(1k² + 1k²) ≒ 1.41kΩ、電流の山は 1V ÷ 1.41kΩ ≒ 0.71mA、OUT の山は 0.71mA × 1kΩ ≒ 0.71V です。OUT の波は IN より 45° (1/8 周期 = 0.125ms) 遅れます。これは RC ローパスフィルタ (レッスン「RC ローパスフィルタ」) が、カットオフ周波数で 0.71 倍 (−3dB) になるのと同じことです。",
    limits: &[
        "コンデンサは、漏れ電流も ESR (中の抵抗) もない理想の部品です。実物のコンデンサ、とくに電解コンデンサは、高い周波数で ESR とリード線のインダクタンスが効き、リアクタンスが式どおりに下がらなくなります。",
        "過渡解析は、電源を入れた瞬間から始まります。始めの数ms は、コンデンサが充電されていく途中で、波が上か下に片寄っています。手順の数字は、片寄りが消えた後ろの 1/4 の時間で読んでいます。",
        "位相のずれを、山の時刻の差で読んでいます。1 周期の 1/8 (0.125ms) は短いので、グラフを拡大して読みます。AC 解析を使うと、大きさと位相を周波数ごとに直接グラフにできます。",
    ],
    real: &[
        "用意するもの: 信号発生器 (1kHz の正弦波)、2 チャンネルのオシロスコープ、抵抗 1kΩ、コンデンサ 0.15µF か 0.22µF (フィルムかセラミック)。",
        "オシロの 1 チャンネルを入力 (IN)、2 チャンネルをコンデンサの両端 (OUT) に当て、2 つの波の山の高さと、山の時刻の差を読みます。差 ÷ 周期 × 360° が位相のずれです。",
        "周波数を 100Hz・1kHz・10kHz と変えて、OUT の山の大きさと、ずれがどう変わるかを記録します。",
        "注意: オシロの 2 本の探り針の GND のクリップは、同じ点 (回路の GND) につなぎます。別の点につなぐと、そこがショートします。",
    ],
    circuit: include_str!("../../../../../docs/examples/ac_phase.schjson"),
    setup: |e| e.set_tran_settings("20m", "5u"),
    steps: &[
        Step {
            tab: PanelTab::Analyze,
            title: "過渡解析で、IN と OUT の波を比べる",
            detail: "「過渡解析を実行」を押します。始めの数ms は、OUT の波が上に片寄っています (コンデンサの充電の途中)。後ろの方では、OUT の山は約 0.71V で、IN (1V) より小さく、山の時刻は IN より 0.125ms (1 周期 1ms の 1/8 = 45°) 遅れています。グラフを拡大して、2 つの山の時刻の差を見てください。",
            done: tran_fresh,
        },
        Step {
            tab: PanelTab::Draw,
            title: "C1 を 1.59u にして (10 倍)、OUT の山を見る",
            detail: "C1 を選び、値を 1.59u にして「過渡解析を実行」。1kHz での C1 のリアクタンスは 1/10 の 100Ω になり、Z = √(1000² + 100²) ≒ 1005Ω です。電流は約 1mA に、OUT の山は 1mA × 100Ω ≒ 0.1V に下がります。ずれは 90° (0.25ms) 近くになります。容量が大きいほど、コンデンサは交流を通しやすく、その両端の電圧は小さくなります。",
            done: phase_big_c,
        },
        Step {
            tab: PanelTab::Draw,
            title: "C1 を 15.9n にして (元の 1/10)、OUT の山を見る",
            detail: "C1 の値を 15.9n にして「過渡解析を実行」。リアクタンスは 10 倍の 10kΩ になり、電流はほとんど C1 で決まります (Z ≒ 10.05kΩ)。OUT の山は入力とほぼ同じ約 1V に、ずれは小さく (約 6°) なります。容量を変える代わりに周波数を変えても、Xc = 1 ÷ (2π f C) なので同じことが起きます。周波数が低いほど OUT が大きいのが、RC ローパスフィルタです。",
            done: phase_small_c,
        },
    ],
};

fn phase_big_c(e: &SchEditor) -> bool {
    value_between(e, "C1", 1.4e-6, 1.8e-6) && tran_fresh(e)
}

fn phase_small_c(e: &SchEditor) -> bool {
    value_between(e, "C1", 14e-9, 18e-9) && tran_fresh(e)
}

//! "How do I pick this value?" calculators for beginners. Each returns the answer, the steps
//! behind it, cautions, and what happens when the part or the wiring goes wrong.

use crate::value::{format_value, parse_value};

#[derive(Clone, Debug, Default)]
pub struct CalcOut {
    /// What to put in the part's value field (the E24 value), when there is one.
    pub primary: Option<String>,
    /// Label / value lines (the answer and what follows from it).
    pub rows: Vec<(String, String)>,
    /// The calculation, step by step.
    pub steps: Vec<String>,
    /// Things to check about this design.
    pub cautions: Vec<String>,
    /// What typically happens when something fails (open, short, wrong value, wrong direction).
    pub faults: Vec<String>,
}

const E24: [f64; 24] = [
    1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6, 6.2, 6.8, 7.5, 8.2, 9.1,
];

/// The E24 value closest to `v` (`up`: the smallest one that is not below `v`).
pub fn e24(v: f64, up: bool) -> f64 {
    let dec = v.log10().floor();
    let mut best = f64::NAN;
    let mut err = f64::MAX;
    for d in [dec - 1.0, dec, dec + 1.0] {
        for m in E24.iter().chain(std::iter::once(&10.0)) {
            let c = m * 10f64.powf(d);
            if up && c < v * (1.0 - 1e-9) {
                continue;
            }
            let e = (c / v).ln().abs();
            if e < err {
                err = e;
                best = c;
            }
        }
    }
    // clean up float noise such as 4.700000000000001
    parse_value(&format_value(best)).unwrap_or(best)
}

fn pos(name: &str, v: f64) -> Result<f64, String> {
    if v.is_finite() && v > 0.0 { Ok(v) } else { Err(format!("{name}は 0 より大きい数にしてください")) }
}

fn r(v: f64) -> String {
    format!("{}Ω", format_value(v))
}

/// The smallest E6 value (the steps capacitors are sold in) that is not below `v`.
fn e6_up(v: f64) -> f64 {
    let dec = 10f64.powf(v.log10().floor());
    let m = [1.0, 1.5, 2.2, 3.3, 4.7, 6.8, 10.0].into_iter().find(|m| m * dec >= v * (1.0 - 1e-9)).unwrap_or(10.0);
    parse_value(&format_value(m * dec)).unwrap_or(m * dec)
}

/// LED current-limiting resistor.
pub fn led_resistor(vs: f64, vf: f64, i_ma: f64) -> Result<CalcOut, String> {
    let (vs, vf, i) = (pos("電源電圧", vs)?, pos("LEDの順方向電圧", vf)?, pos("電流", i_ma)? / 1000.0);
    if vs <= vf {
        return Err(format!("電源電圧 ({vs} V) が LED の順方向電圧 ({vf} V) 以下です。これでは LED は光りません。電源を上げるか、LED の数を減らしましょう"));
    }
    let exact = (vs - vf) / i;
    let std = e24(exact, true);
    let real_i = (vs - vf) / std;
    let p = (vs - vf) * real_i;
    let mut o = CalcOut { primary: Some(format_value(std)), ..Default::default() };
    o.rows = vec![
        ("計算上の抵抗".into(), r(exact)),
        ("使う抵抗 (E24, 切り上げ)".into(), r(std)),
        ("実際に流れる電流".into(), format!("{:.2} mA", real_i * 1000.0)),
        ("抵抗の消費電力".into(), format!("{:.1} mW", p * 1000.0)),
    ];
    o.steps = vec![
        format!("抵抗にかかる電圧 = 電源 − LED電圧 = {vs} − {vf} = {:.2} V", vs - vf),
        format!("オームの法則 R = V ÷ I = {:.2} ÷ {} mA = {}", vs - vf, i_ma, r(exact)),
        format!("市販の値 (E24) の中で、電流が目標を超えないように大きいほうへ丸めて {}", r(std)),
    ];
    if real_i > 0.020 {
        o.cautions.push("20 mA を超えています。一般的な 5mm LED の定格は 20 mA 程度なので、電流を下げてください".into());
    }
    if p > 0.125 {
        o.cautions.push(format!("抵抗の発熱が {:.0} mW あります。1/4 W (250 mW) の抵抗でも余裕が少ないので、W数の大きい抵抗にしましょう", p * 1000.0));
    }
    if real_i < 0.001 {
        o.cautions.push("電流が 1 mA を下回ると、ほとんどの LED はとても暗くなります".into());
    }
    o.cautions.push("LED の順方向電圧は色で違います (赤 約2V・緑 約2.2V・青/白 約3V)。データシートの値を使いましょう。電流は目標より少し小さくても十分明るく見えます (5 mA でも見えます)".into());
    o.faults = vec![
        "抵抗を入れ忘れる/ショートする: LED に電流が制限なく流れ、一瞬で焼損します (電流の上限は LED ではなく抵抗が決めています)".into(),
        "抵抗が大きすぎる: 暗い、または光らない".into(),
        "LED の向きが逆: 電流が流れず光りません (壊れることはほぼありません。アノード/カソードを確認)".into(),
        "電源電圧が上がった (電池 → ACアダプタなど): 抵抗の電圧が増え、電流が増えて LED が傷みます".into(),
    ];
    Ok(o)
}

/// Resistor divider: pick R1 for a given R2.
pub fn divider(vin: f64, vout: f64, r2: f64) -> Result<CalcOut, String> {
    let (vin, vout, r2) = (pos("入力電圧", vin)?, pos("出力電圧", vout)?, pos("R2", r2)?);
    if vout >= vin {
        return Err("出力電圧は入力電圧より小さくしてください。分圧で電圧を上げることはできません".into());
    }
    let r1x = r2 * (vin - vout) / vout;
    let r1 = e24(r1x, false);
    let real = vin * r2 / (r1 + r2);
    let i = vin / (r1 + r2);
    let mut o = CalcOut { primary: Some(format_value(r1)), ..Default::default() };
    o.rows = vec![
        ("計算上のR1".into(), r(r1x)),
        ("使うR1 (E24)".into(), r(r1)),
        ("実際の出力電圧".into(), format!("{real:.3} V")),
        ("分圧に流れ続ける電流".into(), format!("{:.3} mA", i * 1000.0)),
    ];
    o.steps = vec![
        "分圧の式: Vout = Vin × R2 ÷ (R1 + R2)".into(),
        format!("R1 について解くと R1 = R2 × (Vin − Vout) ÷ Vout = {} × {:.3} ÷ {} = {}", r(r2), vin - vout, vout, r(r1x)),
        format!("E24 の最も近い値 {} を使うと、出力は {real:.3} V (目標との差 {:+.1} %)", r(r1), (real / vout - 1.0) * 100.0),
    ];
    o.cautions.push(format!("出力につなぐ負荷の抵抗が R2 ({}) より十分大きい (10 倍以上) ことを確認してください。小さいと電圧が大きく下がります", r(r2)));
    if i > 0.001 {
        o.cautions.push("分圧に 1 mA 以上流れ続けます。電池駆動なら R1・R2 を 10 倍にして電流を減らすのも手です (その代わり負荷の影響を受けやすくなります)".into());
    }
    o.cautions.push("分圧は電源には使えません。大きな電流を取り出すとすぐ電圧が落ちます。電力が必要ならレギュレータを使いましょう".into());
    o.faults = vec![
        "負荷をつないだ: 負荷が R2 と並列になり、出力電圧が設計より下がります (「負荷効果」。DC解析で確かめられます)".into(),
        "R1 が断線 (オープン): 出力が 0 V になります。R2 が断線なら出力が入力電圧まで上がり、後ろの回路を壊すことがあります".into(),
        "R1 か R2 がショート: 出力が入力電圧または 0 V に張り付きます".into(),
        "抵抗の誤差 (±5 % など) で出力もずれます。「温度とばらつき」のばらつき解析で何 V ずれるか見られます".into(),
    ];
    Ok(o)
}

/// RC low-pass (or high-pass) filter: resistor for a given capacitor and cutoff.
pub fn rc_filter(fc: f64, c: f64) -> Result<CalcOut, String> {
    let (fc, c) = (pos("カットオフ周波数", fc)?, pos("コンデンサ", c)?);
    let rx = 1.0 / (2.0 * std::f64::consts::PI * fc * c);
    let rs = e24(rx, false);
    let real = 1.0 / (2.0 * std::f64::consts::PI * rs * c);
    let mut o = CalcOut { primary: Some(format_value(rs)), ..Default::default() };
    o.rows = vec![
        ("計算上のR".into(), r(rx)),
        ("使うR (E24)".into(), r(rs)),
        ("実際のカットオフ".into(), format!("{}Hz", format_value(real))),
        ("時定数 τ = RC".into(), format!("{}s", format_value(rs * c))),
    ];
    o.steps = vec![
        "カットオフ周波数 fc = 1 ÷ (2π × R × C)  (ここでゲインが約 0.7 倍 = −3 dB)".into(),
        format!("R = 1 ÷ (2π × {}Hz × {}F) = {}", format_value(fc), format_value(c), r(rx)),
    ];
    if !(1e3..=1e6).contains(&rs) {
        o.cautions.push("抵抗は 1 kΩ〜1 MΩ に収めると扱いやすくなります。外れるときはコンデンサの値を変えて計算し直しましょう (R が小さいと前段の負担が大きく、大きいとノイズを拾いやすい)".into());
    }
    o.cautions.push("後ろにつなぐ回路の入力抵抗が R の 10 倍以上ないと、カットオフがずれます".into());
    o.cautions.push("ローパスは「R を直列・C を GND 側」、ハイパスは「C を直列・R を GND 側」です。同じ式でカットオフが決まります".into());
    o.faults = vec![
        "コンデンサの容量抜けや誤差 (セラミックは ±20 % や、電圧で容量が減るものもあります): カットオフが動きます".into(),
        "C が断線: ローパスは何も減衰しません。C がショート: 出力が GND に落ちます".into(),
        "電解コンデンサを逆向きにつなぐ: 発熱・破裂の恐れがあります。極性に注意".into(),
    ];
    Ok(o)
}

/// 78xx-style linear regulator: capacitors and heat.
pub fn regulator(vin: f64, vout: f64, i_ma: f64) -> Result<CalcOut, String> {
    let (vin, vout, i) = (pos("入力電圧", vin)?, pos("出力電圧", vout)?, pos("出力電流", i_ma)? / 1000.0);
    if vin <= vout {
        return Err("入力電圧は出力電圧より高くする必要があります (78xx 系はあと 2〜3 V 以上の余裕が必要です)".into());
    }
    let p = (vin - vout) * i;
    let mut o = CalcOut { primary: Some("100n".into()), ..Default::default() };
    o.rows = vec![
        ("入力側コンデンサ".into(), "0.33 µF 以上 (セラミック 330n〜10µ)".into()),
        ("出力側コンデンサ".into(), "0.1 µF 以上 (100n。電解 10µ〜100µ を追加すると負荷変動に強い)".into()),
        ("レギュレータの発熱".into(), format!("{p:.2} W")),
        ("効率 (出力 ÷ 入力)".into(), format!("{:.0} %", vout / vin * 100.0)),
    ];
    o.steps = vec![
        format!("リニアレギュレータは余った電圧を熱にします: 発熱 = (Vin − Vout) × I = ({vin} − {vout}) × {i_ma} mA = {p:.2} W"),
        "コンデンサは、入力側は配線が長いときの発振防止、出力側は負荷が急に変わったときの電圧の揺れ抑制が目的です (データシート推奨値を優先)".into(),
    ];
    if vin - vout < 2.0 {
        o.cautions.push("入力と出力の差が 2 V 未満です。78xx 系は差が小さいと出力が下がります。低ドロップアウト (LDO) 品を検討してください".into());
    }
    if p > 1.0 {
        o.cautions.push("発熱が 1 W を超えます。TO-220 でも放熱板がほぼ必須です。入力電圧を下げる、スイッチングレギュレータにする、などを検討しましょう".into());
    } else if p > 0.5 {
        o.cautions.push("発熱が 0.5 W を超えます。小さなパッケージでは熱くなるので、触って確かめましょう".into());
    }
    if vin > 35.0 {
        o.cautions.push("78xx の入力は 35 V が上限の品が多いです。データシートで最大入力電圧を確認してください".into());
    }
    o.cautions.push("コンデンサはレギュレータの足のすぐ近くに置きます。基板では配線が長いと効果が減ります".into());
    o.faults = vec![
        "出力コンデンサが無い/遠い: 発振して出力がノイズだらけになることがあります".into(),
        "放熱が足りない: 熱保護で出力が止まる/不安定になる。長く使うと寿命が縮みます".into(),
        "入力の電源より出力が高くなる (出力側に電源が残る): 逆流でレギュレータが壊れることがあります。大きな出力コンデンサがある場合は保護ダイオードを検討".into(),
        "入出力の向きを逆にする: 壊れます。ピン配置 (IN・GND・OUT) を確認".into(),
    ];
    Ok(o)
}

/// Heat of a linear regulator (or any part that burns (Vin - Vout) x I): junction temperature and the heat sink it needs.
pub fn heat_design(vin: f64, vout: f64, i_ma: f64, theta_ja: f64, theta_jc: f64, t_amb: f64, t_jmax: f64) -> Result<CalcOut, String> {
    let (vin, vout, i) = (pos("入力電圧", vin)?, pos("出力電圧", vout)?, pos("電流", i_ma)? / 1000.0);
    let (theta_ja, theta_jc) = (pos("熱抵抗 θja", theta_ja)?, pos("熱抵抗 θjc", theta_jc)?);
    if vin <= vout {
        return Err("入力電圧は出力電圧より高くしてください (差が熱になります)".into());
    }
    if t_jmax <= t_amb {
        return Err(format!("最大接合温度 ({t_jmax} ℃) は周囲温度 ({t_amb} ℃) より高くしてください"));
    }
    let p = (vin - vout) * i;
    let rise = p * theta_ja;
    let tj = t_amb + rise;
    // keep 20 % below the maximum junction temperature
    let tj_goal = t_jmax - 0.2 * (t_jmax - t_amb);
    let p_free = (tj_goal - t_amb) / theta_ja;
    let theta_cs = 1.0;
    let theta_total = (tj_goal - t_amb) / p;
    let theta_sa = theta_total - theta_jc - theta_cs;
    let mut o = CalcOut::default();
    o.rows = vec![
        ("発熱 P".into(), format!("{p:.2} W")),
        ("温度上昇 (放熱板なし)".into(), format!("{rise:.0} ℃")),
        ("接合部の温度 Tj".into(), format!("{tj:.0} ℃ (上限 {t_jmax:.0} ℃)")),
        ("放熱板なしで使える電力".into(), format!("{p_free:.2} W")),
    ];
    o.steps = vec![
        format!("発熱 P = (Vin − Vout) × I = ({vin} − {vout}) × {i_ma} mA = {p:.2} W"),
        format!("温度上昇 = P × θja = {p:.2} × {theta_ja} = {rise:.0} ℃。Tj = 周囲 {t_amb} ℃ + {rise:.0} = {tj:.0} ℃"),
        format!("余裕を見て、Tj を {tj_goal:.0} ℃ (上限の手前 2 割) 以下にしたい。放熱板なしで使えるのは P ≦ ({tj_goal:.0} − {t_amb}) ÷ {theta_ja} = {p_free:.2} W"),
    ];
    if tj <= tj_goal {
        o.rows.push(("判定".into(), "放熱板なしで使えます".into()));
    } else if theta_sa > 0.0 {
        o.rows.push(("必要な放熱板の熱抵抗".into(), format!("{theta_sa:.1} ℃/W 以下")));
        o.steps.push(format!(
            "放熱板をつけると、熱は 接合部 → ケース (θjc {theta_jc}) → 放熱板 (取り付け {theta_cs}) → 空気 の順に逃げる。全体 {theta_total:.1} ℃/W 以下にするので、放熱板は {theta_total:.1} − {theta_jc} − {theta_cs} = {theta_sa:.1} ℃/W 以下"
        ));
        o.cautions.push("放熱板をつけても足りないほどの熱です。入力電圧を下げる、スイッチングレギュレータにする、電流を減らす、のほうが現実的です".into());
    } else {
        o.rows.push(("判定".into(), "放熱板をつけても足りません".into()));
        o.cautions.push("熱が大きすぎて、放熱板でも間に合いません。入力電圧を下げる (差を小さくする)、スイッチングレギュレータにする、のどちらかです".into());
    }
    if tj > t_jmax {
        o.cautions.push(format!("放熱板なしだと Tj が上限 {t_jmax:.0} ℃ を超えます。多くのレギュレータは、熱保護で出力が止まります"));
    }
    o.cautions.push("θja は、基板の銅箔の広さや風で大きく変わります。データシートの値は目安として使い、実際は温度を測って確かめます".into());
    o.faults = vec![
        "放熱が足りない: 熱保護で出力が止まる、止まっては復帰を繰り返す (出力が震える)。保護がない部品は壊れる".into(),
        "放熱板の取り付けがゆるい/グリスなし: θcs が大きくなって温度が下がらない".into(),
        "周囲が高温 (箱の中): 周囲温度の分だけ Tj が上がる。25 ℃ でなく 40〜50 ℃ で見積もる".into(),
    ];
    Ok(o)
}

/// The largest copper area (mm², beyond the part's own pads) the cooling calculator offers: about what lies within the 20 mm the
/// board's copper is counted in (`pcb_core::heat_copper::REACH_MM`) on one layer.
const COPPER_MAX_MM2: f64 = 1600.0;
/// The area the copper formula was fitted up to (1 in², the last datasheet point of `pcb_core::heat_copper`).
const COPPER_FITTED_MM2: f64 = 645.0;

/// Cooling from the power a part loses: the junction temperature with nothing added, and what brings it below the goal (20 % under the
/// maximum, as in [`heat_design`]): the board copper joined to its pins (`copper(area mm², thickness µm)` gives the conductance W/K that
/// copper adds beside the part's own θ; the app and the CLI pass `pcb_core::heat_copper::copper_conductance`), or a heat sink.
pub fn cooling_design(p_w: f64, theta_own: f64, theta_jc: f64, t_amb: f64, t_jmax: f64, copper_um: f64, copper: fn(f64, f64) -> f64) -> Result<CalcOut, String> {
    let (p, theta_own, theta_jc, copper_um) = (pos("損失", p_w)?, pos("熱抵抗 θja", theta_own)?, pos("熱抵抗 θjc", theta_jc)?, pos("銅箔の厚さ", copper_um)?);
    if t_jmax <= t_amb {
        return Err(format!("最大接合温度 ({t_jmax} ℃) は周囲温度 ({t_amb} ℃) より高くしてください"));
    }
    let tj_bare = t_amb + p * theta_own;
    let tj_goal = t_jmax - 0.2 * (t_jmax - t_amb);
    let theta_total = (tj_goal - t_amb) / p;
    let with = |a: f64| crate::split_theta(theta_own, theta_jc, copper(a, copper_um), 0.0);
    let mut o = CalcOut::default();
    o.rows = vec![
        ("損失 P".into(), format!("{p:.2} W")),
        ("何もしないときの Tj".into(), format!("{tj_bare:.0} ℃ (上限 {t_jmax:.0} ℃)")),
        ("目標の Tj".into(), format!("{tj_goal:.0} ℃ 以下")),
        ("全体の熱抵抗の上限".into(), format!("{theta_total:.1} ℃/W")),
    ];
    o.steps = vec![
        format!("何もしないとき: Tj = 周囲 {t_amb} ℃ + P × θja = {t_amb} + {p:.2} × {theta_own} = {tj_bare:.0} ℃"),
        format!("余裕を見て、Tj を {tj_goal:.0} ℃ (上限の手前 2 割) 以下にしたい。熱抵抗の全体を ({tj_goal:.0} − {t_amb}) ÷ {p:.2} = {theta_total:.1} ℃/W 以下にする"),
    ];
    if theta_own <= theta_total {
        o.rows.push(("判定".into(), "銅を広げなくても、放熱板なしでも使えます".into()));
    } else {
        // the copper: the conductance it must add beyond the case, and the area that gives it (the formula grows with the area: bisection)
        let jc = theta_jc.min(theta_own);
        let theta_ca = theta_own - jc;
        let g_need = if theta_total > jc { 1.0 / (theta_total - jc) - 1.0 / theta_ca } else { f64::INFINITY };
        o.steps.push(format!(
            "銅で冷やす: 銅はケースから先の熱の道 (ケース → 空気 θca = θja − θjc = {theta_own} − {jc} = {theta_ca:.1} ℃/W) と並列 (コンダクタンス G)。θ = θjc + 1 ÷ (1 ÷ θca + G) なので、G = 1 ÷ ({theta_total:.1} − {jc}) − 1 ÷ {theta_ca:.1} = {:.4} W/K が要る",
            g_need
        ));
        if !g_need.is_finite() || copper(COPPER_MAX_MM2, copper_um) < g_need {
            o.rows.push(("要る銅の面積".into(), format!("{COPPER_MAX_MM2:.0} mm² でも足りません (放熱板が要ります)")));
            o.steps.push(format!("ピンにつながる銅を {COPPER_MAX_MM2:.0} mm² (部品のまわり 20 mm 以内、1 層) まで広げても、熱抵抗は {:.1} ℃/W までしか下がらない", with(COPPER_MAX_MM2)));
        } else {
            let (mut lo, mut hi) = (0.0, COPPER_MAX_MM2);
            for _ in 0..60 {
                let mid = 0.5 * (lo + hi);
                if copper(mid, copper_um) < g_need { lo = mid } else { hi = mid }
            }
            let side = hi.sqrt();
            o.rows.push(("要る銅の面積".into(), format!("{hi:.0} mm² (約 {side:.0} × {side:.0} mm、パッドのほかに)")));
            o.steps.push(format!(
                "その G になる銅の面積は {hi:.0} mm² (銅箔 {copper_um} µm。データシートの曲線に合わせた式 G = k·A^n から逆に解いた)。ピンにつながる銅 (ベタや太い配線) をこれだけ広げる"
            ));
            if hi > COPPER_FITTED_MM2 {
                o.cautions.push(format!("要る銅が {COPPER_FITTED_MM2:.0} mm² (1 平方インチ) を超えました。銅の式は 1 平方インチまでのデータシートの点で作ったので、その先は外挿で、実際はこれより効きにくいことがあります"));
            }
        }
        // the heat sink: junction -> case -> sink (mounting about 1 ℃/W) -> air
        let theta_cs = 1.0;
        let theta_sa = theta_total - theta_jc - theta_cs;
        if theta_sa > 0.0 {
            o.rows.push(("または、放熱板の熱抵抗".into(), format!("{theta_sa:.1} ℃/W 以下")));
            o.steps.push(format!("放熱板で冷やす: 接合部 → ケース (θjc {theta_jc}) → 放熱板 (取り付け 約 {theta_cs}) → 空気。放熱板は {theta_total:.1} − {theta_jc} − {theta_cs} = {theta_sa:.1} ℃/W 以下"));
        } else {
            o.rows.push(("または、放熱板".into(), "放熱板でも足りません".into()));
            o.cautions.push(format!("θjc ({theta_jc} ℃/W) と取り付けだけで、全体の上限 {theta_total:.1} ℃/W を使い切ります。損失を減らす (電圧の差を小さくする、部品を分ける) か、θjc の小さい部品にします"));
        }
    }
    // how the temperature falls as the copper grows
    let areas = [0.0, 100.0, 300.0, COPPER_FITTED_MM2, COPPER_MAX_MM2];
    let table: Vec<String> = areas.iter().map(|&a| { let th = with(a); format!("{a:.0} mm² → {th:.0} ℃/W・{:.0} ℃", t_amb + p * th) }).collect();
    o.steps.push(format!("銅の面積と熱抵抗・Tj (放熱板なし): {}", table.join(" / ")));
    o.cautions.push("銅の効き目は、1 つのデータシート (SOT-223 の曲線) に合わせた目安です。風・まわりの部品・内層で ±数十 % 変わります。大事なときは温度を測って確かめます".into());
    o.cautions.push("数えるのは、部品のピンにつながった銅で、部品の中心から 20 mm 以内のものです (基板の「シミュレーションに反映」と同じ)。遠くの銅は冷えていて、あまり効きません".into());
    o.cautions.push("TO-220 のように放熱板に付ける部品は、熱がおもに放熱板へ逃げるので、基板の銅はあまり効きません。表面実装の部品 (SOT-223・DPAK など) で銅が効きます".into());
    o.faults = vec![
        "銅がピンにつながっていない (別のネットのベタ・サーマルリリーフの細い足だけ): 熱の道にならず、温度が下がらない".into(),
        "放熱板の取り付けがゆるい/グリスなし: θcs が大きくなって温度が下がらない".into(),
        "周囲が高温 (箱の中): 周囲温度の分だけ Tj が上がる。25 ℃ でなく 40〜50 ℃ で見積もる".into(),
    ];
    Ok(o)
}

/// Fuse choice: the standard rating above `i_ma / 0.7`, checked against the supply voltage and the part to protect.
pub fn fuse_design(i_ma: f64, vsupply: f64, r_fault: f64, part_max_ma: f64) -> Result<CalcOut, String> {
    let (i, v, rf, imax) = (pos("通常の電流", i_ma)? / 1000.0, pos("電源電圧", vsupply)?, pos("ショート時の抵抗", r_fault)?, pos("守る部品の最大電流", part_max_ma)? / 1000.0);
    const STANDARD: [f64; 20] = [0.1, 0.125, 0.2, 0.25, 0.315, 0.4, 0.5, 0.63, 0.8, 1.0, 1.25, 1.6, 2.0, 2.5, 3.15, 4.0, 5.0, 6.3, 8.0, 10.0];
    let need = i / 0.7;
    let Some(rating) = STANDARD.iter().copied().find(|s| *s >= need * (1.0 - 1e-9)) else {
        return Err(format!("通常の電流 {i_ma} mA に合う、ふつうのヒューズ (10 A まで) がありません。電流がとても大きいので、専用の部品とデータシートで選びます"));
    };
    let i_short = v / rf;
    let mut o = CalcOut::default();
    o.rows = vec![
        ("ヒューズの定格電流".into(), format!("{rating} A")),
        ("ヒューズの定格電圧".into(), format!("{:.0} V 以上 (直流の定格で)", (v * 1.25).ceil().max(v + 1.0))),
        ("ショート時に流れる電流".into(), format!("{i_short:.1} A (抵抗 {rf} Ω のとき)")),
        ("ヒューズが切れる目安".into(), format!("定格の 2 倍 = {:.2} A で、数秒以内", rating * 2.0)),
    ];
    o.steps = vec![
        format!("通常の電流 {i:.3} A は、ヒューズの定格の 7 割以下にする (熱と寿命のため)。定格 ≧ {i:.3} ÷ 0.7 = {need:.2} A。標準の値で、それ以上の最小は {rating} A"),
        format!("ショート時の電流 = 電源電圧 ÷ 回路の抵抗 = {v} ÷ {rf} = {i_short:.1} A。この電流が流れ続けると、配線や部品が焼ける"),
        format!("ヒューズは、定格の約 2 倍の電流で数秒以内に切れる。守りたい部品の最大電流は {imax:.2} A"),
    ];
    if rating * 2.0 > imax {
        o.cautions.push(format!("定格の 2 倍 ({:.2} A) が、守る部品の最大電流 ({imax:.2} A) を超えます。ヒューズが切れる前に、部品が壊れるかもしれません。もっと小さいヒューズか、電流を制限する抵抗を足しましょう", rating * 2.0));
    }
    if rating > need * 2.0 {
        o.cautions.push("ヒューズの定格が、通常の電流よりかなり大きいです。小さな過電流では切れず、守れない範囲があります".into());
    }
    if i_short < rating * 2.0 {
        o.cautions.push(format!("ショート時の電流 ({i_short:.1} A) が、ヒューズが切れる電流 ({:.2} A) に届きません。電源が弱い場合 (電池など) は、ヒューズが切れずに、部品が熱くなり続けます", rating * 2.0));
    }
    o.cautions.push("ヒューズの定格電圧は、使う電源の電圧以上にします。直流は、交流より切れたあとの火花 (アーク) が消えにくいので、直流の定格を確かめます".into());
    o.cautions.push("切れたヒューズは、原因を直してから交換します。定格の大きいものや、針金で代用してはいけません".into());
    o.faults = vec![
        "ヒューズがない: ショートで電流が流れ続け、配線や部品が焼ける。発煙・発火のもと".into(),
        "定格が大きすぎる: 配線や部品が先に焼ける".into(),
        "定格が小さすぎる: 通常の動作 (起動時の突入電流) で切れる。遅く切れるタイプ (スローブロー) を検討".into(),
        "回復型 (ポリスイッチ) は、切れずに抵抗が上がって電流を減らす。繰り返し使えるが、切れる電流の精度は低い".into(),
    ];
    Ok(o)
}

/// NPN transistor used as a switch: base resistor.
pub fn transistor_switch(vin: f64, ic_ma: f64, hfe: f64) -> Result<CalcOut, String> {
    let (vin, ic, hfe) = (pos("入力電圧", vin)?, pos("負荷電流", ic_ma)? / 1000.0, pos("hFE", hfe)?);
    let vbe = 0.7;
    if vin <= vbe {
        return Err("入力電圧が 0.7 V 以下ではトランジスタが ON になりません。入力電圧を上げてください".into());
    }
    // switch use: drive the base harder than the ideal so the transistor saturates
    let beta = (hfe / 5.0).clamp(1.0, 20.0);
    let ib = ic / beta;
    let rx = (vin - vbe) / ib;
    let rs = e24(rx, false);
    let real_ib = (vin - vbe) / rs;
    let mut o = CalcOut { primary: Some(format_value(rs)), ..Default::default() };
    o.rows = vec![
        ("ベース電流の目標".into(), format!("{:.2} mA", ib * 1000.0)),
        ("計算上のRb".into(), r(rx)),
        ("使うRb (E24)".into(), r(rs)),
        ("実際のベース電流".into(), format!("{:.2} mA", real_ib * 1000.0)),
    ];
    o.steps = vec![
        format!("スイッチとして使うので、確実に ON (飽和) させるため、増幅率を {beta:.0} 倍まで控えめに見て設計します (hFE が {hfe} でも、そこまで頼りません)"),
        format!("ベース電流 Ib = Ic ÷ {beta:.0} = {:.2} mA", ib * 1000.0),
        format!("Rb = (Vin − Vbe) ÷ Ib = ({vin} − {vbe}) ÷ {:.2} mA = {}", ib * 1000.0, r(rx)),
    ];
    if ic > 0.1 {
        o.cautions.push("負荷電流が 100 mA を超えます。2N3904 などの小信号品では足りません。定格 (コレクタ電流) を確認するか、MOSFET を使いましょう".into());
    }
    o.cautions.push("リレーやモーターなどコイル負荷には、逆起電力を逃がすダイオードを負荷に並列に入れます (向きは電源側がカソード)".into());
    o.cautions.push("マイコンのピンから駆動するなら、ピンが出せる電流 (多くは 20 mA 前後) 以下に収めます".into());
    o.faults = vec![
        "Rb を入れない: ベースに大電流が流れ、トランジスタや駆動側のピンが壊れます".into(),
        "Rb が大きすぎる: 十分に ON にならず (飽和しない)、トランジスタが熱くなり負荷も動きません".into(),
        "ベースがオープン (入力が浮く): ノイズで勝手に ON/OFF します。ベースと GND の間に 10k〜100k を入れると安定します".into(),
        "コイル負荷のダイオードが無い: OFF 時の高電圧でトランジスタが壊れます".into(),
        "エミッタとコレクタを逆につなぐ: 増幅率が極端に低く、正しく動きません".into(),
    ];
    Ok(o)
}

/// Smoothing capacitor after a full-wave bridge rectifier.
pub fn smoothing_cap(vrms: f64, i_ma: f64, freq: f64, ripple: f64) -> Result<CalcOut, String> {
    let (vrms, i, f, dv) = (pos("トランスの出力 (実効値)", vrms)?, pos("負荷電流", i_ma)? / 1000.0, pos("電源周波数", freq)?, pos("許容リップル", ripple)?);
    let vpk = vrms * std::f64::consts::SQRT_2;
    let vmax = vpk - 1.4; // two diodes of the bridge conduct at a time
    if dv >= vmax / 2.0 {
        return Err(format!("許容リップル ({dv} V) が大きすぎます。直流の電圧 (約 {vmax:.1} V) の半分より小さくしてください"));
    }
    let cx = i / (2.0 * f * dv);
    let c = e24(cx, true);
    let vmean = vmax - dv / 2.0;
    let rating = [6.3, 10.0, 16.0, 25.0, 35.0, 50.0, 63.0, 100.0, 160.0, 250.0].into_iter().find(|v| *v >= vpk * 1.25).unwrap_or(400.0);
    let mut o = CalcOut { primary: Some(format_value(c)), ..Default::default() };
    o.rows = vec![
        ("計算上の容量".into(), format!("{}F", format_value(cx))),
        ("使う容量 (E24, 切り上げ)".into(), format!("{}F", format_value(c))),
        ("直流電圧の目安 (平均)".into(), format!("{vmean:.1} V")),
        ("コンデンサの耐圧".into(), format!("{rating:.0} V 以上 (ピーク {vpk:.1} V の 1.25 倍以上)")),
        ("ダイオードの逆耐圧".into(), format!("{:.0} V 以上 (余裕を見て ピークの 2 倍以上)", vpk * 2.0)),
    ];
    o.steps = vec![
        format!("交流のピーク電圧 = 実効値 × √2 = {vrms} × 1.414 = {vpk:.1} V。ブリッジはダイオード2個ぶん (約 1.4 V) 下がるので、直流の最大は約 {vmax:.1} V"),
        "ブリッジ整流 (全波) のリップルの周波数は電源の 2 倍。山と山の間の時間は 1 ÷ (2 × f)".into(),
        format!("その間、コンデンサだけが電流 I を出します: ΔV = I × 時間 ÷ C から C = I ÷ (2 × f × ΔV) = {i} ÷ (2 × {f} × {dv}) = {}F", format_value(cx)),
        "式は少し大きめに出ます (ダイオードが電流を流す時間があるため)。そのぶん安全側です".into(),
    ];
    if c * vpk * 2.0 * f > 5.0 {
        o.cautions.push("容量が大きいので、電源を入れた瞬間に大きな突入電流が流れます。ヒューズが切れたりダイオードが傷んだりしないよう、ダイオードの定格 (サージ電流) とヒューズ (スローブロー) を確認しましょう".into());
    }
    o.cautions.push(format!("リップル電流で電解コンデンサが発熱します。負荷電流 {i_ma} mA の 1.5〜2 倍のリップル電流を流せる品 (データシートの許容リップル電流) を選びます"));
    o.cautions.push("電解コンデンサには極性があります。+ を電圧の高いほうにつなぎます。逆につなぐと発熱・破裂のおそれがあります".into());
    o.cautions.push("負荷がかかると、トランスの巻線抵抗の分だけ電圧は下がります (レッスン「交流を直流にする」で確認できます)。安定した電圧が必要なら、このあとにレギュレータを入れます".into());
    o.faults = vec![
        "ダイオード1個が断線: 半波整流になり、リップルが約 2 倍になります (周波数は電源と同じ)。".into(),
        "ダイオード1個がショート: 交流の半周期ごとにトランスの出力が短絡され、大電流・発熱・ヒューズ断になります。".into(),
        "コンデンサの容量抜け/ESR の増加 (電解コンデンサの劣化): リップルが増え、後ろの回路が誤動作します。古い機器で最初に壊れやすい部品です。".into(),
        "コンデンサが断線: 平滑されず、脈流 (全波整流の山の連なり) のままになります。".into(),
        "コンデンサのショート: 出力が 0 V になり、ダイオードとトランスに過電流が流れます。".into(),
    ];
    Ok(o)
}

/// LC low-pass filter on a supply line: the capacitor that, with a given inductor, takes `atten_db` off at `f_khz`
/// (a DC-DC's switching frequency), its resonance, characteristic impedance, Q with the load and the R-C damping that tames it.
pub fn lc_filter(f_khz: f64, atten_db: f64, l_uh: f64, volts: f64, i_ma: f64) -> Result<CalcOut, String> {
    use std::f64::consts::PI;
    let (f, db, l, v, i) = (pos("下げたい周波数", f_khz)? * 1e3, pos("下げたい量", atten_db)?, pos("コイル", l_uh)? * 1e-6, pos("電源の電圧", volts)?, pos("負荷の電流", i_ma)? / 1000.0);
    if db > 100.0 {
        return Err("100 dB を超える量は 1 段の LC では無理です (部品と配線の寄生で 60〜80 dB あたりが限界)。2 段にするか、LDO と組み合わせましょう".into());
    }
    // Above resonance an LC low-pass is 1 / ((f / f0)^2 - 1): solve for f0.
    let f0x = f / (10f64.powf(db / 20.0) + 1.0).sqrt();
    let cx = 1.0 / ((2.0 * PI * f0x).powi(2) * l);
    let c = e6_up(cx);
    let f0 = 1.0 / (2.0 * PI * (l * c).sqrt());
    let real_db = 20.0 * ((f / f0).powi(2) - 1.0).log10();
    let z0 = (l / c).sqrt();
    let rl = v / i;
    let q = rl / z0;
    // R-C damping across C (Erickson): Cd = n C with n = 4, Rd near its optimum 0.61 Z0.
    let cd = e6_up(4.0 * c);
    let rd = e24(0.61 * z0, false);
    let mut o = CalcOut { primary: Some(format_value(c)), ..Default::default() };
    o.rows = vec![
        ("計算上の C".into(), format!("{}F", format_value(cx))),
        ("使う C (E6, 切り上げ)".into(), format!("{}F", format_value(c))),
        ("共振周波数 f0".into(), format!("{}Hz", format_value(f0))),
        (format!("{}Hz で下がる量", format_value(f)), format!("{real_db:.1} dB ({:.4} 倍)", 10f64.powf(-real_db / 20.0))),
        ("特性インピーダンス Z0 = √(L/C)".into(), r(z0)),
        ("負荷の抵抗 (電圧 ÷ 電流)".into(), r(rl)),
        ("共振の Q (負荷だけで)".into(), format!("{q:.1} (山の高さ 約 {:.0} dB)", 20.0 * q.max(1.0).log10())),
        ("ダンピング (C に並べる)".into(), format!("{}F と {} を直列", format_value(cd), r(rd))),
        ("コイルの飽和電流".into(), format!("{:.0} mA 以上 (負荷の 1.3 倍)", i_ma * 1.3)),
    ];
    o.steps = vec![
        "LC のローパスは共振周波数 f0 = 1 ÷ (2π√(LC)) より上で 1 ÷ ((f/f0)² − 1) 倍、つまり 10 倍の周波数ごとに 40 dB 下がります".into(),
        format!("{db} dB は {:.0} 倍なので (f/f0)² = {:.0} + 1、f0 = {}Hz ÷ √{:.0} = {}Hz", 10f64.powf(db / 20.0), 10f64.powf(db / 20.0), format_value(f), 10f64.powf(db / 20.0) + 1.0, format_value(f0x)),
        format!("C = 1 ÷ ((2π f0)² × L) = 1 ÷ ((2π × {}Hz)² × {}H) = {}F。買いやすい E6 (1・1.5・2.2・3.3・4.7・6.8) の大きいほうに丸めると f0 が下がり、よく下がる側になります", format_value(f0x), format_value(l), format_value(cx)),
        format!("共振では L と C が打ち消し合い、Q = 負荷の抵抗 ÷ Z0 = {} ÷ {} = {q:.1} 倍に持ち上がります", r(rl), r(z0)),
        format!("抑えるには C に「4 倍の C と Z0 の約 0.6 倍の抵抗の直列」を並べます (Cd = {}F・Rd = {})。電解コンデンサなら ESR を Rd の代わりにできます", format_value(cd), r(rd)),
    ];
    if q > 1.0 {
        o.cautions.push(format!("共振で f0 ({}Hz) 付近の雑音が約 {:.0} dB 持ち上がります。ダンピングを入れるか、ESR が Z0 くらいの電解コンデンサを並べましょう", format_value(f0), 20.0 * q.log10()));
    }
    if f0 < 1e3 {
        o.cautions.push("f0 が 1 kHz より低いと、負荷の急な変化で電圧が大きく揺れ、L と C も大きくなります。コイルを大きくするか、下げる量を控えめにしましょう".into());
    }
    if db > 60.0 {
        o.cautions.push("60 dB を超えると、コンデンサの ESL やコイルの巻線の容量、配線の結合で、計算ほど下がりません。2 段に分けるのが確実です".into());
    }
    o.cautions.push("セラミックコンデンサは DC の電圧で容量が減ります (X5R・X7R の小さいものは半分以下にも)。電圧をかけたときの容量で選びましょう".into());
    o.cautions.push(format!("コイルの直流抵抗 (DCR) で電圧が下がります: {i_ma} mA × DCR。また、DC-DC の入力に入れるときは、入力が負性抵抗に見えるので発振することがあります"));
    o.cautions.push("回路図に置いたら、解析の「フィルタの共振の点検」で山の高さとダンピングを、AC 解析で下がり方を確かめられます".into());
    o.faults = vec![
        "コイルが飽和 (電流が飽和電流を超える): インダクタンスが急に減り、ほとんど下がらなくなります".into(),
        "C が断線・容量抜け: f0 が上がり、下げたい周波数でほとんど下がりません".into(),
        "ダンピングが無い: f0 付近の雑音や負荷の変化で出力がリンギングし、元より悪くなることがあります".into(),
        "C がショート: 電源が GND に短絡され、コイルと前段に大電流が流れます".into(),
    ];
    Ok(o)
}

/// How long a battery lasts and how far its internal resistance pulls the voltage down.
pub fn battery_life(cap_mah: f64, i_ma: f64, rint: f64, volts: f64, usable_pct: f64) -> Result<CalcOut, String> {
    let (cap, i, rint, v, pct) = (pos("電池の容量", cap_mah)?, pos("負荷の電流", i_ma)?, pos("内部抵抗", rint)?, pos("電池の電圧", volts)?, pos("使える割合", usable_pct)?);
    if pct > 100.0 {
        return Err("使える割合は 100 % 以下にしてください".into());
    }
    let hours = cap * pct / 100.0 / i;
    let drop = i / 1000.0 * rint;
    let mut o = CalcOut::default();
    let days = hours / 24.0;
    o.rows = vec![
        ("持ち時間の目安".into(), if hours >= 48.0 { format!("{hours:.0} 時間 (約 {days:.1} 日)") } else { format!("{hours:.1} 時間") }),
        ("内部抵抗での電圧降下".into(), format!("{:.2} V", drop)),
        ("電流を流したときの端子電圧".into(), format!("{:.2} V", v - drop)),
        ("電池が出す電力".into(), format!("{:.1} mW", i * (v - drop))),
    ];
    o.steps = vec![
        format!("持ち時間 = 容量 × 使える割合 ÷ 電流 = {cap} mAh × {pct} % ÷ {i} mA = {hours:.1} 時間"),
        format!("内部抵抗の電圧降下 = 電流 × 内部抵抗 = {} A × {rint} Ω = {drop:.2} V (そのぶん、負荷にかかる電圧が下がります)", format_value(i / 1000.0)),
    ];
    if drop > v * 0.1 {
        o.cautions.push(format!("電圧降下が電池の電圧の {:.0} % あります。内部抵抗の大きい電池 (コイン電池など) に、これだけの電流を流すのは向きません。電流を減らすか、内部抵抗の小さい電池 (アルカリ・リチウムイオン) にしましょう", drop / v * 100.0));
    }
    if pct > 85.0 {
        o.cautions.push("使える割合が高めです。電流が大きいほど、電池の容量は表示より減ります (データシートの容量は小さい電流のときの値)。余裕を見て 50〜80 % で見積もりましょう".into());
    }
    o.cautions.push("電池の電圧は、使うにつれて下がります。回路が動く最低電圧 (たとえば 3.3V のマイコンなら 2.7V 前後) になったら「空」と考えます。アルカリ電池は 1.5V → 0.9V、コイン電池は 3V → 2V、リチウムイオンは 4.2V → 3.0V が目安です".into());
    o.cautions.push("低温では、容量が減って内部抵抗が増えます。屋外で使う機器は、余裕を多めに見ます".into());
    o.faults = vec![
        "電池を逆向きに入れる: 多くの回路で動きません。ダイオードを入れて守ると、そのぶん電圧が下がります".into(),
        "電池をショートする: 内部抵抗だけで電流が決まり、大きな電流で発熱・膨張・破裂のおそれがあります (特にリチウムイオン)。電池の近くにヒューズや保護回路を入れます".into(),
        "古い電池と新しい電池を混ぜる: 古いほうが先に空になり、逆に充電されたり、液漏れしたりします".into(),
        "電池が弱ってきた: 内部抵抗が増え、負荷をつなぐと電圧が大きく下がって、無負荷では元気そうに見えます (電圧だけでは残量が分かりません)".into(),
    ];
    Ok(o)
}

/// Zener shunt regulator: resistor, and the power in the resistor and the zener.
pub fn zener_regulator(vin: f64, vz: f64, i_load_ma: f64, iz_min_ma: f64) -> Result<CalcOut, String> {
    let (vin, vz, il, izm) = (pos("入力電圧", vin)?, pos("ツェナー電圧", vz)?, pos("負荷電流 (最大)", i_load_ma)? / 1000.0, pos("ツェナーに残す電流", iz_min_ma)? / 1000.0);
    if vin <= vz {
        return Err("入力電圧はツェナー電圧より高くしてください (差が数 V 以上あると安定します)".into());
    }
    let rx = (vin - vz) / (il + izm);
    let rs = e24(rx, false);
    // with the load removed, all the current flows through the zener
    let i_all = (vin - vz) / rs;
    let i_min = i_all - il;
    let (p_r, p_z) = ((vin - vz) * i_all, vz * i_all);
    let mut o = CalcOut { primary: Some(format_value(rs)), ..Default::default() };
    o.rows = vec![
        ("計算上の抵抗".into(), r(rx)),
        ("使う抵抗 (E24)".into(), r(rs)),
        ("負荷最大のときツェナーに流れる電流".into(), format!("{:.1} mA", i_min * 1000.0)),
        ("負荷なしのときツェナーに流れる電流".into(), format!("{:.1} mA", i_all * 1000.0)),
        ("抵抗の発熱".into(), format!("{:.0} mW", p_r * 1000.0)),
        ("ツェナーの発熱 (負荷なし)".into(), format!("{:.0} mW", p_z * 1000.0)),
    ];
    o.steps = vec![
        "ツェナーダイオードは、逆向きに電圧をかけると一定の電圧 (ツェナー電圧) で電流を通します。抵抗で電流を制限して、その電圧を取り出します".into(),
        format!("抵抗の電流 = 負荷電流 + ツェナーに残す電流。R = (Vin − Vz) ÷ (I負荷 + Iz) = ({vin} − {vz}) ÷ {} = {}", format_value(il + izm), r(rx)),
        format!("負荷を外すと、電流がすべてツェナーに流れます: {:.1} mA。そのときの発熱 = Vz × I = {:.0} mW", i_all * 1000.0, p_z * 1000.0),
    ];
    if i_min < izm * 0.9 {
        o.cautions.push("負荷が最大のとき、ツェナーに十分な電流が残りません。電圧がずれます。抵抗を小さくするか、入力電圧を上げましょう".into());
    }
    if p_z > 0.4 {
        o.cautions.push("ツェナーの発熱が 0.4 W を超えます。一般的な 0.5 W 品では余裕が少ないので、1 W 品にするか、入力電圧を下げましょう".into());
    }
    if p_r > 0.2 {
        o.cautions.push("抵抗の発熱が 0.2 W を超えます。1/2 W 以上の抵抗にしましょう".into());
    }
    o.cautions.push("ツェナーの電圧は電流や温度で少しずれます (数 %)。精度が必要なら、リニアレギュレータを使います".into());
    o.cautions.push("大きな電流には向きません。電流が大きく変わる負荷には、ツェナーの後ろにトランジスタを付けるか、レギュレータ IC を使います。電力のほとんどを抵抗とツェナーが熱にします".into());
    o.faults = vec![
        "ツェナーを逆向きにつなぐ: 普通のダイオードとして 0.7 V で導通し、出力が 0.7 V になります".into(),
        "ツェナーが断線: 電圧が安定せず、入力電圧 (または負荷で決まる電圧) が、そのまま負荷にかかります".into(),
        "ツェナーがショート: 出力が 0 V になり、抵抗に大きな電流が流れて発熱します".into(),
        "抵抗が大きすぎる: 負荷が重いときにツェナーが働かず、電圧が下がります".into(),
    ];
    Ok(o)
}

/// Step-down (buck) converter: duty cycle, inductor and output capacitor from the ripple you accept.
pub fn buck_design(vin: f64, vout: f64, i_out_ma: f64, fsw_khz: f64, ripple_pct: f64, vripple_mv: f64) -> Result<CalcOut, String> {
    let (vin, vout, iout, f, rp, dv) = (pos("入力電圧", vin)?, pos("出力電圧", vout)?, pos("出力電流", i_out_ma)? / 1000.0, pos("スイッチング周波数", fsw_khz)? * 1000.0, pos("コイル電流のリップル", ripple_pct)? / 100.0, pos("出力電圧のリップル", vripple_mv)? / 1000.0);
    if vout >= vin {
        return Err("出力電圧は入力電圧より低くしてください。降圧コンバータは、電圧を下げるだけです".into());
    }
    let d = vout / vin;
    let di = rp * iout;
    let lx = (vin - vout) * d / (f * di);
    let l = e24(lx, true);
    let di_real = (vin - vout) * d / (f * l);
    let cx = di_real / (8.0 * f * dv);
    let c = e24(cx, true);
    let peak = iout + di_real / 2.0;
    let mut o = CalcOut { primary: Some(format_value(l)), ..Default::default() };
    o.rows = vec![
        ("デューティ比 (ONの割合)".into(), format!("{:.0} %", d * 100.0)),
        ("コイル (E24, 切り上げ)".into(), format!("{}H  (計算上 {}H)", format_value(l), format_value(lx))),
        ("そのときのコイル電流の揺れ".into(), format!("{:.0} mA (p-p)", di_real * 1000.0)),
        ("コイルに流れる最大の電流".into(), format!("{:.2} A  (コイルの定格はこれ以上に)", peak)),
        ("出力コンデンサ (E24, 切り上げ)".into(), format!("{}F 以上 (ESR の小さいもの)", format_value(c))),
        ("ダイオードの電流 (平均)".into(), format!("{:.0} mA", iout * (1.0 - d) * 1000.0)),
    ];
    o.steps = vec![
        format!("デューティ比 D = Vout ÷ Vin = {vout} ÷ {vin} = {:.2}", d),
        format!("コイル: L = (Vin − Vout) × D ÷ (f × ΔI)。ΔI は出力電流の {:.0} % = {:.0} mA とすると、L = {:.1} V × {:.2} ÷ ({} Hz × {:.3} A) = {}H", rp * 100.0, di * 1000.0, vin - vout, d, format_value(f), di, format_value(lx)),
        format!("出力コンデンサ: C = ΔI ÷ (8 × f × ΔV) = {:.3} A ÷ (8 × {} Hz × {} mV) = {}F", di_real, format_value(f), dv * 1000.0, format_value(cx)),
    ];
    if rp < 0.15 {
        o.cautions.push("コイル電流の揺れを小さくしすぎると、大きなコイルが必要で、応答も遅くなります。出力電流の 20〜40 % が定番です".into());
    }
    if rp > 0.6 {
        o.cautions.push("コイル電流の揺れが大きいと、軽負荷で電流が 0 まで下がる (不連続) ことがあり、リップルも増えます。20〜40 % が定番です".into());
    }
    o.cautions.push("コイルは、最大の電流で飽和しない (インダクタンスが落ちない) 定格電流のものにします。飽和すると電流が急に増え、スイッチやダイオードを壊します".into());
    o.cautions.push("ダイオードはショットキー (順方向電圧が小さい) を使い、逆耐圧は入力電圧より十分高く、電流はコイルの最大電流以上にします。ダイオードの損失が、効率を左右します".into());
    o.cautions.push("出力コンデンサは、容量だけでなく ESR (内部抵抗) でもリップルが決まります (ESR × コイル電流の揺れ)。ESR の小さいセラミックか低ESRの電解を選びます".into());
    o.cautions.push("基板では、スイッチ → ダイオード → コイルの電流が速く流れる輪を小さくし、配線を短く太くします (ノイズと損失を減らします)".into());
    o.faults = vec![
        "ダイオードの付け忘れ/断線: コイルの電流の逃げ場がなくなり、スイッチがOFFになった瞬間に SW の電圧が跳ね上がって、IC が壊れます".into(),
        "ダイオードを逆向きにつなぐ: 常に短絡のようになり、スイッチに大電流が流れます (発熱・破損)".into(),
        "コイルが飽和する・小さすぎる: 電流が大きく揺れ、ピーク電流で保護が働いたり、素子が壊れたりします".into(),
        "出力コンデンサの容量抜け (劣化): リップルが増え、出力が不安定になります。電解コンデンサは熱で劣化します".into(),
        "フィードバック分圧の抵抗が断線: FB の電圧が分からず、出力が入力電圧近くまで上がることがあります (出力に付ける回路を壊します)".into(),
    ];
    Ok(o)
}

/// Step-up (boost) converter: duty cycle, inductor and output capacitor, assuming 85 % efficiency.
pub fn boost_design(vin: f64, vout: f64, i_out_ma: f64, fsw_khz: f64, ripple_pct: f64, vripple_mv: f64) -> Result<CalcOut, String> {
    let (vin, vout, iout, f, rp, dv) = (pos("入力電圧", vin)?, pos("出力電圧", vout)?, pos("出力電流", i_out_ma)? / 1000.0, pos("スイッチング周波数", fsw_khz)? * 1000.0, pos("コイル電流のリップル", ripple_pct)? / 100.0, pos("出力電圧のリップル", vripple_mv)? / 1000.0);
    if vout <= vin {
        return Err("出力電圧は入力電圧より高くしてください。昇圧コンバータは、電圧を上げるだけです (下げるなら降圧コンバータ)".into());
    }
    const EFF: f64 = 0.85;
    let d = 1.0 - vin * EFF / vout;
    let iin = iout * vout / (vin * EFF);
    let di = rp * iin;
    let lx = vin * d / (f * di);
    let l = e24(lx, true);
    let di_real = vin * d / (f * l);
    let peak = iin + di_real / 2.0;
    let cx = iout * d / (f * dv);
    let c = e24(cx, true);
    let mut o = CalcOut { primary: Some(format_value(l)), ..Default::default() };
    o.rows = vec![
        ("デューティ比 (ONの割合)".into(), format!("{:.0} %", d * 100.0)),
        ("入力側に流れる平均電流".into(), format!("{:.2} A  (出力電流の {:.1} 倍)", iin, iin / iout)),
        ("コイル (E24, 切り上げ)".into(), format!("{}H  (計算上 {}H)", format_value(l), format_value(lx))),
        ("コイルに流れる最大の電流".into(), format!("{:.2} A  (コイル・スイッチの定格はこれ以上に)", peak)),
        ("出力コンデンサ (E24, 切り上げ)".into(), format!("{}F 以上 (ESR の小さいもの)", format_value(c))),
    ];
    o.steps = vec![
        format!("電力はほぼ保存されるので、入力電流は出力電流より大きくなります: Iin = Iout × Vout ÷ (Vin × 効率 {EFF}) = {:.2} A", iin),
        format!("デューティ比 D = 1 − Vin × 効率 ÷ Vout = 1 − {vin} × {EFF} ÷ {vout} = {:.2}", d),
        format!("コイル: L = Vin × D ÷ (f × ΔI)。ΔI は入力電流の {:.0} % = {:.0} mA とすると、L = {}H", rp * 100.0, di * 1000.0, format_value(lx)),
        format!("出力コンデンサ: C = Iout × D ÷ (f × ΔV) = {:.3} A × {:.2} ÷ ({} Hz × {} mV) = {}F", iout, d, format_value(f), dv * 1000.0, format_value(cx)),
    ];
    if d > 0.8 {
        o.cautions.push("デューティ比が 80 % を超えます。昇圧の比が大きすぎて、効率が落ち、IC の限界を超えることがあります。昇圧の比は 4〜5 倍くらいまでが目安です".into());
    }
    if iin > 3.0 {
        o.cautions.push("入力側の電流が 3 A を超えます。コイル・スイッチ・配線をそれに合わせて太くし、入力電源が出せるかも確認しましょう".into());
    }
    o.cautions.push("昇圧は、入力電圧が出力に素通しになる経路 (コイル → ダイオード) があります。出力の負荷が短絡すると、電流を止められません。ヒューズや過電流保護を検討します".into());
    o.cautions.push("電池で使うときは、電池の電圧が下がると入力電流が増えます。電池が減った状態 (電圧が低いとき) でも、計算が成り立つか確認します".into());
    o.cautions.push("ダイオードはショットキーにし、逆耐圧は出力電圧より十分高くします。コイルは最大の電流で飽和しない定格のものを選びます".into());
    o.faults = vec![
        "コイルが飽和する・小さすぎる: 電流が急に増え、スイッチやダイオードを壊したり、IC の保護が働いて出力が不安定になったりします".into(),
        "ダイオードの断線/逆向き: 出力に電気が出ません。コイルのエネルギーの逃げ場がなく、スイッチの電圧が跳ね上がって壊れます".into(),
        "出力コンデンサの容量抜け: リップルが増えます。昇圧は出力電流が途切れ途切れなので、降圧よりリップルが大きく出ます".into(),
        "負荷を短絡する: 入力電源からコイルとダイオード経由で直接電流が流れ続けます (降圧と違い、スイッチを切っても止まりません)".into(),
    ];
    Ok(o)
}

/// N-channel MOSFET low-side switch: conduction loss, gate resistor and pull-down.
pub fn mosfet_switch(vdrive: f64, vth: f64, i_ma: f64, rds_mohm: f64, vload: f64) -> Result<CalcOut, String> {
    let (vg, vth, i, rds, vl) = (pos("ゲートの駆動電圧", vdrive)?, pos("しきい値電圧", vth)?, pos("負荷の電流", i_ma)? / 1000.0, pos("オン抵抗", rds_mohm)? / 1000.0, pos("負荷の電源電圧", vload)?);
    if vg <= vth {
        return Err(format!("ゲートの駆動電圧 ({vg} V) がしきい値 ({vth} V) 以下です。これではオンになりません。ゲートを上げるか、しきい値の低い (ロジックレベル) MOSFET を選びましょう"));
    }
    let vds = i * rds;
    let p = i * i * rds;
    let mut o = CalcOut { primary: Some("100".into()), ..Default::default() };
    o.rows = vec![
        ("オンのときのドレイン電圧の降下".into(), format!("{:.3} V", vds)),
        ("MOSFET の発熱 (導通損失)".into(), format!("{:.0} mW", p * 1000.0)),
        ("ゲート抵抗".into(), "100Ω 前後 (47〜330Ω)".into()),
        ("ゲートのプルダウン抵抗".into(), "10kΩ (ゲートと GND の間)".into()),
        ("負荷にかかる電圧".into(), format!("{:.2} V  (電源 {vl} V − 降下)", vl - vds)),
    ];
    o.steps = vec![
        format!("オンのときの降下 = I × Rds(on) = {} A × {} Ω = {:.3} V", i, rds, vds),
        format!("発熱 = I² × Rds(on) = {} A² × {} Ω = {:.0} mW", i * i, rds, p * 1000.0),
        "ゲート抵抗: マイコンの出力と MOSFET のゲート容量の間に入れて、立ち上がりの電流と振動 (リンギング) を抑えます。小さな MOSFET なら 100Ω 前後で十分です".into(),
        "プルダウン: マイコンが起動する前や入力が浮いているときに、ゲートを 0V に引いて、勝手にオンにならないようにします".into(),
    ];
    if vg < 1.5 * vth {
        o.cautions.push(format!("ゲート電圧 {vg} V がしきい値 {vth} V の 1.5 倍に届きません。しきい値のぎりぎりでは、オン抵抗がデータシートの値 (多くはゲート 4.5〜10 V のときの値) より大きくなり、発熱します。データシートの「Rds(on) at Vgs=…」の条件を確認します"));
    }
    if p > 0.25 {
        o.cautions.push("発熱が 0.25 W を超えます。小さな面実装・TO-92 では熱くなるので、オン抵抗の小さい MOSFET を選ぶか、放熱を考えます".into());
    }
    o.cautions.push("誘導性の負荷 (リレー・モーター・ソレノイド) には、負荷と並列に、ダイオードを逆向きに入れます。スイッチが切れる瞬間に出る高い電圧で、MOSFET が壊れます".into());
    o.cautions.push("ドレインの最大電圧 Vds・連続電流 Id は、電源電圧と負荷電流に余裕を持たせます。MOSFET によっては、ボディダイオードで逆向きにも電流が流れます".into());
    o.faults = vec![
        "プルダウン抵抗がない: 起動時にゲートが浮き、負荷が勝手にオン/オフしたり、MOSFET が中途半端にオンになって発熱したりします".into(),
        "ゲート電圧が足りない (しきい値ぎりぎり): 中途半端にオンになり、オン抵抗が大きいまま、大きく発熱します".into(),
        "誘導性負荷の保護ダイオードがない: オフの瞬間に出る高い電圧 (逆起電力) で、MOSFET が壊れます".into(),
        "ゲートの静電気/過電圧: ゲートは薄い絶縁膜で、20V (多くの品の上限) を超えたり、静電気が加わったりすると壊れます".into(),
    ];
    Ok(o)
}

/// Op-amp amplifier resistors for a target gain (non-inverting or inverting).
pub fn opamp_gain(gain: f64, rf_ohm: f64, inverting: f64, gbw_khz: f64, vsupply: f64, vin_peak_mv: f64) -> Result<CalcOut, String> {
    let (g, rf, gbw, vs, vin) = (pos("ゲイン", gain)?, pos("帰還抵抗", rf_ohm)?, pos("利得帯域幅積", gbw_khz)? * 1000.0, pos("電源電圧", vsupply)?, pos("入力の振幅", vin_peak_mv)? / 1000.0);
    let inv = inverting >= 0.5;
    if !inv && g < 1.0 {
        return Err("非反転増幅のゲインは 1 以上です (1 倍はボルテージフォロワで、R2 は不要です)。1 より小さくしたいときは、反転増幅か分圧を使います".into());
    }
    let follower = !inv && (g - 1.0).abs() < 1e-9;
    let rfs = e24(rf, false);
    let r2 = if follower { f64::INFINITY } else if inv { e24(rf / g, false) } else { e24(rf / (g - 1.0), false) };
    let g_real = if follower { 1.0 } else if inv { rfs / r2 } else { 1.0 + rfs / r2 };
    let bw = gbw / g_real;
    let vout = vin * g_real;
    let mut o = CalcOut { primary: if follower { None } else { Some(format_value(r2)) }, ..Default::default() };
    o.rows = vec![
        ("方式".into(), if inv { format!("反転増幅: ゲイン −{g}") } else if follower { "ボルテージフォロワ".to_string() } else { format!("非反転増幅: ゲイン {g}") }),
        ("帰還抵抗 Rf (E24)".into(), r(rfs)),
        ("もう一方の抵抗 R2 (E24)".into(), if follower { "不要 (R2 は外す)".into() } else { r(r2) }),
        ("実際のゲイン".into(), format!("{}{:.2} 倍 ({:.1} dB)", if inv { "−" } else { "" }, g_real, 20.0 * g_real.log10())),
        ("使える帯域 (−3dB)".into(), format!("約 {}Hz", format_value(bw))),
        ("出力の振幅".into(), format!("{:.2} V (電源 ±{vs} V)", vout)),
    ];
    o.steps = vec![
        if inv {
            "反転増幅: ゲイン = −Rf ÷ Rin。入力は Rin (= R2) を通して反転入力に入れ、Rf で出力から戻します。入力インピーダンスは Rin で決まるので、大きくしすぎないよう注意".into()
        } else {
            "非反転増幅: ゲイン = 1 + Rf ÷ R2 (R2 は反転入力と GND の間)。入力は非反転入力に入れるので、入力インピーダンスが非常に大きくなります".into()
        },
        format!("R2 = {}。E24 に丸めると {}、実際のゲインは {:.2} 倍", if inv { "Rf ÷ ゲイン" } else { "Rf ÷ (ゲイン − 1)" }, if follower { "不要".to_string() } else { r(r2) }, g_real),
        format!("帯域: 利得帯域幅積 ÷ ゲイン = {}Hz ÷ {:.1} = 約 {}Hz", format_value(gbw), g_real, format_value(bw)),
    ];
    if vout > vs - 1.5 {
        o.cautions.push(format!("出力の振幅 {vout:.2} V が、電源 ±{vs} V から 1.5 V ほど引いた範囲 (±{:.1} V くらい) を超えます。LM358 などの出力は電源まで届かず、波形の山が削れます (クリップ)。ゲインを下げるか、電源電圧を上げます", vs - 1.5));
    }
    if bw < 20_000.0 {
        o.cautions.push("使える帯域が 20 kHz より狭いです。音声を扱うなら、ゲインを分けて 2 段にするか、利得帯域幅積の大きいオペアンプにします".into());
    }
    if !(1_000.0..=1_000_000.0).contains(&rf) {
        o.cautions.push("帰還抵抗は 1kΩ〜1MΩ くらいにします。小さすぎるとオペアンプの出力に負担がかかり、大きすぎると入力のバイアス電流・ノイズ・基板の容量の影響が出ます".into());
    }
    o.cautions.push("抵抗の許容差でゲインがずれます。精度が必要なら、許容差 1% の金属皮膜を使います (「温度とばらつき」で試せます)".into());
    o.faults = vec![
        "帰還抵抗が断線: 帰還がなくなり、ゲインが非常に大きくなって、出力が電源に張り付きます".into(),
        "R2 が断線 (非反転): ゲインが 1 倍 (ボルテージフォロワ) になります".into(),
        "電源の片方がない (片電源で両電源を前提に設計): 負の入力で出力が 0 V に張り付き、波形の半分が出ません".into(),
        "容量性の負荷 (長いケーブルなど) をつなぐ: 位相余裕が減り、発振することがあります。出力に数十Ωの抵抗を直列に入れます".into(),
    ];
    Ok(o)
}

#[allow(clippy::too_many_arguments)]
/// The filter spec from the calculator's numbers (codes as the inputs' labels say).
pub fn filter_spec(family: f64, shape: f64, order: f64, freq: f64, bandwidth: f64, ripple: f64, topology: f64, series: f64) -> Result<crate::FilterSpec, String> {
    use crate::{FilterFamily, FilterShape, FilterTopology};
    let code = |name: &str, v: f64, n: usize| -> Result<usize, String> {
        let k = v.round();
        if v.is_finite() && k >= 0.0 && (k as usize) < n && (v - k).abs() < 1e-9 { Ok(k as usize) } else { Err(format!("{name}は 0〜{} の番号で選んでください", n - 1)) }
    };
    let family = match code("種類", family, 3)? {
        0 => FilterFamily::Butterworth,
        1 => FilterFamily::Bessel,
        _ => FilterFamily::Chebyshev(ripple),
    };
    let shape = [FilterShape::LowPass, FilterShape::HighPass, FilterShape::BandPass][code("形", shape, 3)?];
    let topology = [FilterTopology::SallenKey, FilterTopology::Mfb][code("回路", topology, 2)?];
    if !(order.is_finite() && order.fract() == 0.0 && order >= 1.0) {
        return Err("次数は 1 以上の整数にしてください".into());
    }
    let e96 = match series.round() as i64 {
        24 => false,
        96 => true,
        _ => return Err("抵抗の系列は 24 (E24) か 96 (E96) にしてください".into()),
    };
    Ok(crate::FilterSpec { family, shape, order: order as usize, freq: pos("周波数", freq)?, bandwidth: bandwidth.max(0.0), topology, e96 })
}

#[allow(clippy::too_many_arguments)]
/// Active filter: the stages, their parts (E12 capacitors, E24 / E96 resistors) and how far the rounding moves the response.
pub fn filter_design(family: f64, shape: f64, order: f64, freq: f64, bandwidth: f64, ripple: f64, topology: f64, series: f64) -> Result<CalcOut, String> {
    use crate::{FilterFamily, FilterShape, FilterTopology};
    let spec = filter_spec(family, shape, order, freq, bandwidth, ripple, topology, series)?;
    let d = crate::design_filter(&spec)?;
    let fam = match spec.family {
        FilterFamily::Butterworth => "バターワース".to_string(),
        FilterFamily::Bessel => "ベッセル".to_string(),
        FilterFamily::Chebyshev(r) => format!("チェビシェフ (リップル {r} dB)"),
    };
    let bp = spec.shape == FilterShape::BandPass;
    let (shape_name, n_total) = match spec.shape {
        FilterShape::LowPass => ("ローパス", spec.order),
        FilterShape::HighPass => ("ハイパス", spec.order),
        FilterShape::BandPass => ("バンドパス", spec.order * 2),
    };
    let series_name = if spec.e96 { "E96" } else { "E24" };
    let hz = |f: f64| format!("{}Hz", format_value(f));
    let mut o = CalcOut::default();
    o.rows.push((
        "フィルタ".into(),
        if bp { format!("{n_total} 次 {fam} {shape_name} (中心 {}・帯域幅 {})", hz(spec.freq), hz(spec.bandwidth)) } else { format!("{n_total} 次 {fam} {shape_name} ({})", hz(spec.freq)) },
    ));
    let inverting = d.stages.iter().filter(|s| s.kind.inverts()).count();
    o.rows.push(("オペアンプの段".into(), format!("{} 段{}", d.stages.len(), if inverting % 2 == 1 { " (出力の向きは逆さ: 位相 180°)" } else { "" })));
    for (k, st) in d.stages.iter().enumerate() {
        let head = if st.q == 0.0 { format!("f0 = {}", hz(st.f0)) } else { format!("f0 = {}・Q = {:.3}", hz(st.f0), st.q) };
        o.rows.push((format!("段 {}: {}", k + 1, st.kind.name()), head));
        let mut parts: Vec<String> = st.r_e.iter().zip(&st.r).enumerate().map(|(i, (e, x))| format!("R{} = {} ({})", i + 1, r(*e), format_value(*x))).collect();
        parts.extend(st.c.iter().enumerate().map(|(i, c)| format!("C{} = {}F", i + 1, format_value(*c))));
        o.rows.push((format!("　段 {} の部品", k + 1), parts.join("、")));
    }
    let f_check = spec.freq;
    let (ideal, real) = (d.db(f_check, false), d.db(f_check, true));
    o.rows.push((
        format!("{}での利得 (目標 → {series_name} に丸めたあと)", if bp { "中心" } else { "遮断周波数" }),
        format!("{ideal:.2} dB → {real:.2} dB"),
    ));
    o.steps = vec![
        format!("{fam} の {} 次の極 (正規化した値) を、1 次 (実数の極) と 2 次 (複素数の極の対) の段に分けます。Q の低い段から順に並べます (Q の高い段は山ができるので、後ろに置くと途中で振り切れにくい)", spec.order),
        match spec.shape {
            FilterShape::LowPass => "ローパス: 各段の f0 = 遮断周波数 × 極の大きさ".into(),
            FilterShape::HighPass => "ハイパス: s → 1/s の置き換えで、各段の f0 = 遮断周波数 ÷ 極の大きさ (Q は同じ)".into(),
            FilterShape::BandPass => "バンドパス: s → (s² + ω0²) ÷ (帯域幅 × s) の置き換えで、極 1 つが 2 つになり、中心の少し上と下にずらした 2 次の段に分かれます".into(),
        },
        "コンデンサは種類の少ない E12 から先に決め (抵抗が 10 kΩ 前後になる値)、抵抗をちょうどの値で計算してから、系列に丸めます".into(),
        "どの段も遠い所の利得は 1 (多重帰還は −1) です。偶数次のチェビシェフは通過域が 0〜+リップルの間で揺れ、遮断周波数で 0 dB に戻ります (奇数次は 0〜−リップル)".into(),
    ];
    let mut said: Vec<&str> = vec![];
    for st in &d.stages {
        let f = stage_formula(st.kind);
        if !said.contains(&f) {
            said.push(f);
            o.steps.push(f.into());
        }
    }
    if bp && spec.topology == FilterTopology::SallenKey {
        o.cautions.push("バンドパスは多重帰還の回路で作ります (サレンキーのバンドパスは、ゲインと Q が一緒に動いて調整しにくいため)".into());
    }
    let gbw = d.stages.iter().map(|s| 100.0 * s.f0 * s.q.max(1.0) * s.gain.max(1.0)).fold(0.0, f64::max);
    o.cautions.push(format!("オペアンプの利得帯域幅積 (GBW) は、100 × Q × f0 の最大 ≒ {} 以上を選びます。足りないと高い Q の段の山がずれます (LM358 は 1 MHz、TL072 は 3 MHz)", hz(gbw)));
    o.cautions.push("コンデンサは C0G (CH) のセラミックかフィルムにします。高誘電率のセラミック (X7R など) は電圧と温度で容量が変わり、特性がずれます".into());
    if !spec.e96 {
        o.cautions.push("E24 (±5 %) の抵抗は丸めの誤差が数 % 出ます。Q の高い段 (チェビシェフ・高い次数) は E96 (±1 %) にすると目標に近づきます".into());
    }
    if matches!(spec.family, FilterFamily::Chebyshev(_)) {
        o.cautions.push("チェビシェフは通過域に波 (リップル) があり、波形が鳴りやすいです。パルスや波形の形を保ちたいならベッセル、平らさならバターワースにします".into());
    }
    if spec.family == FilterFamily::Bessel {
        o.cautions.push("ベッセルは遮断周波数を過ぎてからの落ち方がゆるやかです (波形の形・遅れの揃い方を優先した特性)。切れの良さが要るならバターワースかチェビシェフにします".into());
    }
    if d.stages.iter().any(|s| s.r.iter().any(|v| !(1e3..=1e6).contains(v))) {
        o.cautions.push("1 kΩ〜1 MΩ から外れる抵抗があります。オペアンプの出力の負担 (小さい抵抗) やノイズ・バイアス電流 (大きい抵抗) に気をつけます".into());
    }
    o.cautions.push("回路図に置くと、AC 解析の図に目標の特性が点で重なります。ずれていれば、丸めの誤差かオペアンプの帯域です".into());
    o.faults = vec![
        "Q の高い段のコンデンサが誤差でずれる: 山が大きくなり、発振ぎりぎりのリンギングが出ます".into(),
        "帰還のコンデンサ (サレンキーの C1) が断線: その段はただの RC になり、遮断の近くが丸くなります".into(),
        "オペアンプの帯域が足りない: 高い周波数で減衰が戻ってきます (サレンキーのローパスは、高い所で入力がそのまま抜けやすい)".into(),
        "片電源で GND の基準 (VCC/2) を作り忘れる: 出力が電源の端に張り付きます".into(),
    ];
    Ok(o)
}

fn stage_formula(k: crate::StageKind) -> &'static str {
    use crate::StageKind::*;
    match k {
        RcLowPass | RcHighPass => "1 次の段 (RC + ボルテージフォロワ): f0 = 1 ÷ (2π R1 C1)",
        SkLowPass => "サレンキー ローパス (ゲイン 1): f0 = 1 ÷ (2π √(R1 R2 C1 C2))、Q = √(R1 R2 C1 C2) ÷ (C2 (R1 + R2))。C1 ≥ 4Q² C2 が要ります",
        SkHighPass => "サレンキー ハイパス (ゲイン 1、C1 = C2 = C): R1 = 1 ÷ (2Q ω0 C)、R2 = 2Q ÷ (ω0 C)",
        MfbLowPass => "多重帰還 ローパス (ゲイン −1、R1 = R2): ω0² = 1 ÷ (R2 R3 C1 C2)、ω0/Q = (1/R1 + 1/R2 + 1/R3) ÷ C1。C1 ≥ 8Q² C2 が要ります",
        MfbHighPass => "多重帰還 ハイパス (ゲイン −1、C がすべて同じ): R1 = 1 ÷ (3Q ω0 C)、R2 = 3Q ÷ (ω0 C)",
        MfbBandPass => "多重帰還 バンドパス (C1 = C2 = C): R3 = 2Q ÷ (ω0 C)、中心の利得 A = R3 ÷ (2 R1)、R2 = 1 ÷ (ω0 C (2Q − A/Q))",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn e24_rounding() {
        assert_eq!(e24(100.0, false), 100.0);
        assert_eq!(e24(312.0, true), 330.0);
        assert_eq!(e24(312.0, false), 300.0);
        assert_eq!(e24(4800.0, false), 4700.0);
        assert_eq!(e24(0.95e-3, true), 1.0e-3);
    }

    #[test]
    fn led_resistor_for_a_red_led_on_5v() {
        let o = led_resistor(5.0, 2.0, 10.0).unwrap();
        assert_eq!(o.primary.as_deref(), Some("300"));
        assert!(!o.faults.is_empty() && !o.steps.is_empty());
        // a 3 V supply cannot light a 3.2 V LED
        assert!(led_resistor(3.0, 3.2, 10.0).is_err());
        // too much current is called out
        assert!(led_resistor(5.0, 2.0, 30.0).unwrap().cautions.iter().any(|c| c.contains("20 mA")));
    }

    #[test]
    fn divider_gives_the_requested_voltage() {
        let o = divider(5.0, 3.3, 10e3).unwrap();
        let r1 = parse_value(o.primary.as_deref().unwrap()).unwrap();
        let v = 5.0 * 10e3 / (r1 + 10e3);
        assert!((v - 3.3).abs() < 0.1, "{v}");
        assert!(divider(3.3, 5.0, 1e3).is_err());
    }

    #[test]
    fn rc_filter_hits_the_cutoff() {
        let o = rc_filter(1000.0, 100e-9).unwrap();
        let r = parse_value(o.primary.as_deref().unwrap()).unwrap();
        let fc = 1.0 / (2.0 * std::f64::consts::PI * r * 100e-9);
        assert!((fc / 1000.0 - 1.0).abs() < 0.06, "{fc}");
    }

    #[test]
    fn regulator_warns_about_heat_and_dropout() {
        let hot = regulator(12.0, 5.0, 500.0).unwrap();
        assert!(hot.cautions.iter().any(|c| c.contains("1 W")), "{:?}", hot.cautions);
        let tight = regulator(6.0, 5.0, 10.0).unwrap();
        assert!(tight.cautions.iter().any(|c| c.contains("LDO")));
        assert!(regulator(5.0, 5.0, 10.0).is_err());
    }

    #[test]
    fn transistor_base_resistor_saturates() {
        let o = transistor_switch(5.0, 20.0, 100.0).unwrap();
        let rb = parse_value(o.primary.as_deref().unwrap()).unwrap();
        let ib = (5.0 - 0.7) / rb;
        assert!(ib * 100.0 > 20e-3 * 2.0, "base current {ib} too small to saturate");
        assert!(transistor_switch(0.5, 20.0, 100.0).is_err());
    }

    #[test]
    fn smoothing_cap_matches_the_ripple_formula() {
        let o = smoothing_cap(12.0, 150.0, 50.0, 1.5).unwrap();
        let c = parse_value(o.primary.as_deref().unwrap()).unwrap();
        // I / (2 f dV) = 1 mF
        assert!((c / 1e-3 - 1.0).abs() < 0.1, "{c}");
        assert!(o.rows.iter().any(|(k, v)| k.contains("耐圧") && v.contains("25 V")), "{:?}", o.rows);
        assert!(smoothing_cap(12.0, 150.0, 50.0, 20.0).is_err());
        assert!(!o.faults.is_empty() && !o.cautions.is_empty());
    }

    #[test]
    fn lc_filter_takes_the_asked_db_off_and_names_its_resonance() {
        // 500 kHz down 40 dB with 4.7 uH: f0 = 500k / sqrt(101) = 49.8 kHz, C = 2.18 uF -> 2.2 uF
        let o = lc_filter(500.0, 40.0, 4.7, 5.0, 500.0).unwrap();
        let c = parse_value(o.primary.as_deref().unwrap()).unwrap();
        assert!((c / 2.2e-6 - 1.0).abs() < 1e-6, "{c}");
        let f0 = 1.0 / (2.0 * std::f64::consts::PI * (4.7e-6 * c).sqrt());
        let db = 20.0 * ((500e3 / f0).powi(2) - 1.0).log10();
        assert!(db >= 40.0 && db < 41.0, "{db}");
        // 10 ohm load on Z0 = 1.46 ohm: Q near 7, so the peak is called out with a damping
        assert!(o.cautions.iter().any(|c| c.contains("持ち上がります")), "{:?}", o.cautions);
        assert!(o.rows.iter().any(|(k, v)| k.contains("ダンピング") && v.contains("10uF")), "{:?}", o.rows);
        assert!(!o.faults.is_empty() && !o.steps.is_empty());
        assert!(lc_filter(500.0, 120.0, 4.7, 5.0, 500.0).is_err());
        assert!(lc_filter(500.0, 40.0, 0.0, 5.0, 500.0).is_err());
    }

    #[test]
    fn battery_life_and_zener_regulator() {
        let o = battery_life(230.0, 9.0, 15.0, 3.0, 70.0).unwrap();
        assert!(o.rows[0].1.contains("17.9"), "{:?}", o.rows);
        assert!(o.rows[1].1.contains("0.13"), "{:?}", o.rows);
        assert!(!o.cautions.is_empty() && !o.faults.is_empty());
        assert!(battery_life(230.0, 100.0, 15.0, 3.0, 70.0).unwrap().cautions.iter().any(|c| c.contains("内部抵抗の大きい電池")));
        assert!(battery_life(230.0, 9.0, 15.0, 3.0, 120.0).is_err());
        // 12 V -> 5.1 V zener with 20 mA load and 5 mA left: R = 6.9 / 25 mA = 276 -> 270 ohm
        let z = zener_regulator(12.0, 5.1, 20.0, 5.0).unwrap();
        assert_eq!(z.primary.as_deref(), Some("270"));
        assert!(z.cautions.iter().any(|c| c.contains("ツェナーの電圧は")));
        assert!(zener_regulator(5.0, 5.1, 20.0, 5.0).is_err());
    }

    #[test]
    fn buck_design_matches_the_textbook_numbers() {
        // 12 V -> 5 V, 500 mA, 150 kHz, 40 % current ripple, 30 mV ripple
        let o = buck_design(12.0, 5.0, 500.0, 150.0, 40.0, 30.0).unwrap();
        // D = 0.4167; dI = 0.2 A; L = 7 * 0.4167 / (150k * 0.2) = 97 uH -> 100 uH
        assert_eq!(o.primary.as_deref(), Some("100u"), "{:?}", o.rows);
        assert!(o.rows[0].1.contains("42 %"), "{:?}", o.rows);
        assert!(o.rows[1].1.contains("計算上 97"), "{:?}", o.rows);
        assert!(!o.cautions.is_empty() && !o.faults.is_empty() && o.steps.len() == 3);
        assert!(buck_design(5.0, 12.0, 500.0, 150.0, 40.0, 30.0).is_err());
    }

    #[test]
    fn boost_mosfet_and_opamp_calculators() {
        // 5 V -> 12 V, 200 mA, 200 kHz: D = 1 - 5*0.85/12 = 0.646
        let b = boost_design(5.0, 12.0, 200.0, 200.0, 40.0, 50.0).unwrap();
        assert!(b.rows[0].1.contains("65 %"), "{:?}", b.rows);
        assert!(parse_value(b.primary.as_deref().unwrap()).unwrap() > 10e-6);
        assert!(boost_design(12.0, 5.0, 200.0, 200.0, 40.0, 50.0).is_err());
        assert!(!b.cautions.is_empty() && !b.faults.is_empty() && b.steps.len() == 4);
        // 22 mohm at 5 A is 0.55 W
        let m = mosfet_switch(5.0, 1.0, 5000.0, 22.0, 12.0).unwrap();
        assert!(m.rows[1].1.contains("550 mW"), "{:?}", m.rows);
        assert!(m.cautions.iter().any(|c| c.contains("0.25 W")));
        assert!(mosfet_switch(2.0, 2.5, 100.0, 100.0, 5.0).is_err());
        assert!(mosfet_switch(2.5, 2.0, 100.0, 100.0, 5.0).unwrap().cautions.iter().any(|c| c.contains("1.5 倍")));
        // gain 11 non-inverting with Rf = 10k needs R2 = 1k; 1 MHz / 11 = 91 kHz
        let a = opamp_gain(11.0, 10e3, 0.0, 1000.0, 5.0, 100.0).unwrap();
        assert_eq!(a.primary.as_deref(), Some("1k"));
        assert!(a.rows[4].1.contains("91"), "{:?}", a.rows);
        // gain 101 with 100 mV peak wants 10 V: clipped on a +-5 V supply
        let c = opamp_gain(101.0, 100e3, 0.0, 1000.0, 5.0, 100.0).unwrap();
        assert!(c.cautions.iter().any(|x| x.contains("クリップ")), "{:?}", c.cautions);
        // inverting gain 10 with Rf = 100k needs 10k
        assert_eq!(opamp_gain(10.0, 100e3, 1.0, 1000.0, 5.0, 10.0).unwrap().primary.as_deref(), Some("10k"));
        assert!(opamp_gain(0.5, 10e3, 0.0, 1000.0, 5.0, 100.0).is_err());
    }

    #[test]
    fn heat_design_gives_junction_temperature_and_heat_sink() {
        // 12 V -> 5 V at 500 mA: 3.5 W, +175 C without a heat sink
        let o = heat_design(12.0, 5.0, 500.0, 50.0, 5.0, 25.0, 125.0).unwrap();
        assert!(o.rows.iter().any(|(k, v)| k == "発熱 P" && v.starts_with("3.50")));
        assert!(o.rows.iter().any(|(k, v)| k == "接合部の温度 Tj" && v.starts_with("200")));
        assert!(o.rows.iter().any(|(k, v)| k == "必要な放熱板の熱抵抗" && v.starts_with("16.")), "{:?}", o.rows);
        // 8 V input: 1.5 W, 100 C: fine without a sink
        let cool = heat_design(8.0, 5.0, 500.0, 50.0, 5.0, 25.0, 125.0).unwrap();
        assert!(cool.rows.iter().any(|(_, v)| v.contains("放熱板なしで使えます")));
        assert!(heat_design(5.0, 5.0, 100.0, 50.0, 5.0, 25.0, 125.0).is_err());
        assert!(heat_design(12.0, 5.0, 100.0, 50.0, 5.0, 130.0, 125.0).is_err());
    }

    #[test]
    fn cooling_design_finds_the_copper_area_and_the_heat_sink_for_a_loss() {
        // a simple copper law for the test: 0.1 mW/K per mm², whatever the thickness
        fn linear(a: f64, _t: f64) -> f64 {
            1e-4 * a
        }
        let row = |o: &CalcOut, k: &str| o.rows.iter().find(|(x, _)| x == k).map(|(_, v)| v.clone()).unwrap_or_default();
        // 1 W on 110 K/W (θjc 5): Tj 135 C; the goal 105 C needs 80 K/W, the copper beyond the case G = 1/(80 - 5) - 1/105 = 3.81 mW/K
        // -> 38 mm²; or a sink of 80 - 5 - 1 = 74 K/W
        let o = cooling_design(1.0, 110.0, 5.0, 25.0, 125.0, 35.0, linear).unwrap();
        assert!(row(&o, "何もしないときの Tj").starts_with("135"), "{:?}", o.rows);
        assert!(row(&o, "要る銅の面積").starts_with("38 mm²"), "{:?}", o.rows);
        assert!(row(&o, "または、放熱板の熱抵抗").starts_with("74.0"), "{:?}", o.rows);
        // 20 W: 4 K/W, more than 1600 mm² can give (0.16 W/K)
        let hot = cooling_design(20.0, 110.0, 1.0, 25.0, 125.0, 35.0, linear).unwrap();
        assert!(row(&hot, "要る銅の面積").contains("足りません"), "{:?}", hot.rows);
        // 0.5 W: 160 K/W allowed, the part alone is enough
        let cool = cooling_design(0.5, 110.0, 5.0, 25.0, 125.0, 35.0, linear).unwrap();
        assert!(row(&cool, "判定").contains("使えます"), "{:?}", cool.rows);
        assert!(cooling_design(1.0, 110.0, 5.0, 130.0, 125.0, 35.0, linear).is_err());
        assert!(cooling_design(0.0, 110.0, 5.0, 25.0, 125.0, 35.0, linear).is_err());
    }

    #[test]
    fn fuse_design_picks_a_standard_rating_and_warns_about_weak_protection() {
        // 300 mA normally: 0.3 / 0.7 = 0.43 A -> 0.5 A
        let o = fuse_design(300.0, 9.0, 0.5, 1000.0).unwrap();
        assert!(o.rows.iter().any(|(k, v)| k == "ヒューズの定格電流" && v == "0.5 A"), "{:?}", o.rows);
        assert!(o.rows.iter().any(|(k, v)| k == "ショート時に流れる電流" && v.starts_with("18.0")));
        assert!(o.cautions.iter().all(|c| !c.contains("最大電流 (")), "1 A part is safe behind a 0.5 A fuse");
        // a 0.3 A part cannot be protected by a 0.5 A fuse
        assert!(fuse_design(300.0, 9.0, 0.5, 300.0).unwrap().cautions.iter().any(|c| c.contains("部品が壊れる")));
        // a weak supply never blows it
        assert!(fuse_design(300.0, 3.0, 5.0, 1000.0).unwrap().cautions.iter().any(|c| c.contains("届きません")));
        assert!(fuse_design(20000.0, 9.0, 0.5, 1000.0).is_err());
    }

    #[test]
    fn filter_calculator_reads_its_codes() {
        // 4th-order Butterworth low-pass, Sallen-Key, E96: two stages, −3 dB at the cut-off
        let o = filter_design(0.0, 0.0, 4.0, 1e3, 0.0, 1.0, 0.0, 96.0).unwrap();
        assert!(o.rows.iter().any(|(k, _)| k == "段 2: サレンキー ローパス"), "{:?}", o.rows);
        assert!(o.rows.iter().any(|(_, v)| v.starts_with("-3.01 dB")));
        // MFB band-pass: an odd number of inverting stages is said
        let o = filter_design(0.0, 2.0, 1.0, 1e3, 100.0, 1.0, 1.0, 24.0).unwrap();
        assert!(o.rows.iter().any(|(_, v)| v.contains("逆さ")));
        assert!(filter_design(3.0, 0.0, 2.0, 1e3, 0.0, 1.0, 0.0, 96.0).is_err(), "family code out of range");
        assert!(filter_design(0.0, 0.0, 2.5, 1e3, 0.0, 1.0, 0.0, 96.0).is_err(), "order not whole");
        assert!(filter_design(0.0, 0.0, 2.0, 1e3, 0.0, 1.0, 0.0, 12.0).is_err(), "series");
    }
}

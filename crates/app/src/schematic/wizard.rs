//! "値の決め方" window: calculators that explain how to choose a part value, with cautions and
//! typical failure patterns, for beginners.

use super::*;
use sim_core::{boost_design, cooling_design, filter_design, mosfet_switch, opamp_gain, buck_design, battery_life, zener_regulator, divider, fuse_design, heat_design, lc_filter, led_resistor, rc_filter, regulator, smoothing_cap, transistor_switch, CalcOut};

/// One calculator: its title, what it is for, the inputs (label, default, hover help) and the function.
pub(super) struct Calc {
    pub title: &'static str,
    pub about: &'static str,
    pub inputs: &'static [(&'static str, &'static str, &'static str)],
    pub run: fn(&[f64]) -> Result<CalcOut, String>,
}

/// The calculators by what they are for (titles of `CALCS`), the order of the drop-down.
pub(super) const GROUPS: &[(&str, &[&str])] = &[
    ("抵抗の値", &["LEDの電流制限抵抗", "分圧 (抵抗2本で電圧を下げる)", "RCフィルタの抵抗"]),
    ("電源", &["3端子レギュレータ (78xx) まわり", "整流の平滑コンデンサ", "降圧コンバータのコイルとコンデンサ", "昇圧コンバータのコイルとコンデンサ", LC_TITLE, "ツェナーダイオードで電圧を一定にする", "電池の持ち時間"]),
    ("スイッチ", &["トランジスタのスイッチ (ベース抵抗)", "MOSFET のスイッチ (発熱とゲート抵抗)"]),
    ("アナログ", &["オペアンプの増幅 (抵抗の値)", FILTER_TITLE]),
    ("熱・保護・基板", &["熱 (温度と放熱板)", "放熱 (損失から、銅の面積と放熱板)", "ヒューズの選び方", "基板の配線の太さ (電流から)"]),
];

/// The filter calculator, which can also put its circuit on the sheet (`filter_place.rs`).
pub(super) const FILTER_TITLE: &str = "アクティブフィルタ (バターワース・ベッセル・チェビシェフ)";

const LC_TITLE: &str = "電源の LC フィルタ (コイルとコンデンサ)";

pub(super) const CALCS: &[Calc] = &[
    Calc {
        title: "LEDの電流制限抵抗",
        about: "LED を光らせるとき、直列に入れる抵抗の値を決めます。LED は電流を自分では制限しないので、抵抗が必須です",
        inputs: &[
            ("電源電圧 (V)", "5", "LED と抵抗を直列につなぐ電源の電圧"),
            ("LEDの順方向電圧 (V)", "2", "LED が光るときにかかる電圧。赤 約2V・緑 約2.2V・青/白 約3V。データシートで確認"),
            ("狙う電流 (mA)", "10", "LED に流したい電流。5〜15 mA で十分明るく、定格 (20 mA 前後) より控えめにするのが長持ちのコツ"),
        ],
        run: |v| led_resistor(v[0], v[1], v[2]),
    },
    Calc {
        title: "分圧 (抵抗2本で電圧を下げる)",
        about: "電源電圧から、決まった低い電圧を取り出す R1 (上側) と R2 (下側) を決めます。センサの信号を下げたいときなどに使います",
        inputs: &[
            ("入力電圧 (V)", "5", "分圧する前の電圧"),
            ("欲しい出力電圧 (V)", "3.3", "取り出したい電圧。入力より低い値"),
            ("R2 (Ω)", "10k", "下側の抵抗は先に決めます。1k〜100k がよく使われます (小さいほど負荷に強く、大きいほど省電力)"),
        ],
        run: |v| divider(v[0], v[1], v[2]),
    },
    Calc {
        title: "RCフィルタの抵抗",
        about: "ノイズを除く/ゆっくり変化させるための RC フィルタで、欲しいカットオフ周波数から抵抗を決めます",
        inputs: &[
            ("カットオフ周波数 (Hz)", "1k", "これより高い周波数が弱まり始める点 (ローパスの場合)"),
            ("コンデンサ (F)", "100n", "手持ちの標準値から先に決めます。100n (0.1µF) がよく使われます"),
        ],
        run: |v| rc_filter(v[0], v[1]),
    },
    Calc {
        title: "3端子レギュレータ (78xx) まわり",
        about: "電圧を一定にする 78xx 系のレギュレータに必要なコンデンサと、発熱を確かめます",
        inputs: &[
            ("入力電圧 (V)", "12", "レギュレータにつなぐ電源の電圧"),
            ("出力電圧 (V)", "5", "レギュレータの出力 (7805 なら 5)"),
            ("出力電流 (mA)", "100", "つなぐ回路が使う電流の最大値"),
        ],
        run: |v| regulator(v[0], v[1], v[2]),
    },
    Calc {
        title: "熱 (温度と放熱板)",
        about: "(入力 − 出力) × 電流 が熱になるレギュレータで、部品の温度と、放熱板が要るかを見積もります",
        inputs: &[
            ("入力電圧 (V)", "12", "レギュレータにつなぐ電源の電圧"),
            ("出力電圧 (V)", "5", "レギュレータの出力"),
            ("出力電流 (mA)", "500", "流す電流の最大値"),
            ("熱抵抗 θja (℃/W)", "50", "放熱板なしで、部品の中から空気までの熱の逃げにくさ。データシートで確認 (TO-220 は約 50)"),
            ("熱抵抗 θjc (℃/W)", "5", "部品の中からケースまで。放熱板をつけるときの計算に使う (TO-220 は約 5)"),
            ("周囲温度 (℃)", "25", "部品のまわりの空気の温度。箱の中では 40〜50 ℃ で考える"),
            ("最大接合温度 (℃)", "125", "部品の中の温度の上限。データシートで確認 (78xx は 125 ℃)"),
        ],
        run: |v| heat_design(v[0], v[1], v[2], v[3], v[4], v[5], v[6]),
    },
    Calc {
        title: "放熱 (損失から、銅の面積と放熱板)",
        about: "部品の損失 (W) から、何もしないときの温度と、目標の温度まで下げるのに要る基板の銅の面積、または放熱板の熱抵抗を見積もります。表面実装の部品 (SOT-223・DPAK など) の放熱の設計に",
        inputs: &[
            ("損失 (W)", "1", "部品が熱にする電力。線形の電源なら (入力 − 出力) × 電流、MOSFET なら I² × Rds(on)。自己発熱の表の「電力」も使えます"),
            ("熱抵抗 θja (℃/W)", "110", "最小のパッド (銅を広げないとき) の、部品の中から空気までの熱抵抗。データシートで確認 (SOT-223 は約 110)"),
            ("熱抵抗 θjc (℃/W)", "15", "部品の中からケース (タブ) まで。放熱板の計算に使う (データシートで確認)"),
            ("周囲温度 (℃)", "25", "部品のまわりの空気の温度。箱の中では 40〜50 ℃ で考える"),
            ("最大接合温度 (℃)", "150", "部品の中の温度の上限。データシートで確認 (多くの半導体は 125〜175 ℃)"),
            ("銅箔の厚さ (µm)", "35", "基板の銅の厚さ。ふつうは 35 µm (1 oz)、厚銅は 70 µm (2 oz)"),
        ],
        run: |v| cooling_design(v[0], v[1], v[2], v[3], v[4], v[5], pcb_core::heat_copper::copper_conductance),
    },
    Calc {
        title: "ヒューズの選び方",
        about: "ショートや故障で電流が流れすぎたときに、電源を切るヒューズの定格を決めます",
        inputs: &[
            ("通常の電流 (mA)", "300", "回路が普通に使う電流の最大値"),
            ("電源電圧 (V)", "9", "ヒューズにかかる電源の電圧 (ヒューズの定格電圧を決める)"),
            ("ショート時の抵抗 (Ω)", "0.5", "ショートしたときの、配線と電源の内部抵抗の合計。電池や細い配線だと 0.5〜数 Ω"),
            ("守る部品の最大電流 (mA)", "1000", "ヒューズで守りたい部品 (ダイオードなど) の、データシートの最大電流"),
        ],
        run: |v| fuse_design(v[0], v[1], v[2], v[3]),
    },
    Calc {
        title: "トランジスタのスイッチ (ベース抵抗)",
        about: "NPN トランジスタで LED やリレーなどをオン/オフするときの、ベース抵抗を決めます",
        inputs: &[
            ("入力の電圧 (V)", "5", "ベース抵抗につなぐ信号の High の電圧 (マイコンの出力電圧など)"),
            ("負荷の電流 (mA)", "50", "コレクタ側に流したい電流"),
            ("hFE (電流増幅率)", "100", "トランジスタの増幅率。データシートの最小値に近い値を使うと安全"),
        ],
        run: |v| transistor_switch(v[0], v[1], v[2]),
    },
    Calc {
        title: "整流の平滑コンデンサ",
        about: "トランス + ブリッジ整流のあとに入れる平滑コンデンサの容量と耐圧を、許容できるリップルから決めます",
        inputs: &[
            ("トランスの出力 (V, 実効値)", "12", "トランスの2次側の電圧 (実効値)。12V と書いてあるトランスなら 12"),
            ("負荷電流 (mA)", "150", "つなぐ回路が使う電流の最大値"),
            ("電源周波数 (Hz)", "50", "東日本 50 Hz・西日本 60 Hz"),
            ("許容リップル (V, p-p)", "1.5", "直流に残る波の大きさ。後ろにレギュレータを入れるなら 1〜2 V、そのままマイコンなどにつなぐなら小さく"),
        ],
        run: |v| smoothing_cap(v[0], v[1], v[2], v[3]),
    },
    Calc {
        title: "降圧コンバータのコイルとコンデンサ",
        about: "スイッチングで電圧を下げる降圧 (バック) コンバータの、デューティ比・コイル・出力コンデンサを、許せるリップルから決めます",
        inputs: &[
            ("入力電圧 (V)", "12", "コンバータにつなぐ電源の電圧"),
            ("出力電圧 (V)", "5", "作りたい電圧 (入力より低い値)"),
            ("出力電流 (mA)", "500", "つなぐ回路が使う電流の最大値"),
            ("スイッチング周波数 (kHz)", "150", "降圧ICのスイッチングの周波数。ICのデータシートの値 (多くは 100〜500kHz)"),
            ("コイル電流の揺れ (出力電流の %)", "40", "コイルの電流がどれだけ上下するか。20〜40 % が定番"),
            ("出力電圧のリップル (mV)", "30", "出力に残る細かい波の大きさ (p-p)。マイコン用なら 30〜50mV くらい"),
        ],
        run: |v| buck_design(v[0], v[1], v[2], v[3], v[4], v[5]),
    },
    Calc {
        title: "昇圧コンバータのコイルとコンデンサ",
        about: "スイッチングで電圧を上げる昇圧 (ブースト) コンバータの、デューティ比・コイル・出力コンデンサを決めます。電池 1〜2 本から 5V を作るときなどに使います (効率は 85 % と仮定します)",
        inputs: &[
            ("入力電圧 (V)", "5", "コンバータにつなぐ電源の電圧。電池なら、電圧が下がりきったときの値で見積もると安全です"),
            ("出力電圧 (V)", "12", "作りたい電圧 (入力より高い値)"),
            ("出力電流 (mA)", "200", "つなぐ回路が使う電流の最大値"),
            ("スイッチング周波数 (kHz)", "200", "昇圧ICのスイッチングの周波数。ICのデータシートの値"),
            ("コイル電流の揺れ (入力電流の %)", "40", "コイルの電流がどれだけ上下するか。20〜40 % が定番"),
            ("出力電圧のリップル (mV)", "50", "出力に残る細かい波の大きさ (p-p)"),
        ],
        run: |v| boost_design(v[0], v[1], v[2], v[3], v[4], v[5]),
    },
    Calc {
        title: LC_TITLE,
        about: "電源の線にコイルとコンデンサを入れて、DC-DC のスイッチングの雑音などを下げるときの C を、下げたい周波数と量から決めます。共振の山と、それを抑えるダンピングの部品も出します",
        inputs: &[
            ("下げたい周波数 (kHz)", "500", "下げたい雑音の周波数。DC-DC の後ろならスイッチング周波数 (データシートの値)"),
            ("下げたい量 (dB)", "40", "その周波数で何 dB 下げるか。20 dB = 1/10、40 dB = 1/100。1 段なら 60 dB くらいまで"),
            ("コイル (µH)", "4.7", "手持ちか選んだコイルのインダクタンス。電源の線なら 1〜22 µH がよく使われます"),
            ("電源の電圧 (V)", "5", "フィルタを通る電源の電圧 (負荷の抵抗と共振の Q を出すのに使う)"),
            ("負荷の電流 (mA)", "500", "フィルタを通って負荷に流れる電流の最大値。コイルの飽和電流を決める"),
        ],
        run: |v| lc_filter(v[0], v[1], v[2], v[3], v[4]),
    },
    Calc {
        title: "MOSFET のスイッチ (発熱とゲート抵抗)",
        about: "N チャネル MOSFET で負荷をオン/オフするときの、オンのときの電圧降下・発熱・ゲート抵抗とプルダウン抵抗の目安を調べます",
        inputs: &[
            ("ゲートの駆動電圧 (V)", "5", "マイコンの出力 (High) の電圧。3.3V や 5V が多いです"),
            ("しきい値電圧 Vgs(th) (V)", "2", "MOSFET がオンになり始めるゲート電圧。データシートで確認 (2N7000 は約 2V)"),
            ("負荷の電流 (mA)", "100", "ドレインに流したい電流"),
            ("オン抵抗 Rds(on) (mΩ)", "5000", "データシートの値 (ゲート電圧が近い条件のもの)。2N7000 は約 5Ω = 5000mΩ、IRLZ44N は約 22mΩ"),
            ("負荷の電源電圧 (V)", "5", "負荷につなぐ電源の電圧"),
        ],
        run: |v| mosfet_switch(v[0], v[1], v[2], v[3], v[4]),
    },
    Calc {
        title: "オペアンプの増幅 (抵抗の値)",
        about: "オペアンプで信号を大きくするときの、帰還抵抗と R2 を決め、使える帯域と出力が電源で頭打ちにならないかを確かめます",
        inputs: &[
            ("欲しいゲイン (倍)", "11", "出力 ÷ 入力。反転増幅でも正の数で入れます (出力の向きが逆になります)"),
            ("帰還抵抗 Rf (Ω)", "10k", "出力から戻す抵抗。1k〜1M くらいで、先に決めます (10k がよく使われます)"),
            ("反転増幅にする (0 = 非反転, 1 = 反転)", "0", "非反転は入力が + 側、反転は入力が − 側 (出力の向きが逆になる)"),
            ("利得帯域幅積 (kHz)", "1000", "オペアンプのデータシートの GBW。LM358 は約 1MHz = 1000kHz"),
            ("電源電圧 ± (V)", "5", "オペアンプの電源 (両電源の片側の値)"),
            ("入力の振幅 (mV)", "100", "入力信号の振幅 (ピーク)"),
        ],
        run: |v| opamp_gain(v[0], v[1], v[2], v[3], v[4], v[5]),
    },
    Calc {
        title: FILTER_TITLE,
        about: "オペアンプのフィルタの部品を決めます。種類・形・次数・周波数から、1 次の RC・サレンキー・多重帰還の段に分け、コンデンサは E12、抵抗は E24 か E96 に丸めます。「回路図に置いて AC で確かめる」で、AC 解析の図に目標の特性を重ねて見られます",
        inputs: &[
            ("種類 (0 = バターワース, 1 = ベッセル, 2 = チェビシェフ)", "0", "バターワースは通過域がいちばん平ら。ベッセルは波形の形を崩さない (落ち方はゆるやか)。チェビシェフは通過域が少し波打つかわりに、遮断の先で急に落ちる"),
            ("形 (0 = ローパス, 1 = ハイパス, 2 = バンドパス)", "0", "ローパスは低い周波数を通し、ハイパスは高い周波数を通し、バンドパスは中心の周波数のまわりだけ通します"),
            ("次数", "4", "大きいほど遮断の先で急に落ちます (1 次で 1 桁ごとに 20 dB、4 次で 80 dB)。2 次ごとにオペアンプが 1 つ要ります。1〜8 (バンドパスは 1〜4 で、できるのはその 2 倍の次数)"),
            ("周波数 (Hz)", "1k", "ローパス・ハイパスは遮断周波数 (バターワース・ベッセルは −3 dB、チェビシェフはリップルの端)。バンドパスは中心の周波数"),
            ("帯域幅 (Hz, バンドパスだけ)", "200", "バンドパスで通す幅 (上の端 − 下の端)。中心の 1/10 なら、よく切れるが部品の誤差に敏感になります"),
            ("リップル (dB, チェビシェフだけ)", "1", "通過域の波の大きさ。0.5 か 1 dB がよく使われます。大きいほど遮断の先で急に落ちます"),
            ("回路 (0 = サレンキー, 1 = 多重帰還)", "0", "サレンキーは部品が少なく出力の向きが同じ。多重帰還は高い周波数の漏れが少なく、向きが逆になります (バンドパスはいつも多重帰還)"),
            ("抵抗の系列 (24 = E24, 96 = E96)", "96", "E96 (±1 %) は細かい値があり、目標に近づきます。E24 (±5 %) は手に入りやすい値です"),
        ],
        run: |v| filter_design(v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7]),
    },
    Calc {
        title: "電池の持ち時間",
        about: "電池の容量と負荷の電流から、持ち時間の目安と、内部抵抗による電圧の下がりを調べます。コイン電池に大きな電流を流してよいかの判断にも使えます",
        inputs: &[
            ("電池の容量 (mAh)", "230", "電池の表示容量。CR2032 は約 230、単3アルカリは約 2500、18650 は約 2600"),
            ("負荷の平均電流 (mA)", "9", "つなぐ回路が流す電流の平均。点滅するものは、平均を見積もります"),
            ("電池の内部抵抗 (Ω)", "15", "CR2032 は約 15、アルカリは約 0.15、リチウムイオンは約 0.06"),
            ("電池の電圧 (V)", "3", "新しいときの電圧"),
            ("使える割合 (%)", "70", "表示容量のうち、実際に使える割合。電流が大きいほど減ります。70% くらいで見積もると安全です"),
        ],
        run: |v| battery_life(v[0], v[1], v[2], v[3], v[4]),
    },
    Calc {
        title: "ツェナーダイオードで電圧を一定にする",
        about: "ツェナーダイオードと抵抗で、決まった電圧 (5.1V など) を取り出します。小さな電流の基準電圧に向いています",
        inputs: &[
            ("入力電圧 (V)", "12", "ツェナーと抵抗をつなぐ電源の電圧"),
            ("ツェナー電圧 (V)", "5.1", "ツェナーダイオードの電圧 (1N4733A なら 5.1)"),
            ("負荷の電流 (最大, mA)", "20", "取り出す電流の最大値"),
            ("ツェナーに残す電流 (mA)", "5", "ツェナーが働くのに最低限必要な電流。データシートの試験電流 (5〜10mA くらい)"),
        ],
        run: |v| zener_regulator(v[0], v[1], v[2], v[3]),
    },
    Calc {
        title: "基板の配線の太さ (電流から)",
        about: "基板の銅の配線に流せる電流から、必要な線幅を決めます。電源やモーターの線を信号線と同じ細さにすると、熱を持って焼けることがあります",
        inputs: &[
            ("流す電流 (A)", "1", "その配線に流れる最大の電流。つなぐ部品のデータシートの最大電流や、電源の容量から見積もります"),
            ("許す温度上昇 (℃)", "10", "配線が周囲より何度まで熱くなってよいか。10℃ が一般的で、余裕を見るなら 5〜10℃"),
            ("銅箔の厚さ (µm)", "35", "ふつうの2層基板は 35µm (1oz)。厚銅は 70µm (2oz)。発注先の仕様で確認します"),
        ],
        run: |v| trace_width(v[0], v[1], v[2]),
    },
];

/// Track width for a current (IPC-2221), with cautions and failure patterns, as a calculator result.
fn trace_width(amps: f64, rise: f64, um: f64) -> Result<CalcOut, String> {
    use pcb_core::current::{current_for_width, round_up_width, width_for_current, CopperSpec};
    for (name, v) in [("電流", amps), ("温度上昇", rise), ("銅箔の厚さ", um)] {
        if !(v.is_finite() && v > 0.0) {
            return Err(format!("{name}は 0 より大きい数にしてください"));
        }
    }
    let ext = CopperSpec { thickness_um: um, rise_c: rise, external: true };
    let int = CopperSpec { external: false, ..ext };
    let (w_ext, w_int) = (width_for_current(amps, &ext), width_for_current(amps, &int));
    let rec = round_up_width(w_ext);
    let mut o = CalcOut::default();
    o.rows = vec![
        ("計算上の線幅 (表面・裏面)".into(), format!("{w_ext:.3} mm")),
        ("使う線幅 (0.05mm 刻みで切り上げ)".into(), format!("{rec:.2} mm")),
        ("内層に配線する場合".into(), format!("{w_int:.2} mm (内層は熱が逃げにくい)")),
        ("その幅で流せる電流".into(), format!("{:.2} A", current_for_width(rec, &ext))),
    ];
    o.steps = vec![
        "IPC-2221 の式: I = k × ΔT^0.44 × A^0.725 (A: 配線の断面積 [mil²]、ΔT: 温度上昇、k: 表面 0.048・内層 0.024)".into(),
        format!("断面積 A = (I ÷ (k × ΔT^0.44))^(1/0.725)。幅 = A ÷ 銅箔の厚さ ({um} µm = {:.2} mil) = {w_ext:.3} mm", um / 25.4),
    ];
    if rec > 2.0 {
        o.cautions.push("2 mm を超える太さです。配線でなく、ゾーン (銅を面で塗る) や基板の両面に同じ配線を重ねることを検討しましょう".into());
    }
    o.cautions.push("線幅は配線のいちばん細い所で決まります。パッドにつながる部分や、ビア・コネクタの手前で細くなっていないか確認します".into());
    o.cautions.push("ビア1個に流せる電流は小さい (1A 前後)。大電流の線を層替えするときは、ビアを複数並べます".into());
    o.cautions.push("短時間だけ流れる電流 (モーターの起動など) と、ずっと流れる電流を分けて考えます。この式は、ずっと流れる電流が目安です".into());
    o.cautions.push("線幅を太くすると、隣の配線との間隔が減ります。基板エディタの「配線の太さ」で自動で太くしたあと、DRC で間隔を確かめましょう".into());
    o.faults = vec![
        "細すぎる配線: 熱を持って基板が変色し、最悪は銅が焼き切れて (ヒューズのように) 断線します".into(),
        "ビアが足りない/細い: 大電流の途中で熱を持ちます。電源の層替えにビアを複数使います".into(),
        "パッドへの接続部だけ細い: そこが一番熱くなる所 (ボトルネック) になります".into(),
        "銅箔が計画より薄い (安い発注の既定は 35µm): 流せる電流が減ります。仕様を確認しましょう".into(),
    ];
    Ok(o)
}

impl SchEditor {
    /// Opens the window on calculator `k`.
    pub fn open_wizard(&mut self, k: usize) {
        self.wiz_open = true;
        self.wiz_kind = k.min(CALCS.len() - 1);
        self.wiz_in = CALCS[self.wiz_kind].inputs.iter().map(|i| i.1.to_string()).collect();
    }

    /// The window's result for the current inputs.
    pub(super) fn wizard_result(&self) -> Result<CalcOut, String> {
        let calc = &CALCS[self.wiz_kind.min(CALCS.len() - 1)];
        let mut v = vec![];
        for (k, (label, _, _)) in calc.inputs.iter().enumerate() {
            let t = self.wiz_in.get(k).map_or("", |s| s.as_str());
            v.push(parse_value(t).ok_or_else(|| format!("「{label}」を数値で入力してください (例: 5, 3.3, 10k, 100n)"))?);
        }
        (calc.run)(&v)
    }

    pub fn wizard_window(&mut self, ctx: &egui::Context) {
        if !self.wiz_open {
            return;
        }
        let mut open = true;
        let selected_value = match self.selected {
            Some(Sel::Comp(i)) if self.sch.components.get(i).is_some_and(|c| matches!(c.kind, Kind::Resistor | Kind::Capacitor | Kind::Inductor)) => Some(i),
            _ => None,
        };
        let mut apply = None;
        let mut place = false;
        egui::Window::new(i18n::tr("値の決め方")).open(&mut open).default_pos(crate::widgets::beside_panel()).default_size([480.0, 600.0]).vscroll(true).show(ctx, |ui| crate::widgets::window_body(ui, |ui| {
            // one drop-down with the calculators under their groups: a row of 16 buttons took half the window and moved about as
            // the chosen one grew
            let mut pick = None;
            ui.horizontal(|ui| {
                ui.label(i18n::tr("計算"));
                egui::ComboBox::from_id_salt("wiz_pick")
                    .width(340.0)
                    .height(520.0)
                    .selected_text(i18n::tr(CALCS[self.wiz_kind].title))
                    .show_ui(ui, |ui| {
                        for (group, titles) in GROUPS {
                            ui.label(egui::RichText::new(i18n::tr(group)).small().weak());
                            for t in *titles {
                                if let Some(k) = CALCS.iter().position(|c| c.title == *t)
                                    && ui.selectable_label(self.wiz_kind == k, format!("    {}", i18n::tr(t))).clicked()
                                {
                                    pick = Some(k);
                                }
                            }
                        }
                    })
                    .response
                    .on_hover_text(i18n::tr("何の値を決めるかを選びます (抵抗の値・電源・スイッチ・アナログ・熱と保護と基板に分けてあります)"));
            });
            if let Some(k) = pick.filter(|k| *k != self.wiz_kind) {
                self.open_wizard(k);
            }
            ui.separator();
            let calc = &CALCS[self.wiz_kind];
            ui.label(i18n::tr(calc.about));
            if self.wiz_in.len() != calc.inputs.len() {
                self.wiz_in = calc.inputs.iter().map(|i| i.1.to_string()).collect();
            }
            egui::Grid::new("wiz_inputs").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                for (k, (label, _, tip)) in calc.inputs.iter().enumerate() {
                    if let Some((head, opts)) = choices(label) {
                        // "(0 = A, 1 = B)": a drop-down instead of typing the number
                        ui.label(i18n::tr_dyn(head)).on_hover_text(i18n::tr(tip));
                        let now = parse_value(&self.wiz_in[k]);
                        let shown = opts.iter().find(|(v, _)| Some(*v) == now).map_or_else(|| self.wiz_in[k].clone(), |(_, n)| i18n::tr_dyn(n).to_string());
                        egui::ComboBox::from_id_salt(("wiz_choice", k))
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                for (v, n) in &opts {
                                    if ui.selectable_label(now == Some(*v), i18n::tr_dyn(n)).clicked() {
                                        self.wiz_in[k] = format_value(*v);
                                    }
                                }
                            })
                            .response
                            .on_hover_text(i18n::tr(tip));
                    } else {
                        ui.label(i18n::tr(label)).on_hover_text(i18n::tr(tip));
                        ui.add(egui::TextEdit::singleline(&mut self.wiz_in[k]).desired_width(90.0)).on_hover_text(i18n::tr(tip));
                    }
                    ui.end_row();
                }
            });
            ui.separator();
            match self.wizard_result() {
                Err(msg) => {
                    ui.colored_label(crate::theme::error(), i18n::tr_dyn(&msg));
                }
                Ok(out) => {
                    egui::Grid::new("wiz_rows").num_columns(2).spacing([14.0, 4.0]).show(ui, |ui| {
                        for (k, v) in &out.rows {
                            ui.label(i18n::tr_dyn(k));
                            ui.strong(i18n::tr_dyn(v));
                            ui.end_row();
                        }
                    });
                    if calc.title == FILTER_TITLE
                        && ui
                            .button(i18n::tr("回路図に置いて AC で確かめる"))
                            .on_hover_text(i18n::tr("計算した段をオペアンプ (TL072) で回路図の空いた所に置き、入力 (AC 1) と ±5 V の電源も付けて AC 解析をします。目標の特性は図に点で重なります (Ctrl+Z で戻せます)"))
                            .clicked()
                    {
                        place = true;
                    }
                    if let Some(p) = &out.primary {
                        ui.horizontal(|ui| {
                            let b = crate::widgets::unless(ui, (!selected_value.is_some()).then_some("回路図で部品を 1 つ選ぶと、その値を変えられます"), egui::Button::new(i18n::trf!("選択中の部品の値を {p} にする")));
                            if b.on_hover_text(i18n::tr("回路図で抵抗・コンデンサ・コイルを選ぶと押せます。選んだ部品の値を、この結果で置き換えます (Ctrl+Z で戻せます)")).clicked() {
                                apply = selected_value.map(|i| (i, p.clone()));
                            }
                        });
                    }
                    egui::CollapsingHeader::new(i18n::tr("計算のしかた")).default_open(true).show(ui, |ui| {
                        for s in &out.steps {
                            ui.label(i18n::trf!("・{s}"));
                        }
                    });
                    egui::CollapsingHeader::new(i18n::tr("注意点")).default_open(true).show(ui, |ui| {
                        for s in &out.cautions {
                            ui.colored_label(crate::theme::warn(), format!("⚠ {}", i18n::tr_dyn(s)));
                        }
                    });
                    egui::CollapsingHeader::new(i18n::tr("こうなると壊れる/おかしくなる (故障パターン)")).default_open(false).show(ui, |ui| {
                        for s in &out.faults {
                            ui.label(i18n::trf!("・{s}"));
                        }
                        ui.small(i18n::tr("回路図で実際に抵抗を外したり値を変えたりして、DC解析の結果がどう変わるか試してみましょう"));
                    });
                }
            }
        }));
        if let Some((i, v)) = apply
            && let Some(c) = self.sch.components.get_mut(i)
        {
            c.value = v;
        }
        if place {
            let r = self.wizard_filter().and_then(|d| self.place_filter(&d));
            if let Err(e) = r {
                self.status = format!("フィルタを置けません: {e}");
            }
        }
        if !open {
            self.wiz_open = false;
        }
    }

    /// The filter of the filter calculator's inputs.
    pub(super) fn wizard_filter(&self) -> Result<sim_core::FilterDesign, String> {
        let v: Vec<f64> = self.wiz_in.iter().map(|t| parse_value(t).ok_or_else(|| format!("「{t}」を数値で入力してください"))).collect::<Result<_, _>>()?;
        if v.len() != 8 {
            return Err("フィルタの計算を選んでください".into());
        }
        sim_core::design_filter(&sim_core::filter_spec(v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7])?)
    }
}

/// An input label that ends in "(0 = A, 1 = B, ...)": the part before it and the (number, name) choices.
fn choices(label: &str) -> Option<(&str, Vec<(f64, &str)>)> {
    let inner = label.strip_suffix(')')?;
    let (head, list) = inner.rsplit_once(" (")?;
    let opts: Option<Vec<(f64, &str)>> = list.split(", ").map(|o| o.split_once(" = ").and_then(|(v, n)| Some((v.trim().parse::<f64>().ok()?, n.trim())))).collect();
    opts.filter(|o| o.len() >= 2).map(|o| (head, o))
}

#[cfg(test)]
mod group_tests {
    use super::*;

    #[test]
    fn every_calculator_is_in_one_group() {
        for c in CALCS {
            let n = GROUPS.iter().flat_map(|(_, t)| t.iter()).filter(|t| **t == c.title).count();
            assert_eq!(n, 1, "{} is in {n} groups", c.title);
        }
        assert_eq!(GROUPS.iter().map(|(_, t)| t.len()).sum::<usize>(), CALCS.len(), "a group names a calculator that is not there");
    }

    #[test]
    fn coded_inputs_become_choices() {
        let (head, o) = choices("回路 (0 = サレンキー, 1 = 多重帰還)").unwrap();
        assert_eq!(head, "回路");
        assert_eq!(o, vec![(0.0, "サレンキー"), (1.0, "多重帰還")]);
        assert_eq!(choices("抵抗の系列 (24 = E24, 96 = E96)").unwrap().1[1], (96.0, "E96"));
        assert!(choices("周波数 (Hz)").is_none());
        assert!(choices("帯域幅 (Hz, バンドパスだけ)").is_none());
    }

    #[test]
    fn the_filter_calculator_gives_a_design() {
        let mut e = SchEditor::default();
        e.open_wizard(CALCS.iter().position(|c| c.title == FILTER_TITLE).unwrap());
        assert!(e.wizard_result().is_ok());
        assert_eq!(e.wizard_filter().unwrap().stages.len(), 2, "4th order: two stages");
    }
}

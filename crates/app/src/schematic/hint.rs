//! The context hint shown at the bottom of the window.

use super::*;

impl SchEditor {
    /// A tip for what to try next, based on what is on screen.
    pub fn hint(&self) -> String {
        if self.drawing_model() {
            return "部品のモデルを描いています。だいだい色の札が部品のピンです。素子をつないだら、左の「モデルにして部品に戻る」を押します".into();
        }
        if self.noise_pick && self.pick_probe {
            return "ピンや配線をクリックで電圧、部品の本体をクリックで電流の波形を追加します (Shift+ピンでも電流)。続けて何か所でも追加できます。Esc か右クリックで終了".into();
        }
        if self.loop_pick {
            return "ループを切りたい部品の本体をクリックします (帰還の抵抗が一番かんたん)。ピンや配線をクリックすると、出力側のネットになります。Esc で中止".into();
        }
        if self.pz_pick {
            return "伝達関数の出力にしたいネットをクリックします。Shift+クリックで入力のネット、Esc で中止".into();
        }
        if self.supply_noise.pick {
            return "雑音を見たい電源の線 (LDO の出力など) をクリックします。そこから電源までの鎖で予算を出します。Esc で中止".into();
        }
        if self.z_pick {
            return "インピーダンスを見たいネットをクリックします。Shift+クリックで基準のネット、Esc で中止".into();
        }
        if self.noise_pick {
            return "ノイズを測りたいノードをクリックします。Shift+クリックで基準ノード、Esc で中止".into();
        }
        if self.sch.components.is_empty() {
            return "まず部品を置きましょう。左の一覧から選んで画面をクリック。「ファイル → サンプル回路を開く」で、できあがった回路もすぐ試せます".into();
        }
        if self.pending.is_some() {
            return "配線中: 次の点をクリックして線を延長、ダブルクリックか右クリックで確定します".into();
        }
        match self.tool {
            Tool::Place if !self.has_wave() => return "クリックで部品を置きます。R キーで回転、右クリックで選択ツールに戻ります。置いた後は「選択」で値を変えられます".into(),
            Tool::Wire => return "部品のピン (赤い点) から点へクリックしてつなぎます。T字に分岐する場合は、線の途中に別の線の端を置きます".into(),
            Tool::Bus => return "バス(信号の束)の線を引きます。クリックで折れ線、ダブルクリックで終わり。バスは何もつなぎません: 名前はラベルツールで D[0..7] と書いて、線の上に置きます".into(),
            Tool::Label => return "ラベル名を決めて回路図の点をクリック。同じ名前の場所は線なしでつながります (電源 VCC や GND に便利)".into(),
            Tool::Select | Tool::Place => {}
        }
        if let Some(Sel::Comp(i)) = self.selected
            && let Some(c) = self.sch.components.get(i) {
                return match c.kind {
                    Kind::Resistor => "値を書き換えるか「スライダー」を動かしてみましょう。「自動で再計算」をオンにすると、電圧や波形が動きに合わせて変わります".into(),
                    Kind::Capacitor => "コンデンサは直流では電流を通さず、周波数が高いほど通しやすくなります。AC解析で効き方を見てみましょう".into(),
                    Kind::Pot => "右の「つまみ」を動かすと、真ん中の足の電圧が変わります。「自動で再計算」をオンにすると、回しながら電圧や波形が変わるのを見られます。試作のタブでは、電源を入れたまま回せます".into(),
                    Kind::VSource => "電源の種類は「直流 / 交流 / パルス」のボタンで切り替えられます。「AC解析の入力にする」をオンにすると周波数特性の測定に使えます (ノイズ解析・DCスイープの入力にも指定できます)".into(),
                    Kind::ISource => "電流源は、矢印の向き (+ のピン) から決めた電流を流し出します。PULSE にすると、負荷が急に増えたときの電源の電圧の落ち込みを過渡解析で見られます。電流の行き先 (抵抗や回路) がないと計算できません".into(),
                    Kind::Npn => "トランジスタはベース電流で大きなコレクタ電流を制御します。ベースに抵抗を付けて電圧を見てみましょう".into(),
                    _ => "選んだ部品の値は左の欄で変えられます。R キーで回転、Delete で削除".into(),
                };
            }
        // the temperature sweep first: it is a sweep too, and its hint used to be hidden behind the plain one
        if self.sweep.as_ref().is_some_and(|s| s.temp) && self.wave_mode == WaveMode::Sweep {
            return "温度が上がるとダイオードやトランジスタの電圧が下がります (約 -2 mV/℃)。この変化で回路の動作点がどれだけずれるかを見ましょう".into();
        }
        if self.sweep.is_some() && self.wave_mode == WaveMode::Sweep {
            return "電源の電圧を動かしたときの、各点の電圧と電流です。線が折れる所で部品の働き方が変わります (ツェナーが効き始める・トランジスタが飽和する など)。ロジックの回路なら、「出力 = 入力」の線と交わる所が切り替わりの電圧です".into();
        }
        if self.param.is_some() && self.wave_mode == WaveMode::Param {
            return "線の色ごとに部品の値が違います (色と値は上の凡例)。値でどこがどう動くかを比べましょう。範囲や本数は、左の「パラメータスイープ」で変えられます".into();
        }
        if self.fault_ui.wave.is_some() && self.wave_mode == WaveMode::Fault {
            return "正常 (白い線) と、壊れたとき (色つきの線) の比較です。実物では、この違いから壊れた場所を当てます。部品や壊れ方を変えて、どれが見分けやすいかを比べましょう".into();
        }
        if self.noise.is_some() && self.wave_mode == WaveMode::Noise {
            return "ノイズ一覧の素子名にカーソルを合わせると原因と対策が出ます。抵抗値を変えて再実行すると、雑音が √(抵抗値) に比例して変わるのが分かります".into();
        }
        if self.z.is_some() && self.wave_mode == WaveMode::Impedance {
            return "インピーダンス: 谷は、コンデンサがよく効く周波数 (電源の揺れを吸う)。山は、コイルとコンデンサが打ち消し合って高くなる所で、電圧が揺れやすい周波数です。コンデンサを足す・容量を変えて再実行して、山と谷の動きを見ましょう".into();
        }
        if let Some(ac) = self.ac.as_ref().filter(|_| self.wave_mode == WaveMode::Ac) {
            // the AC viewer also shows the loop gain, the pole-zero fit and the supply rejection: each its own reading
            return if ac.loop_run {
                "ループゲイン: ゲインが 0 dB を横切る周波数で、位相が -180° まで 45° 以上残っていれば安定です。数値は左の「安定性の余裕」に出ます".into()
            } else if ac.pz_run {
                "極と零: 「当てはめ」の線が回路の応答に重なっていれば、見つかった極と零でこの回路を説明できています。極と零の一覧は、解析タブの「極と零」にあります".into()
            } else if ac.cmrr_run {
                "同相除去比: 曲線 CMRR が高いほど、2 つの入力に共通の揺れを打ち消しています。抵抗の組 (R1:R2 と R3:R4) の比がずれると下がるので、精度の要る所は 0.1% の抵抗や、抵抗が組になった IC (計装アンプ) を使います".into()
            } else if ac.psrr_run {
                "電源除去比: 電源の揺れが出力にどれだけ届くかです。dB がマイナスに大きいほど、よく除去しています。悪い周波数には、出力の近くにコンデンサを足すと効きます".into()
            } else {
                "ボード線図: 上が大きさ(dB)、下が位相。-3 dB になる周波数がカットオフ周波数です。グラフはドラッグで移動、ホイールで拡大縮小".into()
            };
        }
        if self.tran.is_some() && self.wave_mode == WaveMode::Tran {
            return "波形はドラッグで移動、ホイールで拡大縮小、ダブルクリックで全体表示。左の一覧で表示する信号を選べます".into();
        }
        if self.mc.is_some() && self.wave_mode == WaveMode::Mc {
            return "同じ回路でも、部品の誤差で実物ごとに電圧が変わります。「効いている部品」の上位を許容差の小さい部品にすると、ばらつきが小さくなります".into();
        }
        if self.sens.is_some() && self.wave_mode == WaveMode::Sens {
            return "感度: 上にある部品ほど結果を大きく動かします。精度の要る値は、上の部品を誤差の小さいもの (1% の抵抗など) にすれば守れます。下の、ほとんど効かない部品は安いものでかまいません".into();
        }
        // the fault and diagnosis results sit in the left panel, with no waveform: the last run is told by its status line
        if self.status.starts_with("故障シミュレーション:") && self.status.contains("通りを試しました") {
            return "よくある故障を順に試した結果です。出力が大きく変わる故障は実物でも気づきやすく、ほとんど変わらない故障は見つけにくい (隠れた故障) ものです".into();
        }
        if self.status.starts_with("故障シミュレーション:") {
            return "壊れたときに電圧がどう変わるかです。「故障時の電圧を回路図に表示」で、回路図の上でも確かめられます。実物では、この変わり方から壊れた場所を当てます".into();
        }
        if self.status.starts_with("故障診断:") {
            return "測った電圧に合う故障の候補です。「次に測るとよい点」を測って入れると、候補が絞れます。どれも合わないときは、テスターの当て方 (GND の当て先) や、故障が 2 つ以上ある可能性を考えます".into();
        }
        if self.dc.is_none() {
            return "回路が描けたら、左の「解析」タブの「DC動作点を解析」で各点の電圧と部品の電流 (配線は低電圧が青、高電圧が赤) を見てみましょう。ERC で配線ミスの点検もできます".into();
        }
        "電圧が想定と違う所から疑ってみましょう。次は過渡解析 (波形)・AC解析 (周波数特性)・ノイズ解析を試せます。回路が完成したら「基板」タブへ".into()
    }
}

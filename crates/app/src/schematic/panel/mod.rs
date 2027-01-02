//! The left side panel: tool and part palette, the selected part, the ERC and the file / form extras.

use super::*;

/// The analyses of the "解析" tab: (key, title, what it is for).
const ANALYSIS_SECTIONS: &[(&str, &str, &str)] = &[
    ("dc", "DC動作点 (電圧・電流)", "落ち着いたあとの各点の電圧と部品の電流を見ます。まずここから"),
    ("tran", "過渡解析 (時間の変化)", "時間とともに電圧・電流がどう変わるかを、オシロスコープのように見ます"),
    ("ac", "AC解析 (周波数特性)", "周波数ごとの強さ (ゲイン) と位相を見ます。フィルタやアンプの帯域も。入力にする電源の値を「AC 1」にしてください。「安定性の余裕」は、帰還ループを1か所で切って1周したときのゲイン (一巡伝達関数) を測った波形に使います"),
    ("sweep", "DCスイープ (入力→出力)", "入力電圧を変えたときの出力の変化 (伝達特性) を見ます。電圧の信号を選ぶと、反転する (インバーターの) 特性なら VOH / VOL / 切替電圧 / ノイズマージンを計算します"),
    ("param", "パラメータスイープ (値を振る)", "部品の値を何通りか変えて同じ解析をくり返し、波形を重ねて比べます。「Rを変えるとカットオフがどう動くか」を一度に見られます"),
    ("valuefit", "値を自動で合わせる (目標から部品の値)", "スペックの表に書いた目標を満たすように、選んだ部品の値をコンピューターが探します。見つけた値は、買える値 (E24 など) に丸めて、もう一度解析して確かめます。「出力を 3.3V にするには何 Ω？」に答えます"),
    ("loopgain", "ループゲイン (帰還の安定性)", "帰還のループを1か所切って、1周したときのゲインを測ります。0 dB を横切る所の位相余裕で、電源やアンプが安定か、振動しそうかが分かります。周波数範囲・点数は AC解析の欄を共用"),
    ("polezero", "極と零 (伝達関数)", "AC解析の結果に分数の式を当てはめて、極と零の周波数を求めます。フィルタのカットオフ・共振の鋭さ (Q)・アンプの補償の効き方が、数字で分かります。周波数範囲・点数は AC解析の欄を共用"),
    ("rootlocus", "根軌跡 (値を変えたときの極の動き)", "部品の値を少しずつ変えながら「極と零」をくり返し、極が複素数の平面をどう動くかを線で描きます。帰還の抵抗や負荷のコンデンサを変えると、どこで振動しやすくなり、どの値で右半面に出て発振するかが一目で分かります。部品と範囲はパラメータスイープ、出力と入力は「極と零」、周波数範囲・点数は AC解析の欄を共用"),
    ("psrr", "電源除去比 (PSRR)", "電源に乗った揺れ (リップル・雑音) が、出力にどれだけ漏れるかを周波数ごとに見ます。選んだ電源だけを揺らすので、回路図の値を「AC 1」に書き換える必要はありません。レギュレータやアンプの電源にコンデンサが要る理由が、数字で分かります。周波数範囲・点数は AC解析の欄を共用"),
    ("cmrr", "同相除去比 (CMRR)", "差動アンプ・計装アンプが、2 つの入力の差 (欲しい信号) を、2 つに共通の揺れ (ハム・雑音) よりどれだけ大きく増幅するかを、周波数ごとに見ます。+ 入力と − 入力の信号源を選ぶだけで、回路図は書き換えません。抵抗の誤差でどこまで悪くなるかも出します"),
    ("noise", "ノイズ解析", "熱雑音・ショット雑音が出力にどれだけ出るかを見ます。周波数範囲・点数は AC解析の欄を共用。入力電源を指定すると入力換算も表示"),
    ("supplynoise", "電源の雑音の予算 (DC-DC → フィルタ → LDO)", "電源から負荷までの鎖 (DC-DC → LC やビーズのフィルタ → LDO) で、スイッチングのリップルが段ごとにどれだけ下がり、LDO などの部品の雑音と合わせて負荷の所の雑音がいくつになるかを表にします。どの段が決め手か、フィルタが共振で持ち上げていないかも出ます"),
    ("filterres", "フィルタの共振の点検 (LC・ビーズ)", "電源の線のコイル・フェライトビーズとコンデンサ (LC のフィルタ) が、共振でかえって雑音を持ち上げていないかを見ます。山の高さ・周波数・Q と、抑えるダンピング (電解コンデンサの ESR・コイルに並べる抵抗) の値を回路で試して出します。DC-DC の入力のフィルタは、発振しないための Middlebrook の条件も"),
    ("antires", "バイパスコンデンサの反共振", "値の違うコンデンサを同じ電源に並べると、大きいほうのコイル分と小さいほうの容量が共振して、ある周波数で電源のインピーダンスがかえって上がります。その山の周波数と高さ、どの 2 個が作っているか、下げる直し方を、回路図だけで出します"),
    ("impedance", "インピーダンス (ネットから見た値)", "あるネットから回路の中を見たインピーダンスを、周波数ごとに求めます。電源ラインの出力インピーダンスとバイパスコンデンサの効き (山と谷)、アンプの出力・入力インピーダンスが分かります。周波数範囲・点数は AC解析の欄を共用"),
    ("variation", "温度とばらつき", "温度を変える、部品の値を許容差の範囲でランダムに変えて何度も計算する、などで、ずれる範囲を調べます。縦棒が高いところほど、よく出る値です。「感度」は、どの部品が結果を決めているかを効く順に並べます"),
    ("settle", "電源の効率と損失 (落ち着くまで解く)", "DC-DC コンバーター (スイッチング電源) を、出力が落ち着くまで自動で解いて、最後の周期で効率・リップル・部品ごとの損失を測ります。終了時間を自分で決める必要はありません。負荷の電流と入力の電圧を変えた、効率の曲線も描けます"),
    ("supplyplan", "電源の検証プラン (合否の表)", "作った電源が、入力の電圧がいちばん低い・高いとき、負荷が急に変わったとき、出力がショートしたときも大丈夫かを、まとめて試して 1 枚の合否の表にします。起動の行き過ぎ・出力のずれ・リップル・効率・急変の落ち込みと戻る時間が出ます"),
    ("soa", "安全動作領域 (SOA) の点検", "トランジスタに、電圧と電流が同時に大きくかかる瞬間 (ゆっくりしたスイッチの切り替わり・コンデンサの突入・短絡) があると、別々には定格の中でも壊れます。過渡解析の動きを、データシートの安全動作領域の図に重ねて、外に出ていないかを見ます"),
    ("budget", "電源の予算表 (あと何 mA)", "電源のレールごとに、流れている電流と定格、あと何 mA つなげるか、レギュレータの発熱と効率を、つながりの順 (電池 → 5V → 3.3V) の表で見ます。電源の容量不足を、動かす前に見つけます"),
    ("inrush", "突入電流 (電源を入れた瞬間)", "電源を入れた瞬間、空のコンデンサへ一気に流れる電流のピークと I²t を出し、ダイオード・ヒューズ・レギュレータの定格と比べます。大きすぎるときは、NTC サーミスタや抵抗の値の目安も出します"),
    ("misuse", "使う人の誤り (逆接続など)", "電源を逆につなぐ、決めた電圧より高い電源をつなぐ、コネクタに出る線を GND にショートする、といった使う人の間違いを回路に入れて、部品が定格を超えないか、ヒューズや逆接続の保護が働くかを確かめます。保護が足りないときは、足す部品の案を出します"),
    ("battery", "電池の持ち時間", "電池で動く回路が、何時間・何日もつかを出します。過渡解析の平均の電流 (眠っている時間と、起きて動く時間を合わせたもの) と電池の容量から求め、電池が減って回路が止まる電圧 (レギュレータのドロップアウトなど) も見ます"),
    ("spec", "スペック (合否の表)", "作りたい回路の目標値 (出力電圧は 4.75〜5.25V、カットオフは 1kHz 前後など) を書いておくと、解析の結果が合格かどうかを ✓/× で表示します。値を変えるたびに判定がやり直されます"),
    ("selfheat", "自己発熱 (部品の温度上昇)", "電流が流れる抵抗・ダイオード・トランジスタは、自分の電力で温まります。温度がどれだけ上がるか、温度係数のある抵抗は値が、ダイオード・トランジスタは電圧と電流がどれだけ動くかを、熱抵抗 (K/W) から計算します。シャント抵抗、精度が要る分圧の抵抗、バイアスの決め方の確認に"),
    ("coverage", "モデルの前提 (何がわからないか)", "シミュレーションが計算に入れていない部品 (モデルがない)、汎用の標準値で計算している部品、モデルの注意書きをまとめて見ます。結果を信じてよい範囲が分かります"),
    ("diagnose", "症状から原因を探す (故障診断)", "動かない回路で測った電圧から、どの部品がどう壊れているかを探します。起こりうる故障を全部計算して、測った値に合う順に並べ、次にどこを測ればよいかも教えます。実物の修理に使えます"),
    ("leak", "汚れの漏れの点検 (ゲートへの漏れ)", "ほこり・塩分・虫・湿気で、高い電圧のパターンとトランジスタのゲート・ベースの間に電気が漏れると、ゲートが勝手に上がって同時オンや半分オンになります。漏れの抵抗を入れて過渡解析し、どこが何 Ω の漏れで壊れ始めるかを、弱い順に並べます。室外機など汚れる所の基板の修理や設計に"),
    ("fault", "故障シミュレーション", "部品を壊した状態 (断線・ショート・逆向き・値の間違い・ピンの断線やブリッジ・電源の低下) で解析し、元の回路と比べます。「どこが壊れると危ないか」を、実物を壊さずに学べます"),
];

/// How many analyses can be pinned (★) to the top of the analysis tab.
const MAX_ANALYSIS_PINS: usize = 6;
/// The group buttons of the analysis list side by side.
const GROUPS_IN_ROW: usize = 4;

/// The analysis sections (key, title, what it shows), for the command palette.
pub fn analysis_sections() -> &'static [(&'static str, &'static str, &'static str)] {
    ANALYSIS_SECTIONS
}

/// The analyses in groups by what they are for: (heading, when to use them, section keys). Every key of `ANALYSIS_SECTIONS` is in one group.
/// The headings are short: they are the buttons over the drum (`GROUPS_IN_ROW` in a row).
const ANALYSIS_GROUPS: &[(&str, &str, &[&str])] = &[
    ("基本", "まずここから。電圧・電流 (DC)、時間の変化 (過渡)、周波数の特性 (AC)、入力を変えたときの出力 (スイープ) を見ます", &["dc", "tran", "ac", "sweep"]),
    ("値を決める", "部品の値をいくつにするか、値がばらついたらどれだけずれるかを調べます", &["param", "valuefit", "variation"]),
    ("安定性", "帰還のある回路 (電源・アンプ) が振動しないかを、周波数ごとに見ます", &["loopgain", "polezero", "rootlocus", "impedance"]),
    ("雑音と揺れ", "雑音や電源の揺れが、出力にどれだけ出るかを見ます", &["noise", "psrr", "cmrr", "supplynoise", "filterres", "antires"]),
    ("電源", "電源の効率・余裕・突入電流・電池の持ち時間を調べます", &["settle", "supplyplan", "budget", "inrush", "battery"]),
    ("定格と熱", "部品が熱くなりすぎないか、間違った使い方や一瞬の負担で壊れないかを確かめます", &["selfheat", "soa", "misuse"]),
    ("合否と前提", "目標の値に合っているかと、計算が何を前提にしているかを確かめます", &["spec", "coverage"]),
    ("故障", "実物が動かないときの原因探しと、部品が壊れたら回路がどうなるかの練習です", &["diagnose", "fault", "leak"]),
];

/// The picture before an analysis's title: what the analysis shows (None for the model assumptions, which no picture says well).
fn analysis_icon(key: &str) -> Option<crate::icons::Icon> {
    use crate::icons::Icon;
    Some(match key {
        "dc" => Icon::Meter,
        "tran" => Icon::Wave,
        "ac" => Icon::Bode,
        "sweep" => Icon::Transfer,
        "param" => Icon::Fan,
        "variation" => Icon::Histogram,
        "loopgain" => Icon::Loop,
        "polezero" => Icon::PoleZero,
        "rootlocus" => Icon::PoleZero,
        "psrr" => Icon::Ripple,
        "cmrr" => Icon::DiffAmp,
        "noise" | "supplynoise" => Icon::Noise,
        "filterres" => Icon::Bode,
        "antires" => Icon::Valley,
        "settle" => Icon::Wave,
        "supplyplan" => Icon::Checklist,
        "soa" => Icon::Transfer,
        "valuefit" => Icon::Search,
        "impedance" => Icon::Valley,
        "spec" => Icon::Checklist,
        "selfheat" => Icon::Thermo,
        "diagnose" => Icon::Search,
        "fault" => Icon::Broken,
        "leak" => Icon::Ripple,
        _ => return None,
    })
}

pub(crate) mod parts;
mod properties;

impl SchEditor {
    pub fn side_panel(&mut self, ui: &mut egui::Ui) {
        if self.desk.is_some() {
            self.desk_panel(ui);
            return;
        }
        // the tabs and the tools (the drawing tab) or the search (the analysis tab) stay at the top: only the part lists, the selected
        // part's settings and the analyses scroll between them and the checks at the bottom
        egui::Panel::top("sch_panel_head").show_separator_line(false).frame(egui::Frame::NONE.inner_margin(egui::Margin { left: 0, right: 0, top: 0, bottom: 6 })).resizable(false).show(ui, |ui| {
            // as wide as the scrolling part under it (which leaves room for its scroll bar), so the edges line up
            let bar = ui.spacing().scroll.allocated_width() + 18.0;
            let w = (ui.available_width() - bar).max(100.0);
            ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down_justified(egui::Align::Min), |ui| {
                ui.set_max_width(w);
                crate::style::dom::scope(ui, "head", |ui| self.side_panel_head(ui));
            });
        });
        // the drawing tab's checks stay at the bottom, in sight however long the lists above grow
        if self.panel_tab == PanelTab::Draw {
            egui::Panel::bottom("sch_draw_checks").frame(egui::Frame::NONE.inner_margin(egui::Margin { left: 0, right: 0, top: 6, bottom: 0 })).resizable(false).show(ui, |ui| {
                let bar = ui.spacing().scroll.allocated_width() + 18.0;
                ui.set_max_width((ui.available_width() - bar).max(100.0));
                // (one scope: the row gap `panel_erc` sets is the guide button's too)
                crate::style::dom::scope(ui, "group#erc", |ui| {
                    self.panel_erc(ui);
                    if ui.button(i18n::tr("操作ガイド (F1)")).on_hover_text(i18n::tr("マウスとキーの操作の一覧を開きます")).clicked() {
                        self.help_request = Some(crate::help::HelpTab::Schematic);
                    }
                });
            });
        }
        // the panel is taller than a small window: let it scroll instead of hiding the bottom controls
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // leave room on the right so this bar does not sit on top of the inner part-list bar, with a clear gap between the two
            let bar = ui.spacing().scroll.allocated_width() + 18.0;
            ui.set_max_width((ui.available_width() - bar).max(100.0));
            self.side_panel_body(ui)
        });
    }

    /// The fixed top of the panel: the 作図 / 解析 tabs, then the drawing tools and quick add, or the search over the analyses.
    fn side_panel_head(&mut self, ui: &mut egui::Ui) {
        crate::widgets::tab_bar(ui, &mut self.panel_tab, &[
            (PanelTab::Draw, "作図", "部品を置く、配線する、部品の値を変える、配線ミスを点検する (ERC)"),
            (PanelTab::Analyze, "解析", "シミュレーションを実行して、電圧・波形・周波数特性・ノイズ・温度やばらつきの影響を見る"),
        ]);
        match self.panel_tab {
            PanelTab::Draw => crate::style::dom::scope(ui, "tools", |ui| self.panel_tools(ui)),
            PanelTab::Analyze => {
                // a filter over the names and descriptions of the analyses (both languages), and the guide by what is made
                ui.horizontal(|ui| {
                    if ui.button(i18n::tr("何を作る?")).on_hover_text(i18n::tr("作るもの (電源・アンプ・センサー …) を選ぶと、確かめる解析を順に並べ、関連のレッスンとチャレンジを出します")).clicked() {
                        self.guide_request = true;
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.analysis_filter)
                            .hint_text(i18n::tr("解析を探す (例: 安定・雑音・温度)"))
                            .desired_width(f32::INFINITY),
                    )
                    .on_hover_text(i18n::tr("解析の名前と説明から探します。空にすると全部に戻ります"));
                });
            }
        }
    }

    /// The scrolling middle of the panel (under `side_panel_head`).
    pub(super) fn side_panel_body(&mut self, ui: &mut egui::Ui) {
        self.poll_fault_scan(ui.ctx());
        match self.panel_tab {
            PanelTab::Draw => {
                // the selected part's settings come first, above the long part lists
                ui.spacing_mut().item_spacing.y = 5.0;
                if !self.selected_part_band(ui, false) {
                    crate::style::dom::scope(ui, "group#props", |ui| self.panel_properties(ui));
                }
                crate::style::dom::scope(ui, "group#parts", |ui| self.panel_parts(ui));
                crate::style::dom::scope(ui, "group#forms", |ui| self.panel_forms(ui));
            }
            PanelTab::Analyze => {
                // the board carried over: what is in the analyses, and the way back to the ideal wiring
                if !self.wiring.is_empty() {
                    ui.horizontal(|ui| {
                        let what = if self.board_heat.is_some() { i18n::tr("基板を反映中: 配線の抵抗・インダクタンス・容量、基板の熱") } else { i18n::tr("基板を反映中: 配線の抵抗・インダクタンス・容量") };
                        ui.label(egui::RichText::new(what).small().color(crate::theme::ok())).on_hover_text(i18n::tr(
                            "基板エディタの「③ 確認する」の「回路図に反映」で、基板の配線と熱が解析に入っています。DC・過渡・AC・ノイズは配線の抵抗などを、自己発熱と温度の時間変化は基板の熱の地図の熱抵抗を使います",
                        ));
                        if ui.small_button(i18n::tr("外す")).on_hover_text(i18n::tr("配線の抵抗と基板の熱を外し、理想の配線に戻します")).clicked() {
                            self.post_layout_request = Some(false);
                        }
                    });
                }
                // the selected part's values, to change one and run again without going back to the drawing tab
                if self.selected_part_band(ui, true) {
                    crate::widgets::group_gap(ui);
                }
                // what the results rest on: a part without a model is not in the calculation at all
                let cov = self.model_coverage();
                if !cov.ignored.is_empty() {
                    let names: Vec<&str> = cov.ignored.iter().map(|p| p.refdes.as_str()).collect();
                    ui.colored_label(crate::theme::warn(), i18n::trf!("⚠ モデルがなく、計算に入っていない部品: {}", names.join("・")))
                        .on_hover_text(i18n::tr("この部品は、回路にないものとして計算されます。動作や電流に関わる部品なら、結果は実物と違います。下の「モデルの前提」で、ほかの注意もまとめて見られます"));
                }
                // during a lesson every section is open, so the lesson's steps can be found; otherwise one at a time
                let lesson = self.lesson.is_some();
                let filter = self.analysis_filter.trim().to_lowercase();
                let matches = |key: &str, title: &str, hint: &str| {
                    filter.is_empty()
                        || [title, hint, key].iter().any(|s| s.to_lowercase().contains(&filter) || i18n::tr_dyn(s).to_lowercase().contains(&filter))
                };
                if filter.is_empty() && !lesson {
                    // the pinned analyses (★), then the one opened from the list, the palette or the command line; the rest
                    // in the list below (`docs/code-notes/app/ui-rules.md`: a fixed few, the rest in a list)
                    let mut keys: Vec<&'static str> = ANALYSIS_SECTIONS.iter().map(|(k, ..)| *k).filter(|k| self.analysis_pins.iter().any(|p| p == k)).collect();
                    keys.sort_by_key(|k| self.analysis_pins.iter().position(|p| p == k));
                    if let Some(f) = self.focus_section.filter(|f| !keys.contains(f)) {
                        keys.push(f);
                    }
                    for key in keys {
                        if let Some((k, t, h)) = ANALYSIS_SECTIONS.iter().find(|(k, ..)| *k == key) {
                            self.analysis_section(ui, k, t, h, lesson);
                        }
                    }
                    // the result and its warnings right under the analyses, above the long list
                    self.panel_results(ui);
                    crate::style::dom::scope(ui, "group#analyses", |ui| self.analysis_list(ui));
                } else {
                    let mut shown = 0;
                    for (heading, when, keys) in ANALYSIS_GROUPS {
                        let sections: Vec<_> =
                            ANALYSIS_SECTIONS.iter().filter(|(k, t, h)| keys.contains(k) && matches(k, t, h)).collect();
                        if sections.is_empty() {
                            continue;
                        }
                        if shown > 0 {
                            ui.add_space(4.0);
                        }
                        crate::icons::help_small(ui, heading, when);
                        for (key, title, hint) in sections {
                            shown += 1;
                            self.analysis_section(ui, key, title, hint, lesson);
                        }
                    }
                    if shown == 0 {
                        ui.weak(i18n::tr("その言葉に合う解析はありません"));
                    }
                    self.panel_results(ui);
                }
            }
        }
        self.result_windows(ui.ctx());
    }

    /// Tools, undo/redo and quick add: the top of the draw tab.
    pub(super) fn panel_tools(&mut self, ui: &mut egui::Ui) {
        // the tools, undo and quick add are one group: close together
        ui.spacing_mut().item_spacing.y = crate::theme::SPACE_S;
        // the four tools are one segmented bar: joined, equal width, one chosen (the buttons below it act; these switch the mode)
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let tools: [(crate::icons::Icon, &str, Tool, &str); 4] = [
                (crate::icons::Icon::Select, "選択", Tool::Select, "部品や配線をクリックで選択、部品はドラッグで移動できます。選ぶと値(抵抗値など)を変えられます"),
                (crate::icons::Icon::Wire, i18n::tr_ctx("回路図", "配線"), Tool::Wire, "端点をクリックして線を引きます。クリックするたびに折れ線が続き、ダブルクリックで終わります。右クリックで配線を確定し、配線していないときの右クリックで選択ツールに戻ります"),
                (crate::icons::Icon::Bus, "バス", Tool::Bus, "太い青の線でバス(信号の束)を描きます。バスの線は何もつなぎません(見た目と点検のためのものです)。名前は、ラベルツールで D[0..7] と書いて、バスの線の上に置きます。つなぐ各ピンには、ラベルツールで D[0..7] と書いたまま、ピンを順にクリックすると、D0 D1 D2 … と順に付きます"),
                (crate::icons::Icon::Label, "ラベル", Tool::Label, "同じ名前のラベルを付けた場所は、線でつながなくても同じ配線 (ネット) になります。図がすっきりします"),
            ];
            let width = ui.available_width() / tools.len() as f32;
            for (n, (icon, label, tool, tip)) in tools.into_iter().enumerate() {
                let r = if n == 0 { 4 } else { 0 };
                let e = if n == 3 { 4 } else { 0 };
                let corners = egui::CornerRadius { nw: r, sw: r, ne: e, se: e };
                // the keys of `crate::actions::ACTIONS` (the same letter picks the same tool on the board)
                let shown_key = match tool {
                    Tool::Wire => crate::actions::action(crate::actions::Act::Wire).key,
                    Tool::Label => crate::actions::action(crate::actions::Act::NetLabel).key,
                    _ => "",
                };
                let key = match tool {
                    // Esc only in the hover: the button is too narrow for it
                    Tool::Select => crate::actions::action(crate::actions::Act::Cancel).key,
                    Tool::Wire => crate::actions::action(crate::actions::Act::Wire).key,
                    Tool::Label => crate::actions::action(crate::actions::Act::NetLabel).key,
                    _ => "",
                };
                let tip = if key.is_empty() { i18n::tr(tip).to_string() } else { format!("{} ({key})", i18n::tr(tip)) };
                if crate::icons::segment_button(ui, icon, label, shown_key, self.tool == tool, true, &tip, width, corners).clicked() {
                    self.tool = tool;
                }
            }
        });
        // undo and redo are on the toolbar at the top (`toolbar.rs`)
        if self.lit(crate::widgets::primary_button_wide(ui, None, "クイック追加 (A)"), "クイック追加 (A)").on_hover_text(i18n::tr("部品の名前を打って探し、↑↓と Enter で置く部品にします。回路図の上で A キーを押しても開きます。お気に入りと最近使った部品が先頭に出ます")).clicked() {
            self.open_quick_add();
        }
        if self.tool == Tool::Label {
            ui.text_edit_singleline(&mut self.label_text).on_hover_text(i18n::tr("ネットの名前 (例: VCC、OUT)。同じ名前のラベルを付けた所は、線でつながなくても同じ配線になります。D[0..7] のように書くと、バスの名前です: バスの線の上をクリックするとバスの名前が付き、ほかの所をクリックすると D0 D1 D2 … と順に付きます"));
            ui.checkbox(&mut self.label_step, i18n::tr("番号を自動で進める")).on_hover_text(i18n::tr("オンにすると、名前の終わりの数字を、ラベルを付けるたびに 1 つ進めます (D0 → D1 → D2 …)"));
            self.port_tool_ui(ui);
        }
    }

    pub(super) fn panel_erc(&mut self, ui: &mut egui::Ui) {
        // it sits in the bottom panel, whose edge is the line above it (a line of its own here made the line double)
        ui.add_space(crate::theme::SPACE_S);
        ui.spacing_mut().item_spacing.y = crate::theme::SPACE_S;
        if self.lit(crate::widgets::primary_button_wide(ui, None, "ERC (電気ルールチェック)"), "ERC (電気ルールチェック)").on_hover_text(i18n::tr("配線ミスの点検。ピンや線の端がつながっていない、電源が短絡している、部品番号がダブっている、などを探して丸で示します (赤紫 = エラー、橙 = 注意、青 = 情報)。データシートが言う部品 (レギュレータのコンデンサ・リセットのプルアップ) の付け忘れ、水晶のコンデンサの値、LED の抵抗の付け忘れも見ます。結果の行をクリックすると、その場所へ移動して直し方を表示します。シミュレーションや基板に進む前にやっておくと安心です")).clicked() {
            self.run_erc();
        }
        // the other two checks of the design: its requirements table, and areas left out of the ERC while drawing
        let skip_enabled = self.selection_box_exists();
        let bar = crate::widgets::segment_row(ui, &[("設計の要件の表…", None), ("選択を描きかけにする", (!skip_enabled).then_some("先に回路図で部品や線を選んでください")), ("付箋…", None)]);
        let open_notes = self.sch.notes.iter().filter(|n| !n.resolved).count();
        if bar[2].clone().on_hover_text(i18n::trf!("回路図の上のコメント (付箋) の一覧を開きます。まだの付箋 {open_notes} 枚。置くのは、図の空いた所を右クリックして「ここに付箋を置く」")).clicked() {
            self.notes_ui.open = true;
        }
        if bar[0].clone().on_hover_text(i18n::tr("「設計の要件」の表を開きます。ネットの役割・近くに置く部品の組・離しておくものを書く所です (「編集」メニューの「設計の要件 (表)」と同じ)")).clicked() {
            self.open_requirements();
        }
        if bar[1].clone().on_hover_text(i18n::tr("選んだ部品・配線を囲む範囲を「描きかけ」にして、その中のERCの指摘を出さなくします。作りながら出るエラーの山を減らすための機能です。範囲は灰色の枠で表示され、完成したら下の×で外します。保存もされます")).clicked() {
            self.skip_selection();
        }
        self.erc_skip_ui(ui);
        self.lib_sync_button(ui);
        if self.erc_ran && self.problems.is_empty() {
            ui.colored_label(crate::theme::ok(), i18n::tr("✔ 問題は見つかりませんでした"));
        }
        let mut jump = None;
        let mut jump_sheet = 0;
        let mut make_nc: Option<(String, String)> = None;
        let mut waive: Option<String> = None;
        // the findings scroll in a box of their own: the checks stay at the bottom of the panel, and a long list must not cover it all
        let tall = (ui.ctx().content_rect().height() * 0.35).max(120.0);
        egui::ScrollArea::vertical().id_salt("erc_findings").max_height(tall).auto_shrink([false, true]).show(ui, |ui| {
        for (k, p) in self.problems.iter().enumerate() {
            let (mark, color) = match p.severity {
                Severity::Error => ("✖", crate::theme::error()),
                Severity::Warning => ("▲", crate::theme::warn()),
                Severity::Info => ("ℹ", crate::theme::info()),
            };
            let sheet = if self.sch.sheet_count() > 1 && p.at.is_some() { format!("[{}] ", self.sch.sheet_name(p.sheet)) } else { String::new() };
            let label = egui::RichText::new(format!("{mark} {sheet}{}", i18n::tr_dyn(&p.message))).color(color);
            let tip = if p.at.is_some() { "クリックで、その場所へ移動して説明を表示します" } else { "クリックで説明を表示します" };
            if ui.link(label).on_hover_text(tip).clicked() {
                self.erc_focus = Some(k);
                jump = p.at;
                jump_sheet = p.sheet;
            }
            if self.erc_focus == Some(k) {
                ui.indent(("erc_hint", k), |ui| {
                    ui.label(i18n::tr_dyn(&p.hint));
                    if let Some((refdes, pin)) = &p.pin
                        && ui.small_button(i18n::tr("使わないピン (NC) にする")).on_hover_text(i18n::tr("このピンは、つながないのが正しいときに押します (使わない出力、データシートが開放と言うピンなど)。印の × が付いて、ERC はこのピンを聞かなくなります。つなぎ忘れなら、押さずに配線しましょう")).clicked()
                    {
                        make_nc = Some((refdes.clone(), pin.clone()));
                    }
                    if p.severity != Severity::Info
                        && ui.small_button(i18n::tr("承知した例外にする…")).on_hover_text(i18n::tr("直さずにこのままにする理由があるときに押します (例: 電源と GND は本体の基板から受ける)。「設計の要件」の表の「承知した例外」に行が足されるので、理由を書いてください。理由を書くと、この指摘は ERC のエラーに数えず、理由つきの情報として出ます")).clicked()
                    {
                        waive = Some(p.message.clone());
                    }
                });
            }
        }
        });
        if let Some(at) = jump {
            self.show_sheet(jump_sheet);
            self.pan = Vec2::new(at.0 as f32, at.1 as f32);
        }
        if let Some(message) = waive {
            let list = &mut self.sch.requirements.waivers;
            if !list.iter().any(|w| w.kind == "erc" && w.name == message) {
                list.push(design_spec::Waiver { kind: "erc".into(), name: message, ..Default::default() });
            }
            self.open_requirements();
            self.req.tab = super::requirements::ReqTab::Waivers;
            self.status = "「承知した例外」に行を足しました。理由を書くと、ERC のエラーに数えなくなります".into();
        }
        if let Some((refdes, pin)) = make_nc {
            self.sch.set_no_connect(&refdes, &pin, true);
            self.problems = erc(&self.sch);
            self.problems.extend(self.conversion_problems());
            self.erc_focus = None;
            self.status = format!("{refdes} ピン{pin} を「使わない (NC)」にしました。印を外すには、部品を選んで「使わないピン」のチェックを外します");
        }
    }

    /// The full-size print of a part's pads, into a file the person chooses.
    pub(super) fn save_pad_print(&mut self, d: &part_lib::PartDef) {
        let name = format!("{}-fullsize.svg", d.name.trim());
        let Some(p) = rfd::FileDialog::new().add_filter("SVG", &["svg"]).set_file_name(name).save_file() else { return };
        self.status = match d.footprint().and_then(|f| pcb_core::print_check::print_footprint_svg(&f, &d.name)).and_then(|s| std::fs::write(&p, s).map_err(|e| e.to_string())) {
            Ok(()) => i18n::trf!("原寸の図を保存しました: {} (ブラウザで開き、「実際のサイズ」で印刷します)", p.display()),
            Err(e) => i18n::trf!("原寸の図を保存できませんでした: {e}"),
        };
    }

    /// The windows of the part form and the KiCad import (nothing is drawn in the panel itself, so no gap or line goes before it: a
    /// line was left under the part buttons).
    pub(super) fn panel_forms(&mut self, ui: &mut egui::Ui) {
        self.series_window(ui.ctx());
        if let Some(mut form) = self.form.take() {
            let mut open = true;
            let mut saved = None;
            let (mut draw, mut draw_text) = (false, false);
            // beside the left panel and as tall as the screen allows, so a long tab (the package, the ratings) shows whole
            let tall = (ui.ctx().content_rect().height() - crate::widgets::beside_panel().y - 40.0).clamp(560.0, 900.0);
            egui::Window::new(if form.editing().is_some() { i18n::tr("部品を編集") } else { i18n::tr("部品を作成") }).open(&mut open).default_pos(crate::widgets::beside_panel()).default_size([980.0, tall]).resizable(true).show(ui.ctx(), |ui| crate::widgets::window_body(ui, |ui| {
                saved = form.ui(ui, &self.library);
            }));
            // the file buttons of the form: the library belongs to the editor
            match form.request.take() {
                Some(crate::part_form::FormRequest::ImportJson) => {
                    let before = self.status.clone();
                    self.import_part_json();
                    if self.status != before {
                        form.pick_msg = Some((self.status.starts_with("ライブラリに追加しました"), self.status.clone()));
                    }
                }
                Some(crate::part_form::FormRequest::ImportKicad) => self.open_kicad_import(),
                Some(crate::part_form::FormRequest::ImportEasyeda) => self.open_easyeda_import(),
                Some(crate::part_form::FormRequest::Use(name)) => {
                    if let Some(k) = self.library.iter().position(|d| d.name == name) {
                        self.choose_library_part(k);
                        self.status = i18n::trf!("ライブラリの {name} を選びました。回路図をクリックすると置けます");
                        open = false;
                    }
                }
                Some(crate::part_form::FormRequest::PrintPads) => {
                    if let Ok(d) = form.to_def() {
                        self.save_pad_print(&d);
                    }
                }
                Some(crate::part_form::FormRequest::OpenTry) => self.try_open = form.take_try(),
                Some(crate::part_form::FormRequest::DrawModel) => draw = true,
                Some(crate::part_form::FormRequest::DrawModelText) => draw_text = true,
                None => {}
            }
            // several parts made at once (every voltage of a regulator)
            if !form.batch.is_empty() {
                let parts = std::mem::take(&mut form.batch);
                let failed: Vec<String> = parts.iter().filter_map(|d| part_lib::save(&self.lib.dir, d).err().map(|e| format!("{}: {e}", d.name))).collect();
                self.reload_library();
                self.status = if failed.is_empty() { format!("ライブラリに {} 部品を保存しました", parts.len()) } else { format!("保存できなかった部品があります: {}", failed.join(" / ")) };
            }
            match saved {
                Some(def) => match part_lib::save(&self.lib.dir, &def) {
                    Ok(p) => {
                        self.reload_library();
                        self.status = format!("ライブラリに保存しました: {}", p.display());
                        self.part_drafts.saved(&def.name);
                    }
                    Err(e) => {
                        self.status = format!("保存失敗: {e}");
                        self.form = Some(form);
                    }
                },
                None if open => {
                    self.part_drafts.tick(&form, false);
                    // (a change typed just before the hand rests is written too: a frame comes without an event)
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs(3));
                    self.form = Some(form);
                    if draw_text {
                        self.open_desk_on_model();
                    } else if draw {
                        self.open_desk();
                    }
                }
                None => {
                    let status = std::mem::take(&mut self.status);
                    self.form = Some(form);
                    self.put_form_away();
                    if self.status.is_empty() {
                        self.status = status;
                    }
                }
            }
        }
        self.kicad_window(ui.ctx());
    }
}

#[cfg(test)]
pub(super) fn lib_hover_for_test(d: &part_lib::PartDef) -> String {
    parts::lib_hover(d)
}

impl SchEditor {
    /// One analysis section (its band and, when open, its settings and run button). Opening one closes the others
    /// outside a lesson.
    fn analysis_section(&mut self, ui: &mut egui::Ui, key: &'static str, title: &'static str, hint: &'static str, lesson: bool) {
        let id = egui::Id::new(("analysis_section", key, self.sec_gen, lesson));
        let open = lesson || self.focus_section.unwrap_or("dc") == key;
        let was = egui::collapsing_header::CollapsingState::load(ui.ctx(), id).map_or(open, |s| s.is_open());
        let done = self.analysis_has_result(key);
        crate::widgets::section_header_marked(ui, id, open, title, hint, Some(analysis_icon(key)), done, |ui| {
            match key {
                "dc" => self.panel_dc(ui),
                "tran" => self.panel_tran(ui),
                "ac" => self.panel_ac(ui),
                "sweep" => self.panel_sweep(ui),
                "param" => self.panel_param(ui),
                "noise" => self.panel_noise(ui),
                "psrr" => self.panel_psrr(ui),
                "cmrr" => self.panel_cmrr(ui),
                "diagnose" => self.panel_troubleshoot(ui),
                "loopgain" => self.panel_loop(ui),
                "impedance" => self.panel_z(ui),
                "polezero" => self.panel_pz(ui),
                "rootlocus" => self.panel_locus(ui),
                "variation" => self.panel_variation(ui),
                "spec" => self.panel_spec(ui),
                "coverage" => self.panel_coverage(ui),
                "battery" => self.panel_battery(ui),
                "budget" => self.panel_budget(ui),
                "supplynoise" => self.panel_supply_noise(ui),
                "filterres" => self.panel_filter_res(ui),
                "antires" => self.panel_antires(ui),
                "settle" => self.panel_settle(ui),
                "supplyplan" => self.panel_supply_plan(ui),
                "soa" => self.panel_soa(ui),
                "valuefit" => self.panel_value_fit(ui),
                "inrush" => self.panel_inrush(ui),
                "leak" => self.panel_leak(ui),
                "misuse" => self.panel_misuse(ui),
                "selfheat" => {
                    self.panel_selfheat(ui);
                    self.panel_heat_tran(ui);
                    self.panel_ambient_sweep(ui);
                }
                _ => self.panel_fault(ui),
            }
        });
        // opening one section closes the others (outside a lesson): the open one gets the height
        let now = egui::collapsing_header::CollapsingState::load(ui.ctx(), id).is_some_and(|s| s.is_open());
        if !lesson && now && !was {
            self.focus_section = Some(key);
            self.sec_gen += 1;
        }
    }

    /// "すべての解析": a button for each group, which turns the drum of all the analyses to it, and the drum. A click on a name
    /// opens it above (under the pinned ones), a ★ keeps it in the panel. Open from the start: what there is to run is in sight.
    fn analysis_list(&mut self, ui: &mut egui::Ui) {
        crate::widgets::group_gap(ui);
        let title = i18n::trf!("すべての解析 ({})", ANALYSIS_SECTIONS.len());
        let hint = "全部の解析を、用途ごとの順にドラムに並べます。上の分類のボタンを押すと、その分類の所まで回ります。名前をクリックすると上に開きます。☆ を押すと、いつも上に出しておけます (★ は 6 個まで)";
        crate::widgets::section_header(ui, egui::Id::new("analysis_all_list"), true, &title, hint, |ui| self.analysis_rows(ui));
    }

    fn analysis_rows(&mut self, ui: &mut egui::Ui) {
        // every analysis in its group's order, as one drum of 9 rows: the group dim at the right, the open one lit, a ★ on kept ones
        let rows: Vec<(&'static str, &'static str, &'static str, &'static str)> = ANALYSIS_GROUPS
            .iter()
            .flat_map(|(heading, _, keys)| keys.iter().filter_map(move |key| ANALYSIS_SECTIONS.iter().find(|(k, ..)| k == key).map(|(k, t, h)| (*k, *t, *h, *heading))))
            .collect();
        let items: Vec<(String, String)> = rows.iter().map(|(_, t, _, g)| (i18n::tr(t).to_string(), i18n::tr(g).to_string())).collect();
        let marked: Vec<bool> = rows.iter().map(|(k, ..)| self.analysis_pins.iter().any(|p| p == k)).collect();
        let lit = rows.iter().position(|(k, ..)| self.focus_section == Some(*k));
        // the drum's row: kept in the memory, and moved to an analysis opened another way (a ★ above, the search)
        let id = egui::Id::new("analysis_drum");
        let (mut sel, seen) = ui.data(|d| d.get_temp::<(usize, Option<usize>)>(id)).unwrap_or((lit.unwrap_or(0), lit));
        if lit != seen
            && let Some(l) = lit
        {
            sel = l;
        }
        // the groups: a click turns the drum to the group's first analysis; the one at the middle is lit
        let group_of = |k: usize| ANALYSIS_GROUPS.iter().position(|(h, ..)| rows.get(k).is_some_and(|r| r.3 == *h));
        let here = group_of(sel);
        for (n, groups) in ANALYSIS_GROUPS.chunks(GROUPS_IN_ROW).enumerate() {
            let base = n * GROUPS_IN_ROW;
            let names: Vec<(&str, Option<&str>)> = groups.iter().map(|(h, ..)| (*h, None)).collect();
            let on = here.and_then(|g| g.checked_sub(base)).filter(|g| *g < groups.len());
            for ((heading, when, _), r) in groups.iter().zip(crate::widgets::segment_bar(ui, &names, on)) {
                if r.on_hover_text(i18n::tr(when)).clicked()
                    && let Some(first) = rows.iter().position(|r| r.3 == *heading)
                {
                    sel = first;
                }
            }
        }
        const STAR: f32 = 22.0;
        let (resp, open) = crate::widgets::drum_list(ui, id, &items, &mut sel, 9, lit, &marked, STAR);
        let Some(&(k, _, hint, _)) = rows.get(sel) else { return };
        // the hint of the row under the pointer
        let under = resp.hover_pos().map(|p| (sel as i32 + ((p.y - resp.rect.center().y) / 22.0).round() as i32).clamp(0, rows.len() as i32 - 1) as usize);
        let tip = match under.and_then(|u| rows.get(u)) {
            Some((_, _, h, _)) => i18n::trf!("{}\n(クリックで開きます。ホイールかドラッグで回します)", i18n::tr(h)),
            None => i18n::trf!("{}\n(クリックで開きます。ホイールかドラッグで回します)", i18n::tr(hint)),
        };
        let rect = resp.rect;
        resp.on_hover_text(tip);
        // the middle row's ★: keep it in the panel, or let it go
        let pinned = marked[sel];
        let full = self.analysis_pins.len() >= MAX_ANALYSIS_PINS;
        let band = egui::Rect::from_center_size(egui::pos2(rect.max.x - 3.0 - STAR / 2.0, rect.center().y), egui::vec2(STAR, 20.0));
        let why = (!pinned && full).then_some("★ は 6 個までです。どれかの ★ を外すと留められます");
        let tip = if pinned { i18n::tr("★ を外して、パネルに出すのをやめます") } else { i18n::tr("★ を付けて、パネルの上にいつも出しておきます") };
        let star = ui.put(band, |ui: &mut egui::Ui| crate::widgets::unless(ui, why, egui::Button::new(if pinned { "★" } else { "☆" }).small().frame(false))).on_hover_text(tip);
        if star.clicked() {
            if pinned {
                self.analysis_pins.retain(|p| p != k);
            } else {
                self.analysis_pins.push(k.to_string());
            }
            self.analysis_pins_changed = true;
        }
        if open && let Some((k, ..)) = rows.get(sel) {
            self.show_analysis_section(k);
        }
        let lit_now = rows.iter().position(|(k, ..)| self.focus_section == Some(*k));
        ui.data_mut(|d| d.insert_temp(id, (sel, lit_now)));
    }

    /// The analysis tab with one section open, by its key (`dc`, `variation`, `coverage` ...: `ANALYSIS_SECTIONS`). False for
    /// a key that is not a section (command line `--section`).
    pub fn open_analysis_section(&mut self, key: &str) -> bool {
        match ANALYSIS_SECTIONS.iter().find(|(k, ..)| *k == key) {
            Some((k, ..)) => {
                self.show_analysis_section(k);
                true
            }
            None => false,
        }
    }

    /// Whether a check of the guide ("何を作る?") has a result: an analysis, or one of the guide's other windows in use.
    pub fn check_done(&self, key: &str) -> bool {
        match key {
            "adcmeasure" => !self.sch.adc_measures.is_empty(),
            "live_logic" => self.live_logic.is_some(),
            "timelog" => !self.bench.logs.is_empty(),
            k => self.analysis_has_result(k),
        }
    }

    /// Opens a check of the guide: its analysis section, or its window.
    pub fn open_check(&mut self, key: &str) {
        match key {
            "adcmeasure" => self.open_adc_measures(self.sch.adc_measures.is_empty()),
            "live_logic" => self.start_live_logic(),
            "timelog" => self.open_time_log(),
            k => {
                self.open_analysis_section(k);
            }
        }
    }

    /// Whether the analysis `key` has a result to show (a ✓ on its heading, so the learner sees what has been done).
    pub(super) fn analysis_has_result(&self, key: &str) -> bool {
        match key {
            "dc" => self.dc.is_some(),
            "tran" => self.tran.is_some(),
            "ac" => self.ac.as_ref().is_some_and(|a| !a.loop_run && !a.psrr_run && !a.cmrr_run),
            "loopgain" => self.ac.as_ref().is_some_and(|a| a.loop_run),
            "psrr" => self.ac.as_ref().is_some_and(|a| a.psrr_run),
            "cmrr" => self.ac.as_ref().is_some_and(|a| a.cmrr_run),
            "sweep" => self.sweep.is_some(),
            "param" => self.param.is_some(),
            "noise" => self.noise.is_some(),
            "impedance" => self.z.is_some(),
            "polezero" => self.pz.is_some(),
            "rootlocus" => self.locus.is_some(),
            "variation" => self.mc.is_some() || self.sens.is_some(),
            "selfheat" => self.heat.view.is_some() || self.heat.tran.is_some(),
            "diagnose" => self.diag.result.is_some(),
            "fault" => self.fault_ui.view.is_some() || !self.fault_ui.scan.is_empty(),
            "battery" => self.bat.view.is_some(),
            "budget" => self.budget.is_some(),
            "supplynoise" => self.supply_noise.has_result(),
            "filterres" => self.filter_res.has_result(),
            "antires" => self.antires.has_result(),
            "settle" => self.settle.has_result(),
            "supplyplan" => self.supply_plan.has_result(),
            "soa" => self.soa.has_result(),
            "valuefit" => self.value_fit.has_result(),
            "inrush" => self.inrush.view.is_some(),
            "leak" => self.leak.view.is_some(),
            "misuse" => self.misuse.view.is_some(),
            _ => false,
        }
    }

    /// Whether the analysis tab is shown with section `key` asked for (tests of `--section`).
    #[cfg(test)]
    pub fn analysis_section_open(&self, key: &str) -> bool {
        self.panel_tab == PanelTab::Analyze && self.focus_section == Some(key)
    }

    /// The settings of the selected part as a band that folds by a click (the drawing tab, and the analysis tab with its own
    /// open state). False when no part is selected.
    fn selected_part_band(&mut self, ui: &mut egui::Ui, analyze: bool) -> bool {
        let Some(Sel::Comp(i)) = self.selected else { return false };
        let Some(c) = self.sch.components.get(i) else { return false };
        if !analyze {
            crate::widgets::group_gap(ui);
        }
        let name = if c.kind.is_power_symbol() { String::new() } else { format!(" {}", c.refdes) };
        let title = egui::RichText::new(i18n::trf!("選択中の部品{name}")).strong();
        let open = if analyze { self.props_open_analyze } else { self.props_open };
        let (_, clicked) = crate::widgets::band_header(ui, if analyze { "props_analyze" } else { "props" }, title, open, true, |ui| {
            crate::widgets::well(ui, |ui| self.panel_properties(ui));
        });
        if clicked {
            if analyze {
                self.props_open_analyze = !self.props_open_analyze;
            } else {
                self.props_open = !self.props_open;
            }
        }
        true
    }
}

/// What a model is and where it comes from (docs/model-policy.md, section 4): its kind and source, from the model's own
/// `origin` or, for a copy saved before that field, from the bundled table measured on the same model text.
pub(super) fn model_origin(part: &str, m: &sch_core::SimModel) -> (Option<sch_core::ModelOrigin>, Option<&'static part_lib::model_checks::ModelChecks>) {
    let checks = part_lib::model_checks::for_model(part, &m.text);
    // a copy without the field (placed or installed before it existed) takes the bundled part's, when it is the same model
    let origin = m
        .origin
        .clone()
        .or_else(|| part_lib::model_checks::bundled_origin(part, &m.text).cloned())
        .or_else(|| checks.map(|c| sch_core::ModelOrigin::new(sch_core::OriginKind::Equivalent, c.source.clone())));
    (origin, checks)
}

/// One line on what kind of model it is.
pub(super) fn origin_kind_text(o: Option<&sch_core::ModelOrigin>) -> &'static str {
    use sch_core::OriginKind::*;
    match o.map(|o| o.kind) {
        Some(Equivalent) => i18n::tr("データシートの値から作った等価モデル (メーカーのモデルではありません)"),
        Some(Vendor) => i18n::tr("メーカーのモデル (取り込んだファイルをそのまま使っています)"),
        Some(Generic) => i18n::tr("一般のモデル (理想の素子や代表的な値で動きを表したもの。特定の型番のデータシートとは比べていません)"),
        None => i18n::tr("モデルの出どころ: 記録なし (データシートとはまだ比べていません)"),
    }
}

/// "モデルの出どころ" and, when the model was measured against its data sheet, the table of the figures side by side.
pub(super) fn origin_ui(ui: &mut egui::Ui, part: &str, m: &sch_core::SimModel, id: &str) {
    let (origin, checks) = model_origin(part, m);
    let kind = origin_kind_text(origin.as_ref());
    let line = ui.small(kind);
    if origin.is_none() {
        line.on_hover_text(i18n::tr("このモデルが何から作られたか、データシートとどれだけ合うかは、まだ記録がありません。結果は目安として使い、大事な値はデータシートで確かめてください"));
    }
    if let Some(src) = origin.as_ref().map(|o| o.source.as_str()).filter(|s| !s.is_empty()) {
        ui.small(i18n::trf!("出典: {}", i18n::tr_text(src)));
    }
    let Some(c) = checks else { return };
    // a heading whose hover holds the table, not a fold: it sits in the part's band, which folds already (at most two levels)
    let header = i18n::trf!("データシートとの比べ ({} 項目)", c.rows.len());
    ui.horizontal(|ui| {
        ui.small(egui::RichText::new(header).strong());
        ui.add(egui::Label::new(egui::RichText::new("(?)").weak()).sense(egui::Sense::hover())).on_hover_cursor(egui::CursorIcon::Help).on_hover_ui(|ui| {
            checks_table(ui, c, id);
        });
    });
}

/// The figures of a model beside its data sheet's (the hover of "データシートとの比べ" and "比べた値").
fn checks_table(ui: &mut egui::Ui, c: &part_lib::model_checks::ModelChecks, id: &str) {
    ui.set_max_width(420.0);
    ui.small(i18n::tr("モデルの値は、データシートの条件に近い回路を、このソフトのシミュレータで測ったものです。緑の値は、決めた幅から外れると開発のテストで止まります。"));
    egui::Grid::new((id, "grid")).num_columns(4).striped(true).spacing([8.0, 2.0]).show(ui, |ui| {
        for h in [i18n::tr("項目"), i18n::tr("データシート"), i18n::tr("モデル"), i18n::tr("差")] {
            ui.small(egui::RichText::new(h).strong());
        }
        ui.end_row();
        for r in &c.rows {
            ui.small(i18n::tr_dyn(&r.item));
            ui.small(i18n::tr_text(if r.target.is_empty() { &r.datasheet } else { &r.target }));
            let model = egui::RichText::new(&r.model);
            ui.small(if r.tested { model.color(crate::theme::ok()) } else { model });
            ui.small(&r.diff);
            ui.end_row();
        }
    });
    ui.small(i18n::tr("部品そのもののばらつき (typ と min / max の差) は、モデルの誤差より大きいことがあります。"));
}

/// A placed part's model in two short lines: what kind it is, then its source, the comparison with the data sheet and its limits,
/// each whole in a hover (docs/model-policy.md, section 4; the library list writes them out: `origin_ui`, `limits_ui`).
pub(super) fn model_notes_ui(ui: &mut egui::Ui, part: &str, m: &sch_core::SimModel, limits: &[String], id: &str) {
    use sch_core::OriginKind::*;
    let (origin, checks) = model_origin(part, m);
    let short = match origin.as_ref().map(|o| o.kind) {
        Some(Equivalent) => i18n::tr("データシートから作った等価モデル"),
        Some(Vendor) => i18n::tr("メーカーのモデル"),
        Some(Generic) => i18n::tr("一般のモデル (型番とは比べていない)"),
        None => i18n::tr("出どころの記録なし"),
    };
    ui.small(short).on_hover_text(origin_kind_text(origin.as_ref()));
    ui.horizontal_wrapped(|ui| {
        let item = |ui: &mut egui::Ui, text: String| ui.add(egui::Label::new(egui::RichText::new(text).small().weak().underline()).sense(egui::Sense::hover())).on_hover_cursor(egui::CursorIcon::Help);
        if let Some(src) = origin.as_ref().map(|o| o.source.as_str()).filter(|s| !s.is_empty()) {
            item(ui, i18n::tr("出典").to_string()).on_hover_text(i18n::tr_text(src));
        }
        if let Some(c) = checks {
            item(ui, i18n::trf!("比べた値 ({})", c.rows.len())).on_hover_ui(|ui| checks_table(ui, c, id));
        }
        if !limits.is_empty() {
            let list: Vec<String> = limits.iter().map(|l| format!("・{l}")).collect();
            item(ui, i18n::trf!("限界 ({})", limits.len())).on_hover_text(i18n::trf!("このモデルが表していないこと\n{}", i18n::tr_text(&list.join("\n"))));
        }
    });
}

/// "このモデルの限界": one line whose hover lists what the model leaves out, so that a result is not mistaken for the real
/// part's behaviour (a hover, not a fold: it sits in a band that folds already).
pub(super) fn limits_ui(ui: &mut egui::Ui, limits: &[String], _id: &str) {
    if limits.is_empty() {
        return;
    }
    let list: Vec<String> = limits.iter().map(|l| format!("・{l}")).collect();
    ui.horizontal(|ui| {
        ui.small(egui::RichText::new(i18n::trf!("このモデルの限界 ({})", limits.len())).strong());
        crate::icons::help(ui, &i18n::tr_text(&list.join("\n")));
    });
}

//! The "記号の形" choice: which symbol a part is drawn with (shared by the part form and the KiCad import window).

use super::*;

const GATE_TIP: &str = "ゲートが複数入った IC。箱とピン名はそのまま、中央にゲートの記号を1つ描きます";
const TWO_PIN_TIP: &str = "左右に1本ずつの2ピン部品だけ";

/// (glyph, label, what it is and which pin names it needs).
pub const GLYPH_CHOICES: &[(&str, &str, &str)] = &[
    ("", "自動 (名前とピンから決める)", "部品名とピン名から、合う記号を選びます。同梱の部品はこれで記号になります。当てはまらなければ箱です"),
    ("box", "箱 (ピン名つきの四角)", "名前やピンに関わらず、四角の箱にピン名を並べます"),
    ("diode", "ダイオード", "整流・スイッチング。ピン名 A K"),
    ("schottky", "ショットキーダイオード", "棒の両端が S 形。ピン名 A K"),
    ("zener", "ツェナーダイオード", "棒の両端が Z 形。ピン名 A K"),
    ("tvs", "TVS ダイオード", "ピン名 A K"),
    ("tvs_bi", "双方向 TVS ダイオード", "三角形が向かい合う形。極性なし。ピン名 1 2 (または A K)"),
    ("bridge", "ブリッジダイオード", "ピン名 AC1 AC2 + - (AC1 は左・AC2 は右・+ は上・- は下)"),
    ("led", "LED", "ピン名 A K"),
    ("photodiode", "フォトダイオード", "ピン名 A K (光は L)"),
    ("npn", "NPN トランジスタ", "ピン名 B C E (左・上・下に1本ずつ)"),
    ("pnp", "PNP トランジスタ", "ピン名 B C E (左・上・下に1本ずつ)"),
    ("nmos", "Nch MOSFET", "ピン名 G D S (左・上・下に1本ずつ)"),
    ("pmos", "Pch MOSFET", "ピン名 G D S (左・上・下に1本ずつ)"),
    ("njf", "Nch JFET", "ピン名 G D S (左・上・下に1本ずつ)"),
    ("pjf", "Pch JFET", "ピン名 G D S (左・上・下に1本ずつ)"),
    ("opamp", "オペアンプ (三角形)", "ピン名 IN+ IN- OUT (電源は上下)"),
    ("comparator", "コンパレータ (三角形+段の印)", "ピン名 IN+ IN- OUT (電源は上下)"),
    ("regulator", "3端子レギュレータ (箱+DC記号)", "ピンの形は箱のまま。ピン名 IN OUT GND なら自動でもこの記号になります"),
    ("gate_and", "ゲート AND (箱の中に記号)", GATE_TIP),
    ("gate_or", "ゲート OR (箱の中に記号)", GATE_TIP),
    ("gate_not", "ゲート NOT (箱の中に記号)", GATE_TIP),
    ("gate_nand", "ゲート NAND (箱の中に記号)", GATE_TIP),
    ("gate_nor", "ゲート NOR (箱の中に記号)", GATE_TIP),
    ("gate_xor", "ゲート XOR (箱の中に記号)", GATE_TIP),
    ("gate_schmitt", "ゲート シュミットNOT (箱の中に記号)", GATE_TIP),
    ("gate_buffer", "ゲート バッファ (箱の中に記号)", GATE_TIP),
    ("ff_d", "フリップフロップ (箱の中に記号)", "D型フリップフロップなどの IC。箱とピン名はそのまま、中央にクロックの三角つきの小さな箱を描きます"),
    ("counter", "カウンタ (箱の中に記号)", "カウンタ IC。箱とピン名はそのまま、中央にクロックの三角と階段を描きます"),
    ("shift_reg", "シフトレジスタ (箱の中に記号)", "シフトレジスタ IC。箱とピン名はそのまま、中央にクロックの三角と矢印を描きます"),
    ("shunt_reg", "シャントレギュレータ (TL431形)", "ピン名 CATHODE REF ANODE"),
    ("triac", "トライアック", "ピン名 MT2 (上) G (左) MT1 (下)"),
    ("scr", "サイリスタ", "ピン名 A (上) G (左) K (下)"),
    ("transformer", "トランス", "ピン名 P1 P2 S1 S2"),
    ("cmchoke", "コモンモードチョーク", "ピン名 A1 A2 (1 つめの巻線) と B1 B2 (2 つめ)。点は A1 と B1 の側"),
    ("battery", "電池", "ピン名 + -"),
    ("crystal", "水晶振動子", "ピン名 X1 X2 (2端子なら 1 2)"),
    ("ldr", "光センサ (LDR)", "ピン名 A B (光は L)"),
    ("motor", "モーター", "ピン名 + - (回転数は SPD)"),
    ("buzzer", "ブザー", "ピン名 + - (ピンは下)"),
    ("seg7", "7 セグメント表示器 (箱の中に 8 の字)", "ピン名 a〜g・dp と COM。箱とピン名はそのまま、中央に 8 の字を描きます。「デジタル回路を動かしながら見る」で、電流の流れるセグメントが光ります"),
    ("switch_push", "押しボタン (タクトスイッチ)", "ピン名 1 2。モデルに押している位置の電源 Vpress を持つと、「動かしながら見る」でクリックで押せます"),
    ("switch_spdt", "切り替えスイッチ (スライド)", "ピン名 A COM B (番号 1 2 3)。モデルに位置の電源 Vpos を持つと、「動かしながら見る」でクリックで切り替えます"),
    ("switch_dpdt", "切り替えスイッチ (2 回路)", "ピン名 A1 COM1 B1 A2 COM2 B2 (番号 1〜6)。2 つの接点が一緒に動きます (点線)。モデルに位置の電源 Vpos を持つと、「動かしながら見る」でクリックで切り替えます"),
    ("switch_4pdt", "切り替えスイッチ (4 回路)", "ピン名 A1 COM1 B1 … A4 COM4 B4 (番号 1〜12)。4 つの接点が一緒に動きます (点線)。モデルに位置の電源 Vpos を持つと、「動かしながら見る」でクリックで切り替えます"),
    ("capacitor", "コンデンサ (2ピン専用)", TWO_PIN_TIP),
    ("electrolytic", "電解コンデンサ (2ピン専用)", TWO_PIN_TIP),
    ("resistor", "抵抗 (2ピン専用)", TWO_PIN_TIP),
    ("inductor", "コイル (2ピン専用)", TWO_PIN_TIP),
];

fn label_of(glyph: &str) -> &'static str {
    GLYPH_CHOICES.iter().find(|c| c.0 == glyph).map_or("(不明な記号)", |c| c.1)
}

/// A drop-down for `glyph`. `sym` is the part the symbol is for: a note says when its pins do not suit the choice.
pub fn glyph_combo(ui: &mut egui::Ui, id: &str, glyph: &mut String, sym: Option<&sch_core::CustomSymbol>) {
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(id)
            .selected_text(i18n::tr(label_of(glyph)))
            .width(260.0)
            .show_ui(ui, |ui| {
                for (g, label, tip) in GLYPH_CHOICES {
                    ui.selectable_value(glyph, g.to_string(), i18n::tr(label)).on_hover_text(i18n::tr(tip));
                }
            })
            .response
            .on_hover_text(i18n::tr("回路図で、この部品を何の記号で描くか。ピンの位置は変わらないので、配線はそのままです。「自動」のままで合っていれば、選ぶ必要はありません"));
        if let Some(sym) = sym.filter(|s| !crate::schematic::glyph_fits(glyph, s)) {
            let need = GLYPH_CHOICES.iter().find(|c| c.0 == glyph.as_str()).map_or("", |c| i18n::tr(c.2));
            ui.colored_label(crate::theme::warn(), i18n::tr("ピンが合わないので、箱で描きます"))
                .on_hover_text(i18n::trf!("この記号が使うピンの名前・数と合っていません ({need})。ピン名を直すか、別の記号を選んでください (部品: {})", sym.name));
        }
    });
}

use super::*;

/// Smallest silk line width and text height most fabs print legibly (mm): the defaults of `Rules::min_silk_width` / `min_silk_text`.
pub const MIN_SILK_WIDTH: f64 = 0.15;
pub const MIN_SILK_TEXT_HEIGHT: f64 = 0.8;

/// Silk-screen problems that are not copper rule violations but spoil the printed board:
/// silk over an exposed pad (the fab trims it away, or the pad solders badly), lines too thin to
/// print, and text too small to read.
pub fn silk_checks(board: &Board) -> Vec<Violation> {
    let mut out = vec![];
    for l in &board.silk {
        if l.width + 1e-9 < board.rules.min_silk_width {
            out.push(v(format!("シルクの線の太さ {:.2}mm が細すぎます (発注先が印刷できるのは {:.2}mm 以上)。太くしましょう", l.width, board.rules.min_silk_width), l.a));
        }
        let line = Geo::Cap { a: l.a, b: l.b, r: l.width / 2.0 };
        for p in &board.pads {
            let exposed = p.drill.is_some() || p.side == l.side;
            if exposed && dist(&line, &shape_geo(p.pos, p.shape)) < 1e-9 {
                out.push(v(
                    format!("シルク (白い線) が {} のパッドに重なっています。パッドの上のシルクは製造時に削られ、はんだ付けにも邪魔です。シルクをずらしましょう", if p.refdes.is_empty() { "穴/パッド".to_string() } else { format!("{}.{}", p.refdes, p.pin) }),
                    p.pos,
                ));
                break;
            }
        }
    }
    for t in board.texts.iter().filter(|t| t.art.is_some()) {
        let need = crate::silkart::min_height(&t.text, t.art.as_ref().unwrap(), board.rules.min_silk_width);
        if t.height + 1e-9 < need {
            out.push(v(format!("シルクの「{}」の高さ {:.2}mm では、マスが発注先の印刷できる細さより細かくなります。{:.1}mm 以上にしましょう", t.text, t.height, need), t.pos));
        }
        let ink = t.ink(board.rules.min_silk_width);
        let covered = board.pads.iter().filter(|p| p.drill.is_some() || p.side == t.side).find(|p| {
            let (lo, hi) = p.bounds();
            ink.iter().any(|[a, b]| t.pos.x + a.x < hi.x && t.pos.x + b.x > lo.x && t.pos.y + a.y < hi.y && t.pos.y + b.y > lo.y)
        });
        if let Some(p) = covered {
            let name = if p.refdes.is_empty() { "穴やパッド".to_string() } else { format!("{} のパッド", p.refdes) };
            out.push(v(format!("シルクの「{}」が {name}に重なっています。パッドの上のシルクは製造時に削られ、コードは読めなくなることがあります。空いた所へ動かしましょう", t.text), p.pos));
        }
    }
    for t in board.texts.iter().filter(|t| t.art.is_none()) {
        if t.height + 1e-9 < board.rules.min_silk_text {
            out.push(v(format!("シルクの文字「{}」の高さ {:.2}mm が小さすぎて読めません (発注先の目安は {:.1}mm 以上)", t.text, t.height, board.rules.min_silk_text), t.pos));
        }
    }
    out
}

/// How far the solder mask may sit off the copper (mm), as the common board makers say for their cheap process.
pub const MASK_SHIFT: f64 = 0.05;

/// Copper of another net that shows in the mask opening of a pad, or would with the mask a little off ([`MASK_SHIFT`]): a track, a
/// via or a pour next to a pad with a wide opening gets solder on it, and is joined to the pad. (The pads next to each other are
/// [`mask_dam_checks`]'s.) One finding for a pad and face, the worst.
pub fn mask_window_checks(board: &Board) -> Vec<Violation> {
    let conn = connectivity(board);
    let items = copper_items(board);
    let (n_tracks, n_pads) = (board.tracks.len(), board.pads.len());
    let fills = crate::zonefill::merged_fills(board, &conn);
    let mut out = vec![];
    for (j, p) in board.pads.iter().enumerate() {
        // the opening: the pad grown by `grow`, or a circle of its own
        let (window, grow) = if p.mask_open > 0.0 { (Geo::Cap { a: p.pos, b: p.pos, r: p.mask_open / 2.0 }, 0.0) } else { (shape_geo(p.pos, p.shape), board.rules.mask_expansion) };
        let own = conn.items[n_tracks + j];
        let net = conn.pad_net(j);
        let reach = grow + MASK_SHIFT;
        let wb = bbox(&window);
        for side in [Side::Top, Side::Bottom].into_iter().filter(|s| p.drill.is_some() || p.side == *s) {
            let mut worst: Option<(f64, &str, String, Point)> = None;
            let mut see = |d: f64, what: &'static str, of: Option<&str>, at: Point| {
                if d + 1e-9 < reach && worst.as_ref().is_none_or(|w| d < w.0) {
                    worst = Some((d, what, of.filter(|n| !n.is_empty()).unwrap_or("ネットなし").to_string(), at));
                }
            };
            for (k, it) in items.iter().enumerate().filter(|(k, it)| !(n_tracks..n_tracks + n_pads).contains(k) && it.on(side)) {
                let group = conn.items[k];
                if group == own || (net.is_some() && conn.group_net(group) == net) {
                    continue;
                }
                let b = bbox(&it.geo);
                if b.0 > wb.1 + reach || b.1 < wb.0 - reach || b.2 > wb.3 + reach || b.3 < wb.2 - reach {
                    continue;
                }
                see(dist(&it.geo, &window), if k < n_tracks { "配線" } else { "ビア" }, conn.group_net(group), gap_point(&it.geo, &window));
            }
            for (_, of, pieces) in fills.iter().filter(|(s, n, _)| *s == side && (n.is_empty() || Some(n.as_str()) != net)) {
                for ring in pieces.iter().flat_map(|f| std::iter::once(&f.outer).chain(&f.holes)) {
                    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                        if a.x.min(b.x) > wb.1 + reach || a.x.max(b.x) < wb.0 - reach || a.y.min(b.y) > wb.3 + reach || a.y.max(b.y) < wb.2 - reach {
                            continue;
                        }
                        let edge = Geo::Cap { a, b, r: 0.0 };
                        see(dist(&edge, &window), "ベタ", Some(of.as_str()), gap_point(&edge, &window));
                    }
                }
            }
            let Some((d, what, of, at)) = worst else { continue };
            let pad = if p.refdes.is_empty() { "穴/パッド".to_string() } else { format!("{}.{}", p.refdes, p.pin) };
            let how = if d + 1e-9 < grow {
                "レジストの窓の中に出ています。はんだが付いて短絡します"
            } else {
                "レジストの窓のすぐ外にあります。レジストが少しずれて作られると窓の中に出て、はんだで短絡することがあります"
            };
            out.push(v(format!("{} {pad} のパッドのそばの{what} ({of}) が、{how}。{:.2}mm 以上離すか、レジストの広げ幅 (いま {:.2}mm) を小さくしましょう", side_name(side), reach, board.rules.mask_expansion), at));
        }
    }
    out
}

/// The narrowest strip of solder mask (mm) that fabs keep between two pad openings. Narrower than this and
/// the strip peels off during manufacturing, so the solder is not held back during reflow.
pub const MIN_MASK_DAM: f64 = 0.1;

/// Solder mask dams: between the openings of two pads of different nets the mask must leave a strip (the
/// "dam"). The openings are the pads grown by `rules.mask_expansion` on each side, so
/// dam = gap between the pad edges - 2 x expansion. Too narrow = the fab drops it and the solder can bridge.
pub fn mask_dam_checks(board: &Board) -> Vec<Violation> {
    let mut out = vec![];
    let e = board.rules.mask_expansion;
    let exposed = |p: &Pad, side: Side| p.drill.is_some() || p.side == side;
    for (i, a) in board.pads.iter().enumerate() {
        for b in &board.pads[i + 1..] {
            if !a.net.is_empty() && a.net == b.net {
                continue;
            }
            // the strokes of letters in copper: nothing is soldered there
            if crate::silkart::is_copper_text(a) && crate::silkart::is_copper_text(b) {
                continue;
            }
            // two pads of the same part and pin (a pad split in pieces) are one opening
            if !a.refdes.is_empty() && a.refdes == b.refdes && a.pin == b.pin {
                continue;
            }
            if ![Side::Top, Side::Bottom].into_iter().any(|s| exposed(a, s) && exposed(b, s)) {
                continue;
            }
            let (sa, sb) = (a.shape.size(), b.shape.size());
            let reach = sa.0.max(sa.1) / 2.0 + sb.0.max(sb.1) / 2.0 + 2.0 * e + MIN_MASK_DAM;
            if (a.pos.x - b.pos.x).abs() > reach || (a.pos.y - b.pos.y).abs() > reach {
                continue;
            }
            let gap = dist(&shape_geo(a.pos, a.shape), &shape_geo(b.pos, b.shape));
            let dam = gap - 2.0 * e;
            if gap < 1e-9 {
                continue; // touching pads are the DRC's job (clearance / short)
            }
            if dam + 1e-9 < MIN_MASK_DAM {
                let name = |p: &Pad| if p.refdes.is_empty() { "穴/パッド".to_string() } else { format!("{}.{}", p.refdes, p.pin) };
                out.push(v(
                    format!(
                        "{} と {} のパッドの間のソルダーマスクの帯が {:.2}mm しかありません ({:.2}mm 以上が目安)。{}パッドを離す、小さくする、または発注先のマスクの設定を確かめましょう",
                        name(a),
                        name(b),
                        dam.max(0.0),
                        MIN_MASK_DAM,
                        if dam <= 0.0 { "マスクの開口がつながり、はんだがブリッジして短絡することがあります。" } else { "製造時に帯が剥がれて、はんだがブリッジすることがあります。" }
                    ),
                    Point::new((a.pos.x + b.pos.x) / 2.0, (a.pos.y + b.pos.y) / 2.0),
                ));
            }
        }
    }
    out
}

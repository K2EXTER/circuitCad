//! The autorouter without and with its negotiated run (`autoroute::negotiate`) on the same placed boards (saved with `ccad`'s
//! `board autoplace` and `board save`): `cargo run --release -p pcb-core --example negotiate_bench -- [show] BOARD.pcbjson ...`
//! `show` writes the second one's board beside each file as `.neg.json`.
use pcb_core::autoroute::{RouteOptions, autoroute_sized};
use pcb_core::model::Board;

struct Got { open: usize, bad: usize, acute: usize, len: f64, vias: usize, secs: f64 }

fn finish(mut b: Board, before: usize, t: std::time::Instant) -> (Got, Board) {
    let new: Vec<usize> = (before..b.tracks.len()).collect();
    pcb_core::padentry::align_entries(&mut b, &pcb_core::padentry::EntryOptions { lead: 0.5, spread: true }, Some(&new));
    pcb_core::merge::merge_collinear(&mut b, before);
    let secs = t.elapsed().as_secs_f64();
    let open = pcb_core::ratsnest::ratsnest(&b).len();
    let bad = pcb_core::drc::check(&b).len();
    let acute = pcb_core::drc::acute_angle_checks(&b).len();
    (Got { open, bad, acute, len: b.tracks.iter().map(|t| t.a.dist(t.b)).sum(), vias: b.vias.len(), secs }, b)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let show = args.iter().any(|a| a == "show");
    let opt = RouteOptions { pad_lead: Some(0.5), ..Default::default() };
    let mut sum = [[0.0f64; 5]; 2];
    for f in args.iter().filter(|a| a.ends_with(".pcbjson")) {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        let Ok(board) = serde_json::from_str::<Board>(&text) else { println!("{f}: not a board"); continue };
        let before = board.tracks.len();
        let run = |negotiate: bool| {
            let t = std::time::Instant::now();
            let mut b = board.clone();
            autoroute_sized(&mut b, &RouteOptions { negotiate, ..opt.clone() }, None);
            finish(b, before, t)
        };
        let ((a, _), (b, done)) = (run(false), run(true));
        let name = f.rsplit(['/', '\\']).next().unwrap_or(f).trim_end_matches(".pcbjson");
        let line = |g: &Got| format!("open {:3} drc {:2} acute {:2} len {:6.0} vias {:3} {:5.1}s", g.open, g.bad, g.acute, g.len, g.vias, g.secs);
        println!("{name:26} now {} | negotiated {}", line(&a), line(&b));
        if show {
            let _ = std::fs::write(f.replace(".pcbjson", ".neg.json"), serde_json::to_string(&done).unwrap_or_default());
        }
        for (s, g) in sum.iter_mut().zip([&a, &b]) {
            for (x, v) in s.iter_mut().zip([g.open as f64, g.bad as f64, g.len, g.vias as f64, g.secs]) { *x += v; }
        }
    }
    println!("total now {:.0?}\ntotal negotiated {:.0?}   [open, drc, mm, vias, s]", sum[0], sum[1]);
}

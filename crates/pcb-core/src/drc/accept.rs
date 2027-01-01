//! Findings the designer knows about and keeps, each with the reason (`Board::accepted`): they leave the list and its count, so a new
//! finding is not lost among the old ones. An entry fits one finding at one place, word for word with its numbers: when the part moves,
//! the gap gets narrower or the rule changes, the finding is back. Only what people read is sorted this way; [`check`] itself, which the
//! router and the tools compare before and after, never leaves anything out.

use super::*;
use serde::{Deserialize, Serialize};

/// How far (mm) the place of a finding may be from where it was accepted.
const SAME_PLACE: f64 = 0.05;

/// A finding that was accepted.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Accepted {
    pub message: String,
    pub at: Point,
    /// Why it may stay.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl Accepted {
    pub fn fits(&self, x: &Violation) -> bool {
        self.at.dist(x.at) <= SAME_PLACE && self.message == x.message
    }
}

/// The findings still open, and the accepted ones with their reasons.
pub fn split_accepted(board: &Board, found: Vec<Violation>) -> (Vec<Violation>, Vec<(Violation, String)>) {
    let (mut open, mut kept) = (vec![], vec![]);
    for x in found {
        match board.accepted.iter().find(|a| a.fits(&x)) {
            Some(a) => kept.push((x, a.note.clone())),
            None => open.push(x),
        }
    }
    (open, kept)
}

/// Accept `x` with a reason (a new reason replaces the one it had).
pub fn accept(board: &mut Board, x: &Violation, note: &str) {
    board.accepted.retain(|a| !a.fits(x));
    board.accepted.push(Accepted { message: x.message.clone(), at: x.at, note: note.trim().to_string() });
}

/// A connection still to be made is not a finding to accept: the board would be ordered without it.
pub fn can_accept(x: &Violation) -> bool {
    !x.message.starts_with("未配線")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_accepted_finding_leaves_the_list_until_it_changes() {
        let mut b = Board::new("t", 30.0, 20.0);
        for x in [10.0, 10.5] {
            b.vias.push(Via { pos: Point::new(x, 10.0), diameter: 0.6, drill: 0.3, net: "A".into() });
        }
        let found = check(&b);
        assert_eq!(found.len(), 1);
        accept(&mut b, &found[0], " 試作なので ");
        let (open, kept) = split_accepted(&b, check(&b));
        assert!(open.is_empty() && kept.len() == 1 && kept[0].1 == "試作なので");
        assert_eq!(check(&b).len(), 1, "the check itself still has it");
        let back: Board = serde_json::from_str(&serde_json::to_string(&b).unwrap()).unwrap();
        assert_eq!(back.accepted, b.accepted);
        // nearer than it was accepted with: back in the list
        b.vias[1].pos.x = 10.45;
        assert_eq!(split_accepted(&b, check(&b)).0.len(), 1);
    }
}

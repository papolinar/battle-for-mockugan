//! Integer geometry for rectilinear province outlines: shared borders, coastline and
//! point containment. Outlines are closed implicitly (last vertex joins the first).

use serde::{Deserialize, Serialize};

/// Board coordinates in integer units, y pointing down.
pub type Point = (i32, i32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Horizontal(i32),
    Vertical(i32),
}

/// An axis-aligned outline edge: the line it lies on and its span `lo < hi` along it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Edge {
    line: Line,
    lo: i32,
    hi: i32,
}

impl Edge {
    fn from_points(a: Point, b: Point) -> Option<Self> {
        let (line, s, t) = match (a.0 == b.0, a.1 == b.1) {
            (true, false) => (Line::Vertical(a.0), a.1, b.1),
            (false, true) => (Line::Horizontal(a.1), a.0, b.0),
            _ => return None,
        };
        Some(Edge {
            line,
            lo: s.min(t),
            hi: s.max(t),
        })
    }

    fn len(&self) -> i64 {
        i64::from(self.hi - self.lo)
    }

    fn overlap(&self, other: &Edge) -> Option<(i32, i32)> {
        let lo = self.lo.max(other.lo);
        let hi = self.hi.min(other.hi);
        (self.line == other.line && lo < hi).then_some((lo, hi))
    }

    fn on_frame(&self, board: Board) -> bool {
        match self.line {
            Line::Horizontal(y) => y == 0 || y == board.height,
            Line::Vertical(x) => x == 0 || x == board.width,
        }
    }
}

fn point_pairs(outline: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    outline
        .iter()
        .copied()
        .zip(outline.iter().copied().cycle().skip(1))
}

fn edges(outline: &[Point]) -> impl Iterator<Item = Edge> + '_ {
    point_pairs(outline).filter_map(|(a, b)| Edge::from_points(a, b))
}

/// True if the outline has at least 4 vertices and every edge is horizontal or vertical
/// with non-zero length.
pub fn is_rectilinear(outline: &[Point]) -> bool {
    outline.len() >= 4 && point_pairs(outline).all(|(a, b)| Edge::from_points(a, b).is_some())
}

/// Enclosed area (shoelace formula), regardless of winding direction.
pub fn area(outline: &[Point]) -> i64 {
    let twice: i64 = point_pairs(outline)
        .map(|(a, b)| i64::from(a.0) * i64::from(b.1) - i64::from(b.0) * i64::from(a.1))
        .sum();
    twice.abs() / 2
}

/// Total length of border two outlines share (collinear, overlapping edges).
pub fn shared_border_length(a: &[Point], b: &[Point]) -> i64 {
    edges(a)
        .flat_map(|ea| edges(b).filter_map(move |eb| ea.overlap(&eb)))
        .map(|(lo, hi)| i64::from(hi - lo))
        .sum()
}

/// Length of `outline`'s edges touched by neither another outline nor the board frame:
/// that is its sea coast.
pub fn sea_coast_length<'a>(
    outline: &[Point],
    others: impl Iterator<Item = &'a [Point]> + Clone,
    board: Board,
) -> i64 {
    edges(outline)
        .filter(|edge| !edge.on_frame(board))
        .map(|edge| {
            let covers = others
                .clone()
                .flat_map(edges)
                .filter_map(|other| edge.overlap(&other));
            edge.len() - merged_length(covers.collect())
        })
        .sum()
}

fn merged_length(mut spans: Vec<(i32, i32)>) -> i64 {
    spans.sort_unstable();
    let mut total = 0;
    let mut current: Option<(i32, i32)> = None;
    for (lo, hi) in spans {
        current = match current {
            Some((clo, chi)) if lo <= chi => Some((clo, chi.max(hi))),
            Some((clo, chi)) => {
                total += i64::from(chi - clo);
                Some((lo, hi))
            }
            None => Some((lo, hi)),
        };
    }
    total + current.map_or(0, |(lo, hi)| i64::from(hi - lo))
}

/// Even-odd containment of a point given in doubled coordinates (`2x`, `2y`).
/// Callers pass points that never lie on an edge (odd sums of two distinct grid lines).
pub fn contains_doubled(outline: &[Point], doubled: (i64, i64)) -> bool {
    let (px, py) = doubled;
    edges(outline)
        .filter(|edge| {
            let Line::Vertical(x) = edge.line else {
                return false;
            };
            2 * i64::from(x) > px && 2 * i64::from(edge.lo) < py && py < 2 * i64::from(edge.hi)
        })
        .count()
        % 2
        == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: [Point; 4] = [(0, 0), (10, 0), (10, 10), (0, 10)];
    const RIGHT: [Point; 4] = [(10, 5), (20, 5), (20, 20), (10, 20)];
    const BOARD: Board = Board {
        width: 100,
        height: 100,
    };

    #[test]
    fn area_of_square() {
        assert_eq!(area(&SQUARE), 100);
    }

    #[test]
    fn diagonal_edge_is_not_rectilinear() {
        assert!(is_rectilinear(&SQUARE));
        assert!(!is_rectilinear(&[(0, 0), (10, 0), (0, 10)]));
        assert!(!is_rectilinear(&[(0, 0), (10, 0), (10, 10), (5, 15)]));
    }

    #[test]
    fn test_req_map_04_one_unit_shared_edge_is_a_border() {
        let below_corner = [(9, 10), (20, 10), (20, 20), (9, 20)];
        assert_eq!(shared_border_length(&SQUARE, &below_corner), 1);
    }

    #[test]
    fn test_req_map_04_corner_touch_is_not_a_border() {
        let diagonal = [(10, 10), (20, 10), (20, 20), (10, 20)];
        assert_eq!(shared_border_length(&SQUARE, &diagonal), 0);
    }

    #[test]
    fn shared_border_counts_overlap_only() {
        assert_eq!(shared_border_length(&SQUARE, &RIGHT), 5);
        let corner_only = [(10, 10), (20, 10), (20, 20), (10, 20)];
        assert_eq!(shared_border_length(&SQUARE, &corner_only), 0);
    }

    #[test]
    fn frame_edges_are_not_sea() {
        let all_frame = [(0, 0), (100, 0), (100, 100), (0, 100)];
        assert_eq!(sea_coast_length(&all_frame, std::iter::empty(), BOARD), 0);
        // SQUARE touches the frame on top and left; right is half covered by RIGHT.
        let others = [&RIGHT[..]];
        assert_eq!(sea_coast_length(&SQUARE, others.iter().copied(), BOARD), 15);
    }

    #[test]
    fn containment_uses_even_odd_rule() {
        assert!(contains_doubled(&SQUARE, (11, 11)));
        assert!(!contains_doubled(&SQUARE, (21, 11)));
        assert!(!contains_doubled(&SQUARE, (-1, 11)));
    }
}

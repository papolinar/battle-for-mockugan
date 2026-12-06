//! Board geometry for drawing, derived once from the outlines in `data/map.ron`: edge
//! lines by kind, a label anchor per province, and a screen position for every spot a
//! token can occupy. Pure presentation; no rules.

use mockugan_core::{ProvinceIx, Rules, Spot};
use mockugan_data::geometry::{Point, contains_doubled};
use serde::Serialize;
use std::collections::BTreeMap;

/// How far a directed border spot sits from the border, towards the province it leaves.
const BORDER_SPOT_OFFSET: f32 = 5.0;
/// How far a sea spot sits off the coast.
const SEA_SPOT_OFFSET: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    /// Between two provinces of the same region.
    Province,
    /// Between two regions.
    Region,
    /// Province against open sea.
    Coast,
    /// Province against the board frame (land's end).
    Frame,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Edge {
    pub kind: EdgeKind,
    pub a: [f32; 2],
    pub b: [f32; 2],
}

/// Where to draw one province's label and tokens.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Anchor {
    pub point: [f32; 2],
    /// Distance from the anchor to the nearest outline edge.
    pub room: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BoardGeometry {
    pub edges: Vec<Edge>,
    /// Indexed by province.
    pub anchors: Vec<Anchor>,
    /// Every spot by [`spot_key`].
    pub spots: BTreeMap<String, [f32; 2]>,
}

/// Unit segment between two grid points, smaller point first.
type Unit = (Point, Point);

/// Stable text key for a spot, shared with the UI.
pub fn spot_key(spot: Spot) -> String {
    match spot {
        Spot::Province(p) => format!("p{}", p.0),
        Spot::Border { from, to } => format!("b{}_{}", from.0, to.0),
        Spot::Sea(p) => format!("s{}", p.0),
    }
}

fn unit_segments(outline: &[Point]) -> Vec<Unit> {
    let mut units = Vec::new();
    let next = outline.iter().cycle().skip(1);
    for (a, b) in outline.iter().zip(next) {
        if a.0 != b.0 && a.1 != b.1 {
            continue;
        }
        let step = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
        let mut p = *a;
        while p != *b {
            let q = (p.0 + step.0, p.1 + step.1);
            units.push(if p < q { (p, q) } else { (q, p) });
            p = q;
        }
    }
    units
}

fn midpoint(unit: Unit) -> [f32; 2] {
    let ((x0, y0), (x1, y1)) = unit;
    [(x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0]
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// The unit whose midpoint is closest to the mean of all midpoints: a spot near the
/// middle of a border, on the border itself.
fn central(units: &[Unit]) -> Option<Unit> {
    let n = units.len().max(1) as f32;
    let mean = units
        .iter()
        .map(|u| midpoint(*u))
        .fold([0.0, 0.0], |acc, m| [acc[0] + m[0] / n, acc[1] + m[1] / n]);
    units
        .iter()
        .copied()
        .min_by(|a, b| distance(midpoint(*a), mean).total_cmp(&distance(midpoint(*b), mean)))
}

fn segment_distance(p: [f32; 2], a: Point, b: Point) -> f32 {
    let (ax, ay, bx, by) = (a.0 as f32, a.1 as f32, b.0 as f32, b.1 as f32);
    let (dx, dy) = (bx - ax, by - ay);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((p[0] - ax) * dx + (p[1] - ay) * dy) / length).clamp(0.0, 1.0)
    };
    distance(p, [ax + t * dx, ay + t * dy])
}

/// Roughly the point inside the outline farthest from its edges (a label spot that also
/// works for L-shaped provinces), with a slight pull towards the bounding-box centre.
fn anchor(outline: &[Point]) -> Anchor {
    let xs = outline.iter().map(|p| p.0);
    let ys = outline.iter().map(|p| p.1);
    let (x0, x1) = (xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0));
    let (y0, y1) = (ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0));
    let centre = [(x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0];
    let next = outline.iter().cycle().skip(1);
    let edges: Vec<(Point, Point)> = outline.iter().copied().zip(next.copied()).collect();
    let mut best = Anchor {
        point: centre,
        room: 0.0,
    };
    let mut best_score = f32::MIN;
    for x in x0..x1 {
        for y in y0..y1 {
            if !contains_doubled(outline, (2 * i64::from(x) + 1, 2 * i64::from(y) + 1)) {
                continue;
            }
            let point = [x as f32 + 0.5, y as f32 + 0.5];
            let room = edges
                .iter()
                .map(|(a, b)| segment_distance(point, *a, *b))
                .fold(f32::MAX, f32::min);
            let score = room - 0.08 * distance(point, centre);
            if score > best_score {
                best_score = score;
                best = Anchor { point, room };
            }
        }
    }
    best
}

/// Joins collinear touching unit segments of one kind into longer lines.
fn merge(kind: EdgeKind, units: &[Unit]) -> Vec<Edge> {
    let mut horizontal: BTreeMap<i32, Vec<(i32, i32)>> = BTreeMap::new();
    let mut vertical: BTreeMap<i32, Vec<(i32, i32)>> = BTreeMap::new();
    for ((x0, y0), (x1, y1)) in units {
        if y0 == y1 {
            horizontal.entry(*y0).or_default().push((*x0, *x1));
        } else {
            vertical.entry(*x0).or_default().push((*y0, *y1));
        }
    }
    let mut edges = Vec::new();
    let mut runs = |line: i32, mut spans: Vec<(i32, i32)>, is_horizontal: bool| {
        spans.sort_unstable();
        let mut current: Option<(i32, i32)> = None;
        let mut push = |(lo, hi): (i32, i32)| {
            let (a, b) = if is_horizontal {
                ([lo as f32, line as f32], [hi as f32, line as f32])
            } else {
                ([line as f32, lo as f32], [line as f32, hi as f32])
            };
            edges.push(Edge { kind, a, b });
        };
        for (lo, hi) in spans {
            current = match current {
                Some((clo, chi)) if chi == lo => Some((clo, hi)),
                Some(run) => {
                    push(run);
                    Some((lo, hi))
                }
                None => Some((lo, hi)),
            };
        }
        if let Some(run) = current {
            push(run);
        }
    };
    for (line, spans) in horizontal {
        runs(line, spans, true);
    }
    for (line, spans) in vertical {
        runs(line, spans, false);
    }
    edges
}

/// Outward unit normal of a coast segment of `outline`.
fn outward(outline: &[Point], unit: Unit) -> [f32; 2] {
    let ((x0, y0), (_, y1)) = unit;
    let probe = (2 * i64::from(x0) + 1, 2 * i64::from(y0) + 1);
    let inside = contains_doubled(outline, probe);
    match (y0 == y1, inside) {
        (true, true) => [0.0, -1.0],
        (true, false) => [0.0, 1.0],
        (false, true) => [-1.0, 0.0],
        (false, false) => [1.0, 0.0],
    }
}

fn towards(from: [f32; 2], to: [f32; 2], amount: f32) -> [f32; 2] {
    let length = distance(from, to);
    if length == 0.0 {
        return from;
    }
    [
        from[0] + (to[0] - from[0]) / length * amount,
        from[1] + (to[1] - from[1]) / length * amount,
    ]
}

/// Builds the drawing geometry for the built-in map.
pub fn board_geometry(rules: &Rules) -> BoardGeometry {
    let map = &rules.data.map;
    let (width, height) = (map.board.width, map.board.height);
    let mut owners: BTreeMap<Unit, Vec<usize>> = BTreeMap::new();
    for (index, province) in map.provinces.iter().enumerate() {
        for unit in unit_segments(&province.outline) {
            owners.entry(unit).or_default().push(index);
        }
    }
    let region_of = |index: usize| rules.provinces().get(index).map(|p| p.region);
    let on_frame = |((x0, y0), (x1, y1)): Unit| {
        (x0 == x1 && (x0 == 0 || x0 == width)) || (y0 == y1 && (y0 == 0 || y0 == height))
    };
    let mut by_kind: BTreeMap<EdgeKind, Vec<Unit>> = BTreeMap::new();
    let mut shared: BTreeMap<(usize, usize), Vec<Unit>> = BTreeMap::new();
    let mut coast: BTreeMap<usize, Vec<Unit>> = BTreeMap::new();
    for (unit, provinces) in &owners {
        let kind = match provinces.as_slice() {
            [a, b] => {
                shared
                    .entry((*a.min(b), *a.max(b)))
                    .or_default()
                    .push(*unit);
                if region_of(*a) == region_of(*b) {
                    EdgeKind::Province
                } else {
                    EdgeKind::Region
                }
            }
            [_] if on_frame(*unit) => EdgeKind::Frame,
            [a] => {
                coast.entry(*a).or_default().push(*unit);
                EdgeKind::Coast
            }
            _ => continue,
        };
        by_kind.entry(kind).or_default().push(*unit);
    }
    let edges = by_kind
        .iter()
        .flat_map(|(kind, units)| merge(*kind, units))
        .collect();
    let anchors: Vec<Anchor> = map.provinces.iter().map(|p| anchor(&p.outline)).collect();
    let anchor_point = |index: usize| anchors.get(index).map_or([0.0, 0.0], |a| a.point);
    let mut spots = BTreeMap::new();
    for (index, province) in map.provinces.iter().enumerate() {
        let Ok(ix) = u8::try_from(index) else {
            continue;
        };
        let here = anchor_point(index);
        spots.insert(spot_key(Spot::Province(ProvinceIx(ix))), here);
        let sea = coast
            .get(&index)
            .and_then(|units| central(units))
            .map(|unit| {
                let (mid, normal) = (midpoint(unit), outward(&province.outline, unit));
                [
                    mid[0] + normal[0] * SEA_SPOT_OFFSET,
                    mid[1] + normal[1] * SEA_SPOT_OFFSET,
                ]
            })
            // A harbor makes a landlocked province coastal: put its sea spot beside the label.
            .unwrap_or([here[0] + 12.0, here[1] - 6.0]);
        spots.insert(spot_key(Spot::Sea(ProvinceIx(ix))), sea);
    }
    for ((a, b), units) in &shared {
        let (Some(unit), Ok(ia), Ok(ib)) = (central(units), u8::try_from(*a), u8::try_from(*b))
        else {
            continue;
        };
        let mid = midpoint(unit);
        for (from, to, from_index) in [(ia, ib, *a), (ib, ia, *b)] {
            let spot = Spot::Border {
                from: ProvinceIx(from),
                to: ProvinceIx(to),
            };
            let point = towards(mid, anchor_point(from_index), BORDER_SPOT_OFFSET);
            spots.insert(spot_key(spot), point);
        }
    }
    BoardGeometry {
        edges,
        anchors,
        spots,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry() -> BoardGeometry {
        let rules = mockugan_core::rules().unwrap_or_else(|e| unreachable!("rules: {e}"));
        board_geometry(rules)
    }

    #[test]
    fn test_req_ui_01_every_land_border_has_both_directed_spots() {
        let rules = mockugan_core::rules().unwrap_or_else(|e| unreachable!("rules: {e}"));
        let geometry = board_geometry(rules);
        for a in rules.province_ixs() {
            for b in rules.province_ixs() {
                if rules.adjacent(a, b) {
                    let key = spot_key(Spot::Border { from: a, to: b });
                    assert!(geometry.spots.contains_key(&key), "missing {key}");
                }
            }
        }
    }

    #[test]
    fn test_req_ui_01_anchors_lie_inside_their_province() {
        let rules = mockugan_core::rules().unwrap_or_else(|e| unreachable!("rules: {e}"));
        let geometry = geometry();
        for (province, anchor) in rules.data.map.provinces.iter().zip(&geometry.anchors) {
            let doubled = (
                (anchor.point[0] * 2.0) as i64,
                (anchor.point[1] * 2.0) as i64,
            );
            assert!(
                contains_doubled(&province.outline, doubled),
                "{}",
                province.name
            );
            assert!(anchor.room >= 8.0, "{} room {}", province.name, anchor.room);
        }
    }

    #[test]
    fn test_req_ui_01_region_borders_and_coast_are_drawn() {
        let geometry = geometry();
        for kind in [EdgeKind::Province, EdgeKind::Region, EdgeKind::Coast] {
            assert!(geometry.edges.iter().any(|e| e.kind == kind), "{kind:?}");
        }
    }
}

//! What a way over land is better not led over, kept such that it is told quickly of each of the many thousand places that are
//! looked at for one way: the character stands there until it is found, as like as not at the edge of a cliff.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

use super::{cell, line_of, middle, Cell, CELL};
use crate::bridge::model::Place;

/// What mixes the bits of a cell's numbers.
const MIX: u64 = 0xf135_7aea_2e62_a9c5;

/// Tells cells apart quickly. (What the library has for that is proof against somebody who picks the names to slow it down, and takes
/// several times as long: nobody picks the cells.)
#[derive(Debug, Default, Clone, Copy)]
pub struct Quick(u64);

impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0.rotate_left(26)
    }

    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|byte| self.write_i32(i32::from(*byte)));
    }

    fn write_i32(&mut self, n: i32) {
        self.0 = (self.0 ^ u64::from(n.cast_unsigned())).wrapping_mul(MIX).rotate_left(23);
    }
}

/// Something kept for cells.
pub type PerCell<T> = HashMap<Cell, T, BuildHasherDefault<Quick>>;
/// Some cells.
pub type Cells = HashSet<Cell, BuildHasherDefault<Quick>>;
/// Steps from one cell to the next.
pub type Steps = HashSet<(Cell, Cell), BuildHasherDefault<Quick>>;

/// What a way is better not led over.
#[derive(Debug, Clone, Copy)]
pub struct Bad<'a> {
    /// the cells to keep away from
    pub spoilt: &'a Cells,
    /// the steps from one cell to the next that look like slopes, and are walls
    pub sheer: &'a Steps,
    /// the steps on which something stands in the way that is not seen from above, as it was felt at the place
    pub barred: &'a Steps,
    /// how many times as dear as usual a climb is
    pub dear: f64,
}

impl Bad<'_> {
    /// Whether a step is better not taken.
    pub fn shuns(&self, from: Cell, to: Cell) -> bool {
        self.spoilt.contains(&to) || self.barred.contains(&(from, to))
    }
}

/// The steps, there and back, that lead into the cell at `met` and out of it again on the straight way from one place to another.
pub fn across(from: Place, to: Place, met: Place) -> Vec<(Cell, Cell)> {
    let way: Vec<Cell> = std::iter::once(cell(from)).chain(line_of(cell(from), cell(to))).collect();
    let near = way.iter().enumerate().min_by(|a, b| middle(*a.1, 0.0).flat(met).total_cmp(&middle(*b.1, 0.0).flat(met))).map_or(0, |(i, _)| i);
    way.windows(2).enumerate().filter(|(i, _)| *i == near || i + 1 == near).flat_map(|(_, step)| [(step[0], step[1]), (step[1], step[0])]).collect()
}

/// The cells within so far of each of these places.
pub fn about(places: &[(Place, f64)]) -> Cells {
    let mut all = Cells::default();
    for (place, about) in places {
        let (at, wide) = (cell(*place), (about / CELL).ceil() as i32 + 1);
        let square = (-wide..=wide).flat_map(|dx| (-wide..=wide).map(move |dy| (at.0 + dx, at.1 + dy)));
        all.extend(square.filter(|c| middle(*c, 0.0).flat(*place) < *about));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cells_about_a_place_are_those_whose_middle_is_near_it() {
        let place = Place { x: 1000.0, y: -450.0, z: 0.0 };
        let all = about(&[(place, 700.0)]);
        for c in (-10..=10).flat_map(|x| (-10..=10).map(move |y| (x, y))) {
            assert_eq!(all.contains(&c), middle(c, 0.0).flat(place) < 700.0, "{c:?}");
        }
        assert!(about(&[]).is_empty());
    }

    #[test]
    fn what_stands_in_the_way_bars_the_steps_by_there_only() {
        let at = |x: f64| Place { x: x * CELL, y: 0.0, z: 0.0 };
        assert_eq!(across(at(0.0), at(4.0), at(2.1)), [((1, 0), (2, 0)), ((2, 0), (1, 0)), ((2, 0), (3, 0)), ((3, 0), (2, 0))]);
        assert_eq!(across(at(0.0), at(1.0), at(0.9)), [((0, 0), (1, 0)), ((1, 0), (0, 0))]);
        assert!(across(at(0.0), at(0.2), at(0.1)).is_empty(), "no step at all");
    }

    #[test]
    fn cells_are_told_apart() {
        let hash = |c: Cell| {
            let mut quick = Quick::default();
            quick.write_i32(c.0);
            quick.write_i32(c.1);
            quick.finish()
        };
        let all: HashSet<u64> = (-60..60).flat_map(|x| (-60..60).map(move |y| (x, y))).map(hash).collect();
        assert_eq!(all.len(), 120 * 120);
        // (A table goes by the last bits first: these have to differ as well.)
        let last: HashSet<u64> = all.iter().map(|hash| hash & 0xfff).collect();
        assert!(last.len() > 3500, "{}", last.len());
    }
}

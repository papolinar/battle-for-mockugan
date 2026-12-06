//! Map: regions, provinces, land borders and outlines (`data/map.ron`, SPEC §5).

use crate::geometry::{Board, Point};
use crate::ids::{ProvinceId, RegionId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Landmass {
    Mainland,
    /// Small island out in the sea; reachable only by navy or shinobi.
    JadeIsle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Region {
    pub id: RegionId,
    pub name: String,
    pub landmass: Landmass,
    pub blight: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Province {
    pub id: ProvinceId,
    pub name: String,
    pub region: RegionId,
    /// Has a coastal border (navy can attack or defend here).
    pub coastal: bool,
    pub flowers: u8,
    /// Printed defense: capitals and Blight provinces.
    pub defense: u8,
    /// Rendering outline; see `geometry` for the conventions.
    pub outline: Vec<Point>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapData {
    pub board: Board,
    pub regions: Vec<Region>,
    pub provinces: Vec<Province>,
    /// Each land border once, as an unordered pair.
    pub land_borders: Vec<(ProvinceId, ProvinceId)>,
}

/// Land neighbors per province. Built from `land_borders`, so symmetric by construction.
pub type Adjacency<'a> = BTreeMap<&'a ProvinceId, BTreeSet<&'a ProvinceId>>;

impl MapData {
    pub fn province(&self, id: &ProvinceId) -> Option<&Province> {
        self.provinces.iter().find(|province| &province.id == id)
    }

    pub fn region(&self, id: &RegionId) -> Option<&Region> {
        self.regions.iter().find(|region| &region.id == id)
    }

    pub fn provinces_in<'a>(&'a self, region: &'a RegionId) -> impl Iterator<Item = &'a Province> {
        self.provinces
            .iter()
            .filter(move |province| &province.region == region)
    }

    /// Landmass of a province, if its region exists.
    pub fn landmass_of(&self, province: &Province) -> Option<Landmass> {
        self.region(&province.region).map(|region| region.landmass)
    }

    /// Whether the province belongs to a Blight region.
    pub fn is_blight(&self, province: &Province) -> bool {
        self.region(&province.region)
            .is_some_and(|region| region.blight)
    }

    /// Every province (even one with no border) mapped to its land neighbors.
    pub fn adjacency(&self) -> Adjacency<'_> {
        let mut adjacency: Adjacency<'_> = self
            .provinces
            .iter()
            .map(|province| (&province.id, BTreeSet::new()))
            .collect();
        for (a, b) in &self.land_borders {
            adjacency.entry(a).or_default().insert(b);
            adjacency.entry(b).or_default().insert(a);
        }
        adjacency
    }

    /// Groups of provinces connected by land borders.
    pub fn land_components(&self) -> Vec<BTreeSet<&ProvinceId>> {
        let adjacency = self.adjacency();
        let mut seen = BTreeSet::new();
        let mut components = Vec::new();
        for start in adjacency.keys() {
            if !seen.insert(*start) {
                continue;
            }
            let mut component = BTreeSet::from([*start]);
            let mut stack = vec![*start];
            while let Some(current) = stack.pop() {
                for next in &adjacency[current] {
                    if seen.insert(*next) {
                        component.insert(*next);
                        stack.push(*next);
                    }
                }
            }
            components.push(component);
        }
        components
    }
}

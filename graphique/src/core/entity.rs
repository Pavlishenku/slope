use slope::{EntityKind, Model};

use super::i18n::Key;
use super::view::Entity;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Family {
    Points,
    Soils,
    Regions,
    WaterLines,
    Reinforcements,
    Situations,
}

impl Family {
    pub const ALL: [Family; 6] = [
        Family::Points,
        Family::Soils,
        Family::Regions,
        Family::WaterLines,
        Family::Reinforcements,
        Family::Situations,
    ];

    pub fn plural(self) -> Key {
        match self {
            Family::Points => Key::FamilyPoints,
            Family::Soils => Key::FamilySoils,
            Family::Regions => Key::FamilyRegions,
            Family::WaterLines => Key::FamilyWaterLines,
            Family::Reinforcements => Key::FamilyReinforcements,
            Family::Situations => Key::FamilySituations,
        }
    }

    pub fn singular(self) -> Key {
        match self {
            Family::Points => Key::OnePoint,
            Family::Soils => Key::OneSoil,
            Family::Regions => Key::OneRegion,
            Family::WaterLines => Key::OneWaterLine,
            Family::Reinforcements => Key::OneReinforcement,
            Family::Situations => Key::OneSituation,
        }
    }

    pub fn ids(self, m: &Model) -> Vec<u32> {
        match self {
            Family::Points => m.points.iter().map(|p| p.id).collect(),
            Family::Soils => m.soils.iter().map(|p| p.id).collect(),
            Family::Regions => m.regions.iter().map(|p| p.id).collect(),
            Family::WaterLines => m.water_lines.iter().map(|p| p.id).collect(),
            Family::Reinforcements => m.reinforcements.iter().map(|p| p.id()).collect(),
            Family::Situations => m.situations.iter().map(|p| p.id).collect(),
        }
    }

    pub fn count(self, m: &Model) -> usize {
        match self {
            Family::Points => m.points.len(),
            Family::Soils => m.soils.len(),
            Family::Regions => m.regions.len(),
            Family::WaterLines => m.water_lines.len(),
            Family::Reinforcements => m.reinforcements.len(),
            Family::Situations => m.situations.len(),
        }
    }

    pub fn target(self, index: usize, m: &Model) -> Option<Target> {
        self.ids(m).get(index).map(|id| Target::new(self, *id))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Target {
    Point(u32),
    Soil(u32),
    Region(u32),
    WaterLine(u32),
    Reinforcement(u32),
    Situation(u32),
}

impl Target {
    pub fn new(family: Family, id: u32) -> Target {
        match family {
            Family::Points => Target::Point(id),
            Family::Soils => Target::Soil(id),
            Family::Regions => Target::Region(id),
            Family::WaterLines => Target::WaterLine(id),
            Family::Reinforcements => Target::Reinforcement(id),
            Family::Situations => Target::Situation(id),
        }
    }

    pub fn family(self) -> Family {
        match self {
            Target::Point(_) => Family::Points,
            Target::Soil(_) => Family::Soils,
            Target::Region(_) => Family::Regions,
            Target::WaterLine(_) => Family::WaterLines,
            Target::Reinforcement(_) => Family::Reinforcements,
            Target::Situation(_) => Family::Situations,
        }
    }

    pub fn id(self) -> u32 {
        match self {
            Target::Point(i)
            | Target::Soil(i)
            | Target::Region(i)
            | Target::WaterLine(i)
            | Target::Reinforcement(i)
            | Target::Situation(i) => i,
        }
    }

    pub fn index(self, m: &Model) -> Option<usize> {
        self.family().ids(m).iter().position(|i| *i == self.id())
    }

    pub fn exists(self, m: &Model) -> bool {
        self.index(m).is_some()
    }

    pub fn view_entity(self) -> Option<Entity> {
        match self {
            Target::Point(i) => Some(Entity::Point(i)),
            Target::Region(i) => Some(Entity::Region(i)),
            Target::WaterLine(i) => Some(Entity::WaterLine(i)),
            Target::Reinforcement(i) => Some(Entity::Reinforcement(i)),
            Target::Soil(_) | Target::Situation(_) => None,
        }
    }

    pub fn from_kernel(kind: EntityKind, id: u32) -> Target {
        match kind {
            EntityKind::Point => Target::Point(id),
            EntityKind::Soil => Target::Soil(id),
            EntityKind::Region => Target::Region(id),
            EntityKind::WaterLine => Target::WaterLine(id),
            EntityKind::Reinforcement => Target::Reinforcement(id),
            EntityKind::Situation => Target::Situation(id),
        }
    }
}

pub fn view_selection(m: &Model, sel: &[Target]) -> Vec<Entity> {
    let mut out = Vec::new();
    for t in sel {
        match t {
            Target::Soil(s) => out.extend(
                m.regions
                    .iter()
                    .filter(|r| r.soil == *s)
                    .map(|r| Entity::Region(r.id)),
            ),
            _ => out.extend(t.view_entity()),
        }
    }
    out
}

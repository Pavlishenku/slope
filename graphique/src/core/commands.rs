use slope::{
    Calculation, Model, Phasing, Point, PoreGrid, Probabilistic, Region, Reinforcement, Situation,
    Soil, TensionCrack, WaterLine, YieldDesign,
};

use super::entity::{Family, Target};
use super::i18n::{tr, trf, Key, Lang};

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Point(Point),
    Soil(Soil),
    Region(Region),
    WaterLine(WaterLine),
    Reinforcement(Reinforcement),
    Situation(Situation),
}

impl Item {
    pub fn family(&self) -> Family {
        match self {
            Item::Point(_) => Family::Points,
            Item::Soil(_) => Family::Soils,
            Item::Region(_) => Family::Regions,
            Item::WaterLine(_) => Family::WaterLines,
            Item::Reinforcement(_) => Family::Reinforcements,
            Item::Situation(_) => Family::Situations,
        }
    }

    pub fn id(&self) -> u32 {
        match self {
            Item::Point(p) => p.id,
            Item::Soil(p) => p.id,
            Item::Region(p) => p.id,
            Item::WaterLine(p) => p.id,
            Item::Reinforcement(p) => p.id(),
            Item::Situation(p) => p.id,
        }
    }

    pub fn target(&self) -> Target {
        Target::new(self.family(), self.id())
    }

    pub fn of(m: &Model, target: Target) -> Option<Item> {
        let i = target.index(m)?;
        Some(match target {
            Target::Point(_) => Item::Point(m.points[i]),
            Target::Soil(_) => Item::Soil(m.soils[i].clone()),
            Target::Region(_) => Item::Region(m.regions[i].clone()),
            Target::WaterLine(_) => Item::WaterLine(m.water_lines[i].clone()),
            Target::Reinforcement(_) => Item::Reinforcement(m.reinforcements[i].clone()),
            Target::Situation(_) => Item::Situation(m.situations[i].clone()),
        })
    }
}

fn insert(m: &mut Model, index: usize, item: Item) {
    match item {
        Item::Point(v) => m.points.insert(index, v),
        Item::Soil(v) => m.soils.insert(index, v),
        Item::Region(v) => m.regions.insert(index, v),
        Item::WaterLine(v) => m.water_lines.insert(index, v),
        Item::Reinforcement(v) => m.reinforcements.insert(index, v),
        Item::Situation(v) => m.situations.insert(index, v),
    }
}

fn remove(m: &mut Model, family: Family, index: usize) {
    match family {
        Family::Points => drop(m.points.remove(index)),
        Family::Soils => drop(m.soils.remove(index)),
        Family::Regions => drop(m.regions.remove(index)),
        Family::WaterLines => drop(m.water_lines.remove(index)),
        Family::Reinforcements => drop(m.reinforcements.remove(index)),
        Family::Situations => drop(m.situations.remove(index)),
    }
}

fn put(m: &mut Model, index: usize, item: Item) {
    match item {
        Item::Point(v) => m.points[index] = v,
        Item::Soil(v) => m.soils[index] = v,
        Item::Region(v) => m.regions[index] = v,
        Item::WaterLine(v) => m.water_lines[index] = v,
        Item::Reinforcement(v) => m.reinforcements[index] = v,
        Item::Situation(v) => m.situations[index] = v,
    }
}

#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum Edit {
    Insert {
        index: usize,
        item: Item,
    },

    Remove {
        index: usize,
        item: Item,
    },

    Replace {
        index: usize,
        before: Item,
        after: Item,
    },

    Calculation {
        before: Box<Calculation>,
        after: Box<Calculation>,
    },

    Title {
        before: String,
        after: String,
    },

    TensionCrack {
        before: Option<TensionCrack>,
        after: Option<TensionCrack>,
    },

    Whole {
        before: Box<Model>,
        after: Box<Model>,
    },

    Phasing {
        before: Option<Box<Phasing>>,
        after: Option<Box<Phasing>>,
    },

    Probabilistic {
        before: Option<Box<Probabilistic>>,
        after: Option<Box<Probabilistic>>,
    },

    PoreGrids {
        before: Vec<PoreGrid>,
        after: Vec<PoreGrid>,
    },

    YieldDesign {
        before: Option<Box<YieldDesign>>,
        after: Option<Box<YieldDesign>>,
    },
}

impl Edit {
    fn apply(&self, m: &mut Model) {
        match self {
            Edit::Insert { index, item } => insert(m, *index, item.clone()),
            Edit::Remove { index, item } => remove(m, item.family(), *index),
            Edit::Replace { index, after, .. } => put(m, *index, after.clone()),
            Edit::Calculation { after, .. } => m.calculation = (**after).clone(),
            Edit::Title { after, .. } => m.title = after.clone(),
            Edit::TensionCrack { after, .. } => m.tension_crack = after.clone(),
            Edit::Whole { after, .. } => *m = (**after).clone(),
            Edit::Phasing { after, .. } => m.phasing = after.as_deref().cloned(),
            Edit::Probabilistic { after, .. } => m.probabilistic = after.as_deref().cloned(),
            Edit::PoreGrids { after, .. } => m.pore_grids = after.clone(),
            Edit::YieldDesign { after, .. } => m.yield_design = after.as_deref().cloned(),
        }
    }

    fn revert(&self, m: &mut Model) {
        match self {
            Edit::Insert { index, item } => remove(m, item.family(), *index),
            Edit::Remove { index, item } => insert(m, *index, item.clone()),
            Edit::Replace { index, before, .. } => put(m, *index, before.clone()),
            Edit::Calculation { before, .. } => m.calculation = (**before).clone(),
            Edit::Title { before, .. } => m.title = before.clone(),
            Edit::TensionCrack { before, .. } => m.tension_crack = before.clone(),
            Edit::Whole { before, .. } => *m = (**before).clone(),
            Edit::Phasing { before, .. } => m.phasing = before.as_deref().cloned(),
            Edit::Probabilistic { before, .. } => m.probabilistic = before.as_deref().cloned(),
            Edit::PoreGrids { before, .. } => m.pore_grids = before.clone(),
            Edit::YieldDesign { before, .. } => m.yield_design = before.as_deref().cloned(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    label: Key,
    args: Vec<Arg>,
    pub edits: Vec<Edit>,

    merge_key: Option<Target>,

    pub created: Option<Target>,
}

impl Command {
    fn new(label: Key, args: Vec<Arg>, edits: Vec<Edit>) -> Command {
        Command {
            label,
            args,
            edits,
            merge_key: None,
            created: None,
        }
    }

    pub fn label(&self, lang: Lang) -> String {
        let args: Vec<String> = self
            .args
            .iter()
            .map(|a| match a {
                Arg::Text(t) => t.clone(),
                Arg::Family(f) => tr(lang, f.singular()).to_string(),
            })
            .collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        trf(lang, self.label, &args)
    }

    pub fn apply(&self, m: &mut Model) {
        for e in &self.edits {
            e.apply(m);
        }
    }

    pub fn revert(&self, m: &mut Model) {
        for e in self.edits.iter().rev() {
            e.revert(m);
        }
    }

    pub fn merge(&mut self, next: &Command) -> bool {
        if self.merge_key.is_none() || self.merge_key != next.merge_key {
            return false;
        }
        match (self.edits.as_mut_slice(), next.edits.as_slice()) {
            (
                [Edit::Replace {
                    index: i, after, ..
                }],
                [Edit::Replace {
                    index: j,
                    after: next_after,
                    ..
                }],
            ) if i == j => {
                *after = next_after.clone();
                true
            }
            _ => false,
        }
    }

    pub fn move_point(m: &Model, id: u32, x: f64, z: f64) -> Option<Command> {
        let index = m.points.iter().position(|p| p.id == id)?;
        let before = m.points[index];
        let after = Point { id, x, z };
        let mut c = Command::new(
            Key::CmdMovePoint,
            vec![Arg::Text(id.to_string())],
            vec![Edit::Replace {
                index,
                before: Item::Point(before),
                after: Item::Point(after),
            }],
        );
        c.merge_key = Some(Target::Point(id));
        Some(c)
    }

    pub fn add_point(m: &Model, x: f64, z: f64) -> Command {
        let id = Model::next_id(m.points.iter().map(|p| p.id));
        Command::add(m, Item::Point(Point { id, x, z }))
    }

    pub fn add(m: &Model, item: Item) -> Command {
        let family = item.family();
        let target = item.target();
        let mut c = Command::new(
            Key::CmdAdd,
            vec![family_word(family), Arg::Text(item.id().to_string())],
            vec![Edit::Insert {
                index: family.count(m),
                item,
            }],
        );
        c.created = Some(target);
        c
    }

    pub fn set(m: &Model, item: Item) -> Option<Command> {
        let target = item.target();
        let index = target.index(m)?;
        let before = Item::of(m, target)?;
        if before == item {
            return None;
        }
        Some(Command::new(
            Key::CmdModify,
            vec![
                family_word(target.family()),
                Arg::Text(target.id().to_string()),
            ],
            vec![Edit::Replace {
                index,
                before,
                after: item,
            }],
        ))
    }

    pub fn delete(m: &Model, target: Target) -> Option<Command> {
        let index = target.index(m)?;
        let item = Item::of(m, target)?;
        let mut edits = Vec::new();
        if let Target::Point(p) = target {
            for (i, r) in m.regions.iter().enumerate() {
                if r.points.contains(&p) {
                    let mut after = r.clone();
                    after.points.retain(|q| *q != p);
                    edits.push(Edit::Replace {
                        index: i,
                        before: Item::Region(r.clone()),
                        after: Item::Region(after),
                    });
                }
            }
        }
        edits.push(Edit::Remove { index, item });
        Some(Command::new(
            Key::CmdDelete,
            vec![
                family_word(target.family()),
                Arg::Text(target.id().to_string()),
            ],
            edits,
        ))
    }

    pub fn delete_many(m: &Model, targets: &[Target]) -> Option<Command> {
        let mut work = m.clone();
        let mut edits = Vec::new();
        for t in targets {
            if let Some(c) = Command::delete(&work, *t) {
                c.apply(&mut work);
                edits.extend(c.edits);
            }
        }
        if edits.is_empty() {
            return None;
        }
        if targets.len() == 1 {
            return Command::delete(m, targets[0]);
        }
        Some(Command::new(
            Key::CmdDeleteMany,
            vec![Arg::Text(targets.len().to_string())],
            edits,
        ))
    }

    pub fn set_calculation(m: &Model, after: Calculation) -> Option<Command> {
        if m.calculation == after {
            return None;
        }
        Some(Command::new(
            Key::CmdCalculation,
            Vec::new(),
            vec![Edit::Calculation {
                before: Box::new(m.calculation.clone()),
                after: Box::new(after),
            }],
        ))
    }

    pub fn set_title(m: &Model, title: &str) -> Option<Command> {
        if m.title == title {
            return None;
        }
        Some(Command::new(
            Key::CmdTitle,
            Vec::new(),
            vec![Edit::Title {
                before: m.title.clone(),
                after: title.to_string(),
            }],
        ))
    }

    pub fn set_tension_crack(m: &Model, after: Option<TensionCrack>) -> Option<Command> {
        if m.tension_crack == after {
            return None;
        }
        Some(Command::new(
            Key::CmdTensionCrack,
            Vec::new(),
            vec![Edit::TensionCrack {
                before: m.tension_crack.clone(),
                after,
            }],
        ))
    }

    pub fn batch(
        label: Key,
        args: &[String],
        edits: Vec<Edit>,
        created: Option<Target>,
        merge_key: Option<Target>,
    ) -> Command {
        let mut c = Command::new(
            label,
            args.iter().map(|a| Arg::Text(a.clone())).collect(),
            edits,
        );
        c.created = created;
        c.merge_key = merge_key;
        c
    }

    pub fn replace_with(
        m: &Model,
        item: Item,
        label: Key,
        args: &[String],
        merge_key: Option<Target>,
    ) -> Option<Command> {
        let target = item.target();
        let index = target.index(m)?;
        let before = Item::of(m, target)?;
        if before == item {
            return None;
        }
        Some(Command::batch(
            label,
            args,
            vec![Edit::Replace {
                index,
                before,
                after: item,
            }],
            None,
            merge_key,
        ))
    }

    pub fn set_phasing(
        m: &Model,
        after: Option<Phasing>,
        label: Key,
        args: &[String],
    ) -> Option<Command> {
        if m.phasing == after {
            return None;
        }
        Some(Command::batch(
            label,
            args,
            vec![Edit::Phasing {
                before: m.phasing.clone().map(Box::new),
                after: after.map(Box::new),
            }],
            None,
            None,
        ))
    }

    pub fn set_probabilistic(
        m: &Model,
        after: Option<Probabilistic>,
        label: Key,
        args: &[String],
    ) -> Option<Command> {
        if m.probabilistic == after {
            return None;
        }
        Some(Command::batch(
            label,
            args,
            vec![Edit::Probabilistic {
                before: m.probabilistic.clone().map(Box::new),
                after: after.map(Box::new),
            }],
            None,
            None,
        ))
    }

    pub fn set_yield_design(
        m: &Model,
        after: Option<YieldDesign>,
        label: Key,
        args: &[String],
    ) -> Option<Command> {
        if m.yield_design == after {
            return None;
        }
        Some(Command::batch(
            label,
            args,
            vec![Edit::YieldDesign {
                before: m.yield_design.clone().map(Box::new),
                after: after.map(Box::new),
            }],
            None,
            None,
        ))
    }

    pub fn set_pore_grids(
        m: &Model,
        after: Vec<PoreGrid>,
        label: Key,
        args: &[String],
    ) -> Option<Command> {
        if m.pore_grids == after {
            return None;
        }
        Some(Command::batch(
            label,
            args,
            vec![Edit::PoreGrids {
                before: m.pore_grids.clone(),
                after,
            }],
            None,
            None,
        ))
    }

    pub fn set_model(m: &Model, after: Model, label: Key, args: &[String]) -> Option<Command> {
        if *m == after {
            return None;
        }
        Some(Command::batch(
            label,
            args,
            vec![Edit::Whole {
                before: Box::new(m.clone()),
                after: Box::new(after),
            }],
            None,
            None,
        ))
    }

    pub fn replace_model(m: &Model, after: Model) -> Command {
        Command::new(
            Key::CmdReplaceModel,
            Vec::new(),
            vec![Edit::Whole {
                before: Box::new(m.clone()),
                after: Box::new(after),
            }],
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Arg {
    Text(String),
    Family(Family),
}

fn family_word(f: Family) -> Arg {
    Arg::Family(f)
}

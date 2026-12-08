use slope::{Model, ProjectReport, ProjectSection, Report};

use super::format::parse_number;
use super::format::Unit;
use super::i18n::{tr, trf, Key, Lang};
use super::project::{FileKind, Project, State, StudyEdit};
use super::results_view::{Table, Value};
use super::tables::{format_plain, CellError, NOT_APPLICABLE};
use super::view::method_name;

pub fn section_name(s: &ProjectSection, lang: Lang) -> String {
    if s.name.trim().is_empty() {
        trf(lang, Key::SectionDefaultName, &[&s.id.to_string()])
    } else {
        s.name.clone()
    }
}

pub fn result_label(s: &slope::SectionResult, lang: Lang) -> String {
    let word = trf(lang, Key::SectionWord, &[&s.section.to_string()]);
    if s.name.trim().is_empty() {
        word
    } else {
        format!("{word} « {} »", s.name)
    }
}

pub fn section_label(p: &Project, lang: Lang) -> String {
    match p.section() {
        Some(s) if p.is_project() => {
            let word = trf(lang, Key::SectionWord, &[&s.id.to_string()]);
            format!("{word} « {} »", section_name(s, lang))
        }
        _ => p.model().title.clone(),
    }
}

pub fn next_id(p: &Project) -> u32 {
    p.study().sections.iter().map(|s| s.id).max().unwrap_or(0) + 1
}

fn edit(label: Key, args: Vec<String>, after: State, focus: Option<u32>) -> StudyEdit {
    StudyEdit {
        label,
        args,
        after,
        focus,
    }
}

pub fn duplicate(p: &Project, lang: Lang) -> Option<StudyEdit> {
    let cur = p.section()?;
    let id = next_id(p);
    let mut after = p.state().clone();
    let name = trf(lang, Key::SectionCopyName, &[&section_name(cur, lang)]);
    let s = ProjectSection {
        id,
        name: name.clone(),
        station: None,
        model: cur.model.clone(),
    };
    after.study.sections.insert(p.current() + 1, s);
    if let Some(t) = p.setting_3d() {
        after.set_setting(id, Some(t.clone()));
    }
    Some(edit(Key::CmdSectionAdd, vec![name], after, Some(id)))
}

pub fn import(p: &Project, text: &str, file_stem: &str) -> Result<StudyEdit, String> {
    let (state, kind) = super::project::parse_document(text)?;
    let mut after = p.state().clone();
    let mut first = None;
    let mut names = Vec::new();
    for s in &state.study.sections {
        let id = after.study.sections.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let model = state.study.section_model(s.id).unwrap_or_default();
        let name = if kind == FileKind::Project && !s.name.trim().is_empty() {
            s.name.clone()
        } else {
            file_stem.to_string()
        };
        names.push(name.clone());
        after.study.sections.push(ProjectSection {
            id,
            name,
            station: s.station,
            model,
        });
        if let Some(t) = state.setting(s.id) {
            after.set_setting(id, Some(t.clone()));
        }
        first.get_or_insert(id);
    }
    if first.is_none() {
        return Err(String::new());
    }
    Ok(edit(
        Key::CmdSectionImport,
        vec![names.join(", ")],
        after,
        first,
    ))
}

fn section_index(p: &Project, i: usize) -> Option<&ProjectSection> {
    p.study().sections.get(i)
}

pub fn rename(p: &Project, i: usize, name: &str) -> Option<StudyEdit> {
    let s = section_index(p, i)?;
    let name = name.trim();
    if s.name == name {
        return None;
    }
    let mut after = p.state().clone();
    after.study.sections[i].name = name.to_string();
    Some(edit(
        Key::CmdSectionRename,
        vec![s.id.to_string()],
        after,
        None,
    ))
}

pub fn station_text(s: &ProjectSection, lang: Lang) -> String {
    s.station
        .map_or_else(|| NOT_APPLICABLE.to_string(), |v| format_plain(v, lang))
}

pub fn set_station(p: &Project, i: usize, text: &str) -> Result<Option<StudyEdit>, CellError> {
    let Some(s) = section_index(p, i) else {
        return Ok(None);
    };
    let t = text.trim();
    let v = if t.is_empty() || t == NOT_APPLICABLE {
        None
    } else {
        let v = parse_number(t).ok_or_else(|| CellError::NotANumber(t.to_string()))?;
        Some(Unit::Length.from_display(v))
    };
    if v == s.station {
        return Ok(None);
    }
    let mut after = p.state().clone();
    after.study.sections[i].station = v;
    Ok(Some(edit(
        Key::CmdSectionStation,
        vec![s.id.to_string()],
        after,
        None,
    )))
}

pub fn delete(p: &Project, i: usize) -> Option<StudyEdit> {
    let s = section_index(p, i)?;
    let mut after = p.state().clone();
    after.study.sections.remove(i);
    after.set_setting(s.id, None);
    let n = after.study.sections.len();
    let focus = (n > 0).then(|| after.study.sections[i.min(n - 1)].id);
    Some(edit(
        Key::CmdSectionDelete,
        vec![s.id.to_string()],
        after,
        focus,
    ))
}

pub fn move_section(p: &Project, i: usize, up: bool) -> Option<StudyEdit> {
    let n = p.study().sections.len();
    let j = if up { i.checked_sub(1)? } else { i + 1 };
    if j >= n || i >= n {
        return None;
    }
    let id = p.study().sections[i].id;
    let mut after = p.state().clone();
    after.study.sections.swap(i, j);
    Some(edit(
        Key::CmdSectionMove,
        vec![id.to_string()],
        after,
        Some(id),
    ))
}

pub fn set_title(p: &Project, title: &str) -> Option<StudyEdit> {
    let title = title.trim();
    if p.study().title == title {
        return None;
    }
    let mut after = p.state().clone();
    after.study.title = title.to_string();
    Some(edit(Key::CmdStudyTitle, Vec::new(), after, None))
}

pub fn share_soils(p: &Project) -> Option<StudyEdit> {
    let cur = p.section()?;
    if cur.model.soils.is_empty() {
        return None;
    }
    let mut after = p.state().clone();
    for soil in &cur.model.soils {
        if !after.study.soils.iter().any(|s| s.id == soil.id) {
            after.study.soils.push(soil.clone());
        }
        let shared = after
            .study
            .soils
            .iter()
            .find(|s| s.id == soil.id)
            .cloned()
            .expect("pushed above");
        for s in &mut after.study.sections {
            s.model.soils.retain(|x| *x != shared);
        }
    }
    after.study.soils.sort_by_key(|s| s.id);
    Some(edit(
        Key::CmdShareSoils,
        vec![cur.model.soils.len().to_string()],
        after,
        None,
    ))
}

pub fn is_shared(p: &Project, id: u32) -> bool {
    p.study().soils.iter().any(|s| s.id == id)
        && p.section().is_some_and(|s| s.model.soil(id).is_none())
}

pub fn min_fs(r: &Report) -> Option<f64> {
    r.situations
        .iter()
        .flat_map(|s| s.methods.iter())
        .filter_map(|m| m.fs)
        .reduce(f64::min)
}

#[derive(Clone, Debug, PartialEq)]
pub struct SectionRow {
    pub id: u32,
    pub name: String,
    pub station: String,

    pub content: String,

    pub three_d: bool,

    pub fs: String,
    pub current: bool,
}

pub fn section_rows(p: &Project, lang: Lang) -> Vec<SectionRow> {
    p.study()
        .sections
        .iter()
        .enumerate()
        .map(|(i, s)| SectionRow {
            id: s.id,
            name: section_name(s, lang),
            station: station_text(s, lang),
            content: trf(
                lang,
                Key::SectionContent,
                &[
                    &s.model.regions.len().to_string(),
                    &s.model.situations.len().to_string(),
                ],
            ),
            three_d: p.state().setting(s.id).is_some(),
            fs: p
                .results_of(s.id)
                .and_then(|r| min_fs(r))
                .map_or_else(|| NOT_APPLICABLE.to_string(), |v| fs_text(v, lang)),
            current: i == p.current(),
        })
        .collect()
}

fn fs_text(v: f64, lang: Lang) -> String {
    super::format::format_number(v, lang)
}

pub fn note_blocks(s: &super::note::SectionsNote, lang: Lang) -> Vec<super::note::Block> {
    use super::note::{note_table, Block, NoteCell, NoteTable};
    let mut out = vec![
        Block::Heading(tr(lang, Key::NoteSections).into()),
        Block::Para(trf(
            lang,
            Key::NoteSectionsIntro,
            &[s.title, &s.rows.len().to_string()],
        )),
    ];
    let headers = [
        Key::ColId,
        Key::ColName,
        Key::ColStation,
        Key::ColContent,
        Key::Col3d,
        Key::ColFsMin,
    ]
    .iter()
    .map(|k| tr(lang, *k).to_string())
    .collect();
    let rows = s
        .rows
        .iter()
        .map(|r| {
            vec![
                NoteCell::num(r.id.to_string()),
                NoteCell::text(r.name.clone()),
                NoteCell::num(r.station.clone()),
                NoteCell::text(r.content.clone()),
                NoteCell::text(if r.three_d { tr(lang, Key::Col3d) } else { "" }),
                NoteCell::num(r.fs.clone()),
            ]
        })
        .collect();
    out.push(Block::Table(NoteTable { headers, rows }));
    out.push(Block::SubHeading(tr(lang, Key::NoteGoverning).into()));
    match s.report {
        Some(r) => out.push(Block::Table(note_table(&governing_table(r, lang), lang))),
        None => out.push(Block::Para(tr(lang, Key::SectionsNoReport).into())),
    }
    out
}

pub fn governing_table(r: &ProjectReport, lang: Lang) -> Table {
    let headers = [
        Key::ColSituation,
        Key::ColMethod,
        Key::ColFsMin,
        Key::ColFsRequired,
        Key::ColRatio,
        Key::ColSection,
        Key::ColSections,
    ]
    .iter()
    .map(|k| tr(lang, *k).to_string())
    .collect();
    let rows = r
        .governing
        .iter()
        .map(|g| {
            let section = match (g.section, &g.section_name) {
                (Some(id), Some(n)) if !n.trim().is_empty() => format!("{id} — {n}"),
                (Some(id), _) => trf(lang, Key::SectionDefaultName, &[&id.to_string()]),
                _ => String::new(),
            };
            let counts = if g.n_without > 0 {
                trf(
                    lang,
                    Key::SectionsWithout,
                    &[&g.n_sections.to_string(), &g.n_without.to_string()],
                )
            } else {
                g.n_sections.to_string()
            };
            vec![
                Value::Text(format!("{} — {}", g.situation, g.name)),
                Value::Text(method_name(g.method, lang).into()),
                g.fs.map_or(Value::Empty, Value::Num),
                Value::Num(g.required),
                g.ratio().map_or(Value::Empty, Value::Num),
                if section.is_empty() {
                    Value::Empty
                } else {
                    Value::Text(section)
                },
                Value::Text(counts),
            ]
        })
        .collect();
    Table { headers, rows }
}

pub fn governing_lines(r: &ProjectReport, lang: Lang) -> Vec<String> {
    r.governing
        .iter()
        .map(|g| match (g.fs, g.section) {
            (Some(fs), Some(id)) => trf(
                lang,
                Key::JournalGoverning,
                &[
                    &format!("{} — {}", g.situation, g.name),
                    method_name(g.method, lang),
                    &fs_text(fs, lang),
                    &match &g.section_name {
                        Some(n) if !n.trim().is_empty() => format!("{id} « {n} »"),
                        _ => id.to_string(),
                    },
                    &fs_text(fs / g.required, lang),
                ],
            ),
            _ => trf(
                lang,
                Key::JournalGoverningNone,
                &[
                    &format!("{} — {}", g.situation, g.name),
                    method_name(g.method, lang),
                ],
            ),
        })
        .collect()
}

pub fn section_model(p: &Project, i: usize) -> Option<Model> {
    let s = p.study().sections.get(i)?;
    p.study().section_model(s.id)
}

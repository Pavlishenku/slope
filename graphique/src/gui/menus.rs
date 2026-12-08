use eframe::egui::{self, containers::menu::MenuConfig, Align2, Atom, Button, RichText, Ui, Vec2};

use crate::core::edit::BarKind;
use crate::core::examples::EXAMPLES;
use crate::core::i18n::{tr, trf, Key, Lang};
use crate::core::palette_commands::Action;
use crate::core::prefs::Look;
use crate::core::project::{Project, RecentFiles};
use crate::core::view::{method_name, situation_label};

use super::fields::choice;
use super::state::{Msg, Tool, UiState};
use super::theme::{self, MUTED, TEXT_SOFT};
use super::widgets::tool_button;

fn item(
    ui: &mut Ui,
    cx: &MenuContext,
    a: Action,
    enabled: bool,
    checked: Option<bool>,
    label: Option<String>,
    out: &mut Vec<Msg>,
) {
    let lang = cx.st.lang;
    let text = label.unwrap_or_else(|| a.label(lang));
    let mut b = match (checked, cx.st.look) {
        (Some(on), Look::Sharp) => {
            let mark = Atom::paint(Vec2::new(12.0, theme::FONT_PX), move |ui, args| {
                if on {
                    ui.painter().text(
                        args.rect.left_center(),
                        Align2::LEFT_CENTER,
                        "✓",
                        theme::font(),
                        args.fallback_text_color,
                    );
                }
            });
            Button::new((mark, text))
        }
        (Some(true), Look::Pixel) => Button::new(format!("✓ {text}")),
        (Some(false), Look::Pixel) => Button::new(format!("  {text}")),
        (None, _) => Button::new(text),
    };
    if let Some(s) = a.shortcut() {
        b = b.shortcut_text(RichText::new(s).color(MUTED));
    }
    if ui.add_enabled(enabled, b).clicked() {
        out.push(Msg::Action(a));
    }
}

pub struct MenuContext<'a> {
    pub project: &'a Project,
    pub st: &'a UiState,
    pub recent: &'a RecentFiles,
    pub busy: bool,
}

pub fn menu_bar(ui: &mut Ui, cx: &MenuContext, out: &mut Vec<Msg>) {
    let lang = cx.st.lang;
    let p = cx.project;
    let open = p.is_open();
    let has_results = p.results().is_some();
    egui::MenuBar::new()
        .style(theme::menu_bar_style)
        .config(MenuConfig::new().style(theme::menu_style))
        .ui(ui, |ui| {
            ui.menu_button(tr(lang, Key::MenuFile), |ui| {
                item(ui, cx, Action::New, true, None, None, out);
                item(ui, cx, Action::Open, true, None, None, out);
                ui.menu_button(tr(lang, Key::MenuRecent), |ui| {
                    if cx.recent.0.is_empty() {
                        ui.add_enabled(false, Button::new(tr(lang, Key::MenuNoRecent)));
                    }
                    for path in &cx.recent.0 {
                        if ui.button(path.display().to_string()).clicked() {
                            out.push(Msg::OpenRecent(path.clone()));
                        }
                    }
                });
                ui.menu_button(tr(lang, Key::MenuExamples), |ui| {
                    for n in 1..=EXAMPLES {
                        let name = crate::core::examples::example_title(n)
                            .map(|t| format!("{n} — {t}"))
                            .unwrap_or_default();
                        item(ui, cx, Action::Example(n), true, None, Some(name), out);
                    }
                });
                item(ui, cx, Action::ImportDxf, open, None, None, out);
                item(ui, cx, Action::ImportSection, open, None, None, out);
                ui.separator();
                item(ui, cx, Action::Save, open, None, None, out);
                item(ui, cx, Action::SaveAs, open, None, None, out);
                ui.menu_button(tr(lang, Key::MenuExport), |ui| {
                    item(ui, cx, Action::ExportPng, open, None, None, out);
                    item(ui, cx, Action::ExportCsv, has_results, None, None, out);
                    let has_proba = cx.project.probabilistic().is_some();
                    item(ui, cx, Action::ExportProbaCsv, has_proba, None, None, out);
                    ui.separator();
                    item(ui, cx, Action::ExportSvg, open, None, None, out);
                    item(ui, cx, Action::ExportDxf, open, None, None, out);
                    ui.separator();
                    item(ui, cx, Action::ExportNoteHtml, open, None, None, out);
                    item(ui, cx, Action::ExportNotePdf, open, None, None, out);
                });
                ui.separator();
                item(ui, cx, Action::Quit, true, None, None, out);
            });
            ui.menu_button(tr(lang, Key::MenuEdit), |ui| {
                let undo = p.undo_label(lang).map(|l| trf(lang, Key::UndoWith, &[&l]));
                item(ui, cx, Action::Undo, p.can_undo(), None, undo, out);
                let redo = p.redo_label(lang).map(|l| trf(lang, Key::RedoWith, &[&l]));
                item(ui, cx, Action::Redo, p.can_redo(), None, redo, out);
                ui.separator();
                item(ui, cx, Action::Palette, true, None, None, out);
                item(ui, cx, Action::Preferences, true, None, None, out);
                item(
                    ui,
                    cx,
                    Action::Delete,
                    open && !cx.st.selection.is_empty(),
                    None,
                    None,
                    out,
                );
            });
            ui.menu_button(tr(lang, Key::MenuModel), |ui| {
                for a in [
                    Action::AddPoint,
                    Action::AddSoil,
                    Action::AddRegion,
                    Action::AddWaterLine,
                    Action::AddReinforcement,
                    Action::AddSituation,
                ] {
                    item(ui, cx, a, open, None, None, out);
                }
            });
            ui.menu_button(tr(lang, Key::MenuCalc), |ui| {
                item(ui, cx, Action::Run, open && !cx.busy, None, None, out);
                let m = cx.project.model();
                let staged = open && !cx.busy && m.phasing.is_some();
                item(ui, cx, Action::RunStaged, staged, None, None, out);
                let proba = open && !cx.busy && m.probabilistic.is_some();
                item(ui, cx, Action::RunProbabilistic, proba, None, None, out);
                let sections = open && !cx.busy && cx.project.is_project();
                item(ui, cx, Action::RunSections, sections, None, None, out);
                let three_d = open && !cx.busy && cx.project.setting_3d().is_some();
                item(ui, cx, Action::Run3d, three_d, None, None, out);
                let yd = open && !cx.busy && m.yield_design.is_some();
                item(ui, cx, Action::RunYield, yd, None, None, out);
                item(ui, cx, Action::Cancel, cx.busy, None, None, out);
                ui.separator();
                item(ui, cx, Action::Diagnose, open, None, None, out);
            });
            ui.menu_button(tr(lang, Key::MenuView), |ui| {
                let st = cx.st;
                item(ui, cx, Action::Fit, open, None, None, out);
                ui.separator();
                item(
                    ui,
                    cx,
                    Action::ToggleFsMap,
                    true,
                    Some(st.show_map),
                    None,
                    out,
                );
                item(
                    ui,
                    cx,
                    Action::ToggleSlices,
                    true,
                    Some(st.show_slices),
                    None,
                    out,
                );
                item(
                    ui,
                    cx,
                    Action::ToggleTrials,
                    true,
                    Some(st.show_trials),
                    None,
                    out,
                );
                ui.separator();
                let sharp = st.look == Look::Sharp;
                item(ui, cx, Action::ToggleSharp, true, Some(sharp), None, out);
                ui.add_enabled_ui(!sharp, |ui| {
                    ui.menu_button(tr(lang, Key::MenuPixel), |ui| {
                        for n in 1..=4u8 {
                            let on = st.pixel == i32::from(n);
                            item(ui, cx, Action::Pixel(n), true, Some(on), None, out);
                        }
                    });
                });
                ui.menu_button(tr(lang, Key::MenuUiScale), |ui| {
                    for n in 1..=2u8 {
                        item(
                            ui,
                            cx,
                            Action::UiScale(n),
                            true,
                            Some(st.scale == n),
                            None,
                            out,
                        );
                    }
                });
                ui.menu_button(tr(lang, Key::MenuLang), |ui| {
                    item(
                        ui,
                        cx,
                        Action::LangFr,
                        true,
                        Some(lang == Lang::Fr),
                        None,
                        out,
                    );
                    item(
                        ui,
                        cx,
                        Action::LangEn,
                        true,
                        Some(lang == Lang::En),
                        None,
                        out,
                    );
                });
            });
            ui.menu_button(tr(lang, Key::MenuHelp), |ui| {
                item(ui, cx, Action::About, true, None, None, out);
                item(ui, cx, Action::Licenses, true, None, None, out);
            });
        });
}

pub fn tool_bar(ui: &mut Ui, p: &Project, st: &mut UiState, out: &mut Vec<Msg>) {
    let lang = st.lang;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for t in Tool::ALL {
            let tip = format!("{} ({})", tr(lang, t.hint()), t.key());
            if tool_button(ui, st.tool == t, tr(lang, t.label()))
                .on_hover_text(tip)
                .clicked()
            {
                out.push(Msg::Action(Action::Tool(t)));
            }
        }
        let m = p.model();
        match st.tool {
            Tool::Region => {
                ui.add_space(4.0);
                ui.label(RichText::new(tr(lang, Key::ToolbarSoil)).color(TEXT_SOFT));
                let names: Vec<String> = m
                    .soils
                    .iter()
                    .map(|s| format!("{} — {}", s.id, s.name))
                    .collect();
                let cur = st
                    .draw_soil_id(p)
                    .and_then(|id| m.soils.iter().position(|s| s.id == id))
                    .and_then(|i| names.get(i).cloned())
                    .unwrap_or_default();
                if let Some(v) = choice(ui, "tb_soil", &cur, &names, 150.0) {
                    if let Some(i) = names.iter().position(|n| *n == v) {
                        st.draw_soil = Some(m.soils[i].id);
                    }
                }
            }
            Tool::Reinforcement => {
                ui.add_space(4.0);
                ui.label(RichText::new(tr(lang, Key::ToolbarKind)).color(TEXT_SOFT));
                let names: Vec<String> = BarKind::ALL
                    .iter()
                    .map(|k| tr(lang, k.label()).to_string())
                    .collect();
                let cur = tr(lang, st.bar_kind.label()).to_string();
                if let Some(v) = choice(ui, "tb_bar", &cur, &names, 130.0) {
                    if let Some(i) = names.iter().position(|n| *n == v) {
                        st.bar_kind = BarKind::ALL[i];
                        st.draft = super::state::Draft::None;
                    }
                }
            }
            _ => {}
        }
        ui.add_space(8.0);
        separator(ui);
        ui.add_space(4.0);
        ui.label(RichText::new(tr(lang, Key::ToolbarSituation)).color(TEXT_SOFT));
        let names: Vec<String> = m
            .situations
            .iter()
            .map(|s| format!("{} — {}", s.id, situation_label(s, lang)))
            .collect();
        let cur = st
            .situation_id(p)
            .and_then(|id| m.situations.iter().position(|s| s.id == id))
            .and_then(|i| names.get(i).cloned())
            .unwrap_or_default();
        if let Some(v) = choice(ui, "tb_situation", &cur, &names, 190.0) {
            if let Some(i) = names.iter().position(|n| *n == v) {
                st.situation = Some(m.situations[i].id);
                st.stage = None;
            }
        }
        if m.phasing.is_some() {
            ui.add_space(8.0);
            ui.label(RichText::new(tr(lang, Key::ToolStage)).color(TEXT_SOFT));
            let opts = crate::core::phasing::stage_choices(m);
            let cur = crate::core::phasing::stage_choice(m, st.stage_id(p));
            if let Some(v) = choice(ui, "tb_stage", &cur, &opts, 150.0) {
                st.stage = crate::core::phasing::stage_of_choice(m, &v);
            }
        }
        ui.add_space(8.0);
        separator(ui);
        ui.add_space(4.0);
        let methods: Vec<&str> = m
            .calculation
            .methods
            .iter()
            .map(|x| method_name(*x, lang))
            .collect();
        ui.label(
            RichText::new(trf(lang, Key::ToolbarMethods, &[&methods.join(", ")])).color(TEXT_SOFT),
        );
    });
}

fn separator(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(2.0, 22.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, theme::BORDER);
}

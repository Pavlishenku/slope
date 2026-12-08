use eframe::egui::{
    self, Color32, ColorImage, Pos2, Rect, Sense, TextureHandle, TextureOptions, Ui, Vec2,
};

use crate::core::commands::Command;
use crate::core::display::DisplayList;
use crate::core::edit::{
    bar_command, bar_geometry, bar_label, bar_preview, geosynthetic_command, insert_water_vertex,
    line_load_command, move_reinforcement, move_water_vertex, overlay, pick_handle, pick_load,
    pile_command, region_click, region_command, strip_load_command, water_click, water_command,
    BarKind, EditError, Handle, Overlay, RegionStep,
};
use crate::core::entity::{view_selection, Target};
use crate::core::palette::BG_BOTTOM;
use crate::core::pick::{pick, snap as round_to, SNAP_STEP};
use crate::core::prefs::Look;
use crate::core::project::Project;
use crate::core::raster::Canvas;
use crate::core::snap::{grid_step, snap, Snap};
use crate::core::view::{
    ground_surface, into_slope, pan_for_zoom_at, section_list, situation_water_lines, Entity,
    Scene, ViewOptions,
};
use crate::core::welcome::welcome_list;

use super::state::{Draft, Msg, RightTab, Tool, UiState, ViewMode};
use super::theme::c;
use super::vector::{self, SHARP_UNIT};

#[derive(Clone, PartialEq)]
struct ViewKey {
    rev: (u64, u64),

    mode: ViewMode,
    camera: (u64, u64),
    colouring: crate::core::view3d::Colouring,
    report_3d: usize,
    yield_report: usize,
    open: bool,
    results: usize,
    method: Option<slope::Method>,
    opts: ViewOptions,
    look: Look,
    w: i32,
    h: i32,
    overlay: Option<Overlay>,

    stage: Option<u32>,
    staged: usize,
}

#[derive(Default)]
pub struct ViewCache {
    tex: Option<TextureHandle>,
    key: Option<ViewKey>,
    scene: Option<Scene>,
    list: Option<DisplayList>,

    rect: Option<Rect>,

    drag: Option<Gesture>,

    cursor: Option<Snap>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Gesture {
    Handle(Handle, bool),

    Sweep((f64, f64)),
}

impl ViewCache {
    pub fn list(&self) -> Option<&DisplayList> {
        self.list.as_ref()
    }

    pub fn canvas(&self) -> Option<Canvas> {
        self.list.as_ref().map(DisplayList::render)
    }

    pub fn rect(&self) -> Option<Rect> {
        self.rect
    }
}

pub fn view_options(p: &Project, st: &UiState) -> ViewOptions {
    ViewOptions {
        lang: st.lang,
        situation: st.situation_id(p),
        selection: {
            let mut v = view_selection(p.model(), &st.selection);
            v.extend(st.load.map(Entity::Load));
            v
        },
        show_grid: true,
        show_fs_map: st.show_map,
        show_trials: st.show_trials,
        show_slices: st.show_slices,
        zoom: st.zoom,
        pan: st.pan,
        crack_water: match (p.results(), st.situation_id(p), st.method_result(p)) {
            (Some(r), Some(s), Some(mr)) => crate::core::crack::crack_water(r, s, mr.method),
            _ => None,
        },
        ghosts: Vec::new(),

        pore_grid: (st.bottom_tab == super::state::BottomTab::Grids)
            .then(|| p.model().pore_grids.get(st.grid_edit).map(|g| g.id))
            .flatten(),
        grid_fill: st.grid_fill,
        traces: {
            let lang = st.lang;
            let mut v = Vec::new();
            v.extend(crate::core::situation_form::newmark_trace(
                p.model(),
                st.situation_id(p),
                lang,
            ));

            if st.right_tab == RightTab::Yield {
                if let Some(c) = st.yield_critical(p) {
                    v.extend(crate::core::yield_form::traces(c, lang));
                }
            }

            if st.right_tab == RightTab::ThreeD {
                if let Some(t) = p.setting_3d() {
                    v.push(crate::core::view3d::section_trace(
                        t,
                        st.method_result_3d(p),
                        lang,
                    ));
                }
            }
            v
        },
    }
}

pub fn view_mode(p: &Project, st: &UiState) -> ViewMode {
    if p.is_open() && p.setting_3d().is_some() {
        st.view_mode
    } else {
        ViewMode::Section
    }
}

fn to_image(cv: &Canvas) -> ColorImage {
    let bytes: Vec<u8> = cv.pixels().iter().flatten().copied().collect();
    ColorImage::from_rgba_unmultiplied([cv.width() as usize, cv.height() as usize], &bytes)
}

pub fn show(ui: &mut Ui, p: &Project, st: &mut UiState, cache: &mut ViewCache, out: &mut Vec<Msg>) {
    let rect = ui.available_rect_before_wrap();
    let resp = ui.allocate_rect(rect, Sense::click_and_drag());
    let ppp = ui.ctx().pixels_per_point();
    let sharp = st.look == Look::Sharp;

    let unit = if sharp {
        SHARP_UNIT
    } else {
        st.pixel.clamp(1, 4) as f32 / ppp
    };

    let origin = Pos2::new(
        (rect.min.x * ppp).ceil() / ppp,
        (rect.min.y * ppp).ceil() / ppp,
    );
    let art_extent = |len: f32| -> i32 {
        let n = len / unit;
        (if sharp { n.ceil() } else { n.floor() } as i32).max(16)
    };
    let w = art_extent(rect.max.x - origin.x);
    let h = art_extent(rect.max.y - origin.y);
    let stage = st.stage_id(p);
    let result = match stage {
        Some(_) => st.stage_method_result(p),
        None => st.method_result(p),
    };
    let mode = view_mode(p, st);
    let key = ViewKey {
        rev: p.stamp(),
        mode,
        camera: if mode == ViewMode::Axonometric {
            (st.camera.azimuth.to_bits(), st.camera.elevation.to_bits())
        } else {
            (0, 0)
        },
        colouring: st.colouring,
        report_3d: p
            .report_3d()
            .map_or(0, |r| std::sync::Arc::as_ptr(r) as usize),
        yield_report: p
            .yield_report()
            .map_or(0, |r| std::sync::Arc::as_ptr(r) as usize),
        open: p.is_open(),
        results: p
            .results()
            .map_or(0, |r| std::sync::Arc::as_ptr(r) as usize),
        method: result.map(|r| r.method),
        opts: view_options(p, st),
        look: st.look,
        w,
        h,
        overlay: if stage.is_some() {
            None
        } else {
            tool_overlay(p, st, cache.cursor)
        },
        stage,
        staged: p.staged().map_or(0, |r| std::sync::Arc::as_ptr(r) as usize),
    };
    if cache.key.as_ref() != Some(&key) || (!sharp && cache.tex.is_none()) {
        let stage_view =
            stage.and_then(|id| crate::core::phasing::stage_view(p.model(), id, st.lang));
        let three_d = p.setting_3d().filter(|_| mode != ViewMode::Section);
        let (list, scene) = if let Some(t) = three_d {
            let r = st.method_result_3d(p);
            let l = if mode == ViewMode::Plan {
                crate::core::view3d::plan_list((w, h), p.model(), t, r, st.colouring, st.lang)
            } else {
                crate::core::view3d::axonometric_list(
                    (w, h),
                    p.model(),
                    t,
                    r,
                    &st.camera,
                    st.colouring,
                    st.lang,
                )
            };
            (l, None)
        } else if let (Some(sv), Some(id)) = (stage_view, stage) {
            let opts = ViewOptions {
                situation: Some(id),
                ghosts: sv.ghosts,
                crack_water: None,
                ..key.opts.clone()
            };
            let (l, s) = section_list(w, h, &sv.model, result, &opts);
            (l, Some(s))
        } else if p.is_open() {
            let (mut l, s) = section_list(w, h, p.model(), result, &key.opts);
            if let Some(o) = &key.overlay {
                overlay(&mut l, &s.transform, o);
            }
            (l, Some(s))
        } else {
            (welcome_list(w, h, st.lang), None)
        };
        if sharp {
            cache.tex = None;
        } else {
            let img = to_image(&list.render());
            match &mut cache.tex {
                Some(t) => t.set(img, TextureOptions::NEAREST),
                None => {
                    cache.tex = Some(
                        ui.ctx()
                            .load_texture("section", img, TextureOptions::NEAREST),
                    )
                }
            }
        }
        cache.scene = scene;
        cache.list = Some(list);
        cache.key = Some(key);
    }
    cache.rect = Some(rect);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, c(BG_BOTTOM));
    if sharp {
        if let Some(list) = &cache.list {
            vector::paint(&painter, list, origin, unit);
        }
    } else if let Some(t) = &cache.tex {
        let size = Vec2::new(w as f32 * unit, h as f32 * unit);
        painter.image(
            t.id(),
            Rect::from_min_size(origin, size),
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    if !p.is_open() {
        st.hover = None;
        return;
    }
    if mode != ViewMode::Section {
        st.hover = None;
        if mode == ViewMode::Axonometric && resp.dragged_by(egui::PointerButton::Primary) {
            let d = resp.drag_delta();
            st.camera = st
                .camera
                .dragged(f64::from(d.x / unit), f64::from(d.y / unit));
        }
        return;
    }
    let Some(scene) = cache.scene.clone() else {
        return;
    };
    let to_art = |pos: Pos2| -> (f64, f64) {
        (
            f64::from((pos.x - origin.x) / unit),
            f64::from((pos.y - origin.y) / unit),
        )
    };
    if let Some(pts) = st.scripted.take() {
        play_script(p, st, &scene, &pts);
    }
    let hover = resp.hover_pos();

    let hover_art = st
        .script_cursor
        .map(|(x, z)| scene.transform.to_art(x, z))
        .or_else(|| hover.map(&to_art));
    st.hover = hover_art.map(|a| scene.transform.to_world(a.0, a.1));
    cache.cursor = match (st.tool, hover_art) {
        (Tool::Select, _) | (_, None) => None,
        (_, Some(a)) => {
            let draft = match &st.draft {
                Draft::Region(_) => st.draft.points(),
                _ => Vec::new(),
            };
            let t = &scene.transform;
            Some(snap(p.model(), t, a, &draft, grid_step(t.scale)))
        }
    };
    if let Some(s) = cache.cursor {
        st.hover = Some(s.at());
    }

    if let Some(pos) = hover {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            let z0 = st.zoom;
            let z1 = (z0 * (f64::from(scroll) * 0.002).exp()).clamp(0.2, 40.0);
            st.pan = pan_for_zoom_at(w, h, to_art(pos), z0, z1, st.pan);
            st.zoom = z1;
        }
    }

    if resp.dragged_by(egui::PointerButton::Secondary)
        || resp.dragged_by(egui::PointerButton::Middle)
    {
        let d = resp.drag_delta();
        st.pan.0 += f64::from(d.x / unit);
        st.pan.1 += f64::from(d.y / unit);
    }
    if stage.is_some() {
        return;
    }
    interact(ui, &resp, p, st, cache, &scene, to_art, out);
}

fn play_script(p: &Project, st: &mut UiState, scene: &Scene, pts: &[(f64, f64)]) {
    let t = &scene.transform;
    let grid = grid_step(t.scale);
    let (clicks, cursor) = pts.split_at(pts.len().saturating_sub(1));
    for &(x, z) in clicks {
        let draft = match &st.draft {
            Draft::Region(_) => st.draft.points(),
            _ => Vec::new(),
        };
        let s = snap(p.model(), t, t.to_art(x, z), &draft, grid);
        match st.tool {
            Tool::Region => {
                if !matches!(st.draft, Draft::Region(_)) {
                    st.draft = Draft::Region(Vec::new());
                }
                if let Draft::Region(v) = &mut st.draft {
                    let _ = region_click(v, s);
                }
            }
            Tool::Water => {
                if !matches!(st.draft, Draft::Water(_)) {
                    st.draft = Draft::Water(Vec::new());
                }
                if let Draft::Water(v) = &mut st.draft {
                    let _ = water_click(v, s.x, s.z);
                }
            }
            Tool::Reinforcement => st.draft = Draft::Bar(s.at()),
            _ => {}
        }
    }
    st.script_cursor = cursor.first().copied();
}

fn tool_overlay(p: &Project, st: &UiState, cursor: Option<Snap>) -> Option<Overlay> {
    if st.tool == Tool::Select || !p.is_open() {
        return None;
    }
    let mut o = Overlay {
        snap: cursor,
        path: st.draft.points(),
        closing: matches!(st.draft, Draft::Region(_)),
        label: None,
    };
    if let (Draft::Bar(head), Some(s)) = (&st.draft, cursor) {
        let side = into_slope(&ground_surface(p.model()));
        o.label = match bar_geometry(*head, s.at(), side) {
            Ok((a, l)) => Some(bar_label(a, l, st.lang)),
            Err(e) => Some(e.message(st.lang)),
        };
        if let Some(end) = bar_preview(p.model(), *head, s.at()) {
            o.path = vec![*head];
            o.snap = Some(Snap {
                x: end.0,
                z: end.1,
                ..s
            });
        }
    }
    Some(o)
}

#[allow(clippy::too_many_arguments)]
fn interact(
    ui: &mut Ui,
    resp: &egui::Response,
    p: &Project,
    st: &mut UiState,
    cache: &mut ViewCache,
    scene: &Scene,
    to_art: impl Fn(Pos2) -> (f64, f64),
    out: &mut Vec<Msg>,
) {
    let m = p.model();
    let t = &scene.transform;
    let lang = st.lang;
    let grid = grid_step(t.scale);
    let draft_pts = match &st.draft {
        Draft::Region(_) => st.draft.points(),
        _ => Vec::new(),
    };
    let snap_at = |a: (f64, f64)| snap(m, t, a, &draft_pts, grid);
    let sit = st.situation_id(p);
    let refuse = |e: EditError, out: &mut Vec<Msg>| out.push(Msg::DrawRefused(e.message(lang)));
    let primary_drag_start = resp.drag_started_by(egui::PointerButton::Primary);
    let press = ui.input(|i| i.pointer.press_origin()).map(&to_art);
    match st.tool {
        Tool::Select => {
            if primary_drag_start {
                let lines = shown_water_lines(p, st);
                if let Some(h) = press.and_then(|a| pick_handle(m, t, a, &lines)) {
                    cache.drag = Some(Gesture::Handle(h, false));
                    let target = match h {
                        Handle::Point(id) => Target::Point(id),
                        Handle::WaterVertex(id, _) => Target::WaterLine(id),
                        Handle::ReinforcementHead(id) => Target::Reinforcement(id),
                    };
                    if !st.is_selected(target) {
                        out.push(Msg::Select(vec![target], false));
                    }
                }
            }
            if let (Some(Gesture::Handle(h, moved)), Some(pos)) =
                (cache.drag, resp.interact_pointer_pos())
            {
                if resp.dragged_by(egui::PointerButton::Primary) {
                    let a = to_art(pos);
                    let (x, z) = t.to_world(a.0, a.1);
                    let (x, z) = (round_to(x, SNAP_STEP), round_to(z, SNAP_STEP));
                    let cmd = match h {
                        Handle::Point(id) => {
                            let same = m.point(id).is_some_and(|q| q.x == x && q.z == z);
                            (!same)
                                .then(|| Command::move_point(m, id, x, z))
                                .flatten()
                                .map(Ok)
                        }
                        Handle::WaterVertex(id, i) => move_water_vertex(m, id, i, x, z).transpose(),
                        Handle::ReinforcementHead(id) => {
                            move_reinforcement(m, id, (x, z)).transpose()
                        }
                    };
                    match cmd {
                        Some(Ok(c)) => {
                            out.push(Msg::Execute(c, moved));
                            cache.drag = Some(Gesture::Handle(h, true));
                        }
                        Some(Err(e)) => out.push(Msg::Status(e.message(lang))),
                        None => {}
                    }
                }
            }
            if resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let add = ui.input(|i| i.modifiers.command || i.modifiers.shift);
                    let a = to_art(pos);
                    match pick(m, t, a) {
                        Some(tg @ Target::Point(_)) => out.push(Msg::Select(vec![tg], add)),
                        picked => match pick_load(m, sit, t, a) {
                            Some(i) => out.push(Msg::SelectLoad(Some(i))),
                            None => match picked {
                                Some(tg) => out.push(Msg::Select(vec![tg], add)),
                                None if !add => out.push(Msg::Select(Vec::new(), false)),
                                None => {}
                            },
                        },
                    }
                }
            }
        }
        Tool::Point => {
            if resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let s = snap_at(to_art(pos));
                    if s.point.is_none() {
                        out.push(Msg::Execute(Command::add_point(m, s.x, s.z), false));
                    }
                }
            }
        }
        Tool::Region => {
            if resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let s = snap_at(to_art(pos));
                    let mut verts = match &st.draft {
                        Draft::Region(v) => v.clone(),
                        _ => Vec::new(),
                    };
                    match region_click(&mut verts, s) {
                        Ok(RegionStep::Added) => st.draft = Draft::Region(verts),
                        Ok(RegionStep::Closed) => {
                            match region_command(m, &verts, st.draw_soil_id(p)) {
                                Ok(c) => out.push(Msg::Execute(c, false)),
                                Err(e) => refuse(e, out),
                            }
                            st.draft = Draft::None;
                        }
                        Err(e) => refuse(e, out),
                    }
                }
            }
        }
        Tool::Water => {
            let finish = resp.double_clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter));
            if finish {
                if let Draft::Water(pts) = &st.draft {
                    match water_command(m, pts, lang) {
                        Ok(c) => out.push(Msg::Execute(c, false)),
                        Err(e) => refuse(e, out),
                    }
                    st.draft = Draft::None;
                }
            } else if resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let s = snap_at(to_art(pos));
                    let selected_line = match st.selection.as_slice() {
                        [Target::WaterLine(id)] => Some(*id),
                        _ => None,
                    };
                    match (&mut st.draft, selected_line) {
                        (Draft::None, Some(id)) => match insert_water_vertex(m, id, s.x, s.z) {
                            Ok(c) => out.push(Msg::Execute(c, false)),
                            Err(e) => refuse(e, out),
                        },
                        (Draft::Water(pts), _) => {
                            if let Err(e) = water_click(pts, s.x, s.z) {
                                refuse(e, out);
                            }
                        }
                        (d, _) => *d = Draft::Water(vec![s.at()]),
                    }
                }
            }
        }
        Tool::Load | Tool::Reinforcement
            if !(st.tool == Tool::Reinforcement && st.bar_kind.by_clicks()) =>
        {
            if primary_drag_start {
                if let Some(a) = press {
                    cache.drag = Some(Gesture::Sweep(snap_at(a).at()));
                }
            }
            let released = resp.drag_stopped() || resp.clicked();
            if released {
                let end = resp
                    .interact_pointer_pos()
                    .map(|pos| snap_at(to_art(pos)).at());
                let start = match cache.drag {
                    Some(Gesture::Sweep(a)) => Some(a),
                    _ => end,
                };
                if let (Some(a), Some(b)) = (start, end) {
                    let r = match st.tool {
                        Tool::Load => {
                            let wide = (a.0 - b.0).abs() * t.scale >= 3.0;
                            if wide {
                                strip_load_command(m, sit, a.0, b.0)
                            } else {
                                line_load_command(m, sit, b.0)
                            }
                        }
                        _ => match st.bar_kind {
                            BarKind::Geosynthetic => geosynthetic_command(m, a, b, lang),
                            _ => pile_command(m, a, b, lang),
                        },
                    };
                    match r {
                        Ok(c) => out.push(Msg::Execute(c, false)),
                        Err(e) => refuse(e, out),
                    }
                }
                cache.drag = None;
            }
        }
        Tool::Load | Tool::Reinforcement => {
            if resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let s = snap_at(to_art(pos));
                    match st.draft {
                        Draft::Bar(head) => match bar_command(m, st.bar_kind, head, s.at(), lang) {
                            Ok(c) => {
                                out.push(Msg::Execute(c, false));
                                st.draft = Draft::None;
                            }
                            Err(e) => refuse(e, out),
                        },
                        _ => st.draft = Draft::Bar(s.at()),
                    }
                }
            }
        }
    }
    if resp.drag_stopped() && matches!(cache.drag, Some(Gesture::Handle(..))) {
        cache.drag = None;
    }
    if st.tool != Tool::Select && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
    }
}

fn shown_water_lines(p: &Project, st: &UiState) -> Vec<u32> {
    st.situation_id(p)
        .and_then(|id| p.model().situation(id))
        .map(situation_water_lines)
        .unwrap_or_default()
}

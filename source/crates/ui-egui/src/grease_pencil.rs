use std::collections::{BTreeMap, BTreeSet};

use egui::{Color32, Event, PointerButton, Pos2, Response, Shape, Stroke, Ui};
use serde_json::json;
use solidcore_record::{Plane, Vec3};
use solidcraft_engine::geom::prelude::*;
use solidcraft_engine::sketch::{DEFAULT_INK_WIDTH, MAX_FIT_POINTS};
use solidcraft_engine::{
    Sel,
    doc::{Mat, ModelState},
    sketch::Wire,
};

use crate::ui_kit::BackingTooltipExt;

use crate::{
    SolveApp,
    tools::Kind,
    viewport::{self, Hit, Proj, ViewTurn},
};

pub(crate) const COMMAND: &str = "sketch.grease_pencil";
pub(crate) const SCALE: &str = "sketch.scale_ink";

#[derive(Clone, Debug)]
pub(crate) struct Brush {
    pub(crate) width: f32,
    pub(crate) owns_sketch: bool,
    pub(crate) picking_color: bool,
    stroke: Option<Freehand>,
    depth: Option<Depth>,
    pub(crate) hover_frame: Option<Mat>,
}

impl Default for Brush {
    fn default() -> Self {
        Self { width: DEFAULT_INK_WIDTH, owns_sketch: false, picking_color: false, stroke: None, depth: None, hover_frame: None }
    }
}

#[derive(Clone, Debug)]
enum Depth {
    Point(Vec3),
    Face { point: Vec3, body: String, face: usize, ray: (Vec3, Vec3) },
}

impl Depth {
    fn point(&self) -> Vec3 {
        match self {
            Self::Point(point) | Self::Face { point, .. } => *point,
        }
    }

    /// Mesh depth is enough for hover and preview. Refine B-rep depth once when saving.
    fn resolve(&self, app: &SolveApp) -> Vec3 {
        let Self::Face { point, body, face, ray: (origin, direction) } = self else { return self.point() };
        let world = crate::open_meshing::shown_world(app);
        let Some(body) = world.body(body).map(|b| &b.body).filter(|b| !b.is_mesh()) else { return *point };
        body.planar_face(*face)
            .and_then(|plane| plane.intersect_ray(*origin, *direction))
            .or_else(|| body.fire_ray(*origin, *direction).ok().flatten().filter(|hit| hit.face == *face).map(|hit| hit.point))
            .unwrap_or(*point)
    }
}

#[derive(Clone, Debug)]
struct Freehand {
    plane: Plane,
    view: Proj,
    points: Vec<Pos2>,
    tip: Pos2,
    spacing: f32,
    width: f32,
    diameter: f64,
    color: Option<[u8; 3]>,
}

fn ink_color(rgb: Option<[u8; 3]>) -> Color32 {
    rgb.map_or_else(|| solidcraft_theme::Tokens::view().sketch, |[r, g, b]| Color32::from_rgb(r, g, b))
}

/// Width in screen points at unit eye depth (or fixed screen points in orthographic view).
pub(crate) fn ink_width(proj: &Proj, width: f32, diameter: Option<f64>) -> f32 {
    if proj.cam.fov <= 0.0 {
        return width;
    }
    let world_per_point = 2.0 * proj.cam.half_height() / f64::from(proj.rect.height()).max(1.0);
    (diameter.unwrap_or(f64::from(width) * world_per_point) / world_per_point * proj.cam.distance) as f32
}

pub(crate) fn ink_width_at(proj: &Proj, width: f32, point: Vec3) -> f32 {
    if proj.cam.fov > 0.0 { (width / proj.vp.apply(point)[3].max(1e-6) as f32).min(1024.0) } else { width }
}

pub(crate) fn color_picker(ui: &mut Ui, choice: &mut Option<[u8; 3]>, picking: &mut bool) {
    ui.label(solidcraft_ui_text::tr_label("Colour"));
    let t = solidcraft_theme::Tokens::get();
    let spacing = t.space_3;
    let side = ((ui.available_width() - spacing * 7.0) / 8.0).clamp(16.0, t.control_height);
    let size = egui::Vec2::splat(side);
    let color = ink_color(*choice);
    let mut rgb = [color.r(), color.g(), color.b()];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = spacing;
        for (name, swatch) in [
            ("sketch.grease_pencil.white", [255, 255, 255]),
            ("sketch.grease_pencil.black", [0, 0, 0]),
            ("color.red", [235, 64, 65]),
            ("sketch.grease_pencil.yellow", [245, 203, 45]),
            ("color.green", [47, 175, 92]),
            ("color.blue", [59, 130, 246]),
        ] {
            let name = solidcraft_ui_text::tr(name);
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
            let selected = rgb == swatch;
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, name));
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand).backing_on_hover_text(name);
            ui.painter().rect(
                rect.shrink(1.0),
                t.control_radius,
                ink_color(Some(swatch)),
                Stroke::new(if selected { 2.0 } else { 1.0 }, if selected || response.hovered() { t.form_primary } else { t.control_border }),
                egui::StrokeKind::Inside,
            );
            crate::panel_runtime::register_content_focus(ui.ctx(), &response);
            if response.clicked() {
                rgb = swatch;
                *choice = Some(swatch);
                *picking = false;
            }
        }

        let (_, rect) = ui.allocate_space(size);
        let tip = solidcraft_ui_text::tr("sketch.grease_pencil.eyedropper");
        let eyedropper = crate::ui_kit::icon_button_at(ui, rect, "render_pick_up", tip);
        crate::panel_runtime::register_content_focus(ui.ctx(), &eyedropper);
        if eyedropper.clicked() {
            *picking = !*picking;
        }
        if *picking {
            ui.painter().rect_stroke(rect, t.control_radius, Stroke::new(1.5, t.form_primary), egui::StrokeKind::Inside);
        }

        let tip = solidcraft_ui_text::tr("sketch.grease_pencil.custom_color");
        let custom = crate::ui_kit::color_wheel_field(ui, size, &mut rgb, tip);
        crate::panel_runtime::register_content_focus(ui.ctx(), &custom);
        if custom.clicked() {
            *picking = false;
        }
        if custom.changed() {
            *choice = Some(rgb);
        }
    });
}

fn picked_color(app: &SolveApp) -> Option<[u8; 3]> {
    let world = crate::open_meshing::shown_world(app);
    let color = match app.viewport.hover.as_ref()? {
        Hit::SketchCurve { sketch, id, .. } => ink_color(ink_wire(&world, *sketch, id)?.ink_color),
        Hit::Face { body, index, .. } => {
            let body = world.body(body)?;
            if let Some(look) = app.session.doc.model_face_look(body, *index) {
                return Some(look.color);
            }
            solidcraft_theme::Tokens::get().body
        }
        _ => return None,
    };
    Some([color.r(), color.g(), color.b()])
}

/// Each stroke uses the depth chosen before it starts.
pub(crate) fn input(app: &mut SolveApp, ui: &egui::Ui, proj: &Proj, inside: bool, navigating: bool) {
    let Some(tool) = app.tool.as_ref().filter(|tool| tool.kind == Kind::Freehand) else { return };
    if navigating || !ui.input(|i| i.focused) {
        if let Some(tool) = app.tool.as_mut() {
            tool.brush.stroke = None;
        }
        return;
    }
    let width = tool.brush.width;
    let color = app.ink_color;
    let press = ui.input(|i| {
        i.events.iter().find_map(|event| match *event {
            Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, .. }
                if inside && proj.rect.contains(pos) && !crate::shell::covered(app, pos) =>
            {
                Some(pos)
            }
            _ => None,
        })
    });
    if tool.brush.picking_color {
        if inside {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if press.is_some()
            && let Some(color) = picked_color(app)
            && let Some(tool) = app.tool.as_mut()
        {
            app.ink_color = Some(color);
            tool.brush.picking_color = false;
        }
        return;
    }
    if inside {
        ui.ctx().set_cursor_icon(egui::CursorIcon::None);
        if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
            let t = solidcraft_theme::Tokens::view();
            ui.painter().circle_stroke(pos, width * 0.5, Stroke::new(2.0, t.sketch_halo));
            ui.painter().circle_stroke(pos, width * 0.5, Stroke::new(1.0, ink_color(color)));
        }
    }
    let mut start = press.and_then(|pos| {
        let (x, y, _) = proj.cam.basis();
        let plane = Plane { origin: tool.brush.depth.as_ref().map_or(proj.cam.target, Depth::point), x, y };
        let (origin, direction) = proj.ray(pos);
        plane.intersect_ray(origin, direction).map(|point| {
            let mm_per_point = 2.0 * proj.cam.half_height() / f64::from(proj.rect.height()).max(1.0);
            let ratio = if proj.cam.fov > 0.0 { proj.vp.apply(point)[3] / proj.cam.distance } else { 1.0 };
            let diameter = (f64::from(width) * mm_per_point * ratio).clamp(1e-9, 1e9);
            Freehand { plane, view: *proj, points: vec![pos], tip: pos, spacing: 4.0, width, diameter, color }
        })
    });
    let Some(tool) = app.tool.as_mut() else { return };
    if tool.brush.stroke.as_ref().is_some_and(|s| s.view.cam != proj.cam || s.view.rect != proj.rect) {
        tool.brush.stroke = None;
    }
    let finished = ui.input(|i| {
        for event in &i.events {
            match *event {
                Event::PointerButton { button: PointerButton::Primary, pressed: true, .. } => {
                    if let Some(stroke) = &start {
                        tool.brush.depth.get_or_insert(Depth::Point(stroke.plane.origin));
                    }
                    tool.brush.stroke = start.take();
                }
                Event::PointerMoved(pos) if let Some(stroke) = &mut tool.brush.stroke => stroke.sample(pos, stroke.spacing),
                Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, .. }
                    if let Some(mut stroke) = tool.brush.stroke.take() =>
                {
                    let spacing = if stroke.points.len() == 1 { 3.0 } else { 1.0 };
                    stroke.sample(pos, spacing);
                    return Some(stroke);
                }
                Event::PointerGone => tool.brush.stroke = None,
                _ => {}
            }
        }
        None
    });
    if let Some(mut stroke) = finished.filter(|stroke| stroke.points.len() >= 2) {
        if let Some(depth) = tool.brush.depth.take() {
            stroke.plane.origin = depth.resolve(app);
        }
        if let Some(tool) = app.tool.as_mut() {
            tool.brush.depth = Some(Depth::Point(stroke.plane.origin));
        }
        if let Some(params) = stroke.finish() {
            match app.run(COMMAND, params) {
                Ok(_) => app.set_tool_hint(crate::tools::hint(COMMAND)),
                Err(error) => app.set_status(error, true),
            }
        }
    }
}

impl Freehand {
    fn finish(self) -> Option<serde_json::Value> {
        let points: Vec<_> = self
            .points
            .into_iter()
            .filter_map(|pos| {
                let (origin, direction) = self.view.ray(pos);
                self.plane.intersect_ray(origin, direction)
            })
            .collect();
        // Keep the visible shape while avoiding redundant spline spans.
        let tolerance = 0.75 * self.diameter / f64::from(self.width);
        let mut points = crate::edge_detail::simplify(&points, tolerance);
        points.dedup_by(|a, b| a.dist(*b) < 1e-9);
        (points.len() >= 2).then(|| {
            json!({
                "points": points.into_iter().map(|p| [p.x, p.y, p.z]).collect::<Vec<_>>(),
                "width": self.width, "diameter": self.diameter, "color": self.color,
            })
        })
    }

    fn sample(&mut self, pos: Pos2, spacing: f32) {
        if !self.view.rect.contains(pos) {
            return;
        }
        self.tip = pos;
        if self.points.last().is_none_or(|last| last.distance(pos) < spacing) {
            return;
        }
        if self.points.len() == MAX_FIT_POINTS {
            // Keep both the early and late parts of a very long stroke.
            let mut i = 0;
            self.points.retain(|_| {
                i += 1;
                i % 2 == 1
            });
            self.spacing *= 2.0;
        }
        self.points.push(pos);
    }
}

impl Brush {
    pub(crate) fn paint(&self, painter: &egui::Painter) {
        let Some(stroke) = &self.stroke else { return };
        let color = ink_color(stroke.color);
        let mut screen = stroke.points.clone();
        if screen.last() != Some(&stroke.tip) {
            screen.push(stroke.tip);
        }
        for &end in screen.first().into_iter().chain(screen.last()) {
            painter.circle_filled(end, stroke.width * 0.5, color);
        }
        if screen.len() >= 2 {
            painter.add(Shape::line(screen, Stroke::new(stroke.width, color)));
        }
    }
}

/// Only a hit updates the depth. Moving into empty space clears the highlight.
pub(crate) fn depth_hover(app: &mut SolveApp, proj: &Proj, pos: Option<Pos2>, ctx: &egui::Context) -> Option<Hit> {
    let tool = app.tool.as_ref()?;
    let sample = pos.filter(|_| tool.brush.stroke.is_none());
    let target = sample.and_then(|pos| depth_at(app, proj, pos, ctx));
    let brush = &mut app.tool.as_mut()?.brush;
    brush.hover_frame = None;
    let ((hit, frame), pos) = target.zip(sample)?;
    brush.depth = match &hit {
        Hit::Face { body, index, point } => Some(Depth::Face { point: *point, body: body.clone(), face: *index, ray: proj.ray(pos) }),
        Hit::SketchCurve { point, .. } => Some(Depth::Point(*point)),
        _ => return None,
    };
    brush.hover_frame = frame;
    Some(hit)
}

fn depth_at(app: &SolveApp, proj: &Proj, pos: Pos2, ctx: &egui::Context) -> Option<(Hit, Option<Mat>)> {
    let world = crate::open_meshing::shown_world(app);
    let section = viewport::section_planes(app);
    let face = crate::view_pick::brush_face(app, &world, proj, pos, &section, ctx)?;
    let back = proj.cam.back();
    let face_depth = match &face {
        Some(Hit::Face { point, .. }) => Some(point.dot(back)),
        _ => None,
    };
    if let Some((hit, frame)) = nearby_ink(app, &world, proj, pos, |point, through| {
        through || (crate::view_pick::section_keeps(&section, point) && face_depth.is_none_or(|depth| depth - point.dot(back) <= 1e-6))
    }) {
        return Some((hit, Some(frame)));
    }
    face.map(|hit| (hit, None))
}

fn nearby_ink(app: &SolveApp, world: &ModelState, proj: &Proj, pos: Pos2, visible: impl Fn(Vec3, bool) -> bool) -> Option<(Hit, Mat)> {
    use crate::viewport::{ray_segment_closest, sketch_frames};
    use solidcraft_engine::{doc::apply_point, view::sketch_shown};

    let back = proj.cam.back();
    let mut best = None;
    let mut rank = (2.0, f64::INFINITY);
    for ss in &world.sketches {
        if ss.sketch.wires.is_empty() {
            continue;
        }
        let id = ss.feature;
        let frames = sketch_frames(app, world, id, sketch_shown(&app.session, id));
        let through =
            proj.cam.fov <= 0.0 && (crate::sketch_view::active_sketch(app) == Some(id) || app.preferences.reference_geometry_through_bodies);
        for frame in &frames {
            for wire in &ss.sketch.wires {
                let Some(width) = wire.ink_width else { continue };
                let width = ink_width(proj, width, wire.ink_diameter);
                let mut previous = None;
                for &p in &wire.pts {
                    let p = apply_point(frame, p);
                    let end = proj.to_screen(p).map(|screen| (p, screen, ink_width_at(proj, width, p)));
                    let Some(((a, sa, wa), (b, sb, wb))) = std::mem::replace(&mut previous, end).zip(end) else { continue };
                    let line = sb - sa;
                    let t = ((pos - sa).dot(line) / line.length_sq().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
                    let screen = sa + line * t;
                    let drawn_width = (1.0 - t) * wa + t * wb;
                    let gap = (pos.distance(screen) - drawn_width * 0.5).max(0.0);
                    if gap > rank.0 || !proj.rect.contains(screen) {
                        continue;
                    }
                    let (origin, dir) = proj.ray(screen);
                    let point = ray_segment_closest(origin, dir, a, b);
                    let next = (gap, -point.dot(back));
                    if next < rank && visible(point, through) {
                        best = Some((id, wire, point, *frame));
                        rank = next;
                    }
                }
            }
        }
    }
    best.map(|(sketch, wire, point, frame)| (Hit::SketchCurve { sketch, id: wire.id.clone(), straight: wire.fit.len() == 2, point }, frame))
}

pub(crate) fn selected_strokes(app: &SolveApp) -> Option<Vec<serde_json::Value>> {
    if app.session.selection.is_empty() {
        return None;
    }
    let world = crate::open_meshing::shown_world(app);
    app.session
        .selection
        .iter()
        .map(|sel| {
            let (sketch, wire) = selected_ink(&world, sel)?;
            Some(json!({"sketch": sketch, "wire": wire.id}))
        })
        .collect()
}

fn selected_ink<'a>(world: &'a ModelState, sel: &Sel) -> Option<(u64, &'a Wire)> {
    let Sel::ExternalSketchCurve { sketch, id } = sel else { return None };
    Some((*sketch, ink_wire(world, *sketch, id)?))
}

pub(crate) fn ink_wire<'a>(world: &'a ModelState, sketch: u64, id: &str) -> Option<&'a Wire> {
    let sk = &world.sketch(sketch)?.sketch;
    sk.wires.get(sk.wire_index(id)?).filter(|wire| wire.ink_width.is_some())
}

pub(crate) struct Move {
    pub(crate) strokes: BTreeMap<u64, BTreeSet<String>>,
    pub(crate) transform: Mat,
    plane: Plane,
    turn: Option<ViewTurn>,
    revision: u64,
}

pub(crate) fn stroke_at(app: &SolveApp, proj: &Proj, pos: Pos2) -> Option<(Vec3, Sel)> {
    let (Hit::SketchCurve { point, .. }, sel @ Sel::ExternalSketchCurve { .. }) = viewport::candidate(app, &viewport::pick(app, proj, pos))? else {
        return None;
    };
    selected_ink(&crate::open_meshing::shown_world(app), &sel)?;
    Some((point, sel))
}

/// Preview the selected strokes together and commit one edit on release.
pub(crate) fn move_input(app: &mut SolveApp, ui: &Ui, proj: &Proj, response: &Response, rotating: bool, available: bool) -> bool {
    use solidcraft_engine::{
        doc::{IDENTITY, rigid},
        geom::Aabb3,
    };
    let (focused, primary, cancelled) = ui.input(|i| (i.focused, i.pointer.primary_down(), i.key_pressed(egui::Key::Escape)));
    if !available || !focused || cancelled {
        return app.viewport.ink_move.take().is_some();
    }
    if response.drag_started_by(PointerButton::Primary)
        && (rotating || app.session.selection.iter().any(|s| matches!(s, Sel::ExternalSketchCurve { .. })))
        && let Some(pos) = ui.input(|i| i.pointer.press_origin()).filter(|p| proj.rect.contains(*p) && !crate::shell::covered(app, *p))
        && let Some((point, sel)) = stroke_at(app, proj, pos)
        && let Sel::ExternalSketchCurve { sketch, id } = &sel
    {
        if rotating && !app.session.selection.contains(&sel) {
            viewport::select(app, Some(sel.clone()), false, false);
        }
        let world = crate::open_meshing::shown_world(app);
        let mut strokes = BTreeMap::<_, BTreeSet<_>>::new();
        let mut bounds = Aabb3::EMPTY;
        for sel in &app.session.selection {
            if let Some((sketch, wire)) = selected_ink(&world, sel) {
                strokes.entry(sketch).or_default().insert(wire.id.clone());
                if rotating {
                    for &point in &wire.pts {
                        bounds.add(point);
                    }
                }
            }
        }
        let (x, y, _) = proj.cam.basis();
        let mut plane = Plane { origin: point, x, y };
        let (o, d) = proj.ray(pos);
        let turn = (rotating && !bounds.is_empty()).then(|| ViewTurn::new(proj, bounds.center(), pos)).flatten();
        if strokes.get(sketch).is_some_and(|ids| ids.contains(id))
            && (!rotating || turn.is_some())
            && let Some(anchor) = plane.intersect_ray(o, d)
        {
            plane.origin = anchor;
            app.viewport.ink_move = Some(Move { strokes, plane, turn, revision: app.session.revision, transform: IDENTITY });
        }
    }
    let Some(drag) = &mut app.viewport.ink_move else { return false };
    if drag.revision != app.session.revision {
        app.viewport.ink_move = None;
        return true;
    }
    if let Some(p) = ui.input(|i| i.pointer.interact_pos()).filter(|p| proj.rect.contains(*p)) {
        if let Some(turn) = drag.turn {
            if let Some(angle) = turn.angle(p) {
                drag.transform = turn.matrix(angle);
            }
        } else {
            let (o, d) = proj.ray(p);
            if let Some(point) = drag.plane.intersect_ray(o, d) {
                drag.transform = rigid(point - drag.plane.origin, Vec3::ZERO, Vec3::Z, 0.0);
            }
        }
    }
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    let released = response.drag_stopped_by(PointerButton::Primary);
    if (released || !primary)
        && let Some(drag) = app.viewport.ink_move.take()
        && released
        && drag.transform != IDENTITY
    {
        let strokes: Vec<_> =
            drag.strokes.into_iter().flat_map(|(sketch, ids)| ids.into_iter().map(move |wire| json!({"sketch": sketch, "wire": wire}))).collect();
        let params = json!({"strokes": strokes, "matrix": crate::dialogs_move::matrix_rows(&drag.transform)});
        if let Err(error) = app.run("sketch.move_ink", params) {
            app.set_status(error, true);
        }
    }
    true
}

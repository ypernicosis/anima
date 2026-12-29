//! The canvas-first paint workspace used by visual → pintura.
//!
//! The canvas fills the whole area. Pages, tools, colour and layers, brush
//! settings, references and the timeline are floating cards over it, each one
//! collapsible from the launcher bar or its own close button, and draggable by
//! its header. Nothing reserves a column: closing a widget gives its space
//! back to the drawing.

use super::*;

const CARD_RADIUS: f32 = 10.0;
const CARD_PAD: f32 = 8.0;
const TOP_INSET: f32 = 12.0;
const GAP: f32 = 8.0;
const TOOLS_W: f32 = 88.0;
const PAGES_W: f32 = 228.0;
const COLORS_W: f32 = 252.0;
const REFS_W: f32 = 240.0;
const BRUSH_W: f32 = 380.0;
const LAUNCHER_H: f32 = 36.0;
const TIMELINE_BODY_H: f32 = 58.0;
const TIMELINE_H: f32 = 104.0;
/// Header + padding of a floating card; used to bound the body max height
/// before the card is drawn.
const CARD_CHROME_H: f32 = 50.0;

/// Which floating widgets are open and where the person dragged them. Positions
/// are offsets from the canvas top-left, so resizing the window never strands a
/// widget off-screen; untouched widgets are laid out in free slots each frame.
#[derive(Clone, Debug)]
pub(super) struct PaintWidgets {
    pub tools: bool,
    pub pages: bool,
    pub colors: bool,
    pub brush: bool,
    pub refs: bool,
    pub timeline: bool,
    moved: HashSet<&'static str>,
    pos: HashMap<&'static str, egui::Vec2>,
    /// Última altura/largura medidas de cada cartão, para o clamp de arraste
    /// nunca deixar um cartão grande sair pela borda de baixo.
    size: HashMap<&'static str, egui::Vec2>,
}

impl PaintWidgets {
    pub(super) fn new(kind: &str) -> Self {
        PaintWidgets {
            tools: true,
            pages: false,
            colors: true,
            brush: true,
            refs: false,
            timeline: matches!(kind, "animatic" | "presentation"),
            moved: HashSet::new(),
            pos: HashMap::new(),
            size: HashMap::new(),
        }
    }

    fn offset(&self, key: &'static str, default: egui::Vec2) -> egui::Vec2 {
        if self.moved.contains(key) {
            self.pos.get(key).copied().unwrap_or(default)
        } else {
            default
        }
    }

    fn size_of(&self, key: &'static str, fallback: egui::Vec2) -> egui::Vec2 {
        self.size.get(key).copied().unwrap_or(fallback)
    }

    fn remember_size(&mut self, key: &'static str, rect: egui::Rect) {
        self.size.insert(key, rect.size());
    }

    fn drag(
        &mut self,
        key: &'static str,
        base: egui::Vec2,
        delta: egui::Vec2,
        full: egui::Rect,
        size: egui::Vec2,
    ) {
        let p = self.pos.entry(key).or_insert(base);
        let max_x = (full.width() - size.x - 8.0).max(8.0);
        let max_y = (full.height() - size.y - 8.0).max(8.0);
        p.x = (p.x + delta.x).clamp(8.0, max_x);
        p.y = (p.y + delta.y).clamp(8.0, max_y);
        self.moved.insert(key);
        self.size.insert(key, size);
    }
}

fn place(full: egui::Rect, offset: egui::Vec2, size: egui::Vec2) -> egui::Pos2 {
    let x = offset
        .x
        .clamp(8.0, (full.width() - size.x - 8.0).max(8.0));
    let y = offset
        .y
        .clamp(8.0, (full.height() - size.y - 8.0).max(8.0));
    full.min + egui::vec2(x, y)
}

fn body_room(full: egui::Rect, pos: egui::Pos2, bottom_offset: f32) -> f32 {
    let y = (pos.y - full.min.y).max(0.0);
    (bottom_offset - y - CARD_CHROME_H).clamp(28.0, 4000.0)
}

/// A floating card: grip + title header with a close button, rounded paper
/// surface and a soft shadow. Returns `(body, rect, close_clicked, drag_delta)`.
fn paint_card<R>(
    ctx: &egui::Context,
    id: &str,
    pos: egui::Pos2,
    width: f32,
    full: egui::Rect,
    p: crate::theme::Palette,
    title: &str,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> (R, egui::Rect, bool, egui::Vec2) {
    let mut close = false;
    let mut delta = egui::Vec2::ZERO;
    let response = egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Foreground)
        .constrain_to(full)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(p.bg)
                .stroke(egui::Stroke::new(1.0_f32, p.border_strong))
                .corner_radius(CARD_RADIUS)
                .inner_margin(CARD_PAD)
                .shadow(egui::epaint::Shadow {
                    offset: [0, 3],
                    blur: 8,
                    spread: 0,
                    color: Color32::from_black_alpha(if p.dark { 90 } else { 28 }),
                })
                .show(ui, |ui| {
                    ui.set_width((width - CARD_PAD * 2.0).max(70.0));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let grip = ui
                            .add(
                                egui::Label::new(
                                    kit::icon(icons::GRIP_VERTICAL, 12.0).color(p.faint),
                                )
                                .sense(Sense::drag()),
                            )
                            .on_hover_text("Arraste para mover");
                        if grip.dragged() {
                            delta = grip.drag_delta();
                        }
                        let label = ui.add(
                            egui::Label::new(
                                RichText::new(title).font(kit::medium(10.5)).color(p.muted),
                            )
                            .sense(Sense::drag()),
                        );
                        if label.dragged() {
                            delta = label.drag_delta();
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if kit::icon_button_sized(ui, icons::X, "Fechar", false, p, 24.0, 12.0)
                                .clicked()
                            {
                                close = true;
                            }
                        });
                    });
                    ui.add_space(2.0);
                    add(ui)
                })
                .inner
        });
    (response.inner, response.response.rect, close, delta)
}

fn short_name(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let t: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{t}…")
    }
}

impl BoardEditor {
    pub(super) fn paint_studio(
        &mut self,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
    ) -> Option<String> {
        let ctx = ui.ctx().clone();
        let full = ui.available_rect_before_wrap();
        let mut toast = None;
        // 1. The canvas takes the entire studio area (full-bleed). Floating
        // widgets are drawn over it afterwards.
        ui.scope_builder(egui::UiBuilder::new().max_rect(full), |ui| {
            if let Some(t) = self.canvas_ui(ui, p) {
                toast = Some(t);
            }
        });
        if full.width() < 40.0 || full.height() < 40.0 {
            return toast;
        }

        // 2. Top document bar: a floating card, responsive by wrapping.
        let top_w = (full.width() - TOP_INSET * 2.0).max(120.0);
        let top_pos = full.min + egui::vec2(TOP_INSET, TOP_INSET);
        let top = egui::Area::new(egui::Id::unique("paint-top-widget"))
            .order(egui::Order::Foreground)
            .constrain_to(full)
            .fixed_pos(top_pos)
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(p.bg)
                    .stroke(egui::Stroke::new(1.0_f32, p.border_strong))
                    .corner_radius(CARD_RADIUS)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 3],
                        blur: 8,
                        spread: 0,
                        color: Color32::from_black_alpha(if p.dark { 90 } else { 28 }),
                    })
                    .show(ui, |ui| {
                        ui.set_width((top_w - 20.0).max(90.0));
                        self.paint_top(ui, p, &mut toast);
                    });
            });
        let top_rect = top.response.rect;
        let top_clear = (top_rect.bottom() + GAP - full.min.y).max(TOP_INSET + 30.0);

        let pages_ok = self.doc.kind() != "canvas";
        let timeline_ok = self.has_timeline();
        if !pages_ok {
            self.paint_widgets.pages = false;
        }
        if !timeline_ok {
            self.paint_widgets.timeline = false;
        }
        let timeline_open = timeline_ok && self.paint_widgets.timeline;
        let bottom_offset = if timeline_open {
            full.height() - TOP_INSET - LAUNCHER_H - GAP - TIMELINE_H - GAP
        } else {
            full.height() - TOP_INSET - LAUNCHER_H - GAP
        };

        // 3. Left row: pages · tools · brush. Untouched widgets flow in free
        // slots; dragged ones keep where the person put them.
        let mut cursor_x = TOP_INSET;
        let pages_open = pages_ok && self.paint_widgets.pages;
        let pages_default = egui::vec2(cursor_x, top_clear);
        if pages_open {
            cursor_x += PAGES_W + GAP;
        }
        let tools_open = self.paint_widgets.tools;
        let tools_default = egui::vec2(cursor_x, top_clear);
        if tools_open {
            cursor_x += TOOLS_W + GAP;
        }
        let right_start = if self.paint_widgets.colors {
            full.width() - TOP_INSET - COLORS_W
        } else if self.paint_widgets.refs {
            full.width() - TOP_INSET - REFS_W
        } else {
            full.width() - TOP_INSET
        };
        let brush_avail = (right_start - TOP_INSET - cursor_x).max(0.0);
        let brush_w = BRUSH_W.min(brush_avail);
        // Em janelas estreitas o pincel não cabe entre as ferramentas e a
        // coluna direita: é omitido em vez de invadir/sobrepor outro cartão.
        let brush_open = self.paint_widgets.brush && brush_w >= 160.0;
        let brush_default = egui::vec2(cursor_x, top_clear);

        if pages_open {
            let off = self.paint_widgets.offset("pages", pages_default);
            let est = self
                .paint_widgets
                .size_of("pages", egui::vec2(PAGES_W, 170.0));
            let pos = place(full, off, est);
            let room = body_room(full, pos, bottom_offset);
            let (_, rect, close, delta) =
                paint_card(&ctx, "paint-card-pages", pos, PAGES_W, full, p, "páginas", |ui| {
                    self.paint_pages_body(ui, p, room);
                });
            self.paint_widgets.remember_size("pages", rect);
            if close {
                self.paint_widgets.pages = false;
            }
            if delta != egui::Vec2::ZERO {
                self.paint_widgets.drag("pages", off, delta, full, rect.size());
            }
        }
        if tools_open {
            let off = self.paint_widgets.offset("tools", tools_default);
            let est = self
                .paint_widgets
                .size_of("tools", egui::vec2(TOOLS_W, 280.0));
            let pos = place(full, off, est);
            let room = body_room(full, pos, bottom_offset);
            let (_, rect, close, delta) = paint_card(
                &ctx,
                "paint-card-tools",
                pos,
                TOOLS_W,
                full,
                p,
                "ferramentas",
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("paint-tools-scroll")
                        .max_height(room)
                        .auto_shrink([false, true])
                        .show(ui, |ui| self.paint_tools_body(ui, p));
                },
            );
            self.paint_widgets.remember_size("tools", rect);
            if close {
                self.paint_widgets.tools = false;
            }
            if delta != egui::Vec2::ZERO {
                self.paint_widgets.drag("tools", off, delta, full, rect.size());
            }
        }
        if brush_open {
            let off = self.paint_widgets.offset("brush", brush_default);
            let est = self
                .paint_widgets
                .size_of("brush", egui::vec2(brush_w, 120.0));
            let pos = place(full, off, est);
            let (_, rect, close, delta) =
                paint_card(&ctx, "paint-card-brush", pos, brush_w, full, p, "pincel", |ui| {
                    self.paint_brush_body(ui, p);
                });
            self.paint_widgets.remember_size("brush", rect);
            if close {
                self.paint_widgets.brush = false;
            }
            if delta != egui::Vec2::ZERO {
                self.paint_widgets.drag("brush", off, delta, full, rect.size());
            }
        }

        // 4. Right column: colour & layers, then references below it.
        let colors_open = self.paint_widgets.colors;
        let refs_open = pages_ok && self.paint_widgets.refs;
        let colors_default = egui::vec2(full.width() - TOP_INSET - COLORS_W, top_clear);
        let mut colors_rect: Option<egui::Rect> = None;
        if colors_open {
            let off = self.paint_widgets.offset("colors", colors_default);
            let est = self
                .paint_widgets
                .size_of("colors", egui::vec2(COLORS_W, 320.0));
            let pos = place(full, off, est);
            let base_room = body_room(full, pos, bottom_offset);
            let room = if refs_open {
                // Two cards share the right column: leave room for the second
                // card's header and the gap between them.
                ((base_room - CARD_CHROME_H - GAP) * 0.5).max(40.0)
            } else {
                base_room
            };
            let (_, rect, close, delta) = paint_card(
                &ctx,
                "paint-card-colors",
                pos,
                COLORS_W,
                full,
                p,
                "cor & camadas",
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("paint-colors-scroll")
                        .max_height(room)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            self.paint_colors(ui, p);
                            ui.add_space(4.0);
                            crate::kit::hairline(ui, p);
                            ui.add_space(4.0);
                            self.layers_ui(ui, p);
                        });
                },
            );
            self.paint_widgets.remember_size("colors", rect);
            colors_rect = Some(rect);
            if close {
                self.paint_widgets.colors = false;
            }
            if delta != egui::Vec2::ZERO {
                self.paint_widgets.drag("colors", off, delta, full, rect.size());
            }
        }
        if refs_open {
            let refs_default = match colors_rect {
                Some(r) => {
                    let below = r.bottom() + GAP - full.min.y;
                    if below + 90.0 <= bottom_offset {
                        egui::vec2(full.width() - TOP_INSET - REFS_W, below)
                    } else {
                        // Sem altura embaixo de cor&camadas: fica à esquerda
                        // dela em vez de sobrepor no mesmo canto.
                        egui::vec2(
                            (full.width() - TOP_INSET - COLORS_W - GAP - REFS_W)
                                .max(TOP_INSET),
                            top_clear,
                        )
                    }
                }
                None => egui::vec2(full.width() - TOP_INSET - REFS_W, top_clear),
            };
            let off = self.paint_widgets.offset("refs", refs_default);
            let est = self
                .paint_widgets
                .size_of("refs", egui::vec2(REFS_W, 200.0));
            let pos = place(full, off, est);
            let room = body_room(full, pos, bottom_offset);
            let (_, rect, close, delta) = paint_card(
                &ctx,
                "paint-card-refs",
                pos,
                REFS_W,
                full,
                p,
                "referências",
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("paint-refs-scroll")
                        .max_height(room)
                        .auto_shrink([false, true])
                        .show(ui, |ui| self.refs_ui(ui, p));
                },
            );
            self.paint_widgets.remember_size("refs", rect);
            if close {
                self.paint_widgets.refs = false;
            }
            if delta != egui::Vec2::ZERO {
                self.paint_widgets.drag("refs", off, delta, full, rect.size());
            }
        }

        // 5. Timeline: a floating bottom card for animatics/presentations.
        if timeline_open {
            let tw = (full.width() - TOP_INSET * 2.0).max(130.0);
            let timeline_default = egui::vec2(
                TOP_INSET,
                full.height() - TOP_INSET - LAUNCHER_H - GAP - TIMELINE_H,
            );
            let off = self.paint_widgets.offset("timeline", timeline_default);
            let est = self
                .paint_widgets
                .size_of("timeline", egui::vec2(tw, TIMELINE_H));
            let pos = place(full, off, est);
            let (_, rect, close, delta) = paint_card(
                &ctx,
                "paint-card-timeline",
                pos,
                tw,
                full,
                p,
                "linha do tempo",
                |ui| {
                    let w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        egui::vec2(w, TIMELINE_BODY_H),
                        egui::Layout::left_to_right(egui::Align::Min),
                        |ui| self.timeline_ui(ui, p),
                    );
                },
            );
            self.paint_widgets.remember_size("timeline", rect);
            if close {
                self.paint_widgets.timeline = false;
            }
            if delta != egui::Vec2::ZERO {
                self.paint_widgets.drag("timeline", off, delta, full, rect.size());
            }
        }

        // 6. Launcher bar: always visible, one click opens/closes each widget.
        let launch_pos = full.min + egui::vec2(TOP_INSET, full.height() - TOP_INSET - LAUNCHER_H);
        egui::Area::new(egui::Id::unique("paint-launcher-widget"))
            .order(egui::Order::Foreground)
            .constrain_to(full)
            .fixed_pos(launch_pos)
            .show(&ctx, |ui| {
                egui::Frame::new()
                    .fill(p.bg)
                    .stroke(egui::Stroke::new(1.0_f32, p.border_strong))
                    .corner_radius(CARD_RADIUS)
                    .inner_margin(egui::Margin::same(4))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 3],
                        blur: 8,
                        spread: 0,
                        color: Color32::from_black_alpha(if p.dark { 90 } else { 28 }),
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if pages_ok {
                                let on = self.paint_widgets.pages;
                                if kit::icon_button_sized(
                                    ui,
                                    icons::FRAME,
                                    if on {
                                        "Fechar páginas e quadros"
                                    } else {
                                        "Páginas e quadros"
                                    },
                                    on,
                                    p,
                                    28.0,
                                    14.0,
                                )
                                .clicked()
                                {
                                    self.paint_widgets.pages = !on;
                                }
                            }
                            {
                                let on = self.paint_widgets.tools;
                                if kit::icon_button_sized(
                                    ui,
                                    icons::BRUSH,
                                    if on {
                                        "Fechar ferramentas"
                                    } else {
                                        "Ferramentas de desenho"
                                    },
                                    on,
                                    p,
                                    28.0,
                                    14.0,
                                )
                                .clicked()
                                {
                                    self.paint_widgets.tools = !on;
                                }
                            }
                            {
                                let on = self.paint_widgets.colors;
                                if kit::icon_button_sized(
                                    ui,
                                    icons::PALETTE,
                                    if on {
                                        "Fechar cor e camadas"
                                    } else {
                                        "Cor e camadas"
                                    },
                                    on,
                                    p,
                                    28.0,
                                    14.0,
                                )
                                .clicked()
                                {
                                    self.paint_widgets.colors = !on;
                                }
                            }
                            {
                                let on = self.paint_widgets.brush;
                                if kit::icon_button_sized(
                                    ui,
                                    icons::SLIDERS_HORIZONTAL,
                                    if on {
                                        "Fechar pincel e ferramenta"
                                    } else {
                                        "Pincel e ferramenta"
                                    },
                                    on,
                                    p,
                                    28.0,
                                    14.0,
                                )
                                .clicked()
                                {
                                    self.paint_widgets.brush = !on;
                                }
                            }
                            if pages_ok {
                                let on = self.paint_widgets.refs;
                                if kit::icon_button_sized(
                                    ui,
                                    icons::IMAGE,
                                    if on {
                                        "Fechar referências"
                                    } else {
                                        "Referências do quadro"
                                    },
                                    on,
                                    p,
                                    28.0,
                                    14.0,
                                )
                                .clicked()
                                {
                                    self.paint_widgets.refs = !on;
                                }
                            }
                            if timeline_ok {
                                let on = self.paint_widgets.timeline;
                                if kit::icon_button_sized(
                                    ui,
                                    icons::CLOCK,
                                    if on {
                                        "Fechar linha do tempo"
                                    } else {
                                        "Linha do tempo"
                                    },
                                    on,
                                    p,
                                    28.0,
                                    14.0,
                                )
                                .clicked()
                                {
                                    self.paint_widgets.timeline = !on;
                                }
                            }
                        });
                    });
            });

        if let Some(e) = self.error.take() {
            toast = Some(e);
        }
        toast
    }

    fn paint_top(
        &mut self,
        ui: &mut egui::Ui,
        p: crate::theme::Palette,
        toast: &mut Option<String>,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
            ui.label(crate::kit::icon(icons::PEN_TOOL, 15.0).color(p.muted));
            let full_name = self
                .path
                .rsplit('/')
                .next()
                .unwrap_or(&self.path)
                .trim_end_matches(".storyboard")
                .to_string();
            let name = short_name(&full_name, 26);
            ui.add(
                egui::Label::new(
                    RichText::new(name)
                        .font(crate::kit::medium(13.0))
                        .color(p.text),
                )
                .sense(Sense::hover()),
            )
            .on_hover_text(&full_name);
            let kind = match self.doc.kind() {
                "canvas" => "tela",
                "animatic" => "animática",
                "presentation" => "prancha",
                "webtoon" => "webtoon",
                "manga" | "name" => "mangá",
                _ => "storyboard",
            };
            ui.label(RichText::new(format!("· {kind}")).size(10.5).color(p.faint));
            ui.separator();
            ui.label(
                RichText::new(format!("{:.0}%", self.zoom * 100.0))
                    .size(10.5)
                    .color(p.faint),
            );
            if crate::kit::icon_button_sized(
                ui,
                icons::MAXIMIZE,
                "Ajustar à tela (0)",
                false,
                p,
                28.0,
                13.0,
            )
            .clicked()
            {
                self.fit = true;
            }
            if self.has_timeline() && !self.is_pages() {
                let playing = self.playing.is_some();
                if crate::kit::icon_button_sized(
                    ui,
                    if playing { icons::SQUARE } else { icons::PLAY },
                    if playing {
                        "Parar (espaço)"
                    } else {
                        "Reproduzir"
                    },
                    playing,
                    p,
                    28.0,
                    13.0,
                )
                .clicked()
                {
                    self.playing = if playing {
                        None
                    } else {
                        Some((Instant::now(), self.frame))
                    };
                    self.invalidate();
                }
            }
            if self.has_timeline() {
                let onion = self.doc.board["onion"]["enabled"]
                    .as_bool()
                    .unwrap_or(false);
                if crate::kit::icon_button_sized(
                    ui,
                    icons::LAYERS_2,
                    "Papel de cebola (O)",
                    onion,
                    p,
                    28.0,
                    13.0,
                )
                .clicked()
                {
                    self.doc.board["onion"]["enabled"] = json!(!onion);
                    self.invalidate();
                    self.schedule_save();
                }
            }
            let fs = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
            if crate::kit::icon_button_sized(
                ui,
                icons::MAXIMIZE_2,
                "Tela cheia imersiva (F11): só o desenho, sem chrome do app",
                fs,
                p,
                28.0,
                13.0,
            )
            .clicked()
            {
                self.enter_immersive();
                if !fs {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
                }
            }
            if crate::kit::icon_button_sized(
                ui,
                icons::FOCUS,
                "Modo imersivo (Tab): só o desenho e a referência",
                false,
                p,
                28.0,
                13.0,
            )
            .clicked()
            {
                self.enter_immersive();
            }
            ui.separator();
            if crate::kit::icon_button_sized(
                ui,
                icons::UNDO_2,
                "Desfazer (Cmd+Z)",
                false,
                p,
                28.0,
                13.0,
            )
            .clicked()
            {
                self.undo();
            }
            if crate::kit::icon_button_sized(
                ui,
                icons::REDO_2,
                "Refazer (Cmd+Shift+Z)",
                false,
                p,
                28.0,
                13.0,
            )
            .clicked()
            {
                self.redo();
            }
            self.export_menu(ui, p);
            if self.doc.kind() != "canvas"
                && crate::kit::icon_button_sized(
                    ui,
                    icons::FILE_DOWN,
                    "Prancha em PDF",
                    false,
                    p,
                    28.0,
                    13.0,
                )
                .clicked()
            {
                if self.is_pages() {
                    self.export_pages_pdf();
                } else {
                    self.export_presentation_pdf();
                }
            }
            if self.is_pages()
                && crate::kit::icon_button_sized(
                    ui,
                    icons::PLUS,
                    "Novo quadro depois deste",
                    false,
                    p,
                    28.0,
                    13.0,
                )
                .clicked()
            {
                let f = self.frame;
                let mut new = 0;
                self.structure(|d| new = techne_core::board::pages::add_page(d, f + 1, "one"));
                self.frame = new;
                self.invalidate();
            }
        });
        let _ = toast;
    }

    fn paint_tools_body(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) {
        let pages_kind = self.is_pages();
        let tools = [
            (Tool::Brush(BrushKind::Pencil), icons::PENCIL, "Lápis (B)"),
            (Tool::Brush(BrushKind::Pen), icons::PEN_TOOL, "Caneta (P)"),
            (Tool::Brush(BrushKind::Brush), icons::PAINTBRUSH, "Pincel"),
            (
                Tool::Brush(BrushKind::Marker),
                icons::HIGHLIGHTER,
                "Marcador",
            ),
            (
                Tool::Brush(BrushKind::Eraser),
                icons::ERASER,
                "Borracha (E)",
            ),
            (Tool::Fill, icons::PAINT_BUCKET, "Balde (G)"),
            (Tool::Lasso, icons::LASSO, "Laço (L)"),
            (
                Tool::Lace,
                icons::SPARKLES,
                "Renda (R): laço na roupa e aplica",
            ),
            (Tool::Shape, icons::SHAPES, "Formas (U)"),
            (Tool::Select, icons::SQUARE_DASHED, "Seleção (M)"),
            (Tool::Move, icons::MOVE, "Mover (V)"),
            (Tool::Hand, icons::HAND, "Mão (H)"),
            (Tool::Picker, icons::PIPETTE, "Conta-gotas (I)"),
            (Tool::Panel, icons::SQUARE_SPLIT_HORIZONTAL, "Quadros (J)"),
            (Tool::Balloon, icons::MESSAGE_CIRCLE, "Balões (W)"),
        ];
        let mut shown = 0;
        for chunk in tools.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (t, glyph, tip) in chunk {
                    if matches!(t, Tool::Panel | Tool::Balloon) && !pages_kind {
                        continue;
                    }
                    let sel = self.tool == *t;
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(32.0, 32.0), Sense::click());
                    if sel {
                        ui.painter().rect_filled(rect, 8.0, p.bg_active);
                        ui.painter().rect_stroke(
                            rect,
                            8.0,
                            egui::Stroke::new(1.0_f32, p.border_strong),
                            egui::StrokeKind::Inside,
                        );
                    } else if resp.hovered() {
                        ui.painter().rect_filled(rect, 8.0, p.bg_hover);
                    }
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        *glyph,
                        crate::kit::icon_font(16.0),
                        if sel { p.text } else { p.muted },
                    );
                    if resp.on_hover_text(*tip).clicked() {
                        self.tool = *t;
                    }
                    shown += 1;
                }
            });
        }
        let _ = shown;
        if self.spread().is_some() {
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(2.0);
            let joined = self.is_joined();
            if crate::kit::icon_button_sized(
                ui,
                icons::BOOK_OPEN,
                if joined {
                    "Separar as páginas"
                } else {
                    "Unir as páginas"
                },
                joined,
                p,
                32.0,
                13.0,
            )
            .clicked()
            {
                self.toggle_joined();
            }
        }
    }

    fn paint_pages_body(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette, room: f32) {
        let has_settings = self.is_pages() || self.doc.kind() != "canvas";
        let usable = room.max(24.0);
        let frames_h = if has_settings {
            ((usable - 8.0) * 0.58).max(20.0)
        } else {
            usable
        };
        let w = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(w, frames_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| self.frames_ui(ui, p),
        );
        if has_settings {
            ui.add_space(4.0);
            crate::kit::hairline(ui, p);
            ui.add_space(4.0);
            let rest = (usable - frames_h - 8.0).max(12.0);
            egui::ScrollArea::vertical()
                .id_salt("paint-page-settings")
                .max_height(rest)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    if self.is_pages() {
                        self.page_ui(ui, p);
                    } else {
                        self.notes_ui(ui, p);
                    }
                });
        }
    }

    fn paint_brush_body(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if let Some(k) = self.brush() {
                let s = self.settings.get_mut(&k).expect("brush settings");
                ui.label(crate::kit::icon(icons::CIRCLE, 12.0).color(p.faint))
                    .on_hover_text("tamanho");
                ui.spacing_mut().slider_width = 78.0;
                ui.add(
                    egui::Slider::new(&mut s.size, 1.0..=300.0)
                        .logarithmic(true)
                        .show_value(false),
                );
                ui.label(
                    RichText::new(format!("{:.0}", s.size))
                        .size(11.0)
                        .color(p.muted),
                );
                ui.label(RichText::new("opacidade").size(10.0).color(p.faint));
                ui.add(egui::Slider::new(&mut s.opacity, 0.05..=1.0).show_value(false));
                ui.label(RichText::new("estabilização").size(10.0).color(p.faint));
                ui.add(egui::Slider::new(&mut s.smoothing, 0.0..=0.95).show_value(false));
                ui.label(RichText::new("dureza").size(10.0).color(p.faint));
                ui.add(egui::Slider::new(&mut s.hardness, 0.0..=1.0).show_value(false));
            } else {
                self.tool_options(ui, p);
            }
        });
    }

    fn paint_colors(&mut self, ui: &mut egui::Ui, p: crate::theme::Palette) {
        let palette = self.doc.palette();
        let recent = self.recent_colors();
        let current = Color32::from_rgb(self.color[0], self.color[1], self.color[2]);
        let mut picked: Option<String> = None;
        let mut add = false;
        let mut removed: Option<String> = None;
        let mut reset = false;
        let mut hsv = self.hsv;
        let mut hsv_changed = false;
        ui.horizontal(|ui| {
            let (rect, trigger) = ui.allocate_exact_size(egui::vec2(38.0, 30.0), Sense::click());
            ui.painter().circle_filled(rect.center(), 12.0, current);
            ui.painter().circle_stroke(
                rect.center(),
                14.0,
                egui::Stroke::new(1.0_f32, p.border_strong),
            );
            let r = trigger.on_hover_text("Cor · abre o seletor");
            egui::Popup::from_toggle_button_response(&r)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_width(crate::color_ui::WIDTH);
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 7.0);
                    hsv_changed |= crate::color_ui::picker(ui, &mut hsv, p);
                    if !recent.is_empty() {
                        ui.label(
                            RichText::new("Recentes")
                                .font(crate::kit::medium(10.0))
                                .color(p.faint),
                        );
                        if let Some(h) = crate::color_ui::recent(ui, &recent, current, p) {
                            picked = Some(h);
                        }
                    }
                    let (a, r) = crate::color_ui::palette_header(ui, palette.len(), p);
                    add |= a;
                    reset |= r;
                    let g = crate::color_ui::palette_grid(ui, &palette, current, p);
                    if g.picked.is_some() {
                        picked = g.picked;
                    }
                    if g.removed.is_some() {
                        removed = g.removed;
                    }
                });
            ui.vertical(|ui| {
                ui.label(RichText::new("cor").size(10.0).color(p.faint));
                ui.label(RichText::new(self.color_hex()).size(10.5).color(p.muted));
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::kit::icon_button_sized(
                    ui,
                    icons::PALETTE,
                    "Todas as cores",
                    false,
                    p,
                    24.0,
                    13.0,
                )
                .clicked()
                {
                    egui::Popup::open_id(ui.ctx(), r.id.with("popup"));
                }
            });
        });
        ui.add_space(3.0);
        // the first twelve at one glance, in rows of six
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
            for sw in palette.iter().take(12) {
                let col = crate::color_ui::color(sw);
                let (rect, r) = ui.allocate_exact_size(egui::vec2(33.0, 22.0), Sense::click());
                ui.painter().rect_filled(rect, 5.0, col);
                ui.painter().rect_stroke(
                    rect,
                    5.0,
                    egui::Stroke::new(1.0_f32, Color32::from_black_alpha(28)),
                    egui::StrokeKind::Inside,
                );
                if col == current {
                    ui.painter().rect_stroke(
                        rect.expand(1.0),
                        6.0,
                        egui::Stroke::new(1.5_f32, p.text),
                        egui::StrokeKind::Inside,
                    );
                }
                if r.on_hover_text(sw).clicked() {
                    picked = Some(sw.clone());
                }
            }
        });
        if !recent.is_empty() {
            ui.add_space(2.0);
            if let Some(h) = crate::color_ui::recent(ui, &recent, current, p) {
                picked = Some(h);
            }
        }
        if hsv_changed {
            self.set_hsv(hsv);
        }
        if let Some(h) = picked {
            let c = crate::color_ui::color(&h);
            self.set_color([c.r(), c.g(), c.b()]);
            self.remember_color(&h);
            if matches!(
                self.tool,
                Tool::Brush(BrushKind::Eraser) | Tool::Hand | Tool::Picker
            ) {
                self.tool = Tool::Brush(BrushKind::Pen);
            }
        }
        if add {
            let hex = self.color_hex();
            self.add_to_palette(&hex);
        }
        if let Some(h) = removed {
            self.remove_from_palette(&h);
        }
        if reset {
            self.reset_palette();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(kind: &str) -> (BoardEditor, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let abs = dir.path().join("teste.storyboard");
        let doc = techne_core::board::pages::board_for_kind(
            &techne_core::board::pages::KindOptions::defaults(kind),
        );
        let mut b = BoardEditor::create_doc("teste.storyboard", abs, doc).unwrap();
        b.paint_layout = true;
        (b, dir)
    }

    fn render(b: &mut BoardEditor, ctx: &egui::Context, w: f32, h: f32) {
        let p = crate::theme::Palette::new(&Default::default());
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h));
        for _ in 0..3 {
            let _ = crate::testutil::run_ui(
                ctx,
                egui::RawInput {
                    screen_rect: Some(bounds),
                    ..Default::default()
                },
                |ui| {
                    let _ = b.ui(ui, p);
                },
            );
        }
    }

    fn test_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        crate::fonts::install(&ctx);
        ctx
    }

    #[test]
    fn paint_studio_draws_canvas_first_at_1280x800_and_900x600() {
        for (w, h) in [(1280.0, 800.0), (900.0, 600.0)] {
            for kind in ["animatic", "name", "canvas"] {
                let (mut b, _dir) = editor(kind);
                // canvas-first defaults: tools, colour/layers and brush float
                // open; pages and references start closed (one click away).
                assert!(b.paint_widgets.tools);
                assert!(b.paint_widgets.colors);
                assert!(b.paint_widgets.brush);
                assert!(!b.paint_widgets.pages);
                assert!(!b.paint_widgets.refs);
                let ctx = test_ctx();
                render(&mut b, &ctx, w, h);
                // every floating widget can be opened and closed.
                b.paint_widgets.pages = true;
                b.paint_widgets.refs = true;
                b.paint_widgets.timeline = b.has_timeline();
                render(&mut b, &ctx, w, h);
                b.paint_widgets.tools = false;
                b.paint_widgets.colors = false;
                b.paint_widgets.brush = false;
                b.paint_widgets.pages = false;
                b.paint_widgets.refs = false;
                b.paint_widgets.timeline = false;
                render(&mut b, &ctx, w, h);
            }
        }
    }

    #[test]
    fn tools_stay_available_and_paint_studio_is_not_the_classic_fixed_columns() {
        let (mut b, _dir) = editor("animatic");
        b.paint_layout = true;
        assert!(!b.is_pages());
        // painter still owns all tools through the floating palette state.
        b.tool = Tool::Brush(BrushKind::Pen);
        b.paint_widgets.tools = true;
        let ctx = test_ctx();
        render(&mut b, &ctx, 900.0, 600.0);
        assert_eq!(b.tool, Tool::Brush(BrushKind::Pen));
        // classic layout still chooses its own branches when paint_layout is off.
        b.paint_layout = false;
        render(&mut b, &ctx, 1280.0, 800.0);
    }
}

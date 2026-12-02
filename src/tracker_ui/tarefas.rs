//! The task screen: the vault's markdown tasks, smart lists, quick capture
//! and the Eisenhower matrix. Nothing is copied out of the notes.

use super::widgets;
use super::{Out, TaskView, Tracker};
use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette};
use crate::vault::Vault;
use ateliet_core::datefmt::Locale;
use ateliet_core::tracker::model::normalize;
use ateliet_core::tracker::tasks::{self, Bucket, Quadrant, Smart, Task};
use chrono::{Datelike, NaiveDate, Weekday};
use eframe::egui::{self, Align2, FontId, RichText, Sense, Stroke};

pub fn ui(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, loc: &Locale, today: NaiveDate, out: &mut Vec<Out>) {
    let all = t.tasks(vault).to_vec();
    let counts = |s: Smart| all.iter().filter(|x| s.matches(x, today)).count();
    let open = all.iter().filter(|x| x.is_open()).count();
    let overdue = all.iter().filter(|x| x.is_overdue(today)).count();

    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Tarefas").font(kit::bold(23.0)).color(p.text));
            ui.add_space(2.0);
            ui.label(RichText::new(format!("{open} em aberto · {overdue} atrasadas · fonte: {}", t.task_note)).font(FontId::proportional(11.5)).color(p.muted));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::icon_chip(ui, icons::LAYOUT_GRID, "Matriz", t.task_view == TaskView::Matrix, p).clicked() {
                t.task_view = TaskView::Matrix;
            }
            if widgets::icon_chip(ui, icons::LAYOUT_LIST, "Lista", t.task_view == TaskView::List, p).clicked() {
                t.task_view = TaskView::List;
            }
        });
    });
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.label(kit::icon(icons::FILE_TEXT, 13.0).color(p.faint));
        ui.label(RichText::new(&t.task_note).font(kit::medium(11.0)).color(p.muted));
        if t.task_note_exists(vault) {
            if kit::quiet(ui, Some(icons::ARROW_UP_RIGHT), "Abrir a nota", p).clicked() {
                out.push(Out::Open(t.task_note.clone()));
            }
        } else {
            ui.label(RichText::new("será criada quando a primeira tarefa entrar").font(FontId::proportional(10.0)).color(p.faint));
        }
    });
    ui.add_space(6.0);

    ui.horizontal_wrapped(|ui| {
        for s in [Smart::Today, Smart::Overdue, Smart::Upcoming, Smart::NoDate, Smart::Open, Smart::Done] {
            let n = counts(s);
            let label = if n > 0 { format!("{}  {}", s.label(), n) } else { s.label().to_string() };
            if widgets::chip(ui, &label, t.task_smart == s, p).clicked() {
                t.task_smart = s;
            }
        }
    });
    ui.add_space(10.0);

    // quick capture
    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(10).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
        let mut add = false;
        ui.horizontal(|ui| {
            let field_w = (ui.available_width() - 104.0).max(160.0);
            let field = ui.add(egui::TextEdit::singleline(&mut t.new_task).hint_text("Nova tarefa… (Enter para guardar)").desired_width(field_w).margin(egui::Margin::symmetric(9, 7)));
            let enter = (field.has_focus() || field.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if enter {
                add = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kit::primary_icon(ui, icons::PLUS, "Adicionar", p).clicked() {
                    add = true;
                }
            });
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new("para").font(FontId::proportional(10.0)).color(p.faint));
            for when in [super::NewTaskWhen::Today, super::NewTaskWhen::Tomorrow, super::NewTaskWhen::NoDate] {
                if widgets::chip(ui, when.label(), t.new_task_when == when, p).clicked() {
                    t.new_task_when = when;
                }
            }
            ui.label(RichText::new(format!("· entra em {}", t.task_note)).font(FontId::proportional(10.0)).color(p.faint));
        });
        if add && !t.new_task.trim().is_empty() {
            out.push(Out::AddTask { note: t.task_note.clone(), text: t.new_task.trim().to_string(), due: t.new_task_when.date(today), created: today });
            t.new_task.clear();
        }
    });
    ui.add_space(12.0);

    let query = normalize(&t.task_query);
    let mut shown: Vec<Task> = all
        .into_iter()
        .filter(|x| t.task_smart.matches(x, today))
        .filter(|x| {
            if query.is_empty() {
                return true;
            }
            let hay = normalize(&format!("{} {} {} {}", x.text, x.path, x.tags.join(" "), x.section.clone().unwrap_or_default()));
            hay.contains(&query)
        })
        .collect();
    sort_tasks(&mut shown, t.task_smart, today);

    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut t.task_query).hint_text("Filtrar por texto, nota ou tag").desired_width(260.0).margin(egui::Margin::symmetric(9, 5)));
        ui.label(RichText::new(format!("{} mostradas", shown.len())).font(FontId::proportional(10.5)).color(p.faint));
    });
    ui.add_space(10.0);

    if shown.is_empty() {
        empty(ui, t, p, today);
        return;
    }

    if t.task_view == TaskView::Matrix {
        matrix(ui, &mut shown, vault, p, today, out);
        return;
    }

    // List: grouped by when, except the lists that are already one bucket.
    let grouped = matches!(t.task_smart, Smart::Open | Smart::Done | Smart::Today);
    if grouped {
        let mut order = [Bucket::Overdue, Bucket::Today, Bucket::Tomorrow, Bucket::Week, Bucket::Later, Bucket::NoDate, Bucket::Done];
        for b in order.iter_mut() {
            let group: Vec<&Task> = shown.iter().filter(|x| tasks::bucket(x, today) == *b).collect();
            if group.is_empty() {
                continue;
            }
            bucket_head(ui, *b, group.len(), p);
            for task in group {
                task_row(ui, task, vault, p, today, out);
                ui.add_space(4.0);
            }
            ui.add_space(8.0);
        }
    } else {
        for task in &shown {
            task_row(ui, task, vault, p, today, out);
            ui.add_space(4.0);
        }
    }
    let _ = loc;
    let _ = tasks::quadrant;
}

fn sort_tasks(list: &mut [Task], smart: Smart, today: NaiveDate) {
    let date_key = |t: &Task| t.plan_date().map(|d| d.num_days_from_ce()).unwrap_or(i32::MAX);
    list.sort_by(|a, b| {
        match smart {
            Smart::Done => b.completed.map(|d| d.num_days_from_ce()).unwrap_or(0).cmp(&a.completed.map(|d| d.num_days_from_ce()).unwrap_or(0)).then(a.text.to_lowercase().cmp(&b.text.to_lowercase())),
            Smart::Overdue | Smart::Upcoming => date_key(a).cmp(&date_key(b)).then(b.priority.rank().cmp(&a.priority.rank())),
            Smart::NoDate => b.priority.rank().cmp(&a.priority.rank()).then(a.text.to_lowercase().cmp(&b.text.to_lowercase())),
            _ => {
                let ba = bucket_order(tasks::bucket(a, today));
                let bb = bucket_order(tasks::bucket(b, today));
                ba.cmp(&bb).then(date_key(a).cmp(&date_key(b))).then(b.priority.rank().cmp(&a.priority.rank())).then(a.text.to_lowercase().cmp(&b.text.to_lowercase()))
            }
        }
    });
}

fn bucket_order(b: Bucket) -> u8 {
    match b {
        Bucket::Overdue => 0,
        Bucket::Today => 1,
        Bucket::Tomorrow => 2,
        Bucket::Week => 3,
        Bucket::Later => 4,
        Bucket::NoDate => 5,
        Bucket::Done => 6,
    }
}

fn bucket_head(ui: &mut egui::Ui, b: Bucket, n: usize, p: Palette) {
    ui.horizontal(|ui| {
        let color = match b {
            Bucket::Overdue => p.error,
            Bucket::Today => p.accent_strong,
            Bucket::Done => p.faint,
            _ => p.muted,
        };
        let (r, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 3.0, color);
        ui.label(RichText::new(b.label()).font(kit::medium(11.0)).color(p.muted));
        ui.label(RichText::new(n.to_string()).font(FontId::proportional(10.0)).color(p.faint));
    });
    ui.add_space(4.0);
}

fn task_row(ui: &mut egui::Ui, t: &Task, _vault: &Vault, p: Palette, today: NaiveDate, out: &mut Vec<Out>) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 54.0), Sense::hover());
    let fill = if resp.hovered() { p.bg_hover } else { p.bg_secondary };
    ui.painter().rect_filled(rect, 8.0, fill);
    ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
    let content = rect.shrink2(egui::vec2(12.0, 8.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::left_to_right(egui::Align::Center)));
    child.spacing_mut().item_spacing.x = 8.0;
    if t.indent > 0 {
        child.add_space((t.indent as f32 * 14.0).min(42.0));
    }
    let done = t.done || t.cancelled;
    let (cr, check) = ui_check(&mut child, done, t.priority, p);
    if check.clicked() {
        out.push(Out::ToggleTask(t.path.clone(), t.line, t.status));
    }
    let _ = cr;
    let right_w = 178.0;
    let mid_w = (content.width() - 26.0 - right_w).max(120.0);
    let mid = child.allocate_ui_with_layout(egui::vec2(mid_w, 38.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        let text_color = if t.done || t.cancelled { p.faint } else { p.text };
        let mut text = RichText::new(&t.text).font(egui::FontId::proportional(12.5)).color(text_color);
        if t.done {
            text = text.strikethrough();
        }
        let label = ui.add(egui::Label::new(text).truncate().sense(Sense::click()));
        if label.clicked() {
            out.push(Out::OpenTask(t.path.clone(), t.line));
        }
        let mut meta = t.note_name().to_string();
        if let Some(s) = &t.section {
            if !s.is_empty() {
                meta.push_str(" · ");
                meta.push_str(s);
            }
        }
        if let (Some(scheduled), Some(due)) = (t.scheduled, t.due) {
            if due != scheduled {
                meta.push_str(" · vence ");
                meta.push_str(&format!("{}", due.format("%d/%m")));
            }
        }
        if !t.tags.is_empty() {
            meta.push_str(" · ");
            meta.push_str(&t.tags.iter().take(3).map(|x| format!("#{x}")).collect::<Vec<_>>().join(" "));
        }
        ui.add(egui::Label::new(RichText::new(meta).font(egui::FontId::proportional(9.5)).color(p.faint)).truncate());
    });
    mid.response.context_menu(|ui| {
        if ui.button("Abrir a nota").clicked() {
            out.push(Out::OpenTask(t.path.clone(), t.line));
            ui.close_menu();
        }
        if ui.button(if t.done { "Marcar como pendente" } else { "Marcar como feita" }).clicked() {
            out.push(Out::ToggleTask(t.path.clone(), t.line, t.status));
            ui.close_menu();
        }
        if ui.button("Copiar o texto").clicked() {
            ui.ctx().copy_text(t.text.clone());
            ui.close_menu();
        }
    });
    child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if t.priority != tasks::Priority::None {
            let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 3.5, super::priority_color(t.priority, p));
            ui.label(RichText::new(t.priority.label()).font(FontId::proportional(9.5)).color(p.faint));
        }
        let when = t.plan_date();
        if let Some(d) = when {
            let (text, color) = if d < today {
                (format!("atrasada · {}", d.format("%d/%m")), p.error)
            } else if d == today {
                ("hoje".to_string(), p.accent_strong)
            } else if d == today + chrono::Duration::days(1) {
                ("amanhã".to_string(), p.muted)
            } else if (d - today).num_days() <= 7 && d.weekday() != Weekday::Sun {
                (format!("{}", widgets::weekday_name(d.weekday(), ateliet_core::datefmt::locale("pt"))), p.muted)
            } else {
                (d.format("%d/%m").to_string(), p.muted)
            };
            ui.label(RichText::new(text).font(kit::medium(10.5)).color(color));
        } else if let Some(d) = t.start {
            ui.label(RichText::new(format!("início {}", d.format("%d/%m"))).font(FontId::proportional(9.5)).color(p.faint));
        }
    });
}

fn empty(ui: &mut egui::Ui, t: &mut Tracker, p: Palette, today: NaiveDate) {
    egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12).inner_margin(egui::Margin::symmetric(22, 26)).show(ui, |ui| {
        ui.vertical_centered(|ui| {
            let (glyph, title) = match t.task_smart {
                Smart::Today => (icons::SUN, "Nada para hoje"),
                Smart::Overdue => (icons::TRIANGLE_ALERT, "Nada atrasado"),
                Smart::Upcoming => (icons::CALENDAR_RANGE, "Nada à frente"),
                Smart::NoDate => (icons::INBOX, "A caixa está limpa"),
                Smart::Done => (icons::CHECK, "Nada concluído ainda"),
                Smart::Open => (icons::CHECK, "Tudo em ordem"),
            };
            ui.label(kit::icon(glyph, 26.0).color(p.faint));
            ui.add_space(8.0);
            ui.label(RichText::new(title).font(kit::medium(15.0)).color(p.text));
            ui.add_space(3.0);
            ui.label(RichText::new(format!("A nota {} está vazia. Escreva uma acima: a Rotina não lê as tarefas do resto do cofre.", t.task_note)).font(FontId::proportional(11.0)).color(p.muted));
            let _ = today;
        });
    });
}

fn matrix(ui: &mut egui::Ui, shown: &mut [Task], vault: &Vault, p: Palette, today: NaiveDate, out: &mut Vec<Out>) {
    let mut groups: Vec<(Quadrant, Vec<&mut Task>)> = vec![(Quadrant::Do, Vec::new()), (Quadrant::Schedule, Vec::new()), (Quadrant::Delegate, Vec::new()), (Quadrant::Drop, Vec::new())];
    for t in shown.iter_mut() {
        let q = tasks::quadrant(t, today);
        if let Some((_, list)) = groups.iter_mut().find(|(x, _)| *x == q) {
            list.push(t);
        }
    }
    for (_, list) in &mut groups {
        list.sort_by(|a, b| a.date().cmp(&b.date()).then(b.priority.rank().cmp(&a.priority.rank())).then(a.text.to_lowercase().cmp(&b.text.to_lowercase())));
    }
    let width = ui.available_width();
    for pair in groups.chunks_mut(2) {
        ui.horizontal_top(|ui| {
            for (q, list) in pair.iter_mut() {
                matrix_card(ui, *q, list, vault, p, today, out, (width - 12.0) / 2.0);
                ui.add_space(12.0);
            }
        });
        ui.add_space(12.0);
    }
}

fn matrix_card(ui: &mut egui::Ui, q: Quadrant, list: &mut [&mut Task], _vault: &Vault, p: Palette, today: NaiveDate, out: &mut Vec<Out>, width: f32) {
    let color = match q {
        Quadrant::Do => p.error,
        Quadrant::Schedule => p.accent_strong,
        Quadrant::Delegate => p.highlight,
        Quadrant::Drop => p.faint,
    };
    let fill = mix(p.bg_secondary, color, if p.dark { 0.07 } else { 0.05 });
    egui::Frame::new().fill(fill).stroke(Stroke::new(1.0_f32, mix(p.border, color, 0.35))).corner_radius(12).inner_margin(egui::Margin::symmetric(14, 12)).show(ui, |ui| {
        ui.set_width(width);
        ui.set_min_height(190.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 4.0, color);
            ui.label(RichText::new(q.label()).font(kit::medium(13.0)).color(p.text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(list.len().to_string()).font(kit::medium(11.0)).color(p.faint));
            });
        });
        ui.label(RichText::new(q.caption()).font(FontId::proportional(10.0)).color(p.faint));
        ui.add_space(8.0);
        if list.is_empty() {
            ui.label(RichText::new("Nada neste quadrante.").font(FontId::proportional(10.5)).color(p.faint));
        }
        for t in list.iter().take(4) {
            ui.horizontal(|ui| {
                let mut done = t.done;
                if ui.add(egui::Checkbox::without_text(&mut done)).clicked() {
                    out.push(Out::ToggleTask(t.path.clone(), t.line, t.status));
                }
                let resp = ui.add(egui::Label::new(RichText::new(&t.text).font(FontId::proportional(11.0)).color(if t.done { p.faint } else { p.text })).truncate().sense(Sense::click()));
                if resp.clicked() {
                    out.push(Out::OpenTask(t.path.clone(), t.line));
                }
                if let Some(d) = t.date() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let text = if d < today { "atrasada".into() } else if d == today { "hoje".into() } else { d.format("%d/%m").to_string() };
                        ui.label(RichText::new(text).font(FontId::proportional(9.0)).color(if d < today { p.error } else { p.faint }));
                    });
                }
            });
        }
        if list.len() > 4 {
            ui.label(RichText::new(format!("e mais {}", list.len() - 4)).font(FontId::proportional(10.0)).color(p.faint));
        }
    });
}

fn ui_check(ui: &mut egui::Ui, done: bool, priority: tasks::Priority, p: Palette) -> (egui::Rect, egui::Response) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::click());
    let painter = ui.painter_at(rect);
    let color = if done { p.accent_strong } else { super::priority_color(priority, p) };
    painter.circle_stroke(rect.center(), 8.0, Stroke::new(1.5_f32, if done { p.accent_strong } else { mix(p.border_strong, color, 0.4) }));
    if done {
        painter.circle_filled(rect.center(), 8.0, p.accent_strong);
        painter.text(rect.center(), Align2::CENTER_CENTER, icons::CHECK, kit::icon_font(11.0), p.on_accent);
    }
    (rect, resp)
}

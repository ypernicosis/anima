//! The insights screen: consistency, streaks, the year heatmap and the shape
//! of the week. Numbers, not badges.

use super::widgets;
use super::{Out, Tab, Tracker};
use crate::icons;
use crate::kit;
use crate::theme::{mix, Palette};
use crate::vault::Vault;
use ateliet_core::datefmt::Locale;
use ateliet_core::tracker::model::{month_start, week_start, Habit};
use ateliet_core::tracker::projects;
use ateliet_core::tracker::stats;
use chrono::{Datelike, Duration, NaiveDate};
use eframe::egui::{self, Align2, Color32, FontId, RichText, Sense, Stroke};

pub fn ui(t: &mut Tracker, ui: &mut egui::Ui, vault: &Vault, p: Palette, loc: &Locale, today: NaiveDate, out: &mut Vec<Out>) {
    let active: Vec<Habit> = t.habits.iter().filter(|h| !h.archived && h.start <= today).cloned().collect();
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new("Ritmo").font(kit::bold(23.0)).color(p.text));
            ui.add_space(2.0);
            ui.label(RichText::new("O que o trabalho mostra quando se olha para trás.").font(FontId::proportional(11.5)).color(p.muted));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::button(ui, Some(icons::DOWNLOAD), "Exportar CSV", p).clicked() {
                match t.export_csv(vault) {
                    Ok(path) => {
                        t.notice = Some((format!("Histórico em {path}."), std::time::Instant::now()));
                        out.push(Out::Rescan);
                    }
                    Err(e) => t.notice = Some((format!("Não foi possível exportar: {e}"), std::time::Instant::now())),
                }
            }
        });
    });
    ui.add_space(16.0);

    if !t.projects.is_empty() {
        project_overview(t, ui, p, today);
        ui.add_space(20.0);
        crate::kit::hairline(ui, p);
        ui.add_space(16.0);
    }

    if active.is_empty() {
        egui::Frame::new().fill(p.bg_secondary).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12).inner_margin(egui::Margin::symmetric(22, 26)).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(kit::icon(icons::TRENDING_UP, 26.0).color(p.faint));
                ui.add_space(8.0);
                ui.label(RichText::new("Ainda não há números").font(kit::medium(15.0)).color(p.text));
                ui.add_space(3.0);
                ui.label(RichText::new("Marque alguns dias e volte aqui: a consistência, a sequência e o mapa do ano aparecem sozinhos.").font(FontId::proportional(11.0)).color(p.muted));
                ui.add_space(12.0);
                if kit::primary(ui, "Criar o primeiro hábito", p).clicked() {
                    t.new_habit(today);
                }
            });
        });
        return;
    }

    let summaries: Vec<(Habit, stats::HabitStats)> = active.iter().map(|h| (h.clone(), stats::stats(h, today))).collect();
    let consistency = summaries.iter().map(|(_, s)| s.consistency).sum::<f32>() / summaries.len() as f32;
    let mut best_streak = 0;
    let mut record = 0;
    for (_, s) in &summaries {
        best_streak = best_streak.max(s.current);
        record = record.max(s.longest);
    }
    let checkins: u32 = active.iter().map(|h| h.count_done(month_start(today), today)).sum();
    let month_name = loc.months[today.month0() as usize];

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
        widgets::stat_tile(ui, icons::TARGET, &format!("{}%", (consistency * 100.0).round() as u32), "consistência em 30 dias", p);
        widgets::stat_tile(ui, icons::FLAME, &format!("{best_streak}"), if best_streak == 1 { "dia de sequência" } else { "dias de sequência" }, p);
        widgets::stat_tile(ui, icons::TROPHY, &format!("{record}"), "recorde de sequência", p);
        widgets::stat_tile(ui, icons::CALENDAR_CHECK, &format!("{checkins}"), &format!("registros em {month_name}"), p);
    });
    ui.add_space(18.0);

    // year heatmap
    let year_weeks = if ui.available_width() >= 740.0 { 52 } else { 26 };
    section_title(ui, if year_weeks == 52 { "Mapa do ano" } else { "Mapa das últimas 26 semanas" }, "cada dia soma os hábitos que venciam", p);
    let heat = {
        let active = active.clone();
        move |d: NaiveDate| {
            let mut due = 0;
            let mut done = 0;
            let mut any_skip = false;
            for h in &active {
                if h.start <= d && h.cadence.due_on(d, h.start) {
                    due += 1;
                    if h.done(d) {
                        done += 1;
                    } else if h.skipped(d) {
                        any_skip = true;
                    }
                }
            }
            widgets::Heat {
                scheduled: due > 0,
                done: due > 0 && done >= due,
                skip: due > 0 && done == 0 && any_skip,
                progress: if due == 0 { 0.0 } else { done as f32 / due as f32 },
                future: d > today,
            }
        }
    };
    let active_for_tip = active.clone();
    let clicked = widgets::heatmap(ui, today, year_weeks, 9.5, 3.0, p.accent_strong, p, heat, move |d, _| {
        let mut due = 0;
        let mut done = 0;
        for h in &active_for_tip {
            if h.start <= d && h.cadence.due_on(d, h.start) {
                due += 1;
                if h.done(d) {
                    done += 1;
                }
            }
        }
        format!("{} · {} de {} hábitos", d.format("%d/%m/%Y"), done, due)
    });
    if let Some(d) = clicked {
        t.day = d;
        t.tab = Tab::Today;
    }
    ui.add_space(18.0);

    // twelve weeks
    section_title(ui, "Ritmo das últimas 12 semanas", "registros feitos sobre os esperados", p);
    let weeks: Vec<(NaiveDate, f32, u32, u32)> = (0..12)
        .map(|i| {
            let start = week_start(today) - Duration::days((11 - i) * 7);
            let end = start + Duration::days(6);
            let mut done = 0;
            let mut expected = 0;
            for h in &active {
                if h.start > end {
                    continue;
                }
                let (d, e) = stats::week_summary(h, start);
                done += d;
                expected += e;
            }
            (start, if expected == 0 { 0.0 } else { (done as f32 / expected as f32).min(1.0) }, done, expected)
        })
        .collect();
    bars(ui, &weeks, p);
    ui.add_space(20.0);
    crate::kit::hairline(ui, p);
    ui.add_space(16.0);

    section_title(ui, "Por hábito", "escolha um para ver o histórico completo", p);
    let selected = t.selected.clone().filter(|id| active.iter().any(|h| &h.id == id)).or_else(|| active.first().map(|h| h.id.clone()));
    let width = ui.available_width();
    let left_w = 226.0f32.min(width * 0.32);
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(egui::vec2(left_w, 600.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            egui::ScrollArea::vertical().id_salt("insights-habits").max_height(600.0).show(ui, |ui| {
                for h in &active {
                    let st = stats::stats(h, today);
                    let is_sel = selected.as_deref() == Some(h.id.as_str());
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), Sense::click());
                    let fill = if is_sel { p.bg_active } else if resp.hovered() { p.bg_hover } else { Color32::TRANSPARENT };
                    ui.painter().rect_filled(r, 7.0, fill);
                    let c = widgets::color(&h.color, p.accent);
                    ui.painter().circle_filled(r.center() - egui::vec2(r.width() / 2.0 - 16.0, 0.0), 10.0, widgets::tone(c, p, 0.2));
                    ui.painter().text(r.center() - egui::vec2(r.width() / 2.0 - 16.0, 0.0), Align2::CENTER_CENTER, widgets::habit_icon(&h.icon), kit::icon_font(11.0), c);
                    let g = ui.painter().layout(h.name.clone(), kit::medium(12.0), p.text, r.width() - 100.0);
                    ui.painter().galley(egui::pos2(r.left() + 32.0, r.center().y - g.size().y / 2.0 - 5.0), g, p.text);
                    ui.painter().text(egui::pos2(r.left() + 32.0, r.center().y + 9.0), Align2::LEFT_CENTER, format!("{}% · {} seguidos", (st.consistency * 100.0).round() as u32, st.current), FontId::proportional(9.0), p.faint);
                    if resp.clicked() {
                        t.select(&h.id);
                    }
                }
            });
        });
        ui.add_space(18.0);
        ui.vertical(|ui| {
            if let Some(h) = selected.as_ref().and_then(|id| active.iter().find(|h| &h.id == id)).cloned() {
                habit_detail(ui, t, &h, vault, p, loc, today, out);
            }
        });
    });
}

fn project_overview(t: &Tracker, ui: &mut egui::Ui, p: Palette, today: NaiveDate) {
    let active = t.projects.iter().filter(|x| x.stage.is_active() && !x.archived).count();
    let minutes: u32 = t.projects.iter().map(|x| x.minutes_recent(today, 30)).sum();
    let areas = t.project_areas().len();
    let attention = t.projects.iter().filter(|x| x.needs_attention(today)).count();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(10.0, 10.0);
        widgets::stat_tile(ui, icons::LAYOUT_DASHBOARD, &format!("{active}"), if active == 1 { "projeto ativo" } else { "projetos ativos" }, p);
        widgets::stat_tile(ui, icons::TIMER, &super::projetos::minutes_label(minutes), "tempo em 30 dias", p);
        widgets::stat_tile(ui, icons::LAYERS, &format!("{areas}"), if areas == 1 { "frente" } else { "frentes" }, p);
        widgets::stat_tile(ui, icons::HISTORY, &format!("{attention}"), "pedindo atenção", p);
    });
    ui.add_space(16.0);
    section_title(ui, "Pulso do ateliê", "minutos por frente nas últimas 12 semanas", p);
    super::projetos::pulse_chart(ui, &t.projects, today, 12, p);
    ui.add_space(14.0);
    section_title(ui, "Tempo por frente", "últimos 30 dias", p);
    let from = today - Duration::days(29);
    let mut totals: Vec<(String, u32)> = projects::minutes_by_area(&t.projects, from, today).into_iter().collect();
    totals.sort_by(|a, b| b.1.cmp(&a.1));
    let max = totals.iter().map(|(_, m)| *m).max().unwrap_or(0).max(1) as f32;
    if totals.is_empty() {
        ui.label(RichText::new("Nenhuma sessão registrada neste mês.").font(FontId::proportional(11.0)).color(p.faint));
    }
    for (area, mins) in totals.iter().take(8) {
        let color = widgets::color(&projects::area_color(area), p.accent);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 4.0, color);
            ui.label(RichText::new(area).font(FontId::proportional(11.0)).color(p.text));
            let w = (ui.available_width() - 100.0).clamp(60.0, 320.0);
            super::projetos::progress_bar(ui, w, 5.0, *mins as f32 / max, color, p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(super::projetos::minutes_label(*mins)).font(FontId::proportional(10.0)).color(p.muted));
            });
        });
        ui.add_space(3.0);
    }
    ui.add_space(14.0);
    section_title(ui, "Projetos em movimento", "progresso e última sessão", p);
    let mut list: Vec<&ateliet_core::tracker::projects::Project> = t.projects.iter().filter(|x| !x.archived && x.stage.is_active()).collect();
    list.sort_by_key(|x| std::cmp::Reverse(x.quiet_days(today)));
    for pr in list.into_iter().take(7) {
        let color = widgets::color(&pr.color, p.accent);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 11.0, widgets::tone(color, p, 0.2));
            ui.painter().text(r.center(), Align2::CENTER_CENTER, widgets::project_icon(&pr.icon), kit::icon_font(10.5), color);
            ui.add(egui::Label::new(RichText::new(&pr.name).font(kit::medium(11.0)).color(p.text)).truncate());
            let w = (ui.available_width() - 170.0).clamp(60.0, 260.0);
            super::projetos::progress_bar(ui, w, 4.0, pr.progress(), color, p);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(format!("{}%", pr.progress_percent())).font(kit::medium(10.0)).color(p.muted));
                let last = pr.last_worked().map(|d| widgets::relative(d, today)).unwrap_or_else(|| "sem sessões".into());
                ui.label(RichText::new(last).font(FontId::proportional(9.5)).color(p.faint));
            });
        });
        ui.add_space(4.0);
    }
}

fn section_title(ui: &mut egui::Ui, title: &str, caption: &str, p: Palette) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).font(kit::medium(13.5)).color(p.text));
        ui.label(RichText::new(caption).font(FontId::proportional(10.0)).color(p.faint));
    });
    ui.add_space(6.0);
}

fn bars(ui: &mut egui::Ui, weeks: &[(NaiveDate, f32, u32, u32)], p: Palette) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 132.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let bottom = rect.bottom() - 22.0;
    let top = rect.top() + 8.0;
    let n = weeks.len().max(1);
    let slot = rect.width() / n as f32;
    let bw = (slot * 0.58).clamp(8.0, 44.0);
    for (i, (start, frac, done, expected)) in weeks.iter().enumerate() {
        let x = rect.left() + slot * i as f32 + (slot - bw) / 2.0;
        let h = (bottom - top) * frac.clamp(0.0, 1.0);
        let track = egui::Rect::from_min_max(egui::pos2(x, top), egui::pos2(x + bw, bottom));
        painter.rect_filled(track, 4.0, mix(p.bg, p.border, 0.55));
        if h > 0.0 {
            let r = egui::Rect::from_min_max(egui::pos2(x, bottom - h), egui::pos2(x + bw, bottom));
            painter.rect_filled(r, 4.0, if i + 1 == n { p.accent_strong } else { mix(p.accent_strong, p.bg, 0.3) });
            painter.text(egui::pos2(x + bw / 2.0, bottom - h - 2.0), Align2::CENTER_BOTTOM, format!("{}%", (frac * 100.0).round() as u32), FontId::proportional(8.5), p.muted);
        }
        painter.text(egui::pos2(x + bw / 2.0, bottom + 4.0), Align2::CENTER_TOP, format!("{}", start.iso_week().week()), FontId::proportional(8.5), p.faint);
        let resp = ui.interact(track, ui.scope_id().with(("week-bar", start.num_days_from_ce())), Sense::hover());
        resp.on_hover_text(format!("Semana {} · {} registros de {} · {}%", start.iso_week().week(), done, expected, (frac * 100.0).round() as u32));
    }
    painter.text(egui::pos2(rect.left(), rect.top() - 2.0), Align2::LEFT_BOTTOM, "100%", FontId::proportional(8.5), p.faint);
    painter.text(egui::pos2(rect.left(), bottom), Align2::LEFT_CENTER, "0", FontId::proportional(8.5), p.faint);
}

fn habit_detail(ui: &mut egui::Ui, t: &mut Tracker, h: &Habit, vault: &Vault, p: Palette, loc: &Locale, today: NaiveDate, out: &mut Vec<Out>) {
    let st = stats::stats(h, today);
    let c = widgets::color(&h.color, p.accent);
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), Sense::hover());
        ui.painter().circle_filled(r.center(), 18.0, widgets::tone(c, p, 0.22));
        ui.painter().text(r.center(), Align2::CENTER_CENTER, widgets::habit_icon(&h.icon), kit::icon_font(18.0), c);
        ui.vertical(|ui| {
            ui.label(RichText::new(&h.name).font(kit::medium(17.0)).color(p.text));
            ui.label(RichText::new(format!("{} · desde {}", h.cadence.label(), h.start.format("%d/%m/%Y"))).font(FontId::proportional(10.5)).color(p.faint));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if kit::icon_button(ui, icons::FILE_TEXT, "Abrir a nota", false, p).clicked() {
                out.push(Out::Open(h.path.clone()));
            }
            if kit::icon_button(ui, icons::PEN_LINE, "Editar hábito", false, p).clicked() {
                t.edit_habit(&h.id);
            }
        });
    });
    ui.add_space(12.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
        widgets::stat_tile(ui, icons::FLAME, &format!("{}", st.current), "sequência", p);
        widgets::stat_tile(ui, icons::TROPHY, &format!("{}", st.longest), "recorde", p);
        widgets::stat_tile(ui, icons::TARGET, &format!("{}%", (st.consistency * 100.0).round() as u32), &format!("{} dias", st.consistency_days), p);
        widgets::stat_tile(ui, icons::ZAP, &format!("{}%", (st.strength * 100.0).round() as u32), "força recente", p);
    });
    ui.add_space(14.0);
    ui.label(RichText::new("Últimas 26 semanas").font(kit::medium(10.5)).color(p.faint));
    ui.add_space(6.0);
    if let Some(day) = widgets::heatmap(ui, today, 26, 11.0, 3.0, c, p, |d| widgets::Heat {
        scheduled: h.cadence.due_on(d, h.start),
        done: h.done(d),
        skip: h.skipped(d),
        progress: h.progress(d),
        future: d > today,
    }, |d, _| {
        let state = if h.done(d) { "feito" } else if h.skipped(d) { "pulado" } else if h.cadence.due_on(d, h.start) { "pendente" } else { "fora da cadência" };
        format!("{} · {} · {}", d.format("%d/%m/%Y"), state, widgets::value_label(h.value(d), h.target, &h.unit))
    }) {
        t.entry_editor = Some(super::editor::EntryEditor::from_habit(h, day));
    }
    ui.add_space(16.0);
    if h.cadence.quota().is_none() {
        ui.label(RichText::new("Por dia da semana").font(kit::medium(10.5)).color(p.faint));
        ui.add_space(6.0);
        weekday_bars(ui, h, today, c, p);
    } else {
        ui.label(RichText::new("Hábitos por cota se medem pela semana ou pelo mês, não por um dia preferido.").font(FontId::proportional(10.5)).color(p.faint));
    }
    ui.add_space(14.0);
    let best = st.best_weekday.map(|w| widgets::weekday_name(w, loc)).unwrap_or("sem amostra");
    let info = if h.description.trim().is_empty() {
        format!("{} registros no total · {} por semana · melhor dia: {}", st.total_done, {
            let (d, q) = h.week_progress(today);
            format!("{d}/{q}")
        }, best)
    } else {
        format!("{} registros no total · {} por semana · melhor dia: {} · {}", st.total_done, {
            let (d, q) = h.week_progress(today);
            format!("{d}/{q}")
        }, best, h.description.trim())
    };
    ui.label(RichText::new(info).font(FontId::proportional(10.5)).color(p.muted));
    let _ = vault;
}

fn weekday_bars(ui: &mut egui::Ui, h: &Habit, today: NaiveDate, c: Color32, p: Palette) {
    let from = (today - Duration::days(89)).max(h.start);
    let mut total = [0u32; 7];
    let mut done = [0u32; 7];
    let mut d = from;
    while d <= today {
        if h.cadence.due_on(d, h.start) && !h.skipped(d) {
            let i = d.weekday().num_days_from_monday() as usize;
            total[i] += 1;
            if h.done(d) {
                done[i] += 1;
            }
        }
        d += Duration::days(1);
    }
    let names = ["Seg", "Ter", "Qua", "Qui", "Sex", "Sáb", "Dom"];
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width().min(520.0), 96.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let gap = 10.0;
    let bw = ((rect.width() - gap * 6.0) / 7.0).max(10.0);
    let bottom = rect.bottom() - 18.0;
    let top = rect.top() + 4.0;
    for i in 0..7 {
        let x = rect.left() + i as f32 * (bw + gap);
        let ratio = if total[i] == 0 { 0.0 } else { done[i] as f32 / total[i] as f32 };
        painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x, top), egui::pos2(x + bw, bottom)), 3.0, p.bg_active);
        let bh = (bottom - top) * ratio;
        if bh > 0.0 {
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(x, bottom - bh), egui::pos2(x + bw, bottom)), 3.0, c);
        }
        painter.text(egui::pos2(x + bw / 2.0, bottom + 3.0), Align2::CENTER_TOP, names[i], FontId::proportional(8.5), p.faint);
        let resp = ui.interact(egui::Rect::from_min_max(egui::pos2(x, top), egui::pos2(x + bw, bottom)), ui.scope_id().with(("weekday", h.id.as_str(), i)), Sense::hover());
        resp.on_hover_text(format!("{} · {} de {} ({:.0}%)", names[i], done[i], total[i], ratio * 100.0));
    }
}

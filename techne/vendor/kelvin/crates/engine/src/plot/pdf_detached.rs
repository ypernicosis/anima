use std::collections::BTreeMap;

use crate::geom::V2;
use crate::geom::box2::Box2I;

use super::pdf::PdfPlotter;
use super::plotter::Plotter;

pub(super) struct StrokeWord {
    pub(super) units: Vec<u16>,
    pub(super) width: i32,
    pub(super) size: V2,
    pub(super) bold: bool,
    pub(super) italic: bool,
    pub(super) font_size: f64,
}

#[derive(Default)]
pub(super) struct Recording {
    pub(super) words: Vec<(usize, StrokeWord)>,
    pub(super) gap: Gap,
    pub(super) needs_document: bool,
}

#[derive(Default, Clone, Copy)]
pub(super) struct Gap {
    pub(super) at: usize,
    pub(super) width_before: i32,
    pub(super) width_after: i32,
}

pub struct DetachedPage {
    pub(super) gap: Gap,
    pub(super) body: Vec<u8>,
    pub(super) words: Vec<(usize, StrokeWord)>,
    pub(super) hyperlinks: Vec<(Box2I, String)>,
    pub(super) hyperlink_menus: Vec<(Box2I, Vec<String>)>,
    pub(super) bookmarks: BTreeMap<Vec<u16>, (String, Vec<(Box2I, String)>)>,
}

impl PdfPlotter {
    pub fn begin_detached_page(&mut self) {
        self.reset_page_state();
        self.base.out.clear();
        self.recording = Some(Recording::default());
    }

    pub fn leave_detached_gap(&mut self, width_after: Option<i32>) {
        let at = self.base.out.len();
        let width_before = self.base.current_pen_width;
        if let Some(width) = width_after {
            self.set_current_line_width(width, None);
            self.base.out.truncate(at);
        }
        let width_after = self.base.current_pen_width;
        if let Some(recording) = &mut self.recording {
            recording.gap = Gap { at, width_before, width_after };
        }
    }

    pub fn into_detached_page(mut self) -> Option<DetachedPage> {
        let recording = self.recording.take()?;
        if recording.needs_document || self.base.pen_state != b'Z' {
            return None;
        }
        Some(DetachedPage {
            gap: recording.gap,
            body: std::mem::take(&mut self.base.out),
            words: recording.words,
            hyperlinks: std::mem::take(&mut self.hyperlinks_in_page),
            hyperlink_menus: std::mem::take(&mut self.hyperlink_menus_in_page),
            bookmarks: std::mem::take(&mut self.bookmarks_in_page),
        })
    }

    pub fn place_detached_page(&mut self, page: DetachedPage, plot_gap: impl FnOnce(&mut PdfPlotter)) -> bool {
        let start = self.base.out.len();
        let width = self.base.current_pen_width;
        let (before, after) = page.words.split_at(page.words.partition_point(|(at, _)| *at <= page.gap.at));
        self.splice(&page.body, 0, page.gap.at, before);
        self.base.current_pen_width = page.gap.width_before;
        plot_gap(self);
        if self.base.current_pen_width != page.gap.width_after || self.base.pen_state != b'Z' {
            self.base.out.truncate(start);
            self.base.current_pen_width = width;
            return false;
        }
        self.splice(&page.body, page.gap.at, page.body.len(), after);
        self.hyperlinks_in_page = page.hyperlinks;
        self.hyperlink_menus_in_page = page.hyperlink_menus;
        self.bookmarks_in_page = page.bookmarks;
        true
    }

    fn splice(&mut self, body: &[u8], from: usize, to: usize, words: &[(usize, StrokeWord)]) {
        let mut copied = from;
        let mut runs = String::new();
        for (at, word) in words {
            self.base.out.extend_from_slice(&body[copied..*at]);
            copied = *at;
            runs.clear();
            self.push_stroke_runs(word, &mut runs);
            self.base.write(&runs);
        }
        self.base.out.extend_from_slice(&body[copied..to]);
    }
}

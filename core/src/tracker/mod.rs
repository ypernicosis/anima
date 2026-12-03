//! The atelier: projects, habits and tasks as notes, with the numbers that
//! make a portfolio readable over time.
//!
//! - `projects` — a project note, its stages, milestones, sessions and review.
//! - `model` — a habit note, its cadence and its log table.
//! - `stats` — streaks, consistency, strength, heatmap and the weekly review.
//! - `tasks` — the vault's markdown tasks, smart lists and quick capture.

pub mod model;
pub mod projects;
pub mod stats;
pub mod tasks;

pub use model::{Cadence, Entry, Habit, HABIT_KIND, REVIEW_KIND};
pub use projects::{Milestone, Project, ProjectTemplate, Session, Stage, PROJECT_KIND};
pub use stats::HabitStats;
pub use tasks::{Priority, Quadrant, Smart, Task};

/// Whether a page's YAML says it is a tracker note of this kind.
pub fn kind_of(yaml: &serde_json::Value) -> Option<String> {
    let kind = yaml.get("tracker").or_else(|| yaml.get("kind")).or_else(|| yaml.get("tipo"))?;
    let text = match kind {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Bool(_) => return None,
        other => other.to_string(),
    };
    Some(model::normalize(&text))
}

pub fn is_habit_page(yaml: &serde_json::Value) -> bool {
    matches!(kind_of(yaml).as_deref(), Some("habito") | Some("hábito") | Some("habit"))
}

pub fn is_review_page(yaml: &serde_json::Value) -> bool {
    matches!(kind_of(yaml).as_deref(), Some("revisao") | Some("revisão") | Some("review"))
}

pub fn is_project_page(yaml: &serde_json::Value) -> bool {
    matches!(kind_of(yaml).as_deref(), Some("projeto") | Some("projetos") | Some("project"))
}

use super::*;
use std::fs;

fn workspace(name: &str) -> (App, PathBuf) {
    let ctx = egui::Context::default();
    let root = std::env::temp_dir().join(format!("ateliet-flow-{}-{name}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("Nota.md"), "início").unwrap();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
    app.vault = Some(Vault::open(&root, ctx));
    app.open("Nota.md", true);
    (app, root)
}

#[test]
fn closing_one_pane_flushes_the_latest_edit_from_either_copy() {
    let (mut app, root) = workspace("panes");
    let other = app.clone_tab(0).unwrap();
    app.tabs[0].text.push_str(" 1");
    app.tabs[0].last_edit = Some(Instant::now());
    app.sync_clones();
    app.active = other;
    app.tabs[other].text.push_str(" 2");
    app.close_tab(0);
    assert_eq!(fs::read_to_string(root.join("Nota.md")).unwrap(), "início 1 2");
    assert_eq!(app.tabs[0].text, "início 1 2");
    assert!(!app.tabs[0].dirty());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_save_keeps_draft_open_across_navigation() {
    let (mut app, root) = workspace("failed-save");
    app.tabs[0].text.push_str(" rascunho");
    fs::remove_file(root.join("Nota.md")).unwrap();
    fs::create_dir(root.join("Nota.md")).unwrap();
    fs::write(root.join("Outra.md"), "outra").unwrap();
    app.close_tab(0);
    app.open("Outra.md", false);
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tabs[0].text, "início rascunho");
    assert_eq!(app.tabs[app.active].path, "Outra.md");
    fs::remove_dir(root.join("Nota.md")).unwrap();
    app.close_tab(0);
    assert_eq!(fs::read_to_string(root.join("Nota.md")).unwrap(), "início rascunho");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn local_trash_preserves_unsaved_edits_and_previous_files() {
    let (mut app, root) = workspace("trash");
    let cfg = VaultConfig::new(&root);
    cfg.merge("app.json", serde_json::json!({"trashOption":"local"}));
    app.cfg = Some(cfg);
    fs::create_dir(root.join(".trash")).unwrap();
    fs::write(root.join(".trash/Nota.md"), "anterior").unwrap();
    app.tabs[0].text.push_str(" final");
    app.delete("Nota.md");
    assert!(app.tabs.is_empty());
    assert!(!root.join("Nota.md").exists());
    assert_eq!(fs::read_to_string(root.join(".trash/Nota.md")).unwrap(), "anterior");
    assert_eq!(fs::read_to_string(root.join(".trash/Nota 1.md")).unwrap(), "início final");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn atomic_note_save_preserves_a_sibling_with_the_old_temporary_name() {
    let (mut app, root) = workspace("atomic");
    fs::write(root.join("Nota.ateliet-tmp"), "outro arquivo").unwrap();
    app.tabs[0].text = "revisão".into();
    app.save_tab(0);
    assert_eq!(fs::read_to_string(root.join("Nota.ateliet-tmp")).unwrap(), "outro arquivo");
    assert_eq!(fs::read_to_string(root.join("Nota.md")).unwrap(), "revisão");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn storyboard_saves_to_its_new_location_while_open() {
    let (mut app, root) = workspace("storyboard-move");
    let old = "Esboço.storyboard";
    let new = "Cena.storyboard";
    crate::board_ui::BoardEditor::create(old, root.join(old), "canvas", 64, 64).unwrap();
    app.open(old, true);
    app.rename(old, new);
    let board = app.tabs[app.active].board.as_mut().unwrap();
    board.doc.board["nome"] = serde_json::json!("Cena final");
    board.dirty = true;
    app.close_tab(app.active);
    let reopened = crate::board_ui::BoardEditor::open(new, root.join(new)).unwrap();
    assert_eq!(reopened.doc.board["nome"], "Cena final");
    assert!(!root.join(old).exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn sheet_with_a_failed_write_can_be_saved_after_retry() {
    let (mut app, root) = workspace("sheet-retry");
    let mut sheet = crate::sc::sheet_ui::SheetView::open("Nota.md", &root);
    sheet.sheet.fm.insert("talentos".into(), serde_json::json!(["canto"]));
    sheet.changed();
    app.tabs[0].view = Some(crate::sc::View::Sheet(Box::new(sheet)));
    fs::remove_file(root.join("Nota.md")).unwrap();
    fs::create_dir(root.join("Nota.md")).unwrap();
    app.close_tab(0);
    assert!(app.tabs[0].dirty());
    fs::remove_dir(root.join("Nota.md")).unwrap();
    app.close_tab(0);
    assert!(app.tabs.is_empty());
    assert!(fs::read_to_string(root.join("Nota.md")).unwrap().contains("canto"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn renaming_a_video_updates_the_embed_in_the_note() {
    let ctx = egui::Context::default();
    let root = std::env::temp_dir().join(format!("ateliet-video-rename-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("Nota.md"), "# Nota\n\n![[clipe.mp4]]\n").unwrap();
    fs::write(root.join("clipe.mp4"), b"video").unwrap();
    let mut app = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
    app.vault = Some(Vault::open(&root, ctx));
    app.open("Nota.md", true);
    // the vault indexes in the background; wait for the note to be there
    for _ in 0..100 {
        let ready = app.vault.as_ref().unwrap().index.read().unwrap().page("Nota.md").is_some();
        if ready { break; }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    app.rename("clipe.mp4", "novo.mp4");
    assert!(root.join("novo.mp4").exists());
    assert!(!root.join("clipe.mp4").exists());
    let text = fs::read_to_string(root.join("Nota.md")).unwrap();
    assert!(text.contains("![[novo.mp4]]"), "the embed follows the rename: {text}");
    fs::remove_dir_all(root).unwrap();
}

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
fn detaching_a_tab_moves_it_into_its_own_window() {
    let (mut app, root) = workspace("window");
    app.tabs[0].text.push_str(" na janela");
    app.detach_tab(0);
    assert!(app.tabs.is_empty());
    assert_eq!(app.windows.len(), 1);
    assert_eq!(app.windows[0].tab.as_ref().unwrap().path, "Nota.md");
    app.save_all();
    assert_eq!(fs::read_to_string(root.join("Nota.md")).unwrap(), "início na janela");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_window_and_the_main_window_keep_twins_in_step() {
    let (mut app, root) = workspace("window-sync");
    let twin = app.clone_tab(0).unwrap();
    app.detach_tab(twin);
    // typing in the window reaches the copy in the main window
    {
        let t = app.windows[0].tab.as_mut().unwrap();
        t.text.push_str(" janela");
        t.last_edit = Some(Instant::now());
    }
    app.sync_clones();
    assert_eq!(app.tabs[0].text, "início janela");
    // and the other way round
    app.active = 0;
    app.tabs[0].text.push_str(" principal");
    app.tabs[0].last_edit = Some(Instant::now());
    app.sync_clones();
    assert_eq!(app.windows[0].tab.as_ref().unwrap().text, "início janela principal");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn renaming_a_note_follows_into_its_window() {
    let (mut app, root) = workspace("window-rename");
    app.detach_tab(0);
    app.rename("Nota.md", "Outra");
    assert_eq!(app.windows[0].tab.as_ref().unwrap().path, "Outra.md");
    assert!(root.join("Outra.md").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn deleting_a_note_closes_its_window() {
    let (mut app, root) = workspace("window-delete");
    let cfg = VaultConfig::new(&root);
    cfg.merge("app.json", serde_json::json!({"trashOption":"local"}));
    app.cfg = Some(cfg);
    app.detach_tab(0);
    app.delete("Nota.md");
    assert!(app.windows.is_empty());
    assert!(!root.join("Nota.md").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn session_keeps_the_paths_of_the_windows() {
    let (mut app, root) = workspace("window-session");
    app.cfg = Some(VaultConfig::new(&root));
    app.detach_tab(0);
    let path = root.join(".obsidian/ateliet/native-session.json");
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(saved["tabs"].as_array().unwrap().len(), 0);
    assert_eq!(saved["windows"], serde_json::json!(["Nota.md"]));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_window_reopens_with_the_session() {
    let (mut app, root) = workspace("window-restore");
    app.cfg = Some(VaultConfig::new(&root));
    app.detach_tab(0);
    let ctx = egui::Context::default();
    let mut reopened = App::new(&eframe::CreationContext::_new_kittest(ctx.clone()), None);
    reopened.open_vault(&ctx, root.clone());
    assert!(reopened.tabs.is_empty());
    assert_eq!(reopened.windows.len(), 1);
    assert_eq!(reopened.windows[0].tab.as_ref().unwrap().path, "Nota.md");
    fs::remove_dir_all(root).unwrap();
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

#[test]
fn an_image_pasted_with_cmd_v_lands_in_the_note() {
    let (mut app, root) = workspace("paste-image");
    app.cfg = Some(VaultConfig::new(&root));
    let ctx = egui::Context::default();
    let image = egui::ColorImage::new(
        [2, 1],
        vec![egui::Color32::from_rgb(255, 0, 0), egui::Color32::from_rgb(0, 255, 0)],
    );
    let mut input = egui::RawInput::default();
    input.events.push(egui::Event::PasteImage(std::sync::Arc::new(image)));
    let _ = crate::testutil::run_pass(&ctx, input, |ctx| app.drops_and_paste(ctx));
    assert!(app.tabs[0].text.contains("![[Pasted image "), "the image is embedded: {:?}", app.tabs[0].text);
    let pasted: Vec<_> = fs::read_dir(&root)
        .unwrap()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("Pasted image ") && entry.path().extension().is_some_and(|ext| ext == "png"))
        .collect();
    assert_eq!(pasted.len(), 1, "one PNG attachment");
    let bytes = fs::read(pasted[0].path()).unwrap();
    assert!(image::load_from_memory(&bytes).is_ok(), "the attachment is a valid PNG");
    fs::remove_dir_all(root).unwrap();
}

use std::path::{Path, PathBuf};

use kelvin_api::kiapi::board::commands as bc;
use kelvin_api::kiapi::common::ApiStatusCode;
use kelvin_api::kiapi::common::commands as cmd;
use kelvin_api::kiapi::common::types as ct;
use kelvin_api::server::{ApiServer, request_bytes, response_status_code};
use kelvin_engine::core::{Call, Engine};
use serde_json::json;

const BOARD: &str = "pic_programmer.kicad_pcb";
const ORIGIN: &str = "(grid_origin 1.234567 -7.654321)";

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &to.join(entry.file_name()));
        } else {
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}

fn open_copy(name: &str) -> (ApiServer, PathBuf) {
    let source = PathBuf::from(std::env::var_os("KELVIN_REF").expect("KELVIN_REF is set")).join("kicad/demos/pic_programmer");
    let directory = std::env::temp_dir().join(format!("kelvin-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    copy_tree(&source, &directory);
    let mut server = ApiServer::new(Engine::open(&directory.join(BOARD)).expect("the board opens"));
    server.set_save_gate(kelvin_ax::cli::gate::ipc);
    (server, directory)
}

fn design_files(directory: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut files: Vec<(PathBuf, Vec<u8>)> = std::fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| {
            let bytes = std::fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect();
    files.sort();
    files
}

fn assert_unchanged(files: &[(PathBuf, Vec<u8>)]) {
    for (path, bytes) in files {
        assert!(std::fs::read(path).unwrap() == *bytes, "{} changed", path.display());
    }
}

fn board_document() -> ct::DocumentSpecifier {
    ct::DocumentSpecifier {
        r#type: ct::DocumentType::DoctypePcb as i32,
        project: None,
        identifier: Some(ct::document_specifier::Identifier::BoardFilename(BOARD.to_string())),
    }
}

fn send(server: &mut ApiServer, request: impl FnOnce(&str) -> Vec<u8>) -> (Option<i32>, String) {
    let request = request(server.token());
    let reply = server.handle(1, &request);
    (response_status_code(&reply), String::from_utf8_lossy(&reply).into_owned())
}

fn checked_save(server: &mut ApiServer) -> (Option<i32>, String) {
    let message = bc::KelvinCheckedSave { document: Some(board_document()), ..Default::default() };
    send(server, |token| request_bytes(token, "ipc_checked", &message))
}

fn save_document(server: &mut ApiServer) -> (Option<i32>, String) {
    let message = cmd::SaveDocument { document: Some(board_document()) };
    send(server, |token| request_bytes(token, "ipc_checked", &message))
}

#[test]
fn the_real_gate_holds_a_checked_save_of_a_short_and_no_design_file_changes() {
    let (mut server, directory) = open_copy("ipc-checked-held");
    let files = design_files(&directory);
    let tracks = server.engine.design().pcb().tracks.len();
    let short = json!({ "layer": "F.Cu", "start": [87_630_000, 118_110_000], "end": [97_790_000, 118_110_000] });
    server.engine.apply_batch(&[Call { command: "board.add_track".to_string(), args: short }]).expect("the track is added");

    let (status, reply) = checked_save(&mut server);
    assert_eq!(status, Some(ApiStatusCode::AsBadRequest as i32), "{reply}");
    assert!(reply.contains("nothing was written:"), "{reply}");
    assert!(reply.contains("new_error") && reply.contains("shorting_items"), "{reply}");
    assert_unchanged(&files);
    assert_eq!(server.engine.design().pcb().tracks.len(), tracks + 1, "the held edit stays open");

    let before = std::fs::read(directory.join(BOARD)).unwrap();
    let (status, reply) = save_document(&mut server);
    assert_eq!(status, Some(ApiStatusCode::AsOk as i32), "{reply}");
    assert!(std::fs::read(directory.join(BOARD)).unwrap() != before, "SaveDocument is not gated");
    let saved = Engine::open(&directory.join(BOARD)).expect("the saved board opens");
    assert_eq!(saved.design().pcb().tracks.len(), tracks + 1);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn the_real_gate_lets_a_checked_save_write_an_edit_that_adds_no_error() {
    let (mut server, directory) = open_copy("ipc-checked-passed");
    assert!(!std::fs::read_to_string(directory.join(BOARD)).unwrap().contains(ORIGIN));
    let origin = ct::Vector2 { x_nm: 1_234_567, y_nm: -7_654_321 };
    let set = bc::SetBoardOrigin { board: Some(board_document()), r#type: bc::BoardOriginType::BotGrid as i32, origin: Some(origin) };
    let (status, reply) = send(&mut server, |token| request_bytes(token, "ipc_checked", &set));
    assert_eq!(status, Some(ApiStatusCode::AsOk as i32), "{reply}");

    let (status, reply) = checked_save(&mut server);
    assert_eq!(status, Some(ApiStatusCode::AsOk as i32), "{reply}");
    assert!(std::fs::read_to_string(directory.join(BOARD)).unwrap().contains(ORIGIN));
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn checked_ipc_save_rejects_malformed_or_stale_rule_approval_even_on_a_clean_board() {
    let (mut server, directory) = open_copy("ipc-checked-exact");
    let files = design_files(&directory);
    let origin = ct::Vector2 { x_nm: 1_234_567, y_nm: -7_654_321 };
    let set = bc::SetBoardOrigin { board: Some(board_document()), r#type: bc::BoardOriginType::BotGrid as i32, origin: Some(origin) };
    let (status, reply) = send(&mut server, |token| request_bytes(token, "ipc_checked", &set));
    assert_eq!(status, Some(ApiStatusCode::AsOk as i32), "{reply}");
    for (expected, reason) in [
        ("not json", "expected_rules"),
        ("null", "expected_rules"),
        (r#""rules""#, "expected_rules"),
        ("[]", "expected_rules"),
        (r#"[{"path":"board.rules.width","before":0.1,"after":0.2}]"#, "rule_mismatch"),
    ] {
        let message = bc::KelvinCheckedSave { document: Some(board_document()), expected_rules: expected.into(), ..Default::default() };
        let (status, reply) = send(&mut server, |token| request_bytes(token, "ipc_checked", &message));
        assert_eq!(status, Some(ApiStatusCode::AsBadRequest as i32), "{expected}: {reply}");
        assert!(reply.contains(reason), "{expected}: {reply}");
        assert_unchanged(&files);
    }
    let _ = std::fs::remove_dir_all(&directory);
}

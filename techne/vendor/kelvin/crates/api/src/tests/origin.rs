use kelvin_engine::core::Author;

use super::*;
use crate::common::beside_program;

const BOARD: &str = "pic_programmer.kicad_pcb";

fn send_as<M: prost::Name>(server: &mut ApiServer, client: &str, message: &M) {
    let bytes = crate::server::request_bytes(server.token(), client, message);
    let response = ApiResponse::decode(server.handle(1, &bytes).as_slice()).expect("the response decodes");
    assert_eq!(status_of(&response), ApiStatusCode::AsOk as i32, "{:?}", response.status);
}

fn newest_entry(server: &ApiServer) -> (usize, Author, Option<u64>) {
    let entries: Vec<_> = server.engine.history_entries().collect();
    let (_, author, run) = entries.last().expect("an undo entry");
    (entries.len(), (*author).clone(), *run)
}

#[test]
fn ipc_title_replacement_still_clears_fields_missing_from_the_protobuf() {
    let directory = pic_programmer_copy("ipc-title");
    let mut server = ApiServer::new(Engine::open(&directory.join(BOARD)).unwrap());
    assert_eq!(server.engine.design().pcb().title_block.title, "SERIAL PIC PROGRAMMER");
    let request = cmd::SetTitleBlockInfo {
        document: Some(board_document(BOARD)),
        title_block: Some(ct::TitleBlockInfo { revision: "E".into(), ..Default::default() }),
    };
    send_as(&mut server, "pcbnew", &request);
    let block = &server.engine.design().pcb().title_block;
    assert_eq!((block.title.as_str(), block.revision.as_str()), ("", "E"));
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn a_direct_edit_is_recorded_under_the_client_and_outside_the_agent_run_that_is_open() {
    let directory = pic_programmer_copy("edit-origin");
    let mut server = ApiServer::new(Engine::open(&directory.join(BOARD)).expect("the board opens"));
    server.engine.set_agent_run(Some(7));
    let origin = bc::SetBoardOrigin {
        board: Some(board_document(BOARD)),
        r#type: bc::BoardOriginType::BotGrid as i32,
        origin: Some(ct::Vector2 { x_nm: 1_234_567, y_nm: -7_654_321 }),
    };
    let title = cmd::SetTitleBlockInfo {
        document: Some(board_document(BOARD)),
        title_block: Some(ct::TitleBlockInfo { title: "From a script".to_string(), ..Default::default() }),
    };
    let variant = cmd::AddVariant { document: Some(board_document(BOARD)), name: "lite".to_string(), description: None };
    let text_variables = cmd::SetTextVariables {
        document: Some(ct::DocumentSpecifier { r#type: ct::DocumentType::DoctypeProject as i32, ..Default::default() }),
        variables: Some(crate::kiapi::common::project::TextVariables { variables: [("ORIGIN".to_string(), "script".to_string())].into() }),
        merge_mode: ct::MapMergeMode::MmmMerge as i32,
    };
    let depth = server.engine.undo_depth();
    send_as(&mut server, "origin-script", &origin);
    let script = Author::Agent { name: "origin-script".to_string() };
    assert_eq!(newest_entry(&server), (depth + 1, script.clone(), None));
    send_as(&mut server, "title-script", &title);
    assert_eq!(newest_entry(&server), (depth + 2, Author::Agent { name: "title-script".to_string() }, None));
    send_as(&mut server, "origin-script", &variant);
    assert_eq!(newest_entry(&server), (depth + 3, script.clone(), None));
    send_as(&mut server, "origin-script", &text_variables);
    assert_eq!(newest_entry(&server), (depth + 4, script, None));
    assert_eq!(server.engine.agent_run(), Some(7));
    let _ = fs::remove_dir_all(&directory);
}

#[test]
fn kicad_cli_is_answered_with_the_kelvin_program_only_when_that_file_exists_and_no_kicad_cli_does() {
    let folder = scratch("binary-path");
    let file = |name: &str| folder.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let asked = |name: &str| beside_program(&file("kelvin-app"), &format!("{name}{}", std::env::consts::EXE_SUFFIX));
    assert_eq!(asked("kicad-cli"), None);
    fs::write(file("kelvin"), b"").expect("the program is written");
    assert_eq!(asked("kicad-cli"), Some(file("kelvin")));
    assert_eq!(asked("pcbnew"), None);
    fs::write(file("kicad-cli"), b"").expect("the program is written");
    assert_eq!(asked("kicad-cli"), Some(file("kicad-cli")));
    let _ = fs::remove_dir_all(&folder);
}

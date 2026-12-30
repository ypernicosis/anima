//! Optional language-server client for the code mode.
//!
//! Plain JSON-RPC over stdio with `Content-Length` framing — no extra crates,
//! only `serde_json`. The server is a configurable command line (for example
//! `rust-analyzer`); when it is not installed the panel says so and the editor
//! keeps working without it. Diagnostics arrive as `textDocument/publishDiagnostics`
//! notifications; hover and completion are simple request/response calls.
//!
//! The framing, the message parsers and the state machine are pure enough to
//! be tested without a server; the round-trip test uses a tiny fake server
//! written in Python over real pipes.

use techne_gui::theme::Palette;
use eframe::egui::{self, Color32, RichText};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

const HEADER_END: &[u8] = b"\r\n\r\n";

/// One JSON-RPC message with the LSP base protocol header.
pub fn encode_message(msg: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(msg).unwrap_or_else(|_| b"{}".to_vec());
    let mut out = Vec::with_capacity(body.len() + 32);
    out.extend_from_slice(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes());
    out.extend_from_slice(&body);
    out
}

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Incremental decoder of LSP frames: push bytes as they arrive from stdout
/// and pull complete JSON messages without losing partial frames.
#[derive(Default, Debug)]
pub struct FrameDecoder {
    buf: Vec<u8>,
}

impl FrameDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    #[allow(dead_code)]
    pub fn buffered(&self) -> usize {
        self.buf.len()
    }

    /// Next complete message, `None` when more bytes are needed. A frame with
    /// a broken header or invalid JSON yields `Some(Err(..))` and is skipped so
    /// the reader never wedges on one bad message.
    pub fn next_message(&mut self) -> Option<Result<Value, String>> {
        let split = find_subslice(&self.buf, HEADER_END)?;
        let header = String::from_utf8_lossy(&self.buf[..split]).into_owned();
        let body_start = split + HEADER_END.len();
        let mut length: Option<usize> = None;
        for line in header.split("\r\n") {
            if let Some((name, value)) = line.split_once(':') {
                if name.trim().eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse::<usize>().ok();
                }
            }
        }
        let Some(len) = length else {
            self.buf.drain(..body_start);
            return Some(Err("cabeçalho sem content-length".into()));
        };
        if self.buf.len() < body_start + len {
            return None;
        }
        let body: Vec<u8> = self.buf[body_start..body_start + len].to_vec();
        self.buf.drain(..body_start + len);
        Some(serde_json::from_slice::<Value>(&body).map_err(|e| format!("json inválido: {e}")))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
    /// 1 = erro, 2 = aviso, 3 = informação, 4 = dica (LSP).
    pub severity: u8,
    pub message: String,
}

impl Diagnostic {
    pub fn is_error(&self) -> bool {
        self.severity == 1
    }

    pub fn severity_label(&self) -> &'static str {
        match self.severity {
            1 => "erro",
            2 => "aviso",
            3 => "info",
            _ => "dica",
        }
    }
}

/// Reads a `textDocument/publishDiagnostics` params object.
pub fn parse_diagnostics(params: &Value) -> Option<(String, Vec<Diagnostic>)> {
    let uri = params.get("uri")?.as_str()?.to_string();
    let list = params.get("diagnostics")?.as_array()?;
    let mut out = Vec::with_capacity(list.len());
    for d in list {
        let range = d.get("range");
        let pos = |key: &str| -> (usize, usize) {
            let p = range.and_then(|r| r.get(key));
            let line = p
                .and_then(|p| p.get("line"))
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            let col = p
                .and_then(|p| p.get("character"))
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            (line, col)
        };
        let (line, col) = pos("start");
        let (end_line, end_col) = pos("end");
        let severity = d
            .get("severity")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .clamp(1, 4) as u8;
        let message = d
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        out.push(Diagnostic {
            line,
            col,
            end_line,
            end_col,
            severity,
            message,
        });
    }
    Some((uri, out))
}

fn contents_text(contents: &Value) -> Option<String> {
    match contents {
        Value::String(s) => Some(s.clone()),
        Value::Object(o) => o.get("value").and_then(Value::as_str).map(str::to_string),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().filter_map(contents_text).collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("\n"))
            }
        }
        _ => None,
    }
}

/// Text of a `textDocument/hover` result (string, MarkupContent or array).
pub fn extract_hover(result: &Value) -> Option<String> {
    let text = contents_text(result.get("contents")?)?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub detail: Option<String>,
    pub kind: Option<u64>,
}

/// Items of a `textDocument/completion` result (array or `{items: [...]}`).
pub fn extract_completions(result: &Value) -> Vec<CompletionItem> {
    let Some(list) = result
        .as_array()
        .or_else(|| result.get("items").and_then(Value::as_array))
    else {
        return Vec::new();
    };
    list.iter()
        .filter_map(|it| {
            let label = it.get("label")?.as_str()?.to_string();
            Some(CompletionItem {
                label,
                detail: it.get("detail").and_then(Value::as_str).map(str::to_string),
                kind: it.get("kind").and_then(Value::as_u64),
            })
        })
        .collect()
}

/// `file://` URI with the bytes that need escaping percent-encoded. Spaces
/// and non-ASCII bytes are the common case on this machine (`Projeto Padrão`).
pub fn path_to_uri(path: &Path) -> String {
    let abs = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = abs.to_string_lossy().replace('\\', "/");
    let mut out = String::from("file://");
    if !raw.starts_with('/') {
        out.push('/');
    }
    for b in raw.bytes() {
        let keep =
            b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~' | b':');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn language_id_for_path(path: &str) -> &'static str {
    match path
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("rs") => "rust",
        Some("gd") => "gdscript",
        Some("json") => "json",
        Some("toml") => "toml",
        Some("md") | Some("markdown") => "markdown",
        Some("py") => "python",
        Some("ts") => "typescript",
        Some("js") => "javascript",
        Some("c") | Some("h") => "c",
        Some("cpp") | Some("hpp") | Some("cc") => "cpp",
        _ => "plaintext",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LspState {
    Stopped,
    Running,
    /// The server binary was not found (not installed, wrong command).
    Missing(String),
    /// It started but failed (handshake, broken pipe…).
    Failed(String),
}

impl LspState {
    pub fn label(&self) -> String {
        match self {
            LspState::Stopped => "desligado".into(),
            LspState::Running => "ligado".into(),
            LspState::Missing(e) => format!("servidor ausente: {e}"),
            LspState::Failed(e) => format!("falhou: {e}"),
        }
    }
}

/// JSON-RPC client connected to a language server child process.
pub struct LspClient {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    rx: Option<Receiver<Value>>,
    next_id: i64,
    pub state: LspState,
    /// Diagnostics by document URI, as published by the server.
    pub diagnostics: HashMap<String, Vec<Diagnostic>>,
    initialized: bool,
    pub last_error: Option<String>,
}

impl Default for LspClient {
    fn default() -> Self {
        Self {
            child: None,
            stdin: None,
            rx: None,
            next_id: 1,
            state: LspState::Stopped,
            diagnostics: HashMap::new(),
            initialized: false,
            last_error: None,
        }
    }
}

impl Drop for LspClient {
    fn drop(&mut self) {
        self.stop();
    }
}

impl LspClient {
    pub fn new() -> Self {
        Self::default()
    }

    #[allow(dead_code)]
    pub fn running(&self) -> bool {
        self.state == LspState::Running
    }

    /// Splits a configured command line on whitespace (no shell quoting).
    fn split_command(server: &str) -> Vec<String> {
        server
            .split_whitespace()
            .map(str::to_string)
            .collect::<Vec<_>>()
    }

    /// Starts `server` in `root`, performs `initialize`/`initialized` and
    /// leaves the client connected. A missing binary is not an error the
    /// caller has to handle: the state records it and the panel shows it.
    pub fn start(&mut self, server: &str, root: &Path, language_id: &str) -> bool {
        self.stop();
        let parts = Self::split_command(server);
        let Some((program, args)) = parts.split_first() else {
            self.state = LspState::Failed("nenhum servidor configurado".into());
            return false;
        };
        let spawned = Command::new(program)
            .args(args)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => {
                self.state = if e.kind() == std::io::ErrorKind::NotFound {
                    LspState::Missing(format!("{program} não encontrado"))
                } else {
                    LspState::Failed(format!("{program}: {e}"))
                };
                return false;
            }
        };
        let Some(stdin) = child.stdin.take() else {
            self.state = LspState::Failed("sem stdin".into());
            let _ = child.kill();
            return false;
        };
        let Some(mut stdout) = child.stdout.take() else {
            self.state = LspState::Failed("sem stdout".into());
            let _ = child.kill();
            return false;
        };
        let (tx, rx) = mpsc::channel::<Value>();
        std::thread::spawn(move || {
            let mut decoder = FrameDecoder::new();
            let mut buf = [0u8; 8192];
            loop {
                match stdout.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        decoder.push(&buf[..n]);
                        while let Some(msg) = decoder.next_message() {
                            if let Ok(v) = msg {
                                if tx.send(v).is_err() {
                                    return;
                                }
                            }
                        }
                    }
                }
            }
        });
        self.child = Some(child);
        self.stdin = Some(stdin);
        self.rx = Some(rx);
        self.next_id = 1;
        self.initialized = false;
        self.diagnostics.clear();
        self.last_error = None;
        self.state = LspState::Running;
        let root_uri = path_to_uri(root);
        let params = json!({
            "processId": Value::Null,
            "rootUri": root_uri,
            "capabilities": {
                "textDocument": {
                    "hover": { "contentFormat": ["markdown", "plaintext"] },
                    "completion": { "completionItem": { "snippetSupport": false } },
                    "publishDiagnostics": {}
                }
            },
            "workspaceFolders": [{ "uri": root_uri, "name": root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "projeto".into()) }]
        });
        let _ = language_id;
        match self.request("initialize", params, Duration::from_secs(12)) {
            Some(_) => {
                self.notify("initialized", json!({}));
                self.initialized = true;
                true
            }
            None => {
                let why = self
                    .last_error
                    .clone()
                    .unwrap_or_else(|| "sem resposta ao initialize".into());
                self.stop();
                self.state = LspState::Failed(why);
                false
            }
        }
    }

    fn send(&mut self, msg: &Value) -> bool {
        let Some(stdin) = self.stdin.as_mut() else {
            return false;
        };
        let bytes = encode_message(msg);
        if let Err(e) = stdin.write_all(&bytes).and_then(|_| stdin.flush()) {
            self.last_error = Some(format!("escrita: {e}"));
            return false;
        }
        true
    }

    pub fn notify(&mut self, method: &str, params: Value) {
        if self.state != LspState::Running {
            return;
        }
        let _ = self.send(&json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    }

    fn request(&mut self, method: &str, params: Value, timeout: Duration) -> Option<Value> {
        if self.state != LspState::Running {
            return None;
        }
        let id = self.next_id;
        self.next_id += 1;
        if !self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })) {
            return None;
        }
        let deadline = Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.last_error = Some(format!("tempo esgotado em {method}"));
                return None;
            }
            let incoming = {
                let Some(rx) = &self.rx else {
                    return None;
                };
                match rx.recv_timeout(remaining) {
                    Ok(v) => Some(v),
                    Err(RecvTimeoutError::Timeout) => {
                        self.last_error = Some(format!("tempo esgotado em {method}"));
                        return None;
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        self.last_error = Some("servidor encerrou".into());
                        return None;
                    }
                }
            };
            let Some(msg) = incoming else { return None };
            if msg.get("id").and_then(Value::as_i64) == Some(id)
                && (msg.get("result").is_some() || msg.get("error").is_some())
            {
                if let Some(err) = msg.get("error") {
                    self.last_error = Some(
                        err.get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("erro do servidor")
                            .to_string(),
                    );
                    return None;
                }
                return Some(msg.get("result").cloned().unwrap_or(Value::Null));
            }
            self.handle_message(msg);
        }
    }

    fn handle_message(&mut self, msg: Value) {
        let Some(method) = msg.get("method").and_then(Value::as_str) else {
            return;
        };
        if method == "textDocument/publishDiagnostics" {
            if let Some(params) = msg.get("params") {
                if let Some((uri, list)) = parse_diagnostics(params) {
                    if list.is_empty() {
                        self.diagnostics.remove(&uri);
                    } else {
                        self.diagnostics.insert(uri, list);
                    }
                }
            }
        }
        // Server-to-client requests (window/workDoneProgress/create, …) are
        // ignored; they do not block the requests we care about.
    }

    /// Drains pending notifications without blocking; call once per frame.
    pub fn poll(&mut self) {
        let mut incoming = Vec::new();
        let mut disconnected = false;
        if let Some(rx) = &self.rx {
            loop {
                match rx.try_recv() {
                    Ok(v) => incoming.push(v),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
        for msg in incoming {
            self.handle_message(msg);
        }
        if disconnected {
            self.rx = None;
            if self.state == LspState::Running {
                self.state = LspState::Stopped;
            }
            self.initialized = false;
        }
    }

    /// Graceful shutdown: `shutdown` request, `exit` notification, close
    /// stdin, wait briefly, then kill if the child is still alive.
    pub fn stop(&mut self) {
        if self.state == LspState::Running {
            let _ = self.request("shutdown", Value::Null, Duration::from_millis(300));
            self.notify("exit", Value::Null);
        }
        self.stdin = None;
        self.rx = None;
        if let Some(mut child) = self.child.take() {
            let deadline = Instant::now() + Duration::from_millis(300);
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    _ if Instant::now() >= deadline => {
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                    _ => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        }
        self.state = LspState::Stopped;
        self.initialized = false;
        self.diagnostics.clear();
    }

    fn ready(&self) -> bool {
        self.state == LspState::Running && self.initialized
    }

    pub fn did_open(&mut self, path: &Path, language_id: &str, text: &str) {
        if !self.ready() {
            return;
        }
        let uri = path_to_uri(path);
        self.notify(
            "textDocument/didOpen",
            json!({
                "textDocument": { "uri": uri, "languageId": language_id, "version": 1, "text": text }
            }),
        );
    }

    pub fn did_change(&mut self, path: &Path, version: i64, text: &str) {
        if !self.ready() {
            return;
        }
        let uri = path_to_uri(path);
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": uri, "version": version },
                "contentChanges": [{ "text": text }]
            }),
        );
    }

    pub fn hover(&mut self, path: &Path, line: usize, character: usize) -> Option<String> {
        if !self.ready() {
            return None;
        }
        let uri = path_to_uri(path);
        let result = self.request(
            "textDocument/hover",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character }
            }),
            Duration::from_millis(1800),
        )?;
        extract_hover(&result)
    }

    pub fn completion(
        &mut self,
        path: &Path,
        line: usize,
        character: usize,
    ) -> Vec<CompletionItem> {
        if !self.ready() {
            return Vec::new();
        }
        let uri = path_to_uri(path);
        let Some(result) = self.request(
            "textDocument/completion",
            json!({
                "textDocument": { "uri": uri },
                "position": { "line": line, "character": character }
            }),
            Duration::from_millis(2000),
        ) else {
            return Vec::new();
        };
        extract_completions(&result)
    }

    /// Diagnostics the server published for a project-relative file.
    pub fn diagnostics_for(&self, root: &Path, rel: &str) -> &[Diagnostic] {
        let uri = path_to_uri(&root.join(rel));
        self.diagnostics.get(&uri).map(Vec::as_slice).unwrap_or(&[])
    }
}

/// 0-based line/column (in chars) of a char index in `text`.
pub fn line_col_at_char(text: &str, char_idx: usize) -> (usize, usize) {
    let mut line = 0;
    let mut col = 0;
    for (i, c) in text.chars().enumerate() {
        if i >= char_idx {
            break;
        }
        if c == '\n' {
            line += 1;
            col = 0;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// Result of picking a completion: replace `[at - prefix, at)` with `text`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Insertion {
    pub at: usize,
    pub text: String,
}

/// The panel state shown in the code mode: server command, toggle, hover text
/// and the last completion list.
pub struct LspPanel {
    pub client: LspClient,
    pub command: String,
    pub hover: Option<String>,
    pub completions: Vec<CompletionItem>,
    opened: Option<String>,
    last_text: String,
    version: i64,
    pub last_message: Option<String>,
}

impl Default for LspPanel {
    fn default() -> Self {
        Self {
            client: LspClient::new(),
            command: "rust-analyzer".into(),
            hover: None,
            completions: Vec::new(),
            opened: None,
            last_text: String::new(),
            version: 1,
            last_message: None,
        }
    }
}

impl LspPanel {
    #[allow(dead_code)]
    pub fn running(&self) -> bool {
        self.client.running()
    }

    #[allow(dead_code)]
    pub fn state_label(&self) -> String {
        self.client.state.label()
    }

    pub fn start(&mut self, root: &Path, rel: Option<&str>) {
        let lang = rel.map(language_id_for_path).unwrap_or("plaintext");
        self.hover = None;
        self.completions.clear();
        self.opened = None;
        self.last_text.clear();
        self.version = 1;
        let ok = self.client.start(&self.command, root, lang);
        if ok {
            self.last_message = None;
            if let Some(rel) = rel {
                let abs = root.join(rel);
                if let Ok(text) = std::fs::read_to_string(&abs) {
                    self.sync_file(root, Some(rel), &text, true);
                }
            }
        } else {
            self.last_message = Some(self.client.state.label());
        }
    }

    pub fn stop(&mut self) {
        self.client.stop();
        self.hover = None;
        self.completions.clear();
        self.opened = None;
        self.last_text.clear();
    }

    /// Sends didOpen/didChange for the active file when needed.
    fn sync_file(&mut self, root: &Path, rel: Option<&str>, text: &str, force_open: bool) {
        if !self.client.ready() {
            return;
        }
        let Some(rel) = rel else { return };
        let abs = root.join(rel);
        let lang = language_id_for_path(rel);
        let changed_file = self.opened.as_deref() != Some(rel);
        if changed_file || force_open {
            self.client.did_open(&abs, lang, text);
            self.opened = Some(rel.to_string());
            self.version = 1;
            self.last_text = text.to_string();
        } else if self.last_text != text {
            self.version += 1;
            self.client.did_change(&abs, self.version, text);
            self.last_text = text.to_string();
        }
    }

    /// Pumps server notifications and syncs the open document without drawing.
    /// Keeps diagnostics fresh even when the Problems panel is closed.
    pub fn tick(&mut self, root: &Path, rel: Option<&str>, text: &str) {
        self.client.poll();
        self.sync_file(root, rel, text, false);
    }

    /// Draws the compact LSP bar (toggle, command, hover/completar, lines of
    /// diagnostics/hover/completions). Returns a completion to insert, if the
    /// user picked one.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        rel: Option<&str>,
        text: &str,
        editor_id: Option<egui::Id>,
        p: Palette,
    ) -> Option<Insertion> {
        self.tick(root, rel, text);
        let mut insertion = None;
        let mut start_now = false;
        let mut stop_now = false;
        let mut do_hover = false;
        let mut do_complete = false;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new("lsp")
                    .font(techne_gui::kit::medium(10.5))
                    .color(p.text),
            );
            let mut want = self.client.running();
            if techne_gui::kit::toggle(ui, &mut want, p).changed() {
                if want {
                    start_now = true;
                } else {
                    stop_now = true;
                }
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.command)
                    .hint_text("servidor (ex.: rust-analyzer)")
                    .desired_width(170.0)
                    .font(egui::TextStyle::Monospace),
            )
            .on_hover_text("comando do servidor de linguagem; espaço separa argumentos");
            let state_color = match &self.client.state {
                LspState::Running => p.accent_strong,
                LspState::Stopped => p.faint,
                LspState::Missing(_) | LspState::Failed(_) => p.error,
            };
            ui.label(
                RichText::new(self.client.state.label())
                    .size(9.5)
                    .color(state_color),
            );
            if self.client.ready() {
                if techne_gui::kit::quiet(ui, None, "hover", p)
                    .on_hover_text("mostra o tipo/documentação do símbolo no cursor")
                    .clicked()
                {
                    do_hover = true;
                }
                if techne_gui::kit::quiet(ui, None, "completar", p).clicked() {
                    do_complete = true;
                }
            }
        });

        if start_now {
            self.start(root, rel);
        }
        if stop_now {
            self.stop();
        }

        let cursor = editor_id.and_then(|id| {
            let state = egui::text_edit::TextEditState::load(ui.ctx(), id)?;
            state.cursor.char_range().map(|r| r.primary.index)
        });
        let cursor: usize = cursor.map(|c| c.0).unwrap_or(0).min(text.chars().count());

        if do_hover || do_complete {
            let (line, col) = line_col_at_char(text, cursor);
            if let Some(rel) = rel {
                let abs = root.join(rel);
                if do_hover {
                    self.hover = Some(match self.client.hover(&abs, line, col) {
                        Some(h) => h,
                        None => self
                            .client
                            .last_error
                            .clone()
                            .unwrap_or_else(|| "sem hover neste ponto".into()),
                    });
                }
                if do_complete {
                    self.completions = self.client.completion(&abs, line, col);
                    self.last_message = if self.completions.is_empty() {
                        Some(
                            self.client
                                .last_error
                                .clone()
                                .unwrap_or_else(|| "nenhuma sugestão".into()),
                        )
                    } else {
                        None
                    };
                }
            }
        }

        if let Some(rel) = rel {
            let diags = self.client.diagnostics_for(root, rel);
            if !diags.is_empty() {
                for d in diags.iter().take(12) {
                    let color = if d.is_error() {
                        p.error
                    } else if d.severity == 2 {
                        Color32::from_rgb(0xc9, 0x8a, 0x27)
                    } else {
                        p.muted
                    };
                    ui.label(
                        RichText::new(format!(
                            "{}:{} {} · {}",
                            d.line + 1,
                            d.col + 1,
                            d.severity_label(),
                            d.message
                        ))
                        .size(10.0)
                        .color(color),
                    );
                }
            }
        }

        if let Some(hover) = &self.hover {
            let mut close_hover = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("hover")
                        .font(techne_gui::kit::medium(9.5))
                        .color(p.faint),
                );
                let shown: String = hover.chars().take(600).collect();
                ui.add(
                    egui::Label::new(RichText::new(shown).monospace().size(10.5).color(p.text))
                        .wrap(),
                );
                close_hover = techne_gui::kit::quiet(ui, None, "fechar", p).clicked();
            });
            if close_hover {
                self.hover = None;
            }
        }

        if !self.completions.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for item in self.completions.iter().take(16) {
                    let label = match &item.detail {
                        Some(d) if !d.is_empty() => format!("{} · {}", item.label, d),
                        _ => item.label.clone(),
                    };
                    if techne_gui::kit::chip(ui, None, &label, false, p).clicked() {
                        // Replace the word being typed before the cursor.
                        let mut prefix = 0usize;
                        let chars: Vec<char> = text.chars().collect();
                        let mut i = cursor;
                        while i > 0 {
                            let c = chars.get(i - 1).copied().unwrap_or(' ');
                            if c.is_alphanumeric() || c == '_' || c == '.' {
                                prefix += 1;
                                i -= 1;
                            } else {
                                break;
                            }
                        }
                        insertion = Some(Insertion {
                            at: cursor - prefix,
                            text: item.label.clone(),
                        });
                    }
                }
                if techne_gui::kit::quiet(ui, None, "limpar", p).clicked() {
                    self.completions.clear();
                }
            });
        }
        if let Some(msg) = &self.last_message {
            ui.label(RichText::new(msg).size(9.5).color(p.faint));
        }
        insertion
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn o_framing_vai_e_volta_em_pedacos() {
        let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}});
        let bytes = encode_message(&msg);
        let header_end = find_subslice(&bytes, HEADER_END).unwrap();
        let header = String::from_utf8_lossy(&bytes[..header_end]);
        assert!(header.starts_with("Content-Length: "));
        let len: usize = header
            .trim_start_matches("Content-Length: ")
            .trim()
            .parse()
            .unwrap();
        assert_eq!(len, bytes.len() - header_end - HEADER_END.len());

        // Byte by byte: nothing until the full frame arrived, then exactly one.
        let mut dec = FrameDecoder::new();
        let mut got = Vec::new();
        for (i, b) in bytes.iter().enumerate() {
            dec.push(&[*b]);
            if let Some(m) = dec.next_message() {
                got.push(m.unwrap());
                assert_eq!(i + 1, bytes.len());
            }
        }
        assert_eq!(got, vec![msg]);
        assert!(dec.next_message().is_none());
        assert_eq!(dec.buffered(), 0);
    }

    #[test]
    fn duas_mensagens_no_mesmo_buffer_e_json_quebrado() {
        let a = json!({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": "file:///a.rs", "diagnostics": []}});
        let b = json!({"jsonrpc": "2.0", "id": 7, "result": {"contents": "ok"}});
        let mut buf = encode_message(&a);
        buf.extend_from_slice(&encode_message(&b));
        let mut dec = FrameDecoder::new();
        dec.push(&buf);
        assert_eq!(dec.next_message().unwrap().unwrap(), a);
        assert_eq!(dec.next_message().unwrap().unwrap(), b);
        assert!(dec.next_message().is_none());

        // Bad JSON yields an error and the next frame still decodes.
        let mut bad = b"Content-Length: 4\r\n\r\nnao!".to_vec();
        bad.extend_from_slice(&encode_message(&b));
        let mut dec = FrameDecoder::new();
        dec.push(&bad);
        assert!(dec.next_message().unwrap().is_err());
        assert_eq!(dec.next_message().unwrap().unwrap(), b);
    }

    #[test]
    fn cabecalho_sem_content_length_nao_trava() {
        let mut dec = FrameDecoder::new();
        dec.push(b"X-Outra-Coisa: 1\r\n\r\n");
        let first = dec.next_message().unwrap();
        assert!(first.is_err());
        assert!(dec.next_message().is_none());
        // Still usable after the broken header.
        let b = json!({"jsonrpc": "2.0", "id": 2, "result": null});
        dec.push(&encode_message(&b));
        assert_eq!(dec.next_message().unwrap().unwrap(), b);
    }

    #[test]
    fn diagnostico_do_servidor_vira_linha_e_mensagem() {
        let params = json!({
            "uri": "file:///tmp/a.rs",
            "diagnostics": [
                {
                    "range": {"start": {"line": 3, "character": 8}, "end": {"line": 3, "character": 12}},
                    "severity": 1,
                    "message": "não encontrado"
                },
                {
                    "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}},
                    "message": "sem severity"
                }
            ]
        });
        let (uri, list) = parse_diagnostics(&params).unwrap();
        assert_eq!(uri, "file:///tmp/a.rs");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].line, 3);
        assert_eq!(list[0].col, 8);
        assert_eq!(list[0].severity, 1);
        assert!(list[0].is_error());
        assert_eq!(list[0].message, "não encontrado");
        assert_eq!(list[1].severity, 1);
        assert!(parse_diagnostics(&json!({"diagnostics": []})).is_none());
    }

    #[test]
    fn hover_e_completion_aceitam_as_formas_do_protocolo() {
        assert_eq!(
            extract_hover(&json!({"contents": {"kind": "markdown", "value": " `fn main()` "}})),
            Some("`fn main()`".into())
        );
        assert_eq!(
            extract_hover(&json!({"contents": "texto"})),
            Some("texto".into())
        );
        assert_eq!(
            extract_hover(&json!({"contents": ["a", {"value": "b"}]})),
            Some("a\nb".into())
        );
        assert_eq!(extract_hover(&json!({"contents": []})), None);
        assert_eq!(extract_hover(&json!({})), None);

        let items = extract_completions(&json!([
            {"label": "println", "detail": "macro", "kind": 15},
            {"label": "print"}
        ]));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].label, "println");
        assert_eq!(items[0].detail.as_deref(), Some("macro"));
        let wrapped =
            extract_completions(&json!({"isIncomplete": false, "items": [{"label": "x"}]}));
        assert_eq!(wrapped.len(), 1);
        assert!(extract_completions(&json!(null)).is_empty());
    }

    #[test]
    fn o_uri_codifica_espacos_e_acentos() {
        let uri = path_to_uri(Path::new("/tmp/Projeto Padrão/a b.rs"));
        assert!(uri.starts_with("file:///"), "{uri}");
        assert!(uri.contains("Projeto%20Padr%C3%A3o"), "{uri}");
        assert!(uri.ends_with("/a%20b.rs"), "{uri}");
        assert_eq!(language_id_for_path("src/main.rs"), "rust");
        assert_eq!(language_id_for_path("player.gd"), "gdscript");
        assert_eq!(language_id_for_path("sem_extensao"), "plaintext");
    }

    #[test]
    fn linha_e_coluna_a_partir_do_char() {
        let text = "um\ndois\nx";
        assert_eq!(line_col_at_char(text, 0), (0, 0));
        assert_eq!(line_col_at_char(text, 2), (0, 2));
        assert_eq!(line_col_at_char(text, 3), (1, 0));
        assert_eq!(line_col_at_char(text, 4), (1, 1));
        assert_eq!(line_col_at_char(text, 8), (2, 0));
        assert_eq!(line_col_at_char(text, 9), (2, 1));
    }

    #[test]
    fn servidor_ausente_nao_quebra_e_desliga_em_silencio() {
        let d = tempfile::tempdir().unwrap();
        let mut client = LspClient::new();
        assert!(!client.running());
        assert!(!client.start("anima-servidor-que-nao-existe-xyz --flag", d.path(), "rust"));
        assert!(!client.running());
        match &client.state {
            LspState::Missing(msg) => {
                assert!(msg.contains("anima-servidor-que-nao-existe-xyz"), "{msg}")
            }
            other => panic!("esperava Missing, veio {other:?}"),
        }
        assert!(client.hover(&d.path().join("a.rs"), 0, 0).is_none());
        assert!(client.completion(&d.path().join("a.rs"), 0, 0).is_empty());
        assert!(client.diagnostics_for(d.path(), "a.rs").is_empty());
        client.did_open(&d.path().join("a.rs"), "rust", "fn main() {}");
        client.poll();
        client.stop();
        assert_eq!(client.state, LspState::Stopped);

        // Comando vazio também é tratado como ausência, sem pânico.
        let mut empty = LspClient::new();
        assert!(!empty.start("   ", d.path(), "rust"));
        assert!(matches!(empty.state, LspState::Failed(_)));
        assert!(!empty.running());
    }

    fn python_available() -> bool {
        Command::new("python3")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    /// A tiny talking server: answers initialize / hover / completion /
    /// shutdown and publishes one diagnostic after didOpen. Proves the client
    /// over real pipes, not only the parser.
    const FAKE_SERVER: &str = r#"
import sys, json

def read_msg():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        k, _, v = line.decode().partition(":")
        headers[k.strip().lower()] = v.strip()
    n = int(headers.get("content-length", "0"))
    body = sys.stdin.buffer.read(n)
    return json.loads(body) if body else None

def send(obj):
    body = json.dumps(obj).encode()
    sys.stdout.buffer.write(b"Content-Length: " + str(len(body)).encode() + b"\r\n\r\n" + body)
    sys.stdout.buffer.flush()

while True:
    msg = read_msg()
    if msg is None:
        break
    method = msg.get("method")
    mid = msg.get("id")
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": mid, "result": {"capabilities": {"hoverProvider": True, "completionProvider": {}}}})
    elif method == "initialized":
        pass
    elif method == "textDocument/didOpen":
        uri = msg["params"]["textDocument"]["uri"]
        send({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": uri, "diagnostics": [{"range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 2}}, "severity": 2, "message": "aviso de teste"}]}})
    elif method == "textDocument/hover":
        send({"jsonrpc": "2.0", "id": mid, "result": {"contents": {"kind": "markdown", "value": "**legal**"}}})
    elif method == "textDocument/completion":
        send({"jsonrpc": "2.0", "id": mid, "result": {"isIncomplete": False, "items": [{"label": "techne", "detail": "fn()"}, {"label": "teste"}]}})
    elif method == "shutdown":
        send({"jsonrpc": "2.0", "id": mid, "result": None})
    elif method == "exit":
        break
"#;

    #[test]
    fn conversa_real_com_um_servidor_falso() {
        if !python_available() {
            eprintln!("python3 ausente; pulando o teste de conversa real");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let script = d.path().join("fake_lsp.py");
        std::fs::write(&script, FAKE_SERVER).unwrap();
        let file = d.path().join("main.rs");
        std::fs::write(&file, "fn main() {}\n").unwrap();
        let cmd = format!("python3 {}", script.display());

        let mut client = LspClient::new();
        assert!(client.start(&cmd, d.path(), "rust"));
        assert!(client.running());
        assert!(client.initialized);

        client.did_open(&file, "rust", "fn main() {}\n");
        let deadline = Instant::now() + Duration::from_secs(3);
        while client.diagnostics_for(d.path(), "main.rs").is_empty() && Instant::now() < deadline {
            client.poll();
            std::thread::sleep(Duration::from_millis(15));
        }
        let diags = client.diagnostics_for(d.path(), "main.rs");
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].message, "aviso de teste");
        assert_eq!(diags[0].severity, 2);

        assert_eq!(client.hover(&file, 0, 3).as_deref(), Some("**legal**"));
        let items = client.completion(&file, 0, 3);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].label, "techne");
        assert_eq!(items[0].detail.as_deref(), Some("fn()"));

        client.stop();
        assert_eq!(client.state, LspState::Stopped);
        assert!(!client.running());
        assert!(client.diagnostics_for(d.path(), "main.rs").is_empty());
    }
}

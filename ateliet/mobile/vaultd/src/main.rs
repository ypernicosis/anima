//! vaultd — o servidor de sync do vault do ateliet na rede local.
//!
//! O celular pede o manifesto (`GET /manifest`), baixa o que mudou
//! (`GET /file?path=`) e manda o que mudou (`PUT /file?path=`). Sem nuvem,
//! sem conta: o vault fica no Mac e o celular fala direto com ele.
//!
//! ```sh
//! vaultd --vault ~/Documents/drive/ocean --port 7788 --token um-segredo
//! ```
//!
//! Rotas:
//!   GET    /health              → {ok, vault, files}
//!   GET    /manifest            → {files:[{path,size,mtime,sha256}]}
//!   GET    /file?path=...       → bytes
//!   PUT    /file?path=...       → grava o corpo da requisição
//!   DELETE /file?path=...       → apaga
//!
//! Autenticação: `Authorization: Bearer <token>` ou `X-Token: <token>`.

use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BODY: usize = 512 * 1024 * 1024;

struct Config {
    vault: PathBuf,
    token: String,
    apps: PathBuf,
}

/// Cache de hash por (caminho, tamanho, mtime): o manifesto de um vault grande
/// não relê 1,6 GB a cada sync.
type HashCache = Mutex<HashMap<PathBuf, (u64, i64, String)>>;

fn main() {
    let mut vault = PathBuf::from(".");
    let mut port: u16 = 7788;
    let mut token = String::new();
    let mut bind = String::from("0.0.0.0");
    let mut apps = PathBuf::from("apps");

    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--vault" | "-v" => {
                i += 1;
                if i < args.len() {
                    vault = PathBuf::from(&args[i]);
                }
            }
            "--port" | "-p" => {
                i += 1;
                if i < args.len() {
                    port = args[i].parse().unwrap_or(7788);
                }
            }
            "--token" | "-t" => {
                i += 1;
                if i < args.len() {
                    token = args[i].clone();
                }
            }
            "--bind" | "-b" => {
                i += 1;
                if i < args.len() {
                    bind = args[i].clone();
                }
            }
            "--apps" | "-a" => {
                i += 1;
                if i < args.len() {
                    apps = PathBuf::from(&args[i]);
                }
            }
            "--help" | "-h" => {
                println!("vaultd --vault <pasta> [--port 7788] [--token <segredo>] [--bind 0.0.0.0] [--apps <pasta>]");
                return;
            }
            other => {
                eprintln!("argumento desconhecido: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let vault = match fs::canonicalize(&vault) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("vault inválido: {} ({e})", vault.display());
            std::process::exit(1);
        }
    };
    if !vault.is_dir() {
        eprintln!("vault não é uma pasta: {}", vault.display());
        std::process::exit(1);
    }

    if token.is_empty() {
        token = random_token();
        println!("sem --token: usei um segredo gerado");
    }

    let cfg = Arc::new(Config { vault: vault.clone(), token: token.clone(), apps: apps.clone() });
    let cache: Arc<HashCache> = Arc::new(Mutex::new(HashMap::new()));

    let addr = format!("{bind}:{port}");
    let listener = match TcpListener::bind(&addr) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("não consegui abrir {addr}: {e}");
            std::process::exit(1);
        }
    };

    println!("vaultd · {}", vault.file_name().and_then(|s| s.to_str()).unwrap_or("vault"));
    println!("  pasta  {}", vault.display());
    println!("  escuta {addr}");
    println!("  token  {token}");
    println!("  apps   {}", apps.display());
    println!("  no celular: ip do Mac na rede, porta {port}, esse token");

    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let cfg = Arc::clone(&cfg);
                let cache = Arc::clone(&cache);
                std::thread::spawn(move || {
                    if let Err(e) = handle(s, &cfg, &cache) {
                        eprintln!("conexão: {e}");
                    }
                });
            }
            Err(e) => eprintln!("accept: {e}"),
        }
    }
}

fn random_token() -> String {
    // Sem dependência de RNG: mistura o relógio e o pid em SHA-256 e fica com
    // 12 caracteres hexadecimais. Suficiente para um segredo de rede local.
    let mut h = Sha256::new();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    h.update(now.as_nanos().to_le_bytes());
    h.update(std::process::id().to_le_bytes());
    h.update(std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_default());
    let d = h.finalize();
    d.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

struct Request {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn handle(mut stream: TcpStream, cfg: &Config, cache: &HashCache) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(60)))?;
    let req = match read_request(&mut stream) {
        Ok(Some(r)) => r,
        Ok(None) => return Ok(()),
        Err(e) => {
            let _ = respond(&mut stream, 400, "text/plain", b"pedido invalido");
            return Err(e);
        }
    };

    if !authorized(&req, &cfg.token) {
        return respond(&mut stream, 401, "application/json", br#"{"ok":false,"error":"token"}"#);
    }

    let (path, query) = split_target(&req.target);
    match (req.method.as_str(), path) {
        ("GET", "/health") => {
            let files = walk(&cfg.vault).len();
            let body = serde_json::json!({
                "ok": true,
                "vault": cfg.vault.file_name().and_then(|s| s.to_str()).unwrap_or(""),
                "files": files,
            });
            respond(&mut stream, 200, "application/json", body.to_string().as_bytes())
        }
        ("GET", "/manifest") => {
            let mut out = Vec::new();
            for (rel, meta) in walk(&cfg.vault) {
                let sha = file_hash(&meta.abs, meta.size, meta.mtime, cache);
                out.push(serde_json::json!({
                    "path": rel,
                    "size": meta.size,
                    "mtime": meta.mtime,
                    "sha256": sha,
                }));
            }
            let body = serde_json::json!({ "files": out });
            respond(&mut stream, 200, "application/json", body.to_string().as_bytes())
        }
        ("GET", "/file") => {
            let rel = match query.get("path") {
                Some(p) => p.clone(),
                None => return respond(&mut stream, 400, "application/json", br#"{"ok":false,"error":"path"}"#),
            };
            let abs = match safe_join(&cfg.vault, &rel) {
                Some(p) => p,
                None => return respond(&mut stream, 400, "application/json", br#"{"ok":false,"error":"path"}"#),
            };
            match fs::read(&abs) {
                Ok(bytes) => respond(&mut stream, 200, "application/octet-stream", &bytes),
                Err(_) => respond(&mut stream, 404, "application/json", br#"{"ok":false,"error":"nao existe"}"#),
            }
        }
        ("PUT", "/file") => {
            let rel = match query.get("path") {
                Some(p) => p.clone(),
                None => return respond(&mut stream, 400, "application/json", br#"{"ok":false,"error":"path"}"#),
            };
            let abs = match safe_join(&cfg.vault, &rel) {
                Some(p) => p,
                None => return respond(&mut stream, 400, "application/json", br#"{"ok":false,"error":"path"}"#),
            };
            if let Some(parent) = abs.parent() {
                let _ = fs::create_dir_all(parent);
            }
            match fs::write(&abs, &req.body) {
                Ok(()) => {
                    let m = fs::metadata(&abs).ok();
                    let body = serde_json::json!({
                        "ok": true,
                        "size": m.as_ref().map(|m| m.len()).unwrap_or(0),
                        "mtime": m.and_then(|m| m.modified().ok()).and_then(to_secs).unwrap_or(0),
                    });
                    respond(&mut stream, 200, "application/json", body.to_string().as_bytes())
                }
                Err(e) => {
                    let body = serde_json::json!({ "ok": false, "error": e.to_string() });
                    respond(&mut stream, 500, "application/json", body.to_string().as_bytes())
                }
            }
        }
        ("DELETE", "/file") => {
            let rel = match query.get("path") {
                Some(p) => p.clone(),
                None => return respond(&mut stream, 400, "application/json", br#"{"ok":false,"error":"path"}"#),
            };
            let abs = match safe_join(&cfg.vault, &rel) {
                Some(p) => p,
                None => return respond(&mut stream, 400, "application/json", br#"{"ok":false,"error":"path"}"#),
            };
            let _ = fs::remove_file(&abs);
            respond(&mut stream, 200, "application/json", br#"{"ok":true}"#)
        }
        ("GET", "/app/version.json") => {
            let file = cfg.apps.join("version.json");
            match fs::read(&file) {
                Ok(bytes) => respond(&mut stream, 200, "application/json", &bytes),
                Err(_) => respond(&mut stream, 404, "application/json", br#"{"ok":false,"error":"sem versao"}"#),
            }
        }
        ("GET", "/app/apk") => {
            let name = query.get("name").cloned().unwrap_or_else(|| "ateliet.apk".to_string());
            if name.contains('/') || name.contains('\\') || name.starts_with('.') {
                return respond(&mut stream, 400, "application/json", br#"{"ok":false,"error":"name"}"#);
            }
            match fs::read(cfg.apps.join(&name)) {
                Ok(bytes) => respond(&mut stream, 200, "application/vnd.android.package-archive", &bytes),
                Err(_) => respond(&mut stream, 404, "application/json", br#"{"ok":false,"error":"sem apk"}"#),
            }
        }
        _ => respond(&mut stream, 404, "application/json", br#"{"ok":false,"error":"rota"}"#),
    }
}

fn respond(stream: &mut TcpStream, status: u16, content_type: &str, body: &[u8]) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "OK",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn read_request(stream: &mut TcpStream) -> std::io::Result<Option<Request>> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Ok(None);
    }
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    if method.is_empty() {
        return Ok(None);
    }

    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? == 0 {
            break;
        }
        let t = h.trim_end();
        if t.is_empty() {
            break;
        }
        if let Some((k, v)) = t.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if len > MAX_BODY {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "corpo grande demais"));
    }
    let mut body = vec![0u8; len];
    if len > 0 {
        reader.read_exact(&mut body)?;
    }

    Ok(Some(Request { method, target, headers, body }))
}

fn authorized(req: &Request, token: &str) -> bool {
    if token.is_empty() {
        return true;
    }
    if let Some(v) = req.headers.get("authorization") {
        if let Some(rest) = v.strip_prefix("Bearer ") {
            return constant_eq(rest.trim(), token);
        }
    }
    if let Some(v) = req.headers.get("x-token") {
        return constant_eq(v.trim(), token);
    }
    false
}

fn constant_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn split_target(target: &str) -> (&str, HashMap<String, String>) {
    let (path, qs) = match target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target, ""),
    };
    let mut query = HashMap::new();
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        query.insert(pct_decode(k), pct_decode(v));
    }
    (path, query)
}

fn pct_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Resolve `rel` dentro do vault sem permitir escapar da pasta.
fn safe_join(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.replace('\\', "/");
    let p = Path::new(&rel);
    if p.is_absolute() {
        return None;
    }
    for c in p.components() {
        match c {
            Component::Normal(_) => {}
            _ => return None,
        }
    }
    let full = root.join(p);
    Some(full)
}

struct Entry {
    abs: PathBuf,
    size: u64,
    mtime: i64,
}

fn walk(root: &Path) -> Vec<(String, Entry)> {
    let mut out = Vec::new();
    visit(root, root, &mut out);
    out
}

fn visit(root: &Path, dir: &Path, out: &mut Vec<(String, Entry)>) {
    let rd = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if skip(&name) {
            continue;
        }
        let path = e.path();
        let meta = match e.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.is_dir() {
            visit(root, &path, out);
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let mtime = meta.modified().ok().and_then(to_secs).unwrap_or(0);
        out.push((rel, Entry { abs: path, size: meta.len(), mtime }));
    }
}

fn skip(name: &str) -> bool {
    matches!(name, ".git" | ".trash" | "node_modules" | ".DS_Store")
        || name.starts_with(".ateliet-sync")
}

fn to_secs(t: SystemTime) -> Option<i64> {
    t.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs() as i64)
}

fn file_hash(path: &Path, size: u64, mtime: i64, cache: &HashCache) -> String {
    if let Ok(c) = cache.lock() {
        if let Some((s, m, h)) = c.get(path) {
            if *s == size && *m == mtime {
                return h.clone();
            }
        }
    }
    let mut hasher = Sha256::new();
    let mut ok = false;
    if let Ok(mut f) = fs::File::open(path) {
        let mut buf = [0u8; 64 * 1024];
        loop {
            match f.read(&mut buf) {
                Ok(0) => {
                    ok = true;
                    break;
                }
                Ok(n) => hasher.update(&buf[..n]),
                Err(_) => break,
            }
        }
    }
    let hex: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if ok {
        if let Ok(mut c) = cache.lock() {
            c.insert(path.to_path_buf(), (size, mtime, hex.clone()));
        }
    }
    hex
}

//! Utilidades de arquivo/path compartilhadas pela importação e exportação.

use crate::erro::{Erro, Resultado};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};

/// Garante que o destino é novo (ou uma pasta vazia), fora da origem, e o cria.
/// Nunca aceita destino igual à origem nem dentro dela.
pub fn preparar_destino(origem: &Path, destino: &Path) -> Resultado<()> {
    if !origem.is_dir() {
        return Err(Erro::formato(format!(
            "origem não é um diretório: {}",
            origem.display()
        )));
    }
    let origem_can = fs::canonicalize(origem).map_err(|e| {
        Erro::io(
            format!("não consegui resolver a origem {}", origem.display()),
            e,
        )
    })?;
    let destino_aprox = canonico_aproximado(destino)?;
    if destino_aprox == origem_can || destino_aprox.starts_with(&origem_can) {
        return Err(Erro::formato(format!(
            "o destino {} não pode ser a origem nem ficar dentro dela",
            destino.display()
        )));
    }
    if destino.exists() {
        let destino_can = fs::canonicalize(destino).map_err(|e| {
            Erro::io(
                format!("não consegui resolver o destino {}", destino.display()),
                e,
            )
        })?;
        if destino_can == origem_can || destino_can.starts_with(&origem_can) {
            return Err(Erro::formato(format!(
                "o destino {} não pode ser a origem nem ficar dentro dela",
                destino.display()
            )));
        }
        if !destino_can.is_dir() {
            return Err(Erro::formato(format!(
                "o destino {} existe e não é um diretório",
                destino.display()
            )));
        }
        let mut entradas = fs::read_dir(&destino_can)
            .map_err(|e| Erro::io(format!("não consegui ler {}", destino.display()), e))?;
        if entradas.next().is_some() {
            return Err(Erro::formato(format!(
                "o destino {} já existe e não está vazio",
                destino.display()
            )));
        }
    } else {
        fs::create_dir_all(destino)
            .map_err(|e| Erro::io(format!("não consegui criar {}", destino.display()), e))?;
    }
    let destino_can = fs::canonicalize(destino).map_err(|e| {
        Erro::io(
            format!("não consegui resolver o destino {}", destino.display()),
            e,
        )
    })?;
    if destino_can == origem_can || destino_can.starts_with(&origem_can) {
        return Err(Erro::formato(format!(
            "o destino {} não pode ser a origem nem ficar dentro dela",
            destino.display()
        )));
    }
    Ok(())
}

fn canonico_aproximado(path: &Path) -> Resultado<PathBuf> {
    let absoluto = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| Erro::io("não consegui obter o diretório atual", e))?
            .join(path)
    };
    let mut atual = absoluto.clone();
    let mut sufixo: Vec<OsString> = Vec::new();
    while !atual.exists() {
        let Some(nome) = atual.file_name().map(|n| n.to_os_string()) else {
            break;
        };
        sufixo.push(nome);
        if !atual.pop() {
            break;
        }
    }
    let mut base = fs::canonicalize(&atual).unwrap_or(atual);
    for parte in sufixo.iter().rev() {
        base.push(parte);
    }
    Ok(normalizar_lexico(&base))
}

fn normalizar_lexico(path: &Path) -> PathBuf {
    let mut saida = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                saida.pop();
            }
            outro => saida.push(outro.as_os_str()),
        }
    }
    saida
}

/// Lista arquivos regulares (caminhos relativos com `/`), em ordem
/// determinística. Ignora `.godot/`, `.git/`, `.DS_Store` e `Thumbs.db`
/// contando cada item ignorado.
pub fn caminhar_arquivos(raiz: &Path) -> Resultado<(Vec<String>, usize)> {
    let mut arquivos = Vec::new();
    let mut ignorados = 0usize;
    visitar(raiz, raiz, "", &mut arquivos, &mut ignorados)?;
    arquivos.sort();
    Ok((arquivos, ignorados))
}

fn visitar(
    raiz: &Path,
    dir: &Path,
    prefixo: &str,
    arquivos: &mut Vec<String>,
    ignorados: &mut usize,
) -> Resultado<()> {
    let leitura = fs::read_dir(dir)
        .map_err(|e| Erro::io(format!("não consegui listar {}", dir.display()), e))?;
    let mut entradas: Vec<_> = leitura.filter_map(Result::ok).collect();
    entradas.sort_by_key(|e| e.file_name());
    for entrada in entradas {
        let nome = entrada.file_name().to_string_lossy().to_string();
        let caminho = entrada.path();
        let rel = if prefixo.is_empty() {
            nome.clone()
        } else {
            format!("{prefixo}/{nome}")
        };
        let tipo = match entrada.file_type() {
            Ok(t) => t,
            Err(_) => {
                *ignorados += 1;
                continue;
            }
        };
        if tipo.is_dir() {
            if nome == ".godot" || nome == ".git" {
                *ignorados += 1;
                continue;
            }
            visitar(raiz, &caminho, &rel, arquivos, ignorados)?;
        } else if tipo.is_file() {
            if nome == ".DS_Store" || nome == "Thumbs.db" {
                *ignorados += 1;
                continue;
            }
            arquivos.push(rel);
        } else {
            // links simbólicos e outros tipos não são seguidos
            *ignorados += 1;
        }
    }
    let _ = raiz;
    Ok(())
}

/// Caminho relativo dentro do projeto Anima para um arquivo original do Godot.
pub fn caminho_asset_anima(rel: &str) -> String {
    if rel.starts_with("addons/") {
        return format!("assets/{rel}");
    }
    if rel.ends_with(".gd") || rel.ends_with(".gd.uid") {
        if rel.starts_with("scripts/") {
            rel.to_string()
        } else {
            format!("scripts/{rel}")
        }
    } else if rel.starts_with("assets/") {
        rel.to_string()
    } else {
        format!("assets/{rel}")
    }
}

/// Classificação simples de um asset copiado, guardada em `meta.godot`.
pub fn tipo_asset(rel: &str) -> &'static str {
    if rel.starts_with("addons/") {
        return "plugin";
    }
    let ext = Path::new(rel)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "gd" => "script",
        "gdshader" | "gdshaderinc" | "shader" => "shader",
        "glb" | "gltf" | "obj" | "fbx" | "dae" | "blend" | "bin" => "model",
        "png" | "jpg" | "jpeg" | "webp" | "svg" | "exr" | "hdr" | "tga" | "bmp" => "texture",
        "ogg" | "wav" | "mp3" | "flac" => "audio",
        "res" => "opaque_res",
        "import" | "uid" => "sidecar",
        "tres" => "resource",
        _ => "asset",
    }
}

/// Evita duas origens diferentes colidirem no mesmo caminho Anima.
pub fn caminho_unico(
    usados: &mut HashMap<String, String>,
    desejado: &str,
    origem_godot: &str,
) -> String {
    if let Some(existente) = usados.get(desejado) {
        if existente == origem_godot {
            return desejado.to_string();
        }
    } else {
        usados.insert(desejado.to_string(), origem_godot.to_string());
        return desejado.to_string();
    }
    let (base, ext) = match desejado.rsplit_once('.') {
        Some((b, e)) if !b.is_empty() => (b.to_string(), format!(".{e}")),
        _ => (desejado.to_string(), String::new()),
    };
    for n in 2usize.. {
        let candidato = format!("{base}__{n}{ext}");
        if !usados.contains_key(&candidato) {
            usados.insert(candidato.clone(), origem_godot.to_string());
            return candidato;
        }
    }
    unreachable!("contador infinito")
}

/// Copia um arquivo, criando as pastas de destino.
pub fn copiar_arquivo(origem: &Path, destino: &Path) -> Resultado<()> {
    if let Some(pai) = destino.parent() {
        fs::create_dir_all(pai)
            .map_err(|e| Erro::io(format!("não consegui criar {}", pai.display()), e))?;
    }
    fs::copy(origem, destino).map_err(|e| {
        Erro::io(
            format!(
                "não consegui copiar {} para {}",
                origem.display(),
                destino.display()
            ),
            e,
        )
    })?;
    Ok(())
}

/// Caminho relativo seguro: rejeita vazio, `.`, `..`, barras invertidas e
/// caminhos absolutos. Aceita `res://` na frente e devolve sem o prefixo.
pub fn relativa_segura(texto: &str) -> Option<PathBuf> {
    let sem_esquema = texto.strip_prefix("res://").unwrap_or(texto);
    if sem_esquema.is_empty() || sem_esquema.starts_with('/') {
        return None;
    }
    let mut saida = PathBuf::new();
    for parte in sem_esquema.split('/') {
        if parte.is_empty() || parte == "." || parte == ".." {
            return None;
        }
        if parte.contains('\\') || parte.contains('\0') || parte.contains(':') {
            return None;
        }
        saida.push(parte);
    }
    Some(saida)
}

/// Caminho relativo a partir de um `res://...` de verdade.
pub fn res_para_relativa(res: &str) -> Option<PathBuf> {
    let resto = res.strip_prefix("res://")?;
    relativa_segura(resto)
}

/// Lê texto UTF-8 com contexto.
pub fn ler_texto(path: &Path) -> Resultado<String> {
    fs::read_to_string(path)
        .map_err(|e| Erro::io(format!("não consegui ler {}", path.display()), e))
}

/// Grava texto UTF-8 criando as pastas.
pub fn escrever_texto(path: &Path, texto: &str) -> Resultado<()> {
    if let Some(pai) = path.parent() {
        fs::create_dir_all(pai)
            .map_err(|e| Erro::io(format!("não consegui criar {}", pai.display()), e))?;
    }
    fs::write(path, texto)
        .map_err(|e| Erro::io(format!("não consegui gravar {}", path.display()), e))
}

/// Lê JSON com contexto e erro de formato legível.
pub fn ler_json<T: DeserializeOwned>(path: &Path) -> Resultado<T> {
    let texto = ler_texto(path)?;
    serde_json::from_str(&texto)
        .map_err(|e| Erro::json(format!("JSON inválido em {}", path.display()), e))
}

/// Grava JSON indentado (com quebra de linha no fim).
pub fn escrever_json<T: Serialize>(path: &Path, valor: &T) -> Resultado<()> {
    let mut texto = serde_json::to_string_pretty(valor)
        .map_err(|e| Erro::json(format!("não consegui serializar {}", path.display()), e))?;
    texto.push('\n');
    escrever_texto(path, &texto)
}

/// Nome de arquivo seguro para ids de sub-recurso virarem nome de `.tmat`.
pub fn sanitizar_nome(texto: &str) -> String {
    let mut s = String::with_capacity(texto.len());
    for c in texto.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            s.push(c);
        } else {
            s.push('_');
        }
    }
    if s.is_empty() {
        s.push('_');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn caminhos_seguros() {
        assert!(relativa_segura("res://a/b.png").is_some());
        assert!(relativa_segura("assets/a.png").is_some());
        assert!(relativa_segura("res://../fora.png").is_none());
        assert!(relativa_segura("res:///abs.png").is_none());
        assert!(relativa_segura("a//b").is_none());
        assert!(relativa_segura("C:/x").is_none());
        assert!(res_para_relativa("a/b").is_none());
        assert_eq!(
            res_para_relativa("res://main.gd").unwrap(),
            PathBuf::from("main.gd")
        );
    }

    #[test]
    fn mapeia_assets_e_scripts() {
        assert_eq!(caminho_asset_anima("main.gd"), "scripts/main.gd");
        assert_eq!(caminho_asset_anima("scripts/a.gd"), "scripts/a.gd");
        assert_eq!(caminho_asset_anima("main.gd.uid"), "scripts/main.gd.uid");
        assert_eq!(caminho_asset_anima("assets/x.glb"), "assets/x.glb");
        assert_eq!(caminho_asset_anima("Andromeda.glb"), "assets/Andromeda.glb");
        assert_eq!(
            caminho_asset_anima("addons/x/mcp.tscn"),
            "assets/addons/x/mcp.tscn"
        );
        assert_eq!(caminho_asset_anima("addons/x/a.gd"), "assets/addons/x/a.gd");
    }

    #[test]
    fn colisao_ganha_sufixo() {
        let mut usados = HashMap::new();
        assert_eq!(
            caminho_unico(&mut usados, "assets/a.png", "res://a.png"),
            "assets/a.png"
        );
        assert_eq!(
            caminho_unico(&mut usados, "assets/a.png", "res://a.png"),
            "assets/a.png"
        );
        assert_eq!(
            caminho_unico(&mut usados, "assets/a.png", "res://outro/a.png"),
            "assets/a__2.png"
        );
    }
}

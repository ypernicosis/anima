//! The shared vault contract between techne and the ateliet.
//!
//! Both apps open the same folder. The ateliet owns Markdown notes and their
//! reading state; techne owns its native packages and the studio products.
//! Images, audio and video are shared media: the ateliet embeds them in notes,
//! the studios use them as sources. Each app keeps its own settings under
//! `.anima/ateliet/` and `.anima/techne/`, and neither locks the folder.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Notes,
    Techne,
    Shared,
    Other,
}

impl Owner {
    pub fn label(self) -> &'static str {
        match self {
            Owner::Notes => "notas do ateliet",
            Owner::Techne => "produto do techne",
            Owner::Shared => "mídia compartilhada",
            Owner::Other => "outro",
        }
    }
}

pub fn classify(path: &str) -> Owner {
    let low = path.to_lowercase();
    let ext = low.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if matches!(
        ext,
        "ttext"
            | "tbook"
            | "timage"
            | "tboard"
            | "tcinema"
            | "taudio"
            | "tmodel"
            | "tsch"
            | "tpcb"
            | "twork"
            | "tlight"
            | "tanima"
            | "tcena"
            | "tcidade"
            | "trec"
            | "tmat"
            | "tscript"
            | "timport"
            | "storyboard"
            | "ecproj"
            | "forma"
            | "cinema"
    ) || low.ends_with(".comp.json")
        || low.ends_with(".pcb.json")
        || low.ends_with(".kicad_pcb")
        || low.ends_with(".kicad_sch")
    {
        return Owner::Techne;
    }
    if matches!(
        ext,
        "glb"
            | "gltf"
            | "obj"
            | "stl"
            | "3mf"
            | "step"
            | "stp"
            | "gbr"
            | "drl"
            | "sch"
            | "pcb"
            | "svg"
            | "dxf"
            | "dwg"
    ) {
        return Owner::Techne;
    }
    if matches!(
        ext,
        "md" | "canvas" | "base" | "pdf" | "epub" | "docx" | "odt" | "rtf" | "txt"
    ) {
        return Owner::Notes;
    }
    if matches!(
        ext,
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "tif"
            | "tiff"
            | "bmp"
            | "psd"
            | "clip"
            | "mp4"
            | "mov"
            | "mkv"
            | "webm"
            | "avi"
            | "m4v"
            | "mp3"
            | "wav"
            | "flac"
            | "ogg"
            | "m4a"
            | "aac"
            | "opus"
            | "aiff"
            | "aif"
    ) {
        return Owner::Shared;
    }
    Owner::Other
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub notes: usize,
    pub techne: usize,
    pub shared: usize,
    pub other: usize,
}

impl Summary {
    pub fn total(&self) -> usize {
        self.notes + self.techne + self.shared + self.other
    }
}

pub fn summarize(files: &[crate::vault::Entry]) -> Summary {
    let mut s = Summary::default();
    for e in files {
        if e.folder {
            continue;
        }
        match classify(&e.path) {
            Owner::Notes => s.notes += 1,
            Owner::Techne => s.techne += 1,
            Owner::Shared => s.shared += 1,
            Owner::Other => s.other += 1,
        }
    }
    s
}

pub fn scan(root: &Path) -> Summary {
    summarize(&crate::vault::list(root))
}

pub fn rules() -> &'static str {
    "O cofre é um só. O ateliet cuida das notas .md (e do que está nelas); o techne cuida dos formatos .t* e dos produtos dos estúdios. Imagens, áudio e vídeo são mídia compartilhada: o ateliet usa nas notas, o techne usa como fonte. Cada app grava suas preferências em .anima/ateliet ou .anima/techne, sem locks; os watchers dos dois veem o que o outro grava."
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_app_ve_os_seus_arquivos() {
        assert_eq!(classify("Notas/ideia.md"), Owner::Notes);
        assert_eq!(classify("Filmes/curta.tcinema"), Owner::Techne);
        assert_eq!(classify("Modelos/peça.tmodel"), Owner::Techne);
        assert_eq!(classify("Jogos/jogo.tanima"), Owner::Techne);
        assert_eq!(classify("Jogos/cenas/main.tcena"), Owner::Techne);
        assert_eq!(classify("Cenas/curta.tcidade"), Owner::Techne);
        assert_eq!(classify("Materiais/parede.tmat"), Owner::Techne);
        assert_eq!(classify("Materiais/parede.trec"), Owner::Techne);
        assert_eq!(classify("Scripts/player.tscript"), Owner::Techne);
        assert_eq!(classify("Assets/hero.timport"), Owner::Techne);
        assert_eq!(classify("Dev/placa.kicad_pcb"), Owner::Techne);
        assert_eq!(classify("Imagens/capa.png"), Owner::Shared);
        assert_eq!(classify("Audio/tema.wav"), Owner::Shared);
        assert_eq!(classify("backup.zip"), Owner::Other);
    }

    #[test]
    fn o_resumo_conta_o_cofre() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("Notas")).unwrap();
        std::fs::write(d.path().join("Notas/a.md"), "# a").unwrap();
        std::fs::write(d.path().join("b.tcinema"), "{}").unwrap();
        std::fs::write(d.path().join("c.png"), b"x").unwrap();
        let s = scan(d.path());
        assert_eq!(s.notes, 1);
        assert_eq!(s.techne, 1);
        assert_eq!(s.shared, 1);
        assert_eq!(summarize(&crate::vault::list(d.path())), s);
    }

    #[test]
    fn summarize_le_a_lista_em_memoria_e_pula_pastas() {
        let e = |path: &str, folder: bool| crate::vault::Entry {
            path: path.to_string(),
            folder,
            size: if folder { 0 } else { 1 },
            ctime: 0,
            mtime: 0,
        };
        let files = vec![
            e("Notas", true),
            e("Notas/a.md", false),
            e("Notas/b.txt", false),
            e("Filmes", true),
            e("Filmes/curta.tcinema", false),
            e("Modelos/peça.tmodel", false),
            e("Imagens/capa.png", false),
            e("Audio/tema.wav", false),
            e("backup.zip", false),
        ];
        let s = summarize(&files);
        assert_eq!(
            s,
            Summary {
                notes: 2,
                techne: 2,
                shared: 2,
                other: 1
            }
        );
        assert_eq!(s.total(), 7);
    }
}

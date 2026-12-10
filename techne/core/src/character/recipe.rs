//! The tutorial's method as an ordered, checkable recipe.
//!
//! The reference video has no narration: it is a speed model over music, and
//! every instruction is in the Blender UI. The times below are the points where
//! each stage starts; the evidence frames are in `docs/lowpoly/`.
//!
//! The `blender` field records what the video does; `techne` records the
//! equivalent in this app. The recipe is data: the UI shows the current step,
//! the MCP returns it, and `docs/LOWPOLY.md` is generated from the same source.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Step {
    /// Seconds into the reference video.
    pub at: f32,
    pub title: String,
    /// What the video does, with the Blender operations and shortcuts.
    pub blender: String,
    /// The same operation in techne.
    pub techne: String,
    /// What to look at before moving on.
    pub check: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Stage {
    pub name: String,
    pub goal: String,
    pub steps: Vec<Step>,
}

fn s(at: f32, title: &str, blender: &str, techne: &str, check: &str) -> Step {
    Step { at, title: title.into(), blender: blender.into(), techne: techne.into(), check: check.into() }
}

/// The recipe, in the order the video builds the character.
pub fn stages() -> Vec<Stage> {
    vec![
        Stage {
            name: "1. Referências e o casco facial".into(),
            goal: "Três fotos alinhadas e um casco de meia-face que já tem a silhueta frontal e o perfil certos.".into(),
            steps: vec![
                s(0.0, "Cena limpa", "File → New → General; apagar cubo, câmera e luz.", "visual → modelagem → novo modelo", "Viewport vazio; grade de 10 cm."),
                s(10.0, "Três imagens de referência", "Shift+A → Image → Reference; frente feminina, perfil feminino e perfil masculino como Empty (Display As: Image, Side: Both, Orthographic, Opacity ≈ 0.87).", "referência de imagem no viewport (frente e perfil)", "As três cabeças têm a mesma altura e o mesmo queixo na grade."),
                s(90.0, "Máscara frontal", "Cubo → Edit Mode; apagar tudo menos uma face; mover os vértices para o contorno do rosto (testa, têmpora, maçã, mandíbula, queixo); Mirror X com Clipping e Merge.", "plano + mover + espelhar", "Metade do contorno; a costura em X=0 não abre."),
                s(120.0, "Perfil", "Numpad 3; mover os vértices da costura em Y até a testa, o nariz, os lábios e o queixo da foto de perfil.", "vista lateral + mover seleção", "O perfil do modelo coincide com a foto em 6 pontos."),
                s(180.0, "Largura e profundidade", "Numpad 7; abrir o contorno lateral em X/Y; a superfície vira um casco curvo.", "vista de topo + mover", "Crânio mais largo que o maxilar; nuca atrás da orelha."),
                s(240.0, "Subdividir o casco", "Ctrl+R / botão direito → Subdivide; loops horizontais e verticais suficientes para olhos, nariz e boca.", "corte em anel / subdividir", "Quads regulares; nenhum triângulo antes das feições."),
            ],
        },
        Stage {
            name: "2. Olhos".into(),
            goal: "Órbita, pálpebras e globo ocular com leitura limpa de perfil e de frente.".into(),
            steps: vec![
                s(240.0, "Contorno do olho", "Anel de quads sobre a referência; canto interno mais baixo, externo mais alto; cerca de 10–12 lados no contorno (contagem exata não legível).", "plano/anel + mover", "Canto interno mais baixo que o externo."),
                s(280.0, "Pálpebra", "Mover o loop superior para cima e o inferior para baixo; o canto externo recebe um vértice a mais.", "mover seleção", "A pálpebra cobre 1/3 da íris quando o olho está aberto."),
                s(300.0, "Ponte do nariz", "Tira vertical de quads entre os olhos, da glabela à ponta do nariz; extrudar e unir aos cantos internos.", "extrudar / ponte de loops", "A tira tem 2 colunas e acompanha a inclinação da testa."),
                s(340.0, "Globo ocular", "UV Sphere; em 5:40 ainda está grande, sendo escalada; encaixar atrás das pálpebras; duplicar/mirror.", "primitiva esfera", "A íris fica centrada e o globo não atravessa a pálpebra."),
                s(380.0, "Órbita", "Empurrar a máscara para dentro ao redor do olho; criar a casca da pálpebra; fechar os cantos.", "inset + mover", "Sem buraco entre a pálpebra e a máscara."),
            ],
        },
        Stage {
            name: "3. Nariz e boca".into(),
            goal: "Nariz com dorso, ponta e asas; boca com lábio superior, inferior e linha de fechamento.".into(),
            steps: vec![
                s(400.0, "Dorso do nariz", "Extrudar a tira central para frente; mover a ponta; criar as asas com 2 quads de cada lado.", "extrudar / inset", "Perfil do nariz acompanha a foto; narinas simétricas."),
                s(470.0, "Ponta e narinas", "Inset na base; empurrar para dentro; soldar as asas ao rosto.", "inset / merge", "Sem ngons; a sombra da narina lê de frente."),
                s(500.0, "Linha da boca", "Loop horizontal na altura dos lábios; marcar os cantos; subdividir 3 vezes.", "corte em anel", "Loop contínuo de uma maçã a outra."),
                s(560.0, "Lábios", "Extrudar o lábio superior e o inferior; um loop no meio de cada um; afinar os cantos.", "extrudar / mover", "Lábio superior mais fino; filtro visível no centro."),
                s(620.0, "Queixo e mandíbula", "Mover os vértices do queixo para frente; arredondar a mandíbula; manter o loop do queixo.", "mover seleção", "Silhueta frontal e lateral corretas ao mesmo tempo."),
            ],
        },
        Stage {
            name: "4. Cabeça, pescoço, UV e tronco".into(),
            goal: "Fechar a cabeça, ligar o pescoço, projetar a textura cedo e bloquear o tronco/camisa com o mesmo Mirror.".into(),
            steps: vec![
                s(600.0, "UV do rosto (cedo)", "UV Editing; U → Project from View com facefront.jpg; costuras no meio das costas da cabeça.", "UV planar (ou Blender)", "Olhos, sobrancelhas e lábios na posição da foto."),
                s(660.0, "Cabeça e pescoço", "Fechar topo e nuca; Mirror + Clipping; cilindro de 12–16 lados para o pescoço; 295 v / 269 f na cabeça.", "cabeça base + mover", "Cabeça fechada; pescoço com 3–4 loops."),
                s(660.0, "Tronco", "Cubo/plano com Mirror X; em 15:10 o Mirror Object é shirt.001; 45 v / 22 f / 44 tris no bloqueio.", "cubo + espelhar + extrudar", "Ombros na largura da referência; tronco aberto embaixo."),
                s(1220.0, "Camisa", "Gola, ombros e caimento; triangular onde o quad não fecha; 127 v / 100 f / 192 tris.", "mover/extrudar/inset", "Gola acompanha o pescoço; sem intersecção."),
            ],
        },
        Stage {
            name: "5. Cabelo".into(),
            goal: "Cap de cabelo com linha de implantação e mechas em curvas com bevel/taper, mantidas como peças separadas.".into(),
            steps: vec![
                s(740.0, "Mechas em curva", "Add → Curve → NURBS Path; desenhar a mecha; Geometry → Bevel Depth + Taper Object.", "gerar cards (workbench)", "Raiz grossa, ponta fina; a mecha acompanha o crânio."),
                s(820.0, "Cap", "Objetos Circle; extrudar/ajustar em bob; 55 v / 44 f / 88 tris em 13:40.", "gerar cap (workbench)", "Cap cobre o crânio e para na linha do cabelo."),
                s(840.0, "Cap detalhado", "Circle ajustado; 97 v / 92 f / 181 tris em 14:00; o painel de modificador não está legível.", "hair cap", "Quase todo quads; sem buraco na nuca."),
                s(980.0, "Camadas", "Duplicar as curvas; 3 camadas (nuca, meio, topo); franja; a curva selecionada tem 18 v.", "hair layers", "Volume sem buracos; a franja cobre a testa."),
                s(1180.0, "Malha final", "Converter curvas em mesh e manter as peças separadas na coleção actual bust; hair back 122 v / 238 tris.", "hair mesh + check", "Sem faces invertidas; o cap não aparece por baixo."),
            ],
        },
        Stage {
            name: "6. Materiais finais e detalhes".into(),
            goal: "Texturizar o cabelo e a camisa, e fechar a boca com dentes e o piercing.".into(),
            steps: vec![
                s(1270.0, "Textura do cabelo", "Material hair back: Base Color faceprofile.jpg; roughness 0.882; metallic 0.523; IOR 1.5.", "material com textura", "Fios na direção da mecha; sem costura visível."),
                s(1280.0, "Camisa", "Textura escura; roughness alta; normal map opcional.", "material", "Tecido sem brilho plástico."),
                s(1290.0, "Dentes e boca", "Peças teeth / teeth bottom.001; material esmalte; encaixar entre os lábios.", "primitivas + material", "Dentes superiores e inferiores se encontram sem atravessar."),
                s(1292.0, "Piercing", "Torus pequeno no nariz; material metálico.", "torus + material", "Anel centrado na narina direita."),
            ],
        },
        Stage {
            name: "7. Luz e render".into(),
            goal: "Um tríptico de retrato com três renders de luz colorida e fundo preto.".into(),
            steps: vec![
                s(1295.0, "Luz", "Três renders, uma Area light colorida cada: azul à esquerda, branca à frente, verde à direita; fundo preto; câmera de perfil.", "luz de estúdio (3 pontos)", "Rim separa o cabelo do fundo; rosto legível."),
                s(1300.0, "Render", "EEVEE/Cycles; 3 renders (azul, branco, verde); compor o tríptico.", "prévia / exportar", "Sem ruído; foco nos olhos."),
            ],
        },
    ]
}

/// The recipe as Markdown, for the study document and the MCP.
pub fn markdown() -> String {
    let mut out = String::from("# O método, passo a passo\n\n");
    for st in stages() {
        out.push_str(&format!("## {}\n\n{}\n\n", st.name, st.goal));
        out.push_str("| t | passo | Blender | techne | conferir |\n|---|---|---|---|---|\n");
        for s in st.steps {
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} |\n",
                clock(s.at), s.title, esc(&s.blender), esc(&s.techne), esc(&s.check)
            ));
        }
        out.push('\n');
    }
    out
}

fn esc(s: &str) -> String { s.replace('|', "\\|").replace('\n', " ") }

pub fn clock(sec: f32) -> String {
    let s = sec.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recipe_is_ordered_and_complete() {
        let stages = stages();
        assert_eq!(stages.len(), 7);
        for st in &stages {
            let mut last = -1.0;
            for step in &st.steps {
                assert!(step.at >= last, "{} after {} in {}", step.at, last, st.name);
                last = step.at;
                assert!(!step.blender.is_empty() && !step.techne.is_empty());
            }
        }
        assert!(markdown().contains("Referências e o casco facial"));
    }
}

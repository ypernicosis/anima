# cinema — paridade desta rodada

## feito (L0 + L1)

- dock fixo com barra superior fina (menus, workspaces `inicial`/`composição`/
  `animação`/`render`, ferramentas, ímã, exportar MP4), projeto com busca e
  colunas tipo/tamanho/duração, viewer com xadrez, régua, área segura, zoom,
  pan e transporte, abas prévia/propriedades, painel de efeitos pesquisável,
  linha do tempo com barras, chaves, marcadores, playhead e zoom, fila de
  renderização e barra de estado.
- fluxo: criar composição (nome, w, h, fps, duração), camadas de texto, sólido,
  forma, imagem e vídeo, transform/opacidade/mescla/entrada/duração, chaves
  com stopwatch, duplicar/apagar, abrir/salvar `.tcinema`, importar/exportar
  `.ecproj` e exportar MP4.
- atalhos: espaço, setas (shift anda 10), home/end, delete, ⌘D, `i`/`o` e `s`,
  com guarda para campos de texto e menus abertos.
- EaseIt, AlignIt, QuickIt, BeatIt e a luz continuam acessíveis pelas abas de
  propriedades e pelo menu `motion`.
- correção necessária no compositor: texto e forma eram escalados duas vezes no
  preview (render em `720/width`); agora o preview mostra o tamanho real. Há
  teste de regressão em `core/src/compositor.rs`.

## fora desta rodada (L2)

- dock arrastável/tearing e workspaces persistidos (egui_tiles).
- caneta bezier real: a ferramenta cria um polígono porque o motor ainda não
  tem caminho bezier.
- dimensões de vídeo por ffprobe: "nova a partir de footage" usa 1920×1080
  para vídeo.
- graph editor completo além do painel EaseIt; A/B de thumbnail; colunas
  configuráveis do projeto.
- áudio da composição na linha do tempo (o campo existe no motor, sem UI).


## nova rodada — cinema unificado (3D + 2D + motion + NLE)

### feito

- **motor de chaves compartilhado** — `core/src/anim.rs`: `Interp`
  (linear/suave/constante/bézier), `Track<T>` genérica, `Keyframe` com `ease`
  Bézier (alças `x1,y1,x2,y2`), avaliação clampada; `model/anim.rs` virou
  fachada e `.tmodel` antigo continua abrindo igual. Testes em
  `anim::tests::*` e `model::anim::tests::bezier_com_alcas_entra_e_sobrevive_ao_json`.
- **animação 3D** — `core/src/anim3d.rs`: `Stage3D` carrega `.tmodel`,
  `.glb`/`.gltf` (importa clipes de animação glTF como actions) e OBJ; trilha
  de transform por objeto (reusa `AnimTrack`), câmera (posição/alvo/lente),
  luzes (posição/intensidade/cor), dope sheet/lista de canais (`channels()`),
  render pelo rasterizador do `model` (`StageRenderer`). Importância prática:
  `Stage3D::from_source`, `key_object`, `key_camera`, `apply_to_main`,
  `render_rgba`. No cinema: workspace **3d**, preview no viewer, timeline de
  canais com losangos, inspetor de objeto/câmera/luzes, editor de curva com
  **alças Bézier arrastáveis** para a chave selecionada (4 interpolações),
  atalhos `K`/`Shift+K`, botão “→ linha do tempo”.
  Prova: `anim3d::tests::*` (4 testes), `cinema.rs` teste
  `o_visual_alimenta_3d_e_2d_e_a_linha_do_tempo_unificada`, screenshot
  `cinema-anim3d.png`.
- **animação 2D quadro a quadro** — `core/src/anim2d.rs`: fonte
  `.storyboard`, `.clip`, PSD/PSB e imagens; folha de exposição (holds em
  quadros, start_frame/start_time, loop A/B com wrap, camadas com papéis
  `arte-final`/`cor`/`fundo`/`outra` por heurística ou atribuição manual);
  `Renderer2D` com cache; papel-cebola e mesa de luz pelo compositor do
  storyboard; edição de hold (+/−/DragValue), loop, papéis, visibilidade,
  novo/duplicar/apagar desenho; gravação atômica no `.storyboard` de origem
  (fontes importadas `.clip`/PSD/imagem são somente leitura para holds);
  export de sequência PNG; preview no viewer com papel-cebola. Workspace
  **2d**, atalhos de animador (`,`/`.` quadro, `[`/`]` desenho, `O`
  papel-cebola, `L` mesa de luz, espaço tocar), “abrir na pintura” e
  “→ linha do tempo”. Prova: `anim2d::tests::*` (7 testes), teste de UI acima,
  screenshot `cinema-anim2d.png`.
- **motion design nativo** — `.tcinema` passa a ser pacote versionado
  `techne.tcinema/2` em `content.json` (`Comp` com `format`, `export`,
  `stages3d`, `anim2d`, `edit` opcionais; arquivos antigos carregam com
  defaults). `save_document`/`save_native` gravam pacote atômico para
  `.tcinema`; `open` lê o pacote (com fallback para JSON plano legado).
  Composições de motion entram na timeline como clipe `Motion`; `.ecproj`
  continua importando/exportando o subconjunto EffectCraft. Prova:
  `o_pacote_tcinema_leva_camadas_chaves_e_marcadores` (existente),
  `accepts_projeto_unificado_ida_e_volta_sem_perdas`,
  `o_visual_alimenta...` (round-trip de `.tcinema` com todas as seções).
- **edição de vídeo/cinema (NLE)** — `core/src/nle.rs` + `core/src/color.rs`:
  faixas de vídeo/áudio, clipes com fonte motion/3D/2D/vídeo/áudio/imagem/
  título/sólido, operações cortar/fatiar/aparar cabeça-cauda/mover/ripple
  delete/ripple trim/velocidade/transições (dissolver, dip to black, wipe),
  fades e volume por clipe/faixa, títulos (`render_title_rgba` com Inter),
  cor básica (exposição/contraste/saturação/temperatura/tinta) + curvas de
  tom + LUT 3D `.cube` com cache, preview/proxy e cache de quadros por job
  para retomada. Export MP4 via ffmpeg com codec (h264/h265/vp9), bitrate/CRF,
  resolução configurável e áudio misturado pelo decoder do DAW; a fila
  persiste um snapshot de `ExportSettings` em cada `RenderJob`. UI workspace
  **edição**: timeline com faixas/clipes coloridos, seleção, arrastar para
  mover e aparar nas bordas, toolbar de fatiar/aparar/mover/ripple/duplicar/
  apagar, menu “+ clipe”, inspetor de clipe/faixa/cor e saída; atalho `B`
  (fatiar no playhead), `Delete`, `⌘D`. Prova: `nle::tests::*` (7 testes,
  incluindo `fluxo_de_aceite_3d_2d_motion_video_audio_salva_exporta_e_reabre`),
  `color::tests::*` (3), app `o_projeto_unificado_exporta_pela_fila_e_reabre`,
  screenshot `cinema-edicao.png`.
- **fila de render** — `RenderJob` ganhou `settings: Option<ExportSettings>`;
  `dims()` respeita a resolução configurada e o proxy; worker chama
  `Comp::export_scaled_with(..., cache_dir, ...)`; cache
  `config/techne/cinema-cache/job-<id>/frame_XXXXXXXX.rgba` é reutilizado em
  retomada e apagado no sucesso. Prova: teste de fila existente + teste de UI
  de aceite + `nle::tests::cache_de_quadros_retoma_sem_redesenhar`.
- **agente de limpeza** — `tools/cleanup/clean-workspace-targets.sh` limpa
  apenas `target/` Cargo do workspace quando há <25 GiB livres, cargo/rustc
  parados e quietude >180 s; agendado a cada 5 min nesta sessão. (Não confundir
  com o `anima-clean` de Documents/Developer, que não cobre `~/anima`.)

### fora / lacunas honestas

- **3D**: armature/skinning, shape keys/morph targets e blending NLA completo
  não existem (glTF skin/morph ainda são ignorados na importação; o que entra
  é animação de transform de nós como clipes/actions). Câmera/luz têm chaves
  no núcleo e na UI, mas o editor de alças Bézier da UI cobre só tracks de
  objeto (o `Track<T>` de câmera/luz suporta `set_bezier_at` via API).
  Luzes atuam como exposição/tinta no rasterizador de software (o `model` tem
  rig fixo de três luzes, sem sombras por luz). O `.tmodel` continua sem
  exportar câmera/luz; o palco 3D mora no projeto do cinema.
- **2D**: desenhar/editar traços continua no visual studio (“abrir na
  pintura”); o cinema cuida de x-sheet, holds, loop, papéis, onion/light
  table, reprodução e export. GIF não foi implementado (saem PNGs por desenho
  e MP4/WebM pela timeline/fila). Fontes `.clip`/PSD/imagem não gravam holds
  de volta no formato de origem.
- **Motion**: `.ecproj` exporta só o subconjunto EffectCraft clássico (as
  seções unificadas ficam no `.tcinema`); o editor de curvas Bézier arrastáveis
  da UI continua o EaseIt/ValueCurve de camadas motion (o 3D tem o seu para
  objeto; 2D usa holds discretos).
- **NLE**: áudio embutido em clipe de vídeo não é extraído automaticamente
  para a mixagem (use um clipe de áudio ou ponha o vídeo numa faixa de áudio);
  transições são de entrada/saída entre clipes sequenciais da mesma faixa;
  curvas de tom existem no core/grade por clipe, mas a UI do inspetor expõe
  sliders + LUT (editor gráfico de curvas de projeto fica no EaseIt); o cache
  de retomada é por job (quadros RGBA), não um cache semântico por clipe;
  codecs além de h264/h265/vp9 e legendas/multicâmera ficam fora.


## fechamento da mission (rigs/shape keys, GIF/MP4 2D, áudio de vídeo, curvas, cache)

- **3D / rig**: `gltf.rs` importa `skins` (joints + inverse bind matrices),
  `JOINTS_0`/`WEIGHTS_0`, `targets[].POSITION` (morph targets) e animações
  `weights`; `anim3d.rs` ganhou `Bone`/`BoneTrack` (hierarquia), `SkinBinding`
  (linear blend skinning na CPU), `MorphBinding`/`MorphTarget`
  (shape keys com peso animável), `Action.{bones,morphs}` e seleção de
  action. `deform_mesh` aplica morph + skinning antes do rasterizador
  (`MeshView` com identidade para malhas skinned) e `pose_bones` resolve a
  pose por hierarquia. A UI 3D lista actions, ossos (com loc/rot/esc e
  “chavear osso”) e shape keys (peso + “chavear”); canais de ossos e shapes
  entram no dope sheet; `key_bone`/`key_morph_weight` gravam na action ativa.
  Prova: `anim3d::tests::importa_skin_armature_shape_keys_e_anima_rig` e
  `o_palco_3d_expoe_action_ossos_e_shape_keys_e_chaveia`.
  Limite restante: autoria de armature/deltas no visual modeling (o rig entra
  por glTF; o cinema salva, anima e renderiza; `.tmodel` não exporta rig).
  NLA avançado com blend de faixas continua opcional/fora (actions tocam uma
  por vez).
- **2D**: `Animation2D::export_gif` (GIF89a com holds), `export_mp4` (ffmpeg,
  respeitando o `ExportSettings` do projeto) e `to_storyboard`; a UI 2D ganhou
  “exportar GIF…”, “exportar MP4…” e “converter em .storyboard” para fontes
  `.clip`/PSD/imagem, tornando holds editáveis numa cópia no cofre. Prova:
  `anim2d::tests::exporta_gif_e_mp4_da_animacao_e_converte_em_storyboard_editavel`
  e `fonte_2d_importada_vira_storyboard_editavel_pela_ui`.
- **NLE**: `mix_audio` agora puxa o som embutido de clipes de vídeo (na faixa
  de vídeo ou de áudio), além de `Comp::audio` e clipes de áudio; 4 codecs
  (`h264`, `h265`, `vp9`, `mpeg4`); `NleCache.frames` cacheia quadros da
  timeline (limite 64 MiB) além dos renderers 2D/3D/imagens/LUTs; a UI ganhou
  editor gráfico de curvas de tom (master/R/G/B, adicionar/arrastar/remover
  pontos) no grade mestre e no clipe. Prova:
  `cache_de_timeline_reusa_quadros_e_limpa`,
  `audio_de_video_na_faixa_de_video_entra_na_mixagem_e_mpeg4_exporta`,
  `o_editor_de_curva_de_tom_adiciona_e_arrasta_pontos`.
- **fila**: além do snapshot de `ExportSettings` e do cache de quadros por job,
  `save_document` grava `.tcinema` como pacote atômico e `open` lê o pacote
  (com fallback JSON); o fluxo de aceite continua passando.
- **docs**: `PARIDADE.md`, `CINEMATICA.md`, `ESTUDIOS.md`, `FORMATOS.md`,
  `MODELAGEM.md` e este arquivo atualizados; screenshots de evidência
  `cinema-anim3d.png`, `cinema-anim2d.png`, `cinema-edicao.png`.

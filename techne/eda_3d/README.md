# techne_eda_3d — render 3D de placas (raytracing Kelvin)

Crate do Techne EDA para renderizar placas em 3D a partir de `.kicad_pcb` ou
`.teda`, usando o raytracer Kelvin vendorizado **em processo** (sem shell-out).

## API (`techne_eda_3d`)

- Enumerações serde-friendly (JSON em minúsculas) com `parse(&str)` e `name()`:
  `Board3dSide` (`top|bottom|left|right|front|back`),
  `Board3dQuality` (`basic|high`),
  `Board3dBackground` (`default|transparent|opaque`).
- `Board3dOptions { width, height, side, rotate_deg: [f64;3], zoom, perspective,
  floor, quality, background, use_board_stackup_colors }`:
  padrão `1200x900`, `top`, rotação `[0,0,0]`, `zoom = 1.0`, `Basic`, `Default`,
  cores de stackup ativadas. `validate()` exige `16..=8192` px, zoom finito `> 0`
  e rotação finita. O raytracer em si precisa de `> 36` px por lado; abaixo disso
  o render devolve `InvalidArgument` com mensagem clara.
- `Board3dMeta { source, width, height, side, quality, background, perspective,
  floor, rotate_deg, zoom, use_board_stackup_colors, backend ("kelvin-raytrace-3d"),
  triangles, synthesized_parts, elapsed_ms, load_ms, render_ms, png_bytes,
  png_sha256, notes, warnings }`.
- `Board3dOutput { png: Vec<u8>, meta: Board3dMeta }` com `save(&Path)`.
- `Board3dError { Io, Teda, Load, InvalidArgument, Render, Unsupported }`
  (`Display` + `Error`).
- Funções:
  - `render_pcb_3d(path, &opts) -> Result<Board3dOutput, Board3dError>`
  - `render_teda_3d(path, &opts) -> Result<Board3dOutput, Board3dError>`
  - `render_pcb_bytes_3d(bytes, file_name, &opts)` e `Board3dRenderer`
    (wrapper reutilizável; o pipeline é sem estado entre chamadas).

Para `.teda`, o crate carrega o projeto, localiza a placa em `source/` via
`techne_eda_edit::teda::teda_board_source_rel`, extrai **toda** a árvore
`source/` (preservando `.kicad_pro`, bibliotecas e modelos referenciados) para
um diretório temporário com limpeza garantida por RAII (`Drop`, inclusive em
erro), lê `edits/board.json` com `edits_from_teda`, aplica as edições com
`apply_edits_to_pcb` e renderiza o texto atual. O `meta.source` fica
`<caminho.teda>#source/<caminho relativo da placa>`.

## CLI (`techne-3d`)

```
techne-3d pcb <placa.kicad_pcb> -o <saida.png> [opções]
techne-3d teda <projeto.teda> -o <saida.png> [opções]
```

Opções: `--width N`, `--height N`, `--side top|bottom|left|right|front|back`,
`--rotate X,Y,Z`, `--zoom Z`, `--perspective`, `--floor`,
`--quality basic|high`, `--background default|transparent|opaque`,
`--no-stackup-colors`, `--json` (imprime `Board3dMeta` em JSON), `-h/--help`.
Também aceita `--opcao=valor`.

Modo humano imprime resumo (origem/destino, dimensões, lado/qualidade/fundo,
câmera, backend, triângulos/modelos sintetizados, tempos, bytes e sha256 curto,
notas/avisos). Códigos de saída: `0` sucesso, `1` erro de arquivo/render,
`2` erro de uso/opção inválida.

## Como o engine é chamado

O pipeline replica `kelvin_ax::cli::pcb_render::trace_picture_owned` usando
apenas APIs públicas de `kelvin-engine` e `kelvin-render`:
`kelvin_engine::pcb::plot::jobs::get_board` → `loaded_board_owned` →
`ModelCache` (com `with_installed_libraries` e `substituting_missing_wrl`) →
`kelvin_render::model3d::synth::with_stand_ins` → `BoardAdapter::init_settings`
→ `kelvin_render::model3d::raytracing::scene::reload` → câmera `TrackBall`
(`place_camera` equivalente) → `render_picture` → `encode_png`.
Usar `plot::jobs::get_board` em vez de `export::jobs::get_board_in` evita o
efeito colateral deste último de gravar `<placa>.kicad_prl` ao lado do arquivo
de entrada.

Motivo de não chamar `trace_picture_owned` diretamente: ele é público, mas não
expõe a síntese de modelos "stand-in" (`fill`/`MissingModels::Synthesized` é
privado) nem preserva as dimensões exatas pedidas. A dependência `kelvin-ax`
foi removida de `eda_3d/Cargo.toml` (o crate não faz shell-out).

## Dimensões e fundo

O `real_buffer` do raytracer tem margem de 36 px e trabalha num buffer interno
múltiplo de 8 px, devolvendo `TracedPicture { size, offset, rgba }`. O crate
compõe esse buffer na janela exata `width x height`, preenchendo as bordas com
a cor de fundo amostrada nas bordas do buffer tracejado (transparente em
`Default`/`Transparent` para PNG; fundo do tema em `Opaque`). Isso é registrado
em `meta.notes` quando há preenchimento. O PNG final é RGBA de 8 bits, sempre
`meta.width x meta.height`.

## Modelos 3D e limitações honestas

- **Modelos ausentes são sintetizados**: pegadas sem modelo instalado recebem
  stand-ins gerados por `synth::with_stand_ins` (gravados no cache do usuário do
  Kelvin, ex. `~/Library/Caches/kelvin/10.0/3d/synth` no macOS). Se o cache não
  estiver disponível, o render continua sem os stand-ins e registra um aviso em
  `meta.warnings`. Modelos de bibliotecas instaladas/stock também são procurados
  quando presentes. A síntese é serializada por um `Mutex` no processo para
  evitar corrida nos arquivos `.part` entre renders concorrentes.
- **Render 3D de `.teda` com edições**: `SetFootprintValue`, `MoveFootprint`,
  `AddTrack`, `AddVia` etc. são aplicados antes do render; o teste de integração
  verifica que `SetFootprintValue` isolado em R1 muda o PNG (diferença pequena)
  e que uma via nova (`AddVia`) muda inequivocamente a geometria. O raytracer
  Kelvin não garante texto 3D legível como em um viewer interativo; para
  diferenças visuais fortes prefira edições geométricas.
- **Tempo**: em build `debug` (perfil de teste), 320×240 `basic` levou ~0,9–1,6 s
  na placa pequena (9 modelos) e ~5,0–5,5 s nas OpenPE grandes (188–194
  modelos, com variação por carga da máquina); `high` + `floor` +
  `perspective` em 400×300 levou ~19,6 s em debug. Use `quality basic` e
  resoluções pequenas em testes/CI; builds release são bem mais rápidos.
- **Determinismo**: o raytracer é determinístico (um RNG por bloco, montagem por
  índice); o teste renderiza a mesma placa/opções duas vezes e compara PNG
  byte-a-byte (idêntico). Depende apenas de arquivos de modelo/cache estáveis.
- **Fundo/alpha**: `Default` e `Transparent` em PNG geram fundo transparente
  (alpha 0), como no Kelvin; `Opaque` usa o fundo do tema do usuário (pode
  variar com configurações locais do KiCad). As bordas preenchidas seguem a
  mesma cor.
- **Lado/rotação/zoom**: `side` escolhe a vista (top/bottom/left/right/front/back)
  e `rotate_deg`/`zoom`/`perspective` são aplicados como no CLI Kelvin. Lados
  laterais/front/back podem deixar a placa parcialmente fora do enquadramento
  dependendo da proporção; o preenchimento de borda usa a cor do canto do
  buffer.
- **Sem shell-out**: nenhum processo externo é chamado; o `kelvin` em
  `target/debug` não é usado pela biblioteca nem pelo CLI `techne-3d`.

## Testes

`eda_3d/tests/integration.rs` (fixture copiada em `eda_3d/tests/fixtures/`):
4 testes unitários em `src/lib.rs` + 5 testes de integração (PNG 240×180 válido
e determinístico, bottom diferente, opções inválidas/arquivos inválidos/`.teda`
sem placa, `.teda` com `source/` e edições tipadas, CLI `--json`/humano/`teda`/
exit codes). Rodar:

```
CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo test -p techne_eda_3d
```

## Validação OpenPE (320×240, basic, top, default; build debug)

| placa | triângulos | sintetizados | carga | render | total | PNG |
|---|---:|---:|---:|---:|---:|---:|
| lm2596-to220-5-buck | 9200 | 9 | 218.5 ms | 1314.1 ms | 1584.5 ms | 11221 B |
| llc-converter | 111907 | 188 | 3034.2 ms | 1972.0 ms | 5097.0 ms | 16300 B |
| battery-balancer | 103312 | 194 | 3064.1 ms | 2304.6 ms | 5473.1 ms | 37623 B |

Todas geraram PNG 320×240 não uniforme (693–763 cores distintas por pixel) e
saída 0. O fixture local `lm2596-to220-5-buck` produz o mesmo SHA-256 da cópia
OpenPE correspondente.

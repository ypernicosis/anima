# techne_eda_library

Pré-visualização PNG de bibliotecas KiCad (`.kicad_mod` e `.kicad_sym`) usando
as cenas prontas do Kelvin (`kelvin_render::library`), inclusive bibliotecas
preservadas em `source/` de projetos `.teda`.

## API

```rust
use techne_eda_library::{
    render_footprint_file, render_symbol_file, render_teda_footprint, render_teda_symbol,
    FootprintRenderOptions, SymbolRenderOptions, LibPalette, SymbolTheme,
};

let fp = render_footprint_file(
    std::path::Path::new("R_0603.kicad_mod"),
    &FootprintRenderOptions { width: 800, height: 800, palette: LibPalette::Kelvin },
)?;
fp.save(std::path::Path::new("R_0603.png"))?;

let sym = render_symbol_file(
    std::path::Path::new("Device.kicad_sym"),
    &SymbolRenderOptions { symbol: Some("R".into()), theme: SymbolTheme::KelvinDark, ..Default::default() },
)?;
```

- `LibPalette`: `Kicad` (padrão), `Kelvin`, `Porcelain`, `KicadClassic`
  (aceita `"classic"`, `"kicad-classic"` e `"kicadclassic"` em `parse`).
- `SymbolTheme`: `Kicad` (padrão), `KelvinDark` (`"kelvin"`), `KelvinLight`
  (`"kelvin-light"`).
- `render_teda_footprint` / `render_teda_symbol`: extraem o blob de `source/`
  para um diretório temporário (removido por `Drop`), aceitam `name` como
  caminho/nome/stem/nome do item/`Lib:Item` e emitem aviso ao escolher a
  primeira biblioteca quando há várias.
- Erros em `LibRenderError` (`Io`, `Parse`, `NotFound`, `Render`, `Gpu`,
  `InvalidArgument`), com `Display`/`Error`.
- Dimensões válidas: `16..=8192`; `unit >= 0` (`0` = todas); `body_style >= 1`
  (`1` = normal, `2` = De Morgan).

## CLI

```sh
techne-lib-render footprint <arquivo.kicad_mod|projeto.teda> -o saida.png \
  [--width N --height N --palette kicad|kelvin|porcelain|classic] \
  [--name <caminho/nome no .teda>] [--json]

techne-lib-render symbol <arquivo.kicad_sym|projeto.teda> -o saida.png \
  [--width N --height N] [--symbol NOME] [--unit N] [--body-style N] \
  [--theme kicad|kelvin|kelvin-light] [--name <arquivo no .teda>] [--json]
```

Saída `--json` é o metadado (`FootprintMeta`/`SymbolMeta`) em JSON; o modo
humano imprime resumo com dimensões, primitivas, paleta/tema, backend, tempo e
sha256 curto do PNG. Códigos de saída: `0` sucesso, `1` erro de
leitura/parse/renderização, `2` uso inválido.

## Limitações

- Requer GPU wgpu (Metal/DX12/Vulkan); sem adaptador devolve `Gpu`.
- Cada chamada cria um `Headless` novo (~120–180 ms por render no corpus
  OpenPE em Metal).
- Um símbolo por render; derivados via `extends` são achatados por
  `SymbolLib::flatten`.
- `.teda` cobre apenas blobs preservados em `source/` (`.kicad_mod` /
  `.kicad_sym`), não documentos JSON tipados de biblioteca.
- `--name` no `.teda` usa correspondência heurística (caminho, arquivo, stem,
  item ou `Lib:Item`), sem consultar `fp-lib-table`/`sym-lib-table`.
- Determinismo dos bytes vale para o mesmo ambiente/adaptador GPU.

## Validação OpenPE

Teste ignorado que percorre todo o corpus (defina `OPENPE_EXAMPLES` ou use o
caminho local padrão):

```sh
OPENPE_EXAMPLES=/caminho/openpe/examples \
  cargo test -p techne_eda_library --test openpe -- --ignored --nocapture
```

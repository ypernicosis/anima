# Presets do kit `cinematic-city-blender`

Os arquivos `harbour/shot.json`, `harbour/look.json`, `village/shot.json`,
`village/look.json` e `camera.json` são cópias **sem alterações** do repositório
[0xGoldTooth/cinematic-city-blender](https://github.com/0xGoldTooth/cinematic-city-blender)
(`examples/harbour`, `examples/village` e `source/matchmove/camera.json`),
distribuído sob a Licença MIT.

Eles servem de presets reais de câmera, sol, céu, névoa e grau para testar a
compatibilidade do `.tcena` com o formato do kit e para inspirar cenas novas.
O `cinematica` lê esse par diretamente com `Project::from_kit` / `Project::apply_kit`
e grava de volta com `Project::save_kit`; as chaves que o kit usa e o `Shot`/`Look`
não modelam (`modules`, `moving_collections`, `solve`, `ridge_far`,
`ridge_height`) são preservadas em `meta["kit"]`.

Créditos e licença do projeto de origem:

```text
MIT License

Copyright (c) 2026 the Cinematic City Blender contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

Os geradores `pessoas` e `veiculos` em `src/city.rs` são ports simplificados e
originais em Rust, apenas inspirados na estrutura e paleta dos módulos
`source/assets/people.py` / `vehicles.py` e `source/lib/mats/people.py` /
`vehicles.py` do mesmo repositório; nenhum código Python é copiado nem executado.

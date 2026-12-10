# Plugins — VST3 e Audio Unit (com o FL Studio no caminho)

![a aba plugins, com o cartão do FL Studio e o render de .flp](screenshots/audio-fl-render.png)

O audio studio passou a ter uma cadeia de inserts por faixa. A engine
hospeda **VST3** (macOS, Windows e Linux) e **Audio Unit v2** (macOS),
que são os formatos usados pelos plugins modernos do FL Studio — e o
próprio FL Studio aparece como um plugin AU nesta máquina. Como os
plugins nativos Fruity não são VST/AU, o caminho compatível com eles é
**renderizar o projeto `.flp` no próprio FL Studio** e trazer o WAV para
a sessão; a aba plugins faz isso sem sair do techne.

## O que o FL Studio é, e o que ele não é

- **FL Studio** em si está instalado em `/Library/Audio/Plug-Ins/Components/FL Studio.component`
  e é um **Audio Unit (instrumento)**. Ele aparece na varredura como
  `FL Studio · Image-Line · au · instrument`.
- **FL Studio VSTi** também existe em `/Library/Audio/Plug-Ins/VST/FL Studio VSTi.vst`,
  mas é VST2. VST2 é um SDK descontinuado e não é carregado por esta engine;
  no macOS, a versão AU cobre o mesmo aplicativo.
- Os **plugins nativos Fruity** (Fruity Limiter, Gross Beat, FLEX, Sytrus,
  Harmor, etc.) **não são VST/AU**. Eles são módulos internos do FL Studio
  e não têm uma ABI pública que outro host possa carregar. O navegador
  mostra quantos foram encontrados e explica isso; não finge que consegue
  abri-los. Para usá-los, o caminho é o **render do projeto `.flp`** (aba
  plugins → *renderizar projeto FL*), que roda o motor do FL e devolve o
  WAV; também é possível renderizar stems no próprio FL e importar a pasta.
- Plugins **VST3/AU de terceiros** (o que normalmente se instala no FL)
  são hospedados de verdade, com áudio, parâmetros, bypass, estado e
  render no mix/stems.
- Uma faixa pode ter um **instrumento** (AU/VST3i), inclusive o FL Studio
  AU, e receber **notas MIDI** importadas de um `.mid`. O render envia
  note-on/note-off sample-accurate para o instrumento e depois passa o
  resultado pelos inserts.
- O **editor nativo** de Audio Units que expõem uma `CocoaUI` é embutido
  numa janela separada do techne. Plugins sem view (por exemplo o
  `AUMIDISynth`) respondem “não expõe editor nativo”. O FL Studio AU é um
  caso à parte: o wrapper `Symbiosis` entrega só um placeholder branco com
  o logo fora do Logic/GarageBand (o binário trata esses dois hosts por
  nome), então o botão de editor é bloqueado com uma mensagem e o projeto
  FL deve ser configurado no próprio FL antes do render.

## Onde ficam

O `PluginRef` é serializado dentro de cada `Track` do `.taudio`:

```json
{
  "name": "AUDynamicsProcessor",
  "vendor": "Apple",
  "format": "au",
  "unique_id": "aufx:dcmp:appl",
  "path": "",
  "category": "effect",
  "bypass": false,
  "params": [{ "id": 0, "value": -12.0 }],
  "state": [ ... ]
}
```

- `params` são valores nativos do plugin (não normalizados 0..1).
- `state` é o blob opaco de `PluginCore::save_state`; serve para plugins
  com presets internos que não se reconstroem só pelos parâmetros.
- A cadeia é processada **antes** do fader/pan da faixa, como inserts de
  DAW. O fader/pan continua depois, e o master no fim.

## Como usar

1. Abra uma sessão e vá em **plugins**.
2. A varredura lista Audio Units e VST3 instalados; `filtrar` procura por
   nome/fabricante.
3. Para um efeito: selecione a faixa e clique **adicionar como insert**.
   Para um instrumento (FL Studio AU, DLSMusicDevice, um VST3i): clique
   **usar como instrumento** e depois **importar MIDI** no cartão do
   instrumento.
4. **parâmetros** abre os controles do plugin; **estado** captura o preset
   opaco para o `.taudio`; **bypass** desliga o insert sem removê-lo.
5. Tocar ou exportar refaz o mix com a cadeia e com as notas MIDI. Os stems
   saem processados.

## Renderizar um projeto FL (plugins nativos)

O FL Studio aceita um projeto `.flp` pela linha de comando e renderiza sem
abrir a interface:

```sh
open -a "FL Studio 20" --args -R -Ewav -O"/pasta/de/saida" "/caminho/projeto.flp"
```

O `-R` renderiza, `-Ewav` escolhe WAV e `-O` aponta a pasta de saída; o
`.flp` fica onde está, então samples com caminho relativo continuam
resolvendo. Na aba plugins, **renderizar projeto FL (.flp)**:

1. pede o `.flp`;
2. cria uma pasta de saída temporária dentro do cofre
   (`.obsidian/techne/fl-render/`) e limpa o conteúdo anterior;
3. roda o FL em background com `-O` apontando para essa pasta, espera o
   WAV estabilizar e o copia para `Áudio/FL Studio/` no cofre;
4. apaga a pasta temporária e importa o WAV como faixa da sessão, já no
   arranjo.

Isso vale para qualquer gerador/efeito nativo: o FL renderiza com o motor
dele e o techne recebe áudio pronto. O FL precisa estar fechado; se já
estiver aberto, o botão avisa em vez de disparar outro processo. O tempo
limite é de 15 minutos.

Evidência nesta máquina: o demo `Sacco - FlashyWaves.flp` (ZGameEditor
Visualizer) gerou um WAV de **7,73 s, 44,1 kHz, estéreo, pico 0,9757**,
importado automaticamente como faixa `Sacco - FlashyWaves`. O projeto de
diagnóstico `FL Keys.flp` também renderiza, mas é silencioso (o pattern
não está no playlist), o que mostra que o caminho respeita o arranjo do
projeto.

## Varrer de novo

O catálogo fica em `.obsidian/techne/plugins.json` e é carregado na próxima
sessão. O botão de recarregar no cabeçalho da lista força uma nova varredura.
A varredura roda numa thread separada; carregar/ativar um plugin para ler
parâmetros também.

## Verificação

`core/examples/plugin_probe.rs`:

- varre as AU e VST3 do sistema;
- encontra o FL Studio como AU;
- pega um efeito real do sistema (`AUDynamicsProcessor`, `AULowPass`,
  `AUReverb2`…), ativa em 48 kHz/512 e processa um seno de 440 Hz;
- imprime RMS antes/depois, erros e alguns parâmetros.

```sh
cargo run -p techne_core --example plugin_probe
```

Saída nesta máquina (macOS, 8 dez. 2026):

```
AU: 37 · VST3: 0 · total: 37
FL Studio: 120 plugins Fruity nativos detectados (não são VST/AU)
  FL Studio plugin: FL Studio · Image-Line · au · instrument

processando com AUDelay (au, effect)
plugins processados: ["AUDelay"]
erros: []
RMS antes 0.14142 · depois 0.10000 · pico depois 0.14142
parâmetros: 4
  Dry/Wet Mix = 50.000
  Delay Time = 1.000
  Feedback = 50.000
  Lowpass Cutoff Frequency = 15000.000
```

Isso prova três coisas: a varredura encontra o FL Studio como AU, os plugins
nativos Fruity são reconhecidos (120) e um efeito AU real processou áudio de
verdade pela mesma `process_chain` que o render usa.

Um insert dentro de uma sessão (clip WAV de 2 s + `AUDelay`) também foi
medido; o mix seco e o mix com o insert são diferentes:

```
efeito: AUDelay · au · effect
dry: pico 0.20000 rms 0.14142 · wet: pico 0.28279 rms 0.15809
amostras diferentes: 191952 · maior delta: 0.082888 · plugins: 1 · erros: []
OK: o insert AU alterou o mix da sessão.
```

E uma faixa de instrumento com notas MIDI gerou áudio através de um AU
instrument (`AUMIDISynth`):

```
instrumento: AUMIDISynth · au · instrument
plugins processados: 1
erros: []
mix: 96000 frames · pico 0.32377 · RMS 0.16560
OK: as notas MIDI chegaram ao instrumento e geraram áudio.
```

Os três comandos são:

```sh
cargo run -p techne_core --example plugin_probe
cargo run -p techne_core --example session_plugin_probe
cargo run -p techne_core --example instrument_probe
```

A UI do estúdio (aba plugins, instrumento e arranjo) também typechecka com o
binário:

```sh
cargo check --bin techne --no-default-features --features audio
# Finished `dev` profile ... (exit 0)
```

O FL Studio AU também recebe as notas (`--fl`), mas com o projeto interno
vazio ele devolve silêncio; o teste mostra `pico 0.00000` e explica que o
projeto do FL precisa ter um gerador. O editor nativo desse AU até abre,
mas o wrapper `Symbiosis` só desenha o placeholder/logo fora do
Logic/GarageBand (a árvore é `SymbiosisView` + `MVCustomControl` 137×41;
o binário tem caminhos específicos para `com.apple.logic.pro`,
`com.apple.logic.express` e `com.apple.garageband`). Por isso o botão de
editor é bloqueado para ele; a configuração é feita no próprio FL.

Já o render nativo devolve áudio de verdade. Rodando o botão da aba
plugins com `Sacco - FlashyWaves.flp`:

```
FL Studio renderizando em background…
Render do FL pronto: .../Áudio/FL Studio/Sacco - FlashyWaves.wav
faixa importada: Sacco - FlashyWaves
WAV: 340893 frames · 7,73 s · pico 0,9757
```

O caminho de render também foi exercitado direto pela linha de comando
com `FL Keys.flp` e com o demo do Sytrus; os WAVs foram medidos com
`ffprobe`/`wave` antes de entrar na sessão.

`cargo test -p techne_core daw::` passa com **19 testes**, incluindo os dois testes novos do host de plugins.

## Limites

- Sem VST2 (o FL Studio VSTi é VST2; use o AU no macOS).
- Instrumentos recebem notas de um `.mid` importado, mas ainda não há piano
  roll para desenhar/editar notas na tela.
- O FL Studio AU é um instrumento: as notas vão para ele, mas ele só produz
  som se o projeto interno do FL tiver um instrumento/canal configurado;
  fora do Logic/GarageBand o editor mostra só o placeholder do wrapper.
  Para os plugins nativos, use o render do `.flp`.
- O editor nativo é embutido para Audio Units que expõem `CocoaUI`; o
  `AUMIDISynth` não expõe view e o FL Studio AU mostra apenas o placeholder
  do wrapper, então ambos ficam sem editor; os parâmetros continuam
  editáveis na janela do techne.
- Sem isolamento de processo: um plugin que derruba o processo derruba o
  app (a varredura VST3 pode carregar código de terceiros).
- O processamento é offline, no render do mix; não há cadeia de tempo real
  por bloco com automação.
- Latência/tail dos plugins não é compensada; o retorno de reverb pode ser
  cortado no fim da sessão.

# ateliet mobile

O ateliet no bolso: o mesmo vault Markdown, no Android, sincronizando com o Mac
pela rede local — sem conta, sem nuvem, sem passar por servidor nenhum.

```
ateliet mobile  ──HTTP──▶  vaultd (Mac)  ──▶  ~/Documents/drive/ocean
     │
     └── cofre local em filesDir/vault
```

## o que tem

- **app nativo** (`ai.anima.ateliet`), minSdk 26, target 34. Interface em
  WebView com a linguagem do ateliet (papel, tinta, azul) desenhada para o
  toque; o que precisa do sistema passa pela ponte `Ateliet`.
- **cofre local** de Markdown em `filesDir/vault`, com lista, busca no texto,
  editor, leitura renderizada (títulos, listas, tarefas, callouts, tabelas,
  código, wikilinks), criar, renomear e apagar.
- **sync de três vias** com o `vaultd`: só um lado mudou → transfere; os dois
  mudaram → guarda a versão do celular como `(conflito do celular)` e traz a do
  Mac; um lado apagou e o outro não mudou → apaga do outro.
- **botão atualizar**: pergunta ao `vaultd` qual é a versão publicada, baixa o
  APK e abre o instalador do Android (content:// via `ApkProvider`, sem
  FileProvider do AndroidX).

## o sync em detalhe

O `vaultd` (em `vaultd/`) é um binário Rust sem dependências de runtime:

```sh
vaultd --vault ~/Documents/drive/ocean --port 7788 --token um-segredo
```

Rotas, todas com `X-Token` ou `Authorization: Bearer`:

| rota | o que faz |
| --- | --- |
| `GET /health` | `{ok, vault, files}` |
| `GET /manifest` | `{files:[{path,size,mtime,sha256}]}` |
| `GET /file?path=` | bytes do arquivo |
| `PUT /file?path=` | grava o corpo |
| `DELETE /file?path=` | apaga |
| `GET /app/version.json` | versões publicadas dos APKs |
| `GET /app/apk?name=` | o APK |

O manifesto ignora `.git`, `.trash`, `node_modules`, `.DS_Store` e o próprio
`.ateliet-sync.json`. O hash é cacheado por (caminho, tamanho, mtime), então um
vault grande não é relido inteiro a cada sync. Caminhos com `..` ou absolutos
são recusados (400).

### conflitos, sem perder nada

Se o mesmo arquivo mudou dos dois lados, o celular:

1. copia a versão local para `nome (conflito do celular).md`;
2. baixa a versão do Mac para o nome original;
3. no sync seguinte, o arquivo de conflito sobe para o Mac.

As duas versões sobrevivem nos dois lados. O estado do último sync fica em
`.ateliet-sync.json` (nunca sincronizado, nunca commitado).

## build

Sem Gradle: `aapt2` → `javac` → `d8` → `zipalign` → `apksigner`.

Requisitos: JDK 17 e Android SDK com `platforms/android-34` e
`build-tools/34.0.0`.

```sh
./build.sh                                  # dist/ateliet.apk (0.1.0, código 1)
./build.sh --version-code 2 --version-name 0.2.0
```

O caminho do JDK e do SDK pode vir de `JAVA_HOME` e `ANDROID_SDK_ROOT`.

## publicando uma atualização

No Mac:

```sh
# no repo anima: ../anima/mobile/publish.sh  (gera os dois APKs + version.json)
vaultd --vault ~/Documents/drive/ocean --port 7788 --token segredo \
       --apps <pasta com ateliet.apk, anima.apk e version.json>
```

No app: menu → **atualizar o app**. Ele compara `versionCode` e, se houver
versão nova, baixa e abre o instalador.

## teste

O teste de ponta a ponta usa **o mesmo `Sync.java` que vai no APK**, contra o
`vaultd` de verdade:

```sh
JAVA_HOME=/opt/homebrew/opt/openjdk@17
$JAVA_HOME/bin/javac -encoding UTF-8 -d /tmp/synctest \
  app/src/ai/anima/ateliet/{Json,Vault,Sync}.java test/SyncTest.java
$JAVA_HOME/bin/java -cp /tmp/synctest SyncTest \
  "$PWD/vaultd/target/release/vaultd" 7792 segredo
```

Cobre: primeira cópia, mudança vinda do Mac, conflito nos dois lados, remoção
e o sync estável (que não faz nada).

## evidência (moto g9 power, android 16)

| | |
| --- | --- |
| ![a lista, com as notas que vieram do Mac](docs/evidencia/android-ateliet-lista.png) | ![a nota aberta no editor](docs/evidencia/android-ateliet-nota.png) |
| ![a leitura renderizada](docs/evidencia/android-ateliet-leitura.png) | ![o sync com o vaultd](docs/evidencia/android-sync.png) |

- **sync de ida**: 5 baixadas · 1 enviada · 1.101 ms — e as notas do `ocean`
  abriram no celular;
- **sync de volta**: 0 baixadas · 1 enviada — o arquivo
  `Notas/Nota do celular.md`, escrito no celular, apareceu no vault do Mac;
- **atualizar**: o app leu o `version.json` do `vaultd`, mostrou "versão 0.2.0
  disponível (a sua é 0.1.0)", baixou o APK e o Android instalou
  (`versionCode=2`, `versionName=0.2.0`) — [diálogo](docs/evidencia/android-atualizar.png).

O teste de sync (12 verificações: primeira cópia, mudança vinda do Mac,
conflito, remoção e estado estável) roda com o mesmo `Sync.java` do APK.

## limites conhecidos

- **HTTP sem TLS na rede local.** O token protege o acesso, mas quem estiver na
  mesma rede vê o tráfego. Para fora de casa, use uma VPN ou um túnel TLS.
- **Sync manual**, um vault por vez; sem sync em segundo plano.
- **Sem plugins da comunidade** e sem a leitura de EPUB/PDF do desktop.
- O instalador do Android pede a permissão "instalar apps desconhecidos" na
  primeira atualização.

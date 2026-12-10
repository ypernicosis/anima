# anima mobile

A porta da suíte no Android: escolhe o modo, guarda o endereço do Mac e atualiza
o próprio APK pelo `vaultd`.

```
anima (launcher)
  ├── ateliet   →  ai.anima.ateliet   (as notas e o vault)
  └── techne    →  em breve (os cinco estúdios ainda são desktop)
```

## o que tem

- **lançador nativo** (`ai.anima.launcher`), minSdk 26, target 34, na linguagem
  da marca: papel, tinta e o azul `#9BD3EA`.
- **ateliêt** abre o app instalado (`ai.anima.ateliet`); se não estiver
  instalado, avisa em vez de falhar.
- **techne** aparece apagado, com o aviso de que ainda não tem versão Android.
- **atualizar** pergunta ao `vaultd` qual é a versão publicada do launcher,
  baixa o APK e abre o instalador.
- **configurar** guarda endereço, porta e token do Mac para a atualização.

## evidência

![a anima no moto g9 power](docs/evidencia/android-anima.png)

No aparelho: `anima` abre, mostra os dois modos e o rodapé com **atualizar** e
**configurar**; tocar em **ateliet** abre `ai.anima.ateliet` levando junto o
endereço do Mac (host, porta e token) que estiver configurado no launcher.

## build

```sh
./build.sh                                   # dist/anima.apk
./build.sh --version-code 2 --version-name 0.2.0
```

Sem Gradle: `aapt2` → `javac` → `d8` → `zipalign` → `apksigner`. Requer JDK 17
e Android SDK (platform 34, build-tools 34.0.0).

## publicar os dois apps

O `publish.sh` compila o ateliet e o launcher e junta o `version.json` que o
`vaultd` serve:

```sh
./publish.sh --version-code 2 --version-name 0.2.0
vaultd --vault ~/Documents/drive/ocean --port 7788 --token segredo --apps "$PWD/dist"
```

Ele funciona no monorepo (`anima/ateliet`) e com os repositórios lado a lado.

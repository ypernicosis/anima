# 14 — lei de postel (robustez)

> prescrição do vídeo: **previna erros de forma proativa**. em uma linha: seja liberal no que aceita (quando o sentido continua claro), conservador no que
> envia. origem em jon postel (RFC 761, 1980), traduzida para UI por yablonski (*laws of ux*, cap. 5). auditoria de 2026-12-20 sobre `crates/anima`, `ateliet/`
> e `techne/`; nada aqui foi medido em teste com usuários ainda.
>
> **nota (24/12/2026):** as referências a `studios/dev/game.rs` e `game/*`
> abaixo são da auditoria original; esse fluxo 2D foi removido e substituído
> pelo workspace Jogo 3D (`studios/dev/jogo3d.rs`) da Engine 3D. O princípio de
> Postel continua valendo para o código atual.

## 1. o que é

**definição.** o sistema aceita entradas imperfeitas quando o sentido não é ambíguo, traduz para a forma que ele exige e emite sempre essa forma — única,
previsível, igual toda vez. "prevenir erros de forma proativa" é o lado visível: a interface absorve a variação (espaços, aspas, `~`, barra final, caixa,
acento, vírgula decimal, colagem) em vez de devolver "inválido".

**origem.** jon postel, RFC 761 (jan/1980, TCP), §2.10: «TCP implementations should follow a general principle of robustness: be conservative in what you do, be
liberal in what you accept from others». a RFC 1122 §1.2.2 repete a regra para hosts. jon yablonski (*laws of ux*, 2ª ed., 2024, cap. 5) traduz para design: ser
flexível com o que a pessoa oferece, antecipar variação, definir limites e dar retorno claro.

**mecanismo em UI.** três tempos, num lugar só (a borda do sistema):
1. *entrada*: normalizar sem perda de sentido — trim, desaspas, `~`, barra final, NFC, caixa, acento, extensão, vírgula decimal;
2. *validação*: decidir pelo significado, não pela grafia — o caminho existe? é pasta ou arquivo? o número é finito? o JSON é objeto?;
3. *saída*: gravar, mostrar e passar adiante só a forma canônica — caminho absoluto canonicalizado, `#rrggbb` minúsculo, decimal com ponto, JSON pretty e
   escrito atomicamente (tmp + rename).

**o limite (RFC 9413, IAB 2023).** tolerar não é adivinhar. se o sentido é ambíguo ou a entrada é inválida, não há correção silenciosa: erro visível com o valor
recebido e o esperado. assinatura de atualização, schema, limites e dados sensíveis continuam estritos — ali a rigidez é a regra.

## 2. números e critérios práticos

| classe | aceitar | emitir | nunca aceitar em silêncio |
|---|---|---|---|
| caminho | trim; aspas simples/duplas em volta; `\ ` de arrastar no terminal; `~` e `~/…`; barra final; relativo (resolvido contra o cwd); symlink | absoluto canonicalizado (`/Users/…/notas`) | inexistente; vazio; NUL/controle; relativo gravado como veio |
| texto/busca | trim; NFC; colapso de espaços internos; busca com caixa e acento dobrados | texto aparado; consulta normalizada | consulta que só acha com a grafia exata |
| número | trim; `,` ou `.` como decimal; `1:30`, `1:02:03` (tempo); `1.234,56` (milhar + decimal) | ponto decimal; finito; dentro da faixa | `NaN`/`inf`; `"abc"` virando `0,0`; lixo ignorado |
| flag/atalho | `--flag valor` e `--flag=valor`; caixa e acento dobrados; aliases (`notas`=`ateliet`) | id canônico (`ateliet`, `techne`, `dark`, `cinema`) | valor fora da lista que cai no padrão sem aviso |
| extensão | comparação com caixa dobrada (`.MD` = `.md`) | extensão minúscula | `.GD` rejeitado como "sem extensão conhecida" |
| colagem/drop | quebras de linha, espaços, aspas em volta, `file://` | caminho limpo, visível antes de aplicar | colar e o campo guardar aspas literais |

**exemplos que devem passar:** `~/notas`, `"~/notas"`, `'/Users/a/Meu Vault/'`, `/Users/a/Meu\ Vault`, `./notas/`, `--vault=~/notas`, `--theme Light`, `--studio
" CINEMA "`, `12,5`, `1:02:03`, `"  joao  "` achando `João`, `capa.MD`, `#8A5CF5`.

**o que nunca passa em silêncio:** `config.json` ou `dev.json` que não faz parse (não sobrescrever; preservar cópia e avisar); um campo com caixa errada que
derruba o arquivo inteiro; caminho inexistente com mensagem genérica; número que não parseia e vira zero; flag desconhecida ou estúdio inválido ignorado; JSON
corrompido reescrito como `{}`.

**como medir:** (a) tabela de casos por parser — entrada suja → saída canônica, com 1 teste por linha da tabela; (b) taxa de fallback silencioso em
config/JSON/CLI = 0; (c) idempotência: `norm(norm(x)) == norm(x)`; (d) toda mensagem de erro nomeia o valor recebido (entre aspas) e o esperado, no mesmo quadro
(toast/linha), sem perder o que a pessoa digitou; (e) nenhum arquivo de config é sobrescrito depois de falha de parse (teste por bytes).

## 3. regras de aplicação (egui desktop)

1. **normalizar na borda, não a cada tecla:** ao perder foco, no Enter ou no clique de ação; o campo passa a mostrar o valor canônico (caminho expandido, cor em
   minúsculas), e o foco vai para o primeiro campo com erro.
2. **um normalizador por tipo, compartilhado:** caminho, número, enum e busca vivem em `anima-core` (ou `*_core`) e são chamados pelo CLI, pelo config e pela
   UI. proibido `PathBuf::from(arg)` cru, `parse::<f64>().unwrap_or(0.0)` e `match` de enum duplicado em dois arquivos.
3. **erro é estado visível, não `return` mudo:** mostrar o valor recebido, o esperado e a ação ("a pasta X não existe; escolher…"); nunca fechar diálogo nem
   cair no padrão sem dizer.
4. **colagem e arrastar são entrada de primeira classe:** limpar aspas, `\ `, `~`, quebra de linha e `file://`; mostrar o destino resolvido antes de gravar.
5. **busca perdona sempre:** `trim` + caixa + dobra de acento num helper único; a consulta normaliza, o texto exibido não.
6. **emitir canônico:** caminho absoluto, `#rrggbb` minúsculo, decimal com ponto, enum em minúsculas; config/estado com escrita atômica e chaves desconhecidas
   preservadas.
7. **rígido onde é contrato:** assinatura, schema de manifesto, limites de faixa e caminho relativo dentro do cofre/projeto (rejeitar `..` e absoluto).

## 4. como o anima, o ateliet e o techne estão hoje

1. **`--vault`/`--file` crus (sem `~`, aspas, trim nem `--flag=valor`).** `crates/anima/src/main.rs:106-107` faz `let path = PathBuf::from(v); if
   !path.is_dir()`; `main.rs:117-126` idem para `--file`. o `--help` sugere `--vault ~/notas` (`main.rs:298`), que só funciona sem aspas; `"~/notas"`, `"
   /Users/a/notas "` e `--vault=~/notas` (cai em `other`, `main.rs:148-150`) falham. `history_cli` tem cópia própria sem canonicalizar (`main.rs:353-358`).
2. **`--open` é liberal, `--theme` não.** `Mode::parse` faz `s.trim().to_ascii_lowercase()` e aceita `notas`/`notes`/`estudios`
   (`crates/anima-core/src/lib.rs:90-96`); `--theme` casa `"dark" | "escuro"` exato (`main.rs:90-97`) — `--theme Light` sai 2. lado a lado, o mesmo CLI tem duas
   réguas.
3. **`--studio` inválido é aceito calado.** `main.rs:75-83` guarda o valor cru e repassa `--studio={s}`; `techne/src/main.rs:128-135` casa a lista exata e cai
   em `_ => None` — `--studio CINEMA` ou `" cinema"` abre o techne sem o estúdio pedido, sem aviso. `Kind::from_id` (`techne/src/studios/mod.rs:82-92`)
   repete a lista com match exato, sem trim nem caixa.
4. **config corrompida é engolida e depois sobrescrita.** `Config::load` faz `Self::load_from(&Self::path()).unwrap_or_default()`
   (`crates/anima-core/src/lib.rs:548`); o erro nunca chega à tela e o próximo `cfg.save()` (`crates/anima/src/main.rs:245`) regrava o default por cima. a
   proteção de versão futura ("atualize a anima antes", `lib.rs:504-508`) cai no mesmo buraco. o teste `list_sobrevive_a_config_corrompida`
   (`crates/anima/tests/cli.rs:609-631`) só cobre `--list`, que não grava.
5. **um campo com caixa errada derruba a config inteira.** `theme` só aceita `"dark"`/`"light"` (`lib.rs:364-370`) e o todo é lido com `serde_json::from_value`
   (`lib.rs:573-574`): `"theme": "Dark"` num arquivo editado à mão invalida também `last_vault` e `recent_files`.
6. **igualdade de caminho é byte a byte.** `Config::remember` deduplica com `self.vaults.retain(|v| v.path != path)` (`lib.rs:610`); `last_file_for` compara
   `f.vault.as_deref() == vault` (`lib.rs:652`). `/vault` e `/vault/` (ou symlink) viram entradas distintas e quebram `--continue`; `legacy_vault` devolve o
   caminho cru (`lib.rs:682-686`).
7. **`ateliet.json` corrompido vira `{ "vaults": {} }` e é regravado.** `techne/src/config.rs:14` e `ateliet/src/config.rs:14` fazem `.unwrap_or_else(|| json!({
   "vaults": {} }))`; `remember_vault` grava por cima com `fs::write` direto (`techne/src/config.rs:42`, `ateliet/src/config.rs:30`) — sem tmp+rename e sem
   backup. `known_vaults` deduplica por `PathBuf` exato (`techne/src/config.rs:80`, `ateliet/src/config.rs:68`).
8. **`parse_hex` pode panicar com `accentColor` não-ASCII.** `techne/src/config.rs:212` e `ateliet/src/config.rs:233` fatiam `&h[i..i + 2]` só checando `h.len()
   == 6` depois de `trim_start_matches('#')`: `"aééa"` tem 6 bytes, não tem fronteira de char em 2, e o load de `appearance.json` (`techne/src/config.rs:165`,
   `ateliet/src/config.rs:186`) panica em vez de cair no azul padrão. `techne_core::moodboard::parse_hex` (`techne/core/src/moodboard.rs:285-288`) valida
   `is_ascii_hexdigit` e é seguro; nenhum dos dois aceita `#fff` nem `#rrggbbaa`.
9. **JSON inválido em `dev.json` e em `.anima/*.json`.** `techne/src/studios/dev.rs:542-545` faz `read_to_string(...).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()` e `save()` (`dev.rs:674-698`) reescreve `Cfg` por cima: pasta, comando e modo somem. no vault, `VaultConfig::read` devolve `Value::Null`
   (`techne/src/config.rs:95`, `ateliet/src/config.rs:109`) e `merge` troca o arquivo corrompido por `{}` (`techne/src/config.rs:101-103`,
   `ateliet/src/config.rs:117-119`), apagando as chaves que não conhece.
10. **`TECHNE_DEV_TAB=Código` é ignorado.** `apply_legacy_tab` usa `t.trim().to_ascii_lowercase()` (`techne/src/studios/dev.rs:636`), então `"Código"` vira
    `"código"` e não casa com `"codigo"` (`dev.rs:654`); `Mode::from_key` já usava `.replace('ó', "o")` (`dev.rs:111`), o que torna o braço `"código"` morto
    (`dev.rs:113`).
11. **`new_file` do dev deixa escapar do projeto e cala o erro.** `techne/src/studios/dev.rs:1212-1216` trims e rejeita vazio/`".."` com `return` mudo, mas
    `self.base(root).join(&name)` com nome começando em `/` resulta no caminho absoluto (`/tmp/x`), fora da pasta; aspas ou `\ ` colados viram nome literal.
    `open_file` (`dev.rs:1149`) tem o mesmo join com `rel` vindo de `TECHNE_DEV_OPEN` (`dev.rs:620-621`).
12. **extensão só é dobrada em parte do código.** `techne/src/studios/cinema.rs:210-215` decide por `rel.ends_with(".tcinema")` / `".ecproj"` sensível a caixa,
    enquanto `probe` no mesmo arquivo faz `let low = rel.to_lowercase()` (`cinema.rs:1960-1970`); `techne/src/studios/dev/game.rs:427` acusa `Main.GD` de
    "script sem extensão conhecida". o caminho de nota acerta: `to_lowercase().ends_with(".md")` (`ateliet/src/app.rs:2482`).
13. **busca sem trim/acento em vários campos.** `techne/src/sc/cast_ui.rs:65-66` usa só `self.query.to_lowercase()`; `techne/src/images_ui/moodboard.rs:946-947`
    e `techne/src/sc/enredo_more.rs:1524` fazem trim + caixa, mas não dobram acento — `" ana "` e `"joao"` não acham `João`. o bom padrão já existe em
    `techne/src/studios/dev/board_lib.rs:655-660` (`fold(query.trim())`) e em `techne/core/src/tracker/model.rs:517-519` (`normalize`, NFD sem diacríticos).
14. **caminho colado na UI contradiz o destino.** `techne/src/studios/download.rs:152-164` salva o campo `folder` cru a cada tecla e rotula `~/Filmes` como "no
    cofre" porque `is_absolute()` é falso — mas `fetch::resolve_dir` (`techne/core/src/fetch.rs:104-125`) expande `~` e `~/…`; o rótulo diz uma coisa e a linha
    de destino outra. o campo de URL só recebe trim no botão "colar" (`download.rs:141-145`); digitado, vai cru e é validado depois (`fetch.rs:53-54`).
15. **número: há bons exemplos, e eles não são a regra.** `ateliet/src/video_tools.rs:40-53` (trim, vírgula, `1:30`, finito; gêmeo em
    `techne/src/video_tools.rs:41`) e `ateliet/src/tracker_ui/editor.rs:541-548, 557-563` fazem certo; `parse_date` aceita três formatos
    (`techne/core/src/tracker/model.rs:637-648`). já `techne/src/studios/dev/game/debug.rs:1242-1259` aceita só ponto (erro honesto, mas rejeita `1,5`) e
    `ATELIET_WINDOW` (`ateliet/src/main.rs:82-85`, gêmeo em `techne/src/main.rs:97-100`) só entende `x` minúsculo e ponto: `1280X820` cai no tamanho padrão sem
    aviso.
16. **`update.rs` emite log não copiável.** `Step::line()` só põe aspas quando `arg.contains(' ')` (`crates/anima-core/src/update.rs:119-123`); um caminho com
    `'`, `"` ou `$` sai ambíguo no log (a execução usa `Command`, linhas 399-401, então é só emissão). `plan` e `suite_root` exigem os nomes exatos
    `ateliet`/`techne` (`update.rs:72-89`).

## 5. mudanças propostas

1. **`crates/anima-core/src/input.rs` (novo, exportado por `lib.rs`).** `split_input(raw, cwd, home) -> PathBuf` puro: trim, tira um par de aspas externas,
   troca `\ ` por espaço, expande `~`/`~/`, junta com `cwd` se relativo. `normalize_vault_input(raw, cwd, home) -> Result<PathBuf, InputError>`: usa
   `split_input`, exige `is_dir`, canonicaliza; erros distintos `Vazio`, `NaoExiste`, `NaoEPasta`. `normalize_file_input` idem com `is_file` (`NaoEArquivo`
   para pasta). `parse_theme_input(&str) -> Result<Theme, InputError>` (trim + caixa + `dark|escuro|light|claro`). testes de tabela em `input.rs`.
2. **`crates/anima/src/main.rs`.** trocar os `PathBuf::from(v)` de `--vault` (`101-116`), `--file` (`117-131`), `--verify-update` (`136-147`) e `history_cli`
   (`348-360`) pelos normalizadores; `--theme` por `parse_theme_input`; aceitar `--flag=valor` para todas as flags no laço de `59-153`; validar `--studio`
   contra a lista única do techne (exit 2 listando os valores); usar `Config::load_checked()` e mostrar o aviso (stderr/toast) antes de qualquer `save()`.
3. **`crates/anima-core/src/lib.rs`.** `Config::load_checked() -> (Config, Option<String>)` guardando o erro de `load_from`; se o arquivo existir e não for
   legível/migrável, copiá-lo para `config.json.bak` antes de gravar. `Config::remember` canonicaliza o caminho antes de comparar/gravar (e `last_file_for`
   compara canonicalizado); `migrate_config` aceita `theme` em qualquer caixa/alias e campo inválido vira default **com aviso**, sem descartar o resto do
   documento. testes: `"theme":"Dark"` preserva `last_vault`; versão 9 não é sobrescrita por `--open`.
4. **`techne/src/config.rs` e `ateliet/src/config.rs`.** apagar o `parse_hex` local e usar `*_core::moodboard::parse_hex` estendido para `#rgb`, `#rrggbb` e
   `#rrggbbaa` (ignora alfa), com teste para `"aééa"`, `"ááá"`, `"#FFF"`, `" #8A5CF5 "`. `load_app_config` devolve `Result`; `remember_vault` copia o arquivo
   ilegível para `.bak` antes de gravar e usa tmp+rename; `known_vaults` canonicaliza antes de deduplicar.
5. **`techne/src/studios/dev.rs`.** `new_file`: rejeitar `RootDir`/`Prefix`/`ParentDir` (via `Path::components()`, e não `contains("..")`), normalizar `\`→`/`, escrever o
   motivo em `self.status` em vez de `return`; `open_file` resolve `rel` relativo à base; `apply_legacy_tab` usa o mesmo `fold` de `from_key`; `Cfg` corrompido
   vira `.bak` + status.
6. **`techne/src/studios/mod.rs` + `techne/src/main.rs`.** uma só `Kind::parse(&str)` (trim + caixa + dobra de acento, mesmos aliases) usada por `from_id`, por
   `--studio=` e por `TECHNE_STUDIO_KIND`; valor inválido = exit 2 com a lista.
7. **extensões, busca e download.** `techne/src/studios/cinema.rs:210` usa `low.ends_with(...)` como `probe`; `techne/src/studios/dev/game.rs:427` dobra caixa;
   helper `search_match(query, text)` (trim + caixa + acento) em `techne/src/kit.rs` e `ateliet/src/kit.rs`, aplicado em `cast_ui.rs:65-66`,
   `moodboard.rs:946-947`, `enredo_more.rs:1524`; `download.rs:164` considera `~/` como "no computador" e normaliza o campo no `lost_focus`; `update.rs:116-126`
   põe aspas sempre que o arg tiver espaço, aspa, `$`, `` ` `` ou `\`.

## 6. prova sugerida

- **unitários de `input`:** `~/notas` e `"~/notas"` → `<home>/notas`; `/Users/a/Meu\ Vault/` → `/Users/a/Meu Vault`; `./notas` → `<cwd>/notas`; `""` → `Vazio`;
  arquivo passado a `normalize_vault_input` → `NaoEPasta`; `parse_theme_input(" Light ")` → `Theme::Light`; `parse_hex("aééa")` → `None` sem panic;
  `parse_hex("#8A5CF5")` → `[0x8a,0x5c,0xf5]`; `"12,5"` e `"1:30"` → `12.5`/`90.0`; `search_match("  joao  ", "João")` → `true`.
- **cli (`crates/anima/tests/cli.rs`):** `--vault` com aspas, `~` e barra final abre o mesmo vault e grava o caminho canonicalizado; `--vault=…` funciona;
  `--theme Light` sai 0; `--studio CINEMA` sai 2 com a lista; config corrompida + `--open` com modo falso não altera os bytes do `config.json` e cria
  `config.json.bak`; o mesmo para versão 9.
- **config/json:** `Config::load_from` com `"theme":"Dark"` mantém vault e recentes; `dev.json` corrompido não é reescrito sem aviso; `VaultConfig` corrompido
  preserva as chaves originais; `remember_vault` com JSON inválido mantém `.bak`.
- **critério de aceite:** zero fallback silencioso em config/JSON/CLI; toda mensagem de erro contém o valor recebido entre aspas e o esperado; rodar `cargo test
  -p anima-core input`, `cargo test -p anima --test cli`, `cargo test -p techne config` e `cargo test -p ateliet config`.
- **manual (1 min):** copiar uma pasta com "Copiar como nome do caminho" no Finder (vem entre aspas) e colar no campo de pasta do download e no `anima --vault`;
  digitar `1,5` num campo numérico; buscar `joao` sem acento.

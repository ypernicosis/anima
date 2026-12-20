# 13 — lei de tesler (conservação da complexidade)

> lei 13 do vídeo "20 leis de ux para o claude melhorar suas interfaces";
> prescrição: **use padrões sensatos**. auditoria de 2026-12-20 sobre
> `crates/anima`, `ateliet/` e `techne/`; números = metas propostas, não medições.

## 1. o que é

**definição.** toda tarefa carrega um núcleo de complexidade que não some: só
muda de lado — o usuário paga (decora, escolhe, repete) ou o sistema paga
(código, padrões, detecção, estado guardado). **o sistema deve absorver o que
puder**; sobra para a pessoa só o que exige intenção dela.

**origem.** larry tesler (1945–2020), cientista da computação e designer de
interação (xerox parc, depois apple). em meados dos anos 1980, entre o parc e
o macapp (1983–85, na apple), formulou a "lei da conservação da complexidade"
para defender padrões de interface em bibliotecas compartilhadas; ficou
conhecida pela entrevista a **dan saffer** em *designing for interaction*
(2006, p. 56; 2.ª ed. 2010, p. 136). também é chamada "waterbed theory".

> "se um milhão de usuários gasta um minuto por dia com complexidade que um
> engenheiro teria eliminado numa semana tornando o software um pouco mais
> complexo, você está penalizando o usuário para facilitar o trabalho do
> engenheiro." — tesler a saffer (tradução livre; em laws of ux)

**mecanismo.** a complexidade mora em três lugares: usuário, produto
(designer/desenvolvedor) ou plataforma/padrão. "padrão sensato" é o nome
prático da escolha de tesler: em vez de perguntar, o sistema deriva do
contexto (último cofre, último arquivo, formato, estado anterior) e acerta na
maioria dos casos; o que não dá para derivar é decisão da pessoa, perguntada
uma vez, na hora certa. **limite:** o padrão precisa ser visível, reversível em
um passo e nunca decidir o irreversível (apagar, sobrescrever, enviar).

## 2. números e critérios práticos

régua da casa (proposta; mede-se antes e depois):

| grandeza | o que conta | meta |
|---|---|---|
| dob — decisões obrigatórias no caminho feliz | campos/perguntas entre abrir o app e estar lendo/editando o conteúdo continuado | 0 campos; ≤ 1 tecla (`↵`) |
| drs — dados repetidos entre sessões | cofre, modo, arquivo, estúdio, obra ou workspace pedidos sem o contexto mudar | 0 |
| ad — acerto do default | aberturas em que o palpite é aceito sem troca ÷ total | ≥ 9 em 10 (≤ 7 = default errado) |
| dd — desvio do default | passos para trocar o palpite | 1 (chip "escolher…", `1–5`, `n`) |
| tpq — trabalho perdido em queda | segundos de edição/estado perdidos sem `on_exit` | 0 em notas (~1 s de autosave); 0 em estúdio; modelo: rascunho de recuperação |
| ena — escritas de estado sem tmp+rename | gravações diretas de json de estado/Config | 0 |

**padrões sensatos que poupam decisões** (com o que a suíte já faz):
- *caminho canônico* — `--vault`/`--file` canonicalizam (`crates/anima/src/main.rs:111-113`,
  `127-128`); os modos também (`ateliet/src/main.rs:57`; `techne/src/main.rs:68`).
- *migração automática* — config v1 → v2 com backup `config.json.v1.bak` e gravação
  atômica (`crates/anima-core/src/lib.rs:493-526`, `562-585`).
- *formato/tipo detectado* — modo pelo arquivo (`lib.rs:663-668`; `main.rs:189-194`),
  estúdio pela extensão no hub (`techne/src/studios/home.rs:81-100`), cofre subindo
  até `.obsidian` (`ateliet/src/main.rs:64-70`).
- *output atômico* — config (`lib.rs:591-603`), workspace do dock
  (`techne/src/studios/dock.rs:917-927`), notas (`ateliet/src/vault.rs:200-203`).
- *retomada de estado* — sessão de abas/painéis (`ateliet/src/app.rs:430-503`;
  `techne/src/app.rs:428-469`), último arquivo por (modo, cofre)
  (`lib.rs:626-660`), último toque do hub (`techne/src/studios/mod.rs:131-153`).
- *atalho de continuação* — `1`/`2`/`↵` no lançador (`main.rs:1601`, `1681-1707`),
  `↵`/`c`/`1–5`/`n` no hub (`home.rs:213-222`, `714-753`), `--continue`
  (`main.rs:196-218`).

**quando a pessoa decide de verdade:** intenção nova (criar obra — tipo já vem
`Book`, `mod.rs:200-208`; trocar de cofre; enviar para obra — já pré-seleciona a
obra aberta ou a primeira, `home.rs:1174-1178`), ambiguidade real (`--file` +
`--continue` é erro claro, `main.rs:182-185`) e ação destrutiva (apagar,
sobrescrever, descartar modelo sujo). alerta: perguntar o que o sistema já sabe.

**como medir.** no caminho feliz (abrir o app → estar no conteúdo certo), contar:
(1) campos/perguntas obrigatórios, (2) teclas/cliques, (3) dados repetidos em duas
sessões, (4) aberturas em que o default foi aceito sem troca; e `kill -9` no meio
do uso. inventário: `decisão | quem saberia | onde está a resposta | veredito`.

## 3. regras de aplicação (egui desktop)

1. **default do contexto, não fixo.** último cofre, modo, arquivo, estúdio e obra
   saem do disco/config; pergunta só sem histórico ou quando o palpite falha.
2. **palpite visível e desviável em 1 passo.** "continuar: nota.md" antes do
   `↵`; o cofre é um chip; o estúdio é `1–5`.
3. **retomar antes de perguntar.** sessão, estúdio, obra e workspace voltam como
   estavam; "novo" e "trocar" são explícitos.
4. **normalizar na borda.** encoding, caminho, versão de config e JSON corrompido:
   o sistema resolve ou explica sem jargão, nunca erro cru de `std::io`.
5. **gravar cedo e atomicamente.** tmp + rename em todo estado; autosave (~1 s)
   para rascunho; nada essencial depende de `on_exit`.
6. **uma fonte da verdade por estado.** espelhos derivam, não gravam; lançador e
   modos não guardam cada um o seu "último".
7. **atalho é a mesma porta do mouse** e nunca automatiza o irreversível: apagar,
   sobrescrever e enviar continuam com o usuário.

## 4. como o anima/ateliet/techne estão hoje

| # | onde | o que há | veredito |
|---|---|---|---|
| a1 | `crates/anima-core/src/lib.rs:473-487`; `crates/anima/src/main.rs:805`, `186-195` | tema escuro, `stay_open=false` ("the launcher is a door", `lib.rs:451-454`), modo inicial `last_mode` senão ateliet; arquivo sem `--open` usa `mode_for_file` → `last_mode` → ateliet | ok |
| a2 | `lib.rs:545-555`, `673-702` | sem `last_vault`, adota o `last` de `ateliet/ateliet.json` ou `techne/techne.json` (`676-677`); sem config, o primeiro subfolder de `Documents` com `.obsidian` (`693-701`) | ressalva: `techne/techne.json` nunca é escrito (`techne/src/config.rs:9-11, 36-42` grava em `ateliet/ateliet.json`); não lê `obsidian.json` como `ateliet/src/config.rs:38-56` |
| a3 | `techne/src/config.rs:19-29`, `45-47`; `ateliet/src/config.rs:17-35` | a guarda `scratch` ignora cofres em `/tmp` etc. só no techne; ateliet e anima não têm | lacuna: harness/teste pode virar "último cofre" |
| a4 | `lib.rs:538-543`; `ateliet/src/config.rs:9-11`; `techne/src/config.rs:9-11`; `ateliet/src/app.rs:567`; `techne/src/app.rs:506` | três "últimos": `anima/config.json`, `ateliet.json` (compartilhado) e a sessão dentro do cofre | violação: `remember_file` só é chamado pelo lançador (`main.rs:243`, `902`); abrir nota dentro do app não atualiza o "continuar" do lançador, que fica velho ou ausente enquanto a sessão restaura abas |
| a5 | `main.rs:101-131`, `182-195`, `887-894`, `1376-1384` | `--vault` canonicaliza e lembra; `--file` canonicaliza, exige arquivo e escolhe o modo; `--file` + `--continue` é erro claro; o cartão mostra "continuar: …" e `abrir ↵` continua | ok |
| a6 | `lib.rs:649-660`; `main.rs:200-209` | `continue_file` testa `is_file()` só na entrada mais nova do par (modo, cofre); se ela sumiu, sai com código 2 | lacuna: ignora arquivos anteriores ainda existentes; `docs/ATUALIZACOES.md` §3 trata como intencional |
| a7 | `ateliet/src/main.rs:64-70`; `techne/src/main.rs:75-81`; `main.rs:226`, `243` | o modo resolve o cofre do arquivo subindo até `.obsidian`, mas o lançador grava `remember_file` com o próprio `last_vault` e não o troca no `--file` | risco: arquivo de outro cofre entra no par errado |
| a8 | `main.rs:75-84`, `220-237`; `techne/src/main.rs:126-138` | `--studio cinema` sem `--open` é erro; o valor não é validado; techne cai no hub em silêncio para nome desconhecido | lacuna |
| a9 | `lib.rs:493-526`, `529-535`, `562-585`, `591-603` | `migrate_config` pura e idempotente; v1→v2 com backup sem sobrescrever e gravação atômica | ok |
| a10 | `lib.rs:547-551`; `main.rs:245`, `923-927` | `Config::load` faz `load_from(...).unwrap_or_default()`: config de versão futura ou JSON quebrado vira default sem aviso, e o próximo save regrava por cima | risco: `docs/ATUALIZACOES.md:92` diz "sem mexer no arquivo" — só vale até o primeiro save |
| a11 | `ateliet/src/app.rs:680-686`; `techne/src/app.rs:629-635`; `ateliet/src/config.rs:180-185`; `techne/src/config.rs:159-164` | nota não-UTF-8 falha com erro cru de io; `appearance.json` com `"theme": "system"` ou ausente vira claro fixo ("follow the system later") | lacuna |
| a12 | `techne/src/studios/mod.rs:243`, `142-153`; `techne/src/app.rs:2186-2188`; `techne/src/studios/home.rs:170-204`, `615-640`, `714-753` | `Studio::new` nasce `Home` e `enter_studio()` sempre abre o hub; o hub sabe o que continuar (faixa + `↵`/`c`; sem histórico, obra mais nova ou arquivo por mtime) | ok, com ressalva: 1 decisão por sessão mesmo quando o último estúdio era cinema |
| a13 | `techne/src/app.rs:534-535`, `2268-2275` | `App::open` começa com `self.studio = None`; só o caminho do dock salva antes; paleta/drop/atalhos chamam `open` (ex.: `1648`, `1808-1811`, `2483`) | violação: cinema/audio/dev/visual/dock/recent podem perder o que mudou desde a última saída |
| a14 | `ateliet/src/app.rs:2280-2293`; `techne/src/app.rs:2043-2051`, `2145-2147`; `techne/src/studios/model.rs:260-262` | notas têm autosave de 900 ms e escrita atômica; estado dos estúdios só é salvo em `on_exit`, troca de cofre ou saída do estúdio; modelo "never auto-saved" e só ele segura o fechar (`app.rs:1943-1956`) | lacuna: queda custa o estado desde a última saída |
| a15 | `techne/src/studios/dock.rs:864-871`, `873-927`, `983-994`; `techne/src/studios/chrome.rs:236-250` | workspace por estúdio em `.obsidian/techne/workspaces/<estúdio>.json`, atômico, corrompido cai no padrão, `sync` salva o anterior sujo, menu com "layout padrão"/"todas em abas" | ok; ressalva: `default_for(kind)` dá o mesmo layout a todos os estúdios |
| a16 | `techne/core/src/techne.rs:264-270`; `techne/src/studios/mod.rs:174-189`; `crates/anima-core/src/history.rs:120-129`; `ateliet/src/app.rs:588`; `techne/src/app.rs:512`; `ateliet/src/config.rs:30`, `129`; `techne/src/config.rs:42`, `113` | `Works::save`, `Recent::save`, histórico, sessão, `remember_vault` e `VaultConfig::merge` usam `fs::write` direto | lacuna: contrato de durabilidade desigual |
| a17 | `techne/src/studios/home.rs:1137-1144`; `techne/core/src/techne.rs:274-277` | `↵` no diálogo "nova obra" exige título; o botão "criar obra" cria com título vazio e o core usa o nome do tipo | ok no resultado; ressalva: mouse e teclado divergem |

resumo: o caminho de abertura (lançador → modo → hub) já absorve bem (cofre
herdado, modo pelo arquivo, `continuar:`, atalhos, sessão); a complexidade sobra
onde o estado é **espelhado em três lugares** e **só existe até o próximo `on_exit`**.

## 5. mudanças propostas (executáveis nesta rodada)

| # | arquivo / função | mudança | efeito |
|---|---|---|---|
| m1 | `crates/anima-core/src/lib.rs` (`last_file_for`/`continue_file`, `649-660`); `crates/anima/src/main.rs` (`--continue`, `196-218`) | devolver o primeiro arquivo do par (modo, cofre) que ainda existe, percorrendo `recent_files`; erro só se nenhum existir; ajustar teste (`lib.rs:956-998`) e `docs/ATUALIZACOES.md` §3 | arquivo apagado não custa mais decisão manual |
| m2 | `lib.rs` (`Config::load`, `547-556`; novo `load_checked`); `main.rs` (`save_config`, `868-872`; `245`) | distinguir "sem arquivo" de "não entendi" (JSON inválido ou `version > CONFIG_VERSION`); no segundo caso abrir com config somente-leitura, toast explicando e nenhum save por cima | config futura ou corrompida nunca é destruída |
| m3 | `lib.rs` (novo `vault_of(path)`, regra de `ateliet/src/main.rs:64-74`); `main.rs` (`--file` `117-131`; `--studio` `75-84`, `220-237`) | derivar o cofre do arquivo e gravar `remember_file(f, mode, Some(&vault_of(f)))`; `--studio <nome>` implica `Mode::Techne` e valida `letter\|visual\|cinema\|audio\|dev` (erro com a lista, como `--open`) | acaba o par (modo, cofre) errado e o typo silencioso |
| m4 | `lib.rs` (`legacy_vault`, `673-702`); `ateliet/src/config.rs` (`remember_vault`, `17-31`) | ler o arquivo que o techne realmente grava e o `obsidian.json` (como `ateliet/src/config.rs:38-56`); aplicar a guarda `scratch` (`techne/src/config.rs:19-24`) também no anima e no ateliet | o primeiro cofre não é um temp de teste nem pior que o palpite do Obsidian |
| m5 | `techne/src/app.rs` (`enter_studio` `2186-2188`; `open` `534-535`; `open_vault` `418`); `techne/src/main.rs` (`126-139`) | (a) sem `--studio=`, `enter_studio` retoma `Recent::last()` (obra → Home com `work`; estúdio → `Kind`); (b) extrair `leave_studio()` que chama `st.save(&root)` antes de `self.studio = None`, usado em `open` e `open_vault` (como `2268-2281`, `2304-2306`); `--studio=` explícito continua vencendo | abrir no cinema de ontem sem tecla; abrir nota não descarta estúdio |
| m6 | `techne/src/app.rs` (`studio_ui`, `2289-2306`); `techne/src/studios/mod.rs` (`Recent::save`, `174-189`); `techne/core/src/techne.rs` (`Works::save`, `264-270`); `anima-core/src/history.rs` (`save`, `120-129`); `save_session` (`ateliet/src/app.rs:588`; `techne/src/app.rs:512`) | salvar o estúdio com debounce (~1 s) quando houver sujeira e gravar tudo com tmp+rename (helpers atômicos já existem: `techne_core::vault::write_atomic_bytes`, `ateliet_core::vault::write_atomic`); rascunho de recuperação do modelo em `.obsidian/techne/recovery/model.tmodel`, mantendo o `.tmodel` oficial só no salvar explícito | queda não custa mais que ~1 s de estado |
| m7 | `ateliet/src/app.rs:680-686`; `techne/src/app.rs:629-635`; `Appearance::load` (`ateliet/src/config.rs:180-185`; `techne/src/config.rs:159-164`) | decodificar bytes na borda (UTF-8 com/sem BOM, UTF-16 com BOM, fallback windows-1252; `Tab` guarda a codificação e converte para UTF-8 ao salvar, avisando no toast uma vez); resolver `theme: "system"` ou ausente com `ctx.system_theme()` do egui 0.38 (já há `ctx` em `open_vault`) | nota em latin-1 abre; tema do Obsidian é respeitado |

## 6. prova sugerida

- **anima-core (puro):** `continuar_pula_arquivo_apagado_e_pega_o_anterior` (3
  entradas, apaga a 1.ª, espera a 2.ª); `config_futura_nao_e_sobrescrita` (v9 +
  save → bytes idênticos); `vault_do_arquivo_sobe_ate_obsidian`;
  `legacy_vault_ignora_tmp_e_le_obsidian`; `studio_invalido_lista_os_cinco`.
- **techne / ateliet:** `retomar_abre_ultimo_estudio` (`touch_studio(Cinema)` →
  resume abre cinema); `abrir_nota_salva_o_estudio_antes` (dock sujo + `open()` →
  workspace gravado); `obras_e_recent_sao_atomicos`; `nota_latin1_abre_e_avisa`
  (`0xE9` → "é" + encoding marcado); `tema_system_segue_o_contexto` (dark segue
  `Some(Dark)`); modelo reaberto com rascunho de recuperação.
- **manual, no binário:** apagar o mais recente e rodar `anima --list` e `anima
  --continue` (mostra/abre o anterior, sem erro); rodar `anima --open ateliet
  --file /outro/cofre/nota.md` e conferir `--list` com o cofre certo; `kill -9`
  no techne após mexer no dock e reabrir; sair no cinema e reabrir `anima --open
  techne` (abre no cinema; se o hub ficar como casa, registrar a decisão).
- **contagem:** tabela do caminho feliz antes/depois (dob, drs, ad, dd, tpq,
  ena), checklist das seis categorias de padrão e screenshot em
  `docs/evidencia/tesler-*.png` para UI nova (toast de config somente-leitura).

**o que fica de fora (honesto).** as metas de dob/ad são propostas, não medidas;
manter o hub como tela inicial é decisão de produto defensável (custa 1 tecla,
`↵`); o modelo "never auto-saved" é deliberado e a proposta é um rascunho à
parte; unificar o "último cofre" entre os três apps (todos lendo
`anima/config.json`) é maior que esta rodada — m3/m4 resolvem os furos graves.

## fontes

- saffer, dan. *designing for interaction* (2006, p. 56; 2.ª ed. 2010, p. 136) — entrevista com larry tesler.
- yablonski, jon. "tesler's law". *laws of ux* — https://lawsofux.com/articles/2024/teslers-law/ (2.ª ed., o'reilly, 2024).
- "law of conservation of complexity". *wikipedia* — https://en.wikipedia.org/wiki/Law_of_conservation_of_complexity; código auditado neste repositório em 2026-12-20.

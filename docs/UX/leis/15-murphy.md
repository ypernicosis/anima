# 15 · lei de murphy

> prescrição do vídeo (conforme o dono): «torne os erros recuperáveis». em uma linha: o que pode dar errado dá — projete para a
> falha, com camadas que impedem, recuperam e só por último avisam. estudo da lei + auditoria do anima, ateliet e techne. data:
> 2026-12-20.

## o que é

- **definição.** lei de murphy é o princípio de que, se existe mais de uma forma de fazer algo e uma delas termina mal, alguém vai
  escolher essa. para ui, erros são normais — clique errado, enter repetido, arquivo somente-leitura, disco cheio, processo morto no
  meio — e a interface não pode depender de atenção, memória nem sorte.
- **origem.** em 1949, no projeto MX981 (base de edwards, então muroc, califórnia), o engenheiro edward a. murphy jr. lidou com
  sensores ligados ao contrário que zeraram a medição no trenó-foguete de john p. stapp. a frase («se há um jeito de fazer errado, ele
  vai fazer») virou coleção de «leis» com george nichols e foi popularizada por stapp em coletiva; as contas divergem em detalhes e a
  primeira menção publicada é de 1955. o que importa para design é o deslocamento que stapp deu à frase: não é fatalismo, é planejar
  assumindo o pior caso.
- **poka-yoke.** shigeo shingo formalizou a ideia no toyota production system a partir de 1961 (yamada electric, nagoya): em vez de
  pedir atenção, o processo impede o erro ou o mostra na hora. o primeiro dispositivo foi um prato para duas molas — mola sobrando no
  prato = mola esquecida no interruptor. shingo chamou de *baka-yoke* («à prova de idiota») até 1963, quando virou *poka-yoke* («à
  prova de erro involuntário»), porque culpar a pessoa não previne defeito. a distinção central: **erro é inevitável; defeito é erro
  que passou.** dois tipos: *prevenção* (um conector que só encaixa de um jeito) e *detecção* (o aviso imediato, o prato com a mola
  sobrando).
- **defesa em profundidade.** da engenharia de segurança: camadas independentes, para que uma falha não derrube o sistema. o modelo
  do queijo suíço (james reason) é a mesma imagem — cada camada tem furos, o acidente acontece quando eles se alinham. numa ui, as
  camadas são: impedir a ação impossível; lixeira e undo; confirmação nomeada; autosave; escrita atômica; backup; mensagem com saída.
- **mecanismo.** ordene por custo de recuperação: **prevenção > recuperação > mensagem**. prevenção age na causa e não depende de
  ninguém; recuperação (undo, lixeira, backup) age depois, mas não depende de leitura nem de pressa; mensagem (confirmação, aviso) é a
  camada mais fraca — depende de o usuário ler e agir sob pressão, e diálogo repetido vira enter reflexo. por isso confirmação sozinha
  nunca basta.

## números e critérios práticos

- **meta mínima:** toda ação irreversível com pelo menos **2 barreiras independentes** (ex.: lixeira + confirmação com nome; ou undo
  + autosave).
- **confirmação:** nome do objeto no título/corpo (nunca «este item»), quantidade, consequência e destino («vai para a lixeira», «os
  arquivos ficam»); botão com verbo e objeto; foco inicial em cancelar; **enter não confirma exclusão**; nada de dois «sim» em
  sequência.
- **undo:** pelo menos 1 passo para toda ação que muda dados sem confirmação; alvo usual de 20–50 passos; lixeira para arquivos.
  «descartar» num diálogo de saída descarta a edição em memória, nunca apaga o arquivo do disco. undo que falha ao gravar precisa
  dizer que não desfez.
- **nunca perder trabalho:** autosave ≤ 1–2 s após a última edição; escrita atômica = temporário no mesmo diretório + `fsync` +
  `rename`; se a escrita falha, o estado continua «sujo» e a ui mostra; guardar cópia da versão anterior; sessão, config e documento
  **novo nunca salvo** têm a mesma proteção que o já salvo.
- **erro com causa + saída:** toda mensagem responde três coisas: qual objeto (caminho/nome), qual causa (o erro do sistema), qual
  saída de um clique (tentar de novo, salvar como, abrir a pasta, copiar log, desfazer). toast de 4 s não serve para erro que bloqueia
  a tarefa.
- **dependência externa:** git, cargo, assinatura, lixeira do sistema, app externo, rede — falha é cenário normal. mantenha o estado
  anterior ou diga exatamente até onde foi e como refazer. atualização parcial não é sucesso nem fracasso mudo: é um estado a mostrar
  com saída («tentar de novo», «reverter»).
- **como medir:** inventário de ações destrutivas/irreversíveis com colunas (ação, `arquivo:linha`, confirmação?, undo?, backup?,
  saída?); percentual com guarda; contagem de escritas de dados do usuário com erro engolido (`let _ =` em `write*`); testes de falha
  injetada (somente-leitura, disco cheio, processo morto no meio do save, fechar janela com documento novo). metas: 100% das
  irreversíveis com ≥ 2 barreiras; 0 escrita de dado do usuário sem checagem.

## regras de aplicação (egui desktop)

1. **funil único para ação irreversível:** ou vai para a lixeira/undo, ou abre confirmação que nomeia o objeto e o destino. nunca um
   clique só.
2. **escrita de dado do usuário é sempre atômica e checada:** proibido `let _ =` em `write`, `write_atomic`, `save`, `persist`;
   em falha, manter o buffer sujo e mostrar causa + saída.
3. **porta de saída única:** fechar janela, trocar de estúdio, trocar de cofre e «arquivo novo» passam pela mesma pergunta
   salvar/descartar/cancelar — para todo estúdio e inclusive para documento nunca salvo.
4. **erro bloqueante fica na tela:** diálogo ou faixa persistente com causa e botão de saída; toast só para o que não impede
   continuar.
5. **atualização parcial mostra o que já mudou:** se o passo N falha, dizer quais passos concluíram, qual falhou e oferecer nova
   tentativa ou reversão.
6. **entrada repetida não destrói:** o enter que confirma um diálogo não pode disparar a ação de novo; atalho destrutivo não vale
   dentro de campo de texto.
7. **o que não tem undo tem snapshot:** estados pequenos (tracker, listas de obra) ganham cópia em disco ou em memória com limite
   explícito.
8. **teste a falha, não só o caminho feliz:** cada guarda nova nasce com um teste de disco somente-leitura ou erro injetado.

## como o anima, o ateliet e o techne estão hoje

o que já está certo: arquivo único excluído por diálogo que nomeia o item e manda para a lixeira
(`ateliet/src/panels.rs:783`); undo no tracker; `Ask`/`ExitAsk` com salvar/descartar/cancelar;
escrita atômica na maioria das notas (`ateliet/src/vault.rs:201-206` →
`ateliet/core/src/vault.rs:52-69`); o model tem `write_atomic` com `sync_all`
(`techne/src/studios/dev.rs:229-249`) e um diálogo de saída que segura o usuário quando o save falha
(`techne/src/studios/model.rs:469-491`). os furos estão onde a lei manda olhar:

1. **cinema: composição nova nunca salva não é protegida.** `new_comp` zera `rel` (`techne/src/studios/cinema.rs:733-735`) e
   `unsaved()` exige `rel.is_some()` (`cinema.rs:518-520`); fechar a janela (`cinema.rs:6778`) e sair para techne/notas
   (`cinema.rs:6789-6792`) só perguntam se `unsaved()`. a composição nova editada some sem diálogo. «nova composição» também troca a
   atual por outra sem perguntar (`cinema.rs:4109`, `4521-4522`), embora `create` já saiba derivar o caminho (`cinema.rs:713`).
2. **cinema: autosave engole o erro.** `pub fn save` faz `let _ = self.save_document(root);` (`cinema.rs:367-375`). em troca de
   estúdio ou fechamento, falha de disco não vira mensagem nem segura a saída.
3. **dev: «salvar» no diálogo de saída ignora a falha e sai.** `AskChoice::Save` chama `st.dev.save_buffers(&root)` sem olhar o
   retorno (`techne/src/studios/dev.rs:5738-5741`), que é só a contagem de salvos (`dev.rs:733-747`); `Dev::save` engole os erros com
   `let _ = write_atomic(...)` (`dev.rs:692-720`); e a saída acontece de qualquer jeito (`dev.rs:5743-5756`).
4. **ateliet: excluir e renomear abortam em silêncio.** `delete` salva a aba e, se continuar suja, faz `return`
   (`ateliet/src/app.rs:1767-1771`); `rename` chama `save_all()` e retorna se houver aba suja (`app.rs:1615-1625`). o diálogo já
   fechou; o usuário não sabe por que nada aconteceu.
5. **exclusão em lote não nomeia o que sai e aceita enter.** `ConfirmDeleteMany` mostra só «Excluir N itens?»
   (`ateliet/src/panels.rs:635`) e «Os arquivos vão para a lixeira.» (`panels.rs:1673`); enter confirma (`panels.rs:1681`), diferente
   do arquivo único, que nomeia (`panels.rs:783`).
6. **sessão gravada de forma não atômica e com erro engolido nos dois apps.** `let _ = std::fs::write(path, ...)` em
   `ateliet/src/app.rs:588` e `techne/src/app.rs:512`.
7. **escrita atômica sem fsync nem versão anterior.** `file.persist(path)?` em `ateliet/core/src/vault.rs:52-69` e
   `techne/core/src/vault.rs:52-75` troca o arquivo por rename, mas não força os dados ao disco antes e não guarda cópia do que foi
   sobrescrito. `crates/anima-core/src/lib.rs:591-603` usa tmp de nome fixo (`json.tmp`) e devolve `e.to_string()` sem caminho nem
   saída.
8. **atualização da suíte: parcial, sem rollback e sem saída na ui.** `run_with` para no primeiro erro e devolve os passos que
   rodaram (`crates/anima-core/src/update.rs:265-293`); a assinatura é conferida antes (`update.rs:218-233`), o que é bom, mas
   `poll_update` só mostra o erro e «✗ interrompido» (`crates/anima/src/main.rs:1054-1069`) e o modal só oferece «fechar»
   (`main.rs:1169-1181`). se o `git pull` passou e o `build techne` falhou, nada diz o que mudou nem oferece tentar de novo ou
   reverter.
9. **techne home: ações de registro sem confirmação nem undo.** «excluir a obra» remove direto (`techne/src/studios/home.rs:991-993`,
   `1065-1070`) e só depois avisa que os arquivos ficam; «tirar» asset remove na hora (`home.rs:978-983`), sem desfazer.
10. **erros de save sem causa nem saída no techne.** `techne/src/app.rs:1166`, `1178`, `1186`, `1198` e `1211` mostram «Não foi
    possível salvar as alterações.» sem arquivo nem motivo; o caminho de nota em `app.rs:1228` faz melhor («Não foi possível salvar
    {caminho}: {e}»).
11. **tracker do ateliet: undo bom, mas o próprio undo engole a falha.** `let _ = vault.write(&snapshot.path, &snapshot.source)` em
    `ateliet/src/tracker_ui/mod.rs:410-415`; `save`/`save_project` mudam a memória antes de gravar (`mod.rs:391-406`, `515-531`),
    então com disco cheio a tela mostra marcado o que o arquivo não tem; o aviso é toast que some (`mod.rs:1424-1426`).
12. **model: o diálogo segura, mas o erro vira toast de 4 s.** `resolve_leave` mantém `pending_leave` quando o save falha
    (`model.rs:469-491`) e o diálogo nomeia o modelo (`techne/src/studios/visual.rs:293`), mas a falha sai como toast
    (`visual.rs:175-178`), não fixa ao lado do diálogo; e o guarda central de fechamento só olha `model.dirty`
    (`techne/src/app.rs:1946-1955`).

## mudanças propostas

1. `techne/src/studios/cinema.rs`: `unsaved()` vira `self.dirty && !self.discard`; `save_document` com `rel == None` deriva
   `Comp::rel(&self.comp.name)` como `create` faz (`cinema.rs:713`); `new_comp` com `self.dirty` pede confirmação nomeando a
   composição; `save` registra o erro em `st.toast`/`self.error` e mantém `dirty`.
2. `techne/src/studios/dev.rs`: `save_buffers` devolve `(salvos, Vec<(rel, erro)>)`; `AskChoice::Save` só sai com falhas vazias,
   senão mantém `exit_ask` e lista nomes e erros no diálogo; `save()` propaga o primeiro erro para `st.toast`/status.
3. `ateliet/core/src/vault.rs::write_atomic` e `techne/core/src/vault.rs::write_atomic`: `sync_all()` antes do `persist` e helper de
   backup da versão anterior (`.ateliet/backups/…`, com poda).
4. `ateliet/src/app.rs::save_session` e `techne/src/app.rs::save_session`: trocar `let _ = std::fs::write` por `write_atomic` com
   `if let Err(e)` → toast persistente; `crates/anima-core/src/lib.rs::save_to` usa tmp único (pid) + `sync_all`, erro com caminho e
   sugestão.
5. `ateliet/src/app.rs::delete`/`rename`/`open_vault`: se a aba continuar suja após `save_tab`, avisar «nada foi excluído: não
   consegui salvar <arquivo>: <erro>» em vez de retornar calado.
6. `ateliet/src/panels.rs::ask_dialog`: em `ConfirmDeleteMany`, listar até 8 nomes + «e mais N» e não aceitar enter como
   confirmação (exigir clique no botão de perigo).
7. `crates/anima-core/src/update.rs::Report` + `crates/anima/src/main.rs` (`poll_update`, `update_modal`): `Report` ganha
   `done: Vec<String>` e `failed_step: Option<String>`; o modal mostra «concluído: git pull; falhou: build techne; nada foi
   revertido» e oferece «tentar de novo» e «copiar log».
8. `techne/src/studios/home.rs::work_ui`: «excluir a obra» abre confirmação nomeando `work.title` e dizendo que os arquivos ficam;
   «tirar» guarda o item removido e mostra «desfazer» (ou undo de 1 passo).
9. `ateliet/src/tracker_ui/mod.rs::undo` e `save`: no undo, checar o `vault.write` e devolver o snapshot à pilha se falhar; em
   `save`/`save_project`, falha mantém selo «não salvo» visível até o próximo save dar certo; persistir a pilha de undo em disco.
10. `techne/src/app.rs::save_tab`: os `save()` de sc devolvem `Option`; passar a devolver `Result<_, String>` para montar «não
    salvei <caminho>: <motivo>».

## prova sugerida

- **unidade:** `write_atomic` com diretório somente-leitura mantém o arquivo antigo, não deixa tmp órfão e nomeia o caminho no erro;
  `cinema::unsaved` é true após `new_comp` + `bump()` e `save_document` grava em `Filmes/<slug>.tcinema`; `dev::save_buffers` com
  arquivo somente-leitura devolve falha e `dev_ui` não sai; `update::run_with` com runner falso que falha no 2º passo devolve `done` e
  `failed_step` corretos.
- **roteiro manual (10 min):** (1) nota com `chmod 444` aberta e editada → excluir: não some calado, diz arquivo e motivo; (2) cinema
  → nova composição → editar → fechar janela: pergunta; (3) dev → editar buffer em arquivo somente-leitura → sair → «salvar»: não sai
  e lista o arquivo; (4) excluir 5 itens no ateliet: os nomes aparecem e enter não dispara a exclusão.
- **inventário antes/depois:**
  `rg -n "let _ = (std::fs::write|write_atomic|vault.write|self.save_document)" crates ateliet/src techne/src` com meta zero em dados
  do usuário; tabela de ações destrutivas com as colunas guarda/undo/backup/saída anexada à evidência.


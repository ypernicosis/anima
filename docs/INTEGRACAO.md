# integração — como as branches viram main

> o orquestrador é o único que integra. agente não faz merge nem push.

## pré-voo

```sh
cd "/Users/omena/Documents/Projeto Padrão/techne"
git worktree list
git status --short          # main limpa
git log --oneline -3
```

Cada branch precisa ter:

- commit com mensagem honesta;
- `cargo fmt --all` aplicado;
- `cargo check -p techne --features screenshot` verde;
- `cargo test -p techne --features screenshot` verde (ou escopo do estúdio);
- screenshot em `docs/evidencia/` (quando for UI).

## ordem

1. `agent/home` (mexe no hub e no cromo; é a base visual);
2. `agent/cinema` (não mexe em home/dev/visual);
3. `agent/visual`;
4. `agent/dev`;
5. marca (`main` direto, só brand/);
6. dedup do ateliet (repo separado).

Se houver conflito em `src/studios/mod.rs` ou `chrome.rs`, resolver a favor da
API mais estável e recompilar todos os estúdios.

## comando por branch

```sh
git checkout main
git merge --no-ff agent/cinema -m "integra cinema (a2)"
cargo fmt --all --check
cargo clippy -p techne --all-targets --features screenshot -- -D warnings
cargo test -p techne --features screenshot
```

Se falhar:

1. ler o erro inteiro;
2. `git diff main...agent/cinema -- <arquivo>` para achar a suposição;
3. corrigir na main (não na branch do agente) ou pedir follow-up ao agente;
4. rodar de novo; nunca commitar build quebrado.

## depois de integrar

- atualizar `anima/docs/PARIDADE.md` com o que foi provado;
- copiar as screenshots para `anima/docs/evidencia/` (ou referenciar as do techne);
- rodar o smoke test da anima;
- rodar o QA (a8);
- instalar `anima.app` e `anima-clean`;
- push.

## critério de pronto

```text
[ ] anima: cargo test --workspace verde
[ ] techne: cargo test -p techne --features screenshot verde
[ ] ateliet: cargo test verde
[ ] screenshots de cinema, visual, dev (3 modos), home
[ ] PARIDADE atualizado sem promessa sem prova
[ ] anima.app abre e lista os dois modos
[ ] anima-clean instalado com dry-run verde
```

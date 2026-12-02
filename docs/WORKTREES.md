# Worktrees do Ateliet

O app principal fica em `~/Developer/ateliet` (branch `main`), já em
eframe 0.38 + wgpu 30. O worktree `~/Developer/ateliet-wgpu` (branch
`wgpu/native`) guarda a mesma migração para experimentos sem arriscar o app
instalado; ele não é mais necessário para usar o 0.38.

```sh
# abrir um shell no app principal
scripts/ateliet-worktree.sh main
# abrir um shell na migração
scripts/ateliet-worktree.sh wgpu
```

Ou diretamente:

```sh
cd ~/Developer/ateliet        # main (eframe 0.38/wgpu + liquid-rust nativo)
cd ~/Developer/ateliet-wgpu   # wgpu/native (worktree de experimentos)
git -C ~/Developer/ateliet worktree list
```

A migração foi mesclada na `main` em `c945422`; `cargo test` passa (126
testes) e o vidro nativo wgpu foi instalado em `/Applications/Ateliet.app`.

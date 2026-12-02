# Worktrees do Ateliet

O app principal fica em `~/Developer/ateliet` (branch `main`). A migração para
eframe 0.38 + wgpu 30 fica em `~/Developer/ateliet-wgpu` (branch `wgpu/native`),
para não arriscar o app que funciona.

```sh
# abrir um shell no app principal
scripts/ateliet-worktree.sh main
# abrir um shell na migração
scripts/ateliet-worktree.sh wgpu
```

Ou diretamente:

```sh
cd ~/Developer/ateliet        # main (eframe 0.31/glow + liquid-rust)
cd ~/Developer/ateliet-wgpu   # wgpu/native (eframe 0.38/wgpu, em migração)
git -C ~/Developer/ateliet worktree list
```

Na migração, `cargo check` já passa; `cargo test`, o callback nativo do
liquid-rust e o teste visual ainda estão em andamento. Só mescle quando
`cargo test` passar e o app abrir com o vidro nativo.

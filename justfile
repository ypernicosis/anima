# atalhos de trabalho (precisa de `just`: brew install just)

run:
    cargo run -p anima

test:
    cargo test --workspace

check:
    cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings

shot:
    ANIMA_SCREENSHOT="$PWD/docs/evidencia/anima-escuro.png" cargo run -p anima

bundle:
    sh scripts/bundle-macos.sh

install:
    sh scripts/bundle-macos.sh --install

clean:
    cargo clean

//! Tipos leves do histórico unificado: `Feed`/`Probe` que cada pilha local
//! mantém para o host reconciliar sem hook em cada botão.

use std::sync::atomic::{AtomicU64, Ordering};

/// Quantos rótulos recentes cada `Feed` carrega para o host.
pub const FEED_LABELS: usize = 64;

static NEXT_EPOCH: AtomicU64 = AtomicU64::new(1);

fn fresh_epoch() -> u64 {
    NEXT_EPOCH.fetch_add(1, Ordering::Relaxed)
}

/// O contador que cada pilha local mantém para o host reconciliar sem hook
/// em cada botão: quantos passos foram empilhados/desfeitos/refeitos e os
/// últimos rótulos. `epoch` muda quando a pilha é zerada (documento novo).
#[derive(Clone, Debug)]
pub struct Feed {
    epoch: u64,
    pushes: u64,
    undone: u64,
    redone: u64,
    labels: Vec<String>,
}

impl Default for Feed {
    fn default() -> Feed {
        Feed::fresh()
    }
}

impl Feed {
    /// Um feed novo (época única) para um documento/pilha que nasce agora.
    pub fn fresh() -> Feed {
        Feed {
            epoch: fresh_epoch(),
            pushes: 0,
            undone: 0,
            redone: 0,
            labels: Vec::new(),
        }
    }

    /// Um passo novo foi empilhado (e o redo local foi limpo).
    pub fn push(&mut self, label: impl Into<String>) {
        self.pushes += 1;
        self.labels.push(label.into());
        if self.labels.len() > FEED_LABELS {
            self.labels.remove(0);
        }
    }

    /// A pilha local foi zerada (abrir documento novo, descartar, limpar).
    pub fn clear(&mut self) {
        self.epoch = fresh_epoch();
        self.pushes = 0;
        self.undone = 0;
        self.redone = 0;
        self.labels.clear();
    }

    /// Um desfazer local aconteceu (inclusive os roteados pelo host).
    pub fn note_undo(&mut self) {
        self.undone += 1;
    }

    /// Um refazer local aconteceu.
    pub fn note_redo(&mut self) {
        self.redone += 1;
    }

    pub fn probe(&self) -> Probe {
        Probe {
            epoch: self.epoch,
            pushes: self.pushes,
            undone: self.undone,
            redone: self.redone,
            labels: self.labels.clone(),
        }
    }
}

/// O que uma pilha local conta ao host.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    pub epoch: u64,
    pub pushes: u64,
    pub undone: u64,
    pub redone: u64,
    pub labels: Vec<String>,
}

impl Probe {
    pub fn from_parts(
        epoch: u64,
        pushes: u64,
        undone: u64,
        redone: u64,
        labels: &[String],
    ) -> Probe {
        let skip = labels.len().saturating_sub(FEED_LABELS);
        Probe {
            epoch,
            pushes,
            undone,
            redone,
            labels: labels[skip..].to_vec(),
        }
    }
}


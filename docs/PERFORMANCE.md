# performance — medido, não prometido

> máquina: MacBook M3, 8 GB, macOS. build release instalado em 2026-12-10.
> números de uma execução; o script `anima/scripts/bench.sh` reproduz.

## binários (release)

| app | tamanho |
| --- | ---: |
| anima | 9,3 MB |
| ateliet | 37 MB |
| techne | 68 MB |

O anima é um lançador: não carrega egui de notas nem motores de estúdio.

## cli da anima

```text
$ /usr/bin/time -p anima --list
real 0.00
user 0.00
sys  0.00
```

A descoberta de apps é `stat` de poucos caminhos; sem rede, sem índice.

## memória em repouso (RSS, logo após abrir)

| app | RSS |
| --- | ---: |
| anima (tela de escolha) | 89 MB |
| techne (hub, cofre de demonstração) | 378 MB |
| ateliet (nota aberta) | 370 MB |

A maior parte é o egui/wgpu, as fontes embutidas e o cofre. O anima não
compartilha processo com os motores de propósito: abrir o modo certo não paga
o custo do outro.

## metas

| métrica | meta | estado |
| --- | --- | --- |
| anima: clique → janela | < 300 ms | não medido com instrumentação; abertura subjetiva imediata |
| input → frame | 1 frame (60 Hz) | egui imediato; sem benchmark de frame ainda |
| anima RSS | < 150 MB | **89 MB** |
| techne/ateliet RSS | < 400 MB | **378/370 MB** (no limite) |
| build incremental | < 30 s | não medido após limpeza dos targets |

## o que ainda falta medir

- tempo até o primeiro frame com `ANIMA_SCREENSHOT`/Instruments;
- frame time do viewer do cinema e do viewport do visual em cena densa;
- abertura de um cofre de 10 GB;
- custo de salvar uma composição de 100 MB (com o save atômico novo).

## regra

Nenhum número deste documento é estimativa. Se não foi medido, está na lista
acima como não medido.

# Desempenho — medições reais

Só registramos o que foi medido. Cada linha diz onde e como.

## Linux, build de **debug** (não representa o instalador final)
Ambiente: Ubuntu 24.04 em container, Xvfb + Openbox, 2 players MPRIS de teste
(um tocando, um pausado), 1 cliente `socket.io-client` conectado, janela do
Ornidget **fechada (oculta na bandeja)**, 30 s de observação.

| Métrica | Resultado |
|---|---|
| CPU do processo `ornidget` | ≈ 0,17 % de um núcleo |
| Memória residente (RSS) | ≈ 166 MiB (inclui bibliotecas GTK/WebKit carregadas; build de debug) |
| Threads | 14 |
| Mensagens `state-update` enviadas ao overlay | 1 (apenas o estado inicial) em todo o período |

Observação: um primeiro teste revelou que players que não atualizam a posição
geravam `state-update` a cada leitura; isso foi corrigido (teste automatizado
`stale_position_from_the_player_does_not_flood`).

## Ainda não medido
- Build de **release** em Windows e Linux (CPU/memória com janela oculta).
- Execução prolongada (horas): crescimento de memória, handles e sockets.
- Muitos clientes simultâneos.
- Consumo do processo do WebView2/WebKit (separado do `ornidget`).

Como medir no Windows: abrir o Gerenciador de Tarefas → aba Detalhes, observar
`ornidget.exe` e os processos `msedgewebview2.exe` com a janela oculta, por pelo
menos 30 minutos tocando música.

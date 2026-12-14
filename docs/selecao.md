# Seleção de fontes

O Ornidget detecta **todas** as sessões de mídia ao mesmo tempo. O overlay mostra
apenas **uma**, escolhida assim:

## Modo manual
Só o aplicativo escolhido alimenta o overlay. Se ele não estiver aberto, o overlay
fica sem mídia: o Ornidget não troca de fonte por conta própria. (Clicar numa
"outra fonte" em Now Playing ativa o modo manual para aquele aplicativo;
"Voltar ao automático" desfaz.)

## Modo automático
1. Aplicativos **ignorados** nunca são considerados (lista vazia por padrão).
2. Uma sessão **tocando** vence uma pausada/parada.
3. Entre as que estão tocando, vence a de **maior prioridade** (ordem da lista em
   Sources; apps fora da lista ficam depois de todos os listados).
4. **Empate** (mesma prioridade, ou nenhuma lista): mantém a sessão atual. Se a atual
   não está no empate, usa a primeira na ordem do adaptador.
5. A sessão atual que para de tocar tem **3 segundos de tolerância** antes de a
   seleção migrar para outra que está tocando (trocas de faixa passam brevemente
   por "parado").
6. Sem nada tocando, mantém a sessão atual (pausada).
7. Se uma sessão de prioridade **maior** começa a tocar, a seleção volta a ela na hora.

O motivo da escolha aparece em Now Playing/Sources e em `/api/v1/status`
(`selection.reason`).

## Identificação dos aplicativos
- Windows: AppUserModelId (ex.: `Spotify.exe`, `Chrome`, `MSEdge`).
- Linux: nome MPRIS sem o sufixo de instância (`firefox.instance_1_77` → `firefox`).
Prioridades e exclusões usam esse identificador, não o nome exibido.

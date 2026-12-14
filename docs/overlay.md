# Ligando o overlay ao Ornidget

## Conexão
```javascript
import { io } from 'socket.io-client';
const socket = io('http://127.0.0.1:1997', { transports: ['websocket'], autoConnect: false });
socket.on('state-update', (state) => { /* contrato de /api/v1/playing */ });
socket.connect();
```
Também funciona `io('http://127.0.0.1:1997/api/v1/playing', …)` (builds 0.3.0-beta.2 ou
mais novas): o Socket.IO trata esse caminho como *namespace* e o Ornidget aceita os dois.
Nas builds anteriores só a URL base funciona (`Invalid namespace` no outro caso).

Prefira `127.0.0.1` a `localhost`: o Ornidget escuta só em IPv4 e alguns navegadores/OBS
tentam `::1` primeiro (funciona, mas com atraso).

## Se o overlay é aberto de um site (https://…)
- Cadastre o endereço em **Endpoint → Sites autorizados**; sem isso o servidor responde `403` (Origin).
- Chrome/Edge recentes podem pedir permissão para o site acessar a rede local. No OBS (Browser Source) isso não acontece.
- Overlays abertos como arquivo local ou em `localhost` não precisam de cadastro.

## Pontos de atenção no conector (script `universal`)
Testados contra o servidor real em `tests/overlay-harness/` (`universal.original.js` é o seu script; `universal.patched.js` é o corrigido; diferença completa no fim deste arquivo):

1. **Sem mídia a tela não limpava.** Com nada selecionado o Ornidget envia `track: null`; `UpdatePlayerData` devolve `null` e `handleStateUpdate` retornava sem fazer nada, então a música anterior ficava na tela. Correção: nesse caso chamar `onData(() => null)` (confirme que a sua interface aceita `null`; ela usa `current?.` na maior parte).
2. **A capa tardia nunca aparecia.** No Windows a miniatura costuma chegar *depois* do título; o Ornidget então reenvia o estado com a capa. Como a faixa é a mesma, `albumCover: isNewTrack ? data.albumCover : current.albumCover` mantinha o valor vazio. Correção: aceitar a capa do Ornidget enquanto `current.albumCover` estiver vazio.
3. **Barra de progresso.** O Ornidget **não** envia um evento por segundo; ele envia `progress` (segundos) quando algo muda (faixa, play/pause, salto, capa) e deixa o overlay avançar sozinho. Se o seu componente só mostra `duration.elapsed` sem animar localmente, a barra vai parar entre os eventos. Se for o caso, avance localmente no conector, por exemplo:

```javascript
// dentro de connect(), depois de criar o socket
let anchor = null;                       // { elapsed, total, at }
const timer = setInterval(() => {
  if (!anchor) return;
  const elapsed = Math.min(anchor.total || Infinity,
    anchor.elapsed + (performance.now() - anchor.at) / 1000);
  onData?.(cur => cur && cur.isPlaying
    ? { ...cur, duration: { elapsed, remaining: Math.max(0, anchor.total - elapsed), total: anchor.total } }
    : cur);
}, 1000);
// em handleStateUpdate, depois de calcular `data`:
anchor = data.isPlaying ? { elapsed: data.duration.elapsed, total: data.duration.total, at: performance.now() } : null;
// no cleanup: clearInterval(timer);
```
Use isto **só** se o componente não animar por conta própria; senão o tempo avança em dobro.

## Sobre `ResolveMetadata` / `GetAlbumCoverAnimated`
Essas chamadas acontecem no overlay, não no Ornidget. O Ornidget entrega somente o que a fonte
(Spotify, navegador…) informou. Se o overlay substitui título, artista ou capa por dados externos,
o que aparece na tela pode diferir do que o Ornidget mostra e do que `/api/v1/playing` retorna.

## Diferença entre o script original e o corrigido
    --- universal.original.js	2026-12-12 18:19:29.158384260 +0000
    +++ universal.patched.js	2026-12-12 18:21:10.198394385 +0000
    @@ -4,7 +4,7 @@
     
     const params = GetURLParams();
     
    -const host = params?.get('host') || 'localhost';
    +const host = params?.get('host') || '127.0.0.1';
     const port = params?.get('port') || 1997;
     
     const baseURL = `http://${host}:${port}`;
    @@ -72,7 +72,7 @@
     
     function GetData(debug = false) {
       try {
    -    const socket = io(`${baseURL}/api/v1/playing`, {
    +    const socket = io(baseURL, {
           transports: ['websocket'],
           autoConnect: false
         });
    @@ -109,8 +109,17 @@
       
         const handleStateUpdate = state => {
           const data = UpdatePlayerData(state);
    -  
    -      if (!data) return;
    +
    +      if (!data) {
    +        // O Ornidget envia `track: null` quando não há mídia selecionada (parou,
    +        // player fechado, fonte ignorada...). Sem isto, a música anterior ficaria na tela.
    +        if (state && !state.error && state.track == null) {
    +          activeTrackId = null;
    +          onData?.(() => null);
    +        }
    +
    +        return;
    +      }
       
           const trackChanged = data._id !== activeTrackId;
       
    @@ -127,7 +136,11 @@
       
             const next = {
               ...current, ...data,
    -          albumCover: isNewTrack ? data?.albumCover : current?.albumCover,
    +          // No Windows a miniatura costuma chegar DEPOIS do título: para a mesma faixa, aceita
    +          // a capa do Ornidget enquanto ainda não existe uma (preserva a capa resolvida
    +          // externamente, se já houver).
    +          albumCover: isNewTrack || !current?.albumCover
    +            ? data?.albumCover : current?.albumCover,
               albumAnimatedCover: isNewTrack
                 ? null : current?.albumAnimatedCover
             };

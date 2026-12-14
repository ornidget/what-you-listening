# API do Ornidget — v1

Base padrão: `http://127.0.0.1:1997` (Socket.IO na mesma URL e porta).

Somente leitura. JSON em UTF-8; datas em RFC 3339 UTC com milissegundos. Campos
que a fonte não informa vêm como `null`: nada é inventado nem buscado em
serviços externos.

| Rota | Uso |
|---|---|
| `GET /api/v1/playing` | **Overlay.** Mídia da fonte selecionada (contrato compatível com o overlay atual). |
| Socket.IO, evento `state-update` | Mesmo contrato de `/playing`, em tempo real. |
| `GET /api/v1/status` | Diagnóstico operacional completo. |
| `GET /api/v1/health` | O servidor está de pé? |
| `GET /covers/current` | Capa da fonte selecionada. |
| `GET /api/v1/state` | Estado normalizado complementar (inclui todas as sessões). |

## GET `/api/v1/playing`

```json
{
  "source": "spotify",
  "is_playing": true,
  "progress": 68.3,
  "track": {
    "id": "track-123",
    "name": "The Logical Song",
    "title": "The Logical Song",
    "artist": "Supertramp",
    "artists": ["Supertramp"],
    "duration": 251,
    "album": {
      "name": "Breakfast In America",
      "image": "http://127.0.0.1:1997/covers/current?v=7a92134661413678"
    }
  }
}
```

Sem mídia selecionada (nada tocando, fonte desconectada, fonte manual fechada
ou tudo ignorado):

```json
{ "source": null, "is_playing": false, "progress": 0, "track": null }
```

| Campo | Tipo | Observação |
|---|---|---|
| `source` | string ou null | Identificador do player (`spotify`, `chrome`, `firefox`…). |
| `is_playing` | boolean | Estado real da fonte. |
| `progress` | number | Posição em **segundos**, estimada no momento da resposta. |
| `track.id` | string ou null | Id original, quando a fonte fornece (MPRIS `mpris:trackid`). O Windows não fornece. |
| `track.name` / `track.title` | string ou null | Mesmo valor (compatibilidade). |
| `track.artist` | string ou null | Texto de artista **como a fonte informou**. Várias fontes MPRIS: unido com `, `. |
| `track.artists` | array ou null | Artistas individuais **só quando a fonte os separa** (MPRIS). No Windows (GSMTC) é `null`: o sistema entrega um único texto e dividi-lo quebraria nomes como "Tyler, The Creator". |
| `track.duration` | number ou null | Segundos. |
| `track.album.name` | string ou null | |
| `track.album.image` | string ou null | URL de `/covers/current` com `?v=` que muda a cada capa nova; `null` sem capa. |

Quando a fonte não informa duração, `progress` é `0` (alguns navegadores publicam posição sem duração).

## Socket.IO

Protocolo Socket.IO real (Engine.IO v4), compatível com `socket.io-client` v4.
Não é um WebSocket puro.

```javascript
const socket = io('http://127.0.0.1:1997', { transports: ['websocket'], autoConnect: false });
socket.on('state-update', (state) => { /* mesmo contrato de /api/v1/playing */ });
socket.connect();
```

- Namespaces aceitos: `/` (use `io(baseURL)`) e `/api/v1/playing` (use `io(baseURL + "/api/v1/playing")`, forma do overlay existente). O contrato e o evento são idênticos.
- O estado atual é enviado imediatamente após conectar.
- `state-update` é enviado quando muda: faixa, fonte selecionada, reprodução (play/pause/parada), salto de posição, capa, desconexão da fonte.
- Não é enviado: o avanço normal da posição (o overlay interpola localmente a partir de `progress`) nem mudanças em fontes **não selecionadas**.
- Reconexão automática do `socket.io-client` funciona, inclusive quando o servidor é reiniciado pela tela Endpoint (o servidor fecha as conexões e o cliente reconecta).
- Limite de 32 clientes simultâneos.

## GET `/api/v1/status`

Diagnóstico completo, sem tokens. Principais blocos:

```json
{
  "apiVersion": 1,
  "server": { "state": "running", "listener": "bound", "host": "127.0.0.1", "port": 1997,
              "baseUrl": "http://127.0.0.1:1997", "appVersion": "0.3.0-beta.2", "uptimeSecs": 842 },
  "connections": { "count": 1, "clients": [
    { "id": "…", "remoteAddr": "127.0.0.1:50122", "origin": null, "userAgent": null,
      "client": null, "connectedAt": "2026-12-12T20:00:00.000Z", "connectedForSecs": 31 } ] },
  "sources": {
    "local": { "id": "local", "platform": "windows", "adapter": "gsmtc", "state": "connected", "error": null },
    "remote": null,
    "sessions": [ { "id": "Spotify.exe#0", "appId": "Spotify.exe", "playerId": "spotify",
                    "playerName": "Spotify", "status": "playing", "hasMetadata": true,
                    "selected": true, "title": "…", "artist": "…", "kind": "local" } ]
  },
  "selection": { "mode": "auto", "manualApp": null, "selectedSessionId": "Spotify.exe#0",
                 "reason": "keeping_current", "priorities": [], "ignored": [] },
  "playback": { "status": "playing", "player": "Spotify" },
  "adapters": [ { "id": "mpris", "name": "MPRIS over D-Bus", "method": "mpris", "level": 1,
                  "capabilities": { "title": true, "artist": true, "artistsIndividual": true, "album": true,
                                    "cover": true, "playbackState": true, "position": true, "duration": true, "trackId": true } } ],
  "compatibility": { "checkedAt": "…", "apps": [ { "id": "spotify", "name": "Spotify", "known": true, "running": true,
                       "method": "mpris", "status": "supported", "reason": "session_observed", "sessions": 1 } ],
                     "problems": [ { "appId": "mpv", "severity": "blocking", "reason": "plugin_not_found", "confirmed": true } ],
                     "discoveryLimits": ["no_audio_activity_discovery", "no_version_detection"] },
  "allowedOrigins": [],
  "diagnostics": { "recentErrors": [], "adapterError": null, "stateUpdatesSent": 12 }
}
```

- `connections.clients[].client` é deduzido **só** do que o User-Agent declara (ex.: OBS inclui `OBS/`); sem pista, `null` ("Desconhecido" na interface). `origin` e `userAgent` vêm dos cabeçalhos da conexão e podem ser `null`.
- `selection.reason`: `manual`, `manual_unavailable`, `highest_priority_playing`, `keeping_current`, `grace_period`, `only_session`, `no_sessions`, `all_ignored`.
- `sources.local.state`: `connected`, `connecting`, `connection_error`, `not_supported`.
- `sources.remote` é sempre `null` nesta versão (fontes remotas ainda não existem).
- `compatibility` é um **resumo** (estados e motivos). Caminhos de arquivo e evidências detalhadas ficam só na interface do app.
- Não há medição de CPU/memória no status; use o gerenciador de tarefas (veja `docs/desempenho.md`).

## GET `/api/v1/health`

```json
{ "ok": true, "service": "ornidget", "apiVersion": 1, "status": "running" }
```

## GET `/covers/current`

- Capa entregue como a fonte publicou (sem recodificar), `Content-Type` confirmado pelos bytes (JPEG, PNG, GIF, WebP, BMP), `ETag`, `Cache-Control: no-cache`; `If-None-Match` → `304`.
- Fontes que publicam uma URL `http(s)` (ex.: MPRIS no Spotify) → `302` para essa URL da própria fonte.
- Sem capa → `404 {"error":"no_artwork"}`.

## GET `/api/v1/state`

Estado normalizado em camelCase, com `selection`, `session`, `track` e a lista completa `sessions`. É complementar: não substitui `/playing` nem `/status`.

## Segurança e CORS

- Escuta somente em `127.0.0.1`.
- `Host` precisa ser `127.0.0.1`, `localhost` ou `[::1]` com a porta correta (proteção contra DNS rebinding) → senão `403`.
- Navegadores só leem a API a partir de `localhost`/`127.0.0.1`, de arquivos locais (`Origin: null`), do **overlay oficial** (`https://music-widget.netlify.app`, já autorizado por padrão, origem exata) ou de sites cadastrados em **Endpoint → Sites autorizados** → senão `403`.
- Requisições sem `Origin` (OBS carregando uma URL local, curl, apps) são aceitas.
- Pré-requisições com `Access-Control-Request-Private-Network` são respondidas, para overlays hospedados em sites públicos.
- Limite de 64 requisições HTTP simultâneas. O servidor não tem timeout de leitura de cabeçalhos (risco baixo, só loopback).

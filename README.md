# Ornidget — What you listening? (Beta)

Ornidget detecta a música que está tocando no computador e a publica num
endpoint local para overlays web e para o OBS Studio (fonte **Navegador**).

- Overlay (JSON): `http://127.0.0.1:1997/api/v1/playing`
- Tempo real (Socket.IO): `http://127.0.0.1:1997`, evento `state-update`
- Diagnóstico: `http://127.0.0.1:1997/api/v1/status`
- Capa atual: `http://127.0.0.1:1997/covers/current`

API: [docs/api.md](docs/api.md) · Seleção de fontes: [docs/selecao.md](docs/selecao.md) · Compatibilidade: [docs/compatibilidade.md](docs/compatibilidade.md) · Segurança: [docs/seguranca.md](docs/seguranca.md) · Overlay: [docs/overlay.md](docs/overlay.md) · Mudanças: [CHANGELOG.md](CHANGELOG.md)

> **Beta.** Veja "Suporte por sistema" antes de instalar.

## Suporte por sistema

| Sistema | Detecção de mídia | Situação |
|---|---|---|
| Windows 10/11 | GSMTC (todas as sessões: Spotify, navegadores, players…) | Implementado; **aguardando validação em PCs reais** |
| Linux | MPRIS/D-Bus (todos os players `org.mpris.MediaPlayer2.*`) | Implementado e testado contra D-Bus real com players de teste; faltam testes com Spotify/VLC/navegadores reais |
| macOS | **Sem suporte.** O macOS não oferece API pública para ler a mídia de outros apps; o Ornidget não usa APIs privadas. O app abre e o endpoint funciona, mas informa `not_supported`. | Documentado, não simulado |

Players e navegadores testados de verdade: ver [docs/testes-manuais.md](docs/testes-manuais.md) (a lista só inclui o que foi efetivamente testado).

## Usando com o OBS

1. Abra o Ornidget. Em **Endpoint**, confirme "Endpoint ativo · 1997".
2. Abra `http://127.0.0.1:1997/api/v1/playing` no navegador e veja o JSON (com música tocando).
3. No OBS: **Fontes → + → Navegador** com a URL do seu overlay (que lê o endpoint acima).
4. Feche a janela: o Ornidget fica na bandeja e o endpoint continua ativo. Para encerrar de vez: bandeja → **Sair completamente**.

**Várias fontes tocando?** Em **Sources** você escolhe o modo (automático/manual), a ordem de prioridade (arraste) e os aplicativos ignorados. Regras: [docs/selecao.md](docs/selecao.md).

**Overlay hospedado num site?** O overlay oficial (`music-widget.netlify.app`) já vem autorizado. Para outro site, cadastre o endereço em **Endpoint → Sites autorizados**. Overlays locais (arquivo ou localhost) funcionam sem isso.

**Um player não aparece ou não funciona?** Abra **Compatibility**: o Ornidget mostra o que encontrou, por que a integração não funciona (confirmado ou provável), o que falta e como resolver, e permite verificar de novo. Em **Settings → Copiar diagnóstico** você gera um relatório para suporte sem dados das músicas.

**Idioma:** Settings → Language (en, pt-BR, pt-PT, es-ES, ja, ko). As traduções de ja/ko/pt-PT/es-ES ainda aguardam revisão por falantes nativos.

**Porta ocupada?** A tela Endpoint mostra o erro; feche o outro programa ou troque a porta ali (o servidor reinicia sozinho). No Windows, algumas faixas de portas são reservadas pelo Hyper-V/WSL e aparecem como "permissão negada".

## Reportar problemas

Abra uma issue no repositório com: versão (About), sistema operacional, player/navegador usado, o que esperava e o que aconteceu, e o conteúdo de `http://127.0.0.1:1997/api/v1/status` (não contém tokens). Logs ficam em:

| | Logs (3 arquivos de 2 MB) | Configurações |
|---|---|---|
| Windows | `%LOCALAPPDATA%\br.com.bardoclovao.ornidget\logs\` | `%APPDATA%\br.com.bardoclovao.ornidget\` |
| Linux | `~/.local/share/br.com.bardoclovao.ornidget/logs/` | `~/.config/br.com.bardoclovao.ornidget/` |
| macOS | `~/Library/Logs/br.com.bardoclovao.ornidget/` | `~/Library/Application Support/br.com.bardoclovao.ornidget/` |

Os logs não registram metadados das faixas nem a posição.

## Desenvolvimento

Requisitos: Node.js 20.19+ ou 22.12+, Rust 1.90+ (rustup) e as dependências do Tauri
(<https://v2.tauri.app/start/prerequisites/>).

```bash
npm ci                  # dependências do frontend (inclui socket.io-client para os testes)
npm run tauri:dev       # desenvolvimento
npm run tauri:build     # build de produção + instaladores
npm run i18n:check      # traduções: chaves, placeholders, nenhuma chave visível
cd src-tauri && cargo test -- --include-ignored   # testes (o último grupo exige Node e, no Linux, dbus-daemon)
```

- **Windows:** Visual Studio Build Tools ("Desenvolvimento para desktop com C++"). Saída em `src-tauri\target\release\bundle\` (NSIS, MSI).
- **Linux (Ubuntu/Debian):** `sudo apt install build-essential curl wget file libssl-dev libayatana-appindicator3-dev librsvg2-dev libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev pkg-config patchelf dbus`
- **macOS:** `xcode-select --install`. Distribuição pública exige Developer ID, assinatura e notarização (não configuradas).

Scripts `lint` e `test` do frontend (ESLint/Vitest) ainda não existem; os testes de lógica ficam no Rust.

## Arquitetura

```text
src-tauri/src/
  lib.rs            montagem: plugins, estado, eventos, ciclo de vida
  media/            model.rs (modelo comum) · state.rs (estado + eventos) ·
                    windows/ (GSMTC) · linux/ (MPRIS)
  source/           Source Selector (manual, prioridades, ignorados, tolerância)
  server/           Overlay Server: routes · socket (Socket.IO) · security · api (contratos)
  compat/           Compatibility Engine: knowledge (catálogo), discovery, probe (plugins), avaliação
  text.rs           limpeza e decodificação de texto, diagnóstico de codificação
  settings.rs       configurações persistentes (gravação atômica, validação)
  diagnostics.rs    últimos erros operacionais (exibidos em /status)
  tray/ window.rs   bandeja, janela, fechar = ocultar, início oculto
src/                interface React (Now Playing, Sources, Endpoint, Settings, About)
```

O servidor e a detecção rodam no backend Rust, independentes da janela: fechar ou destruir a WebView não os afeta.

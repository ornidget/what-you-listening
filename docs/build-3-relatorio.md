# Relatório — Build 3 (0.3.0-beta.1)

Base: especificação "Nova implementação / Beta público".

## Implementado
- `/api/v1/playing` (contrato compatível), `/api/v1/status` completo, `/api/v1/health`, `/covers/current`, `/api/v1/state` complementar.
- **Socket.IO real** (socketioxide 0.18.3) com `state-update`; `/ws` removido.
- Clientes conectados com origem, endereço, User-Agent e tempo (identificação amigável só quando o UA declara).
- Detecção simultânea de todas as sessões: GSMTC (Windows) e MPRIS (Linux). macOS: `not_supported` declarado.
- Seleção manual/automática, prioridades (arrastar e soltar + setas), ignorados, tolerância de 3 s, retorno à maior prioridade.
- Now Playing com fonte principal + outras fontes (clique para trocar); páginas Sources e Endpoint; barra de título personalizada; iniciar com o sistema (oculto); Beta identificado; CHANGELOG; workflows de CI e de release (instaladores em runners nativos + SHA-256).

## Verificado (Linux, Ubuntu 24.04)
- `cargo test -- --include-ignored`: **38 testes** passando, incluindo:
  - servidor real (contratos, capa, CORS/Host/Origin, conflito de porta, liberação da porta);
  - **`socket.io-client` oficial** (Node): conexão, estado inicial, troca de faixa, sessões não selecionadas não geram atualização, reinício do servidor com reconexão, desconexão ao parar, cliente listado em `/status`;
  - **MPRIS contra dbus-daemon real** com dois players de teste: detecção simultânea, mudança por sinal D-Bus, saída de um player; capa de arquivo validada por bytes (arquivo que não é imagem nunca é servido).
- `cargo clippy` sem avisos em Linux e no alvo `x86_64-pc-windows-msvc`.
- App completo rodando com 2 players de teste + overlay Socket.IO real: `/playing` correto; clicar em outra fonte muda o que o overlay recebe (e persiste); tabela de clientes; fechar a janela mantém o endpoint; CPU ≈ 0,17 % com janela oculta (build de debug, ver `docs/desempenho.md`).
- Bug encontrado e corrigido nos testes: players que não atualizam a posição geravam `state-update` a cada leitura.

## NÃO verificado — precisa de você
- **Windows: nada foi executado.** O código GSMTC (agora multi-sessão) só passou na checagem de tipos/lint. Os testes unitários exclusivos do Windows (nomes de players, capa, datas) rodam no CI do Windows. A detecção real, a bandeja, o início com o sistema, o instalador NSIS/MSI e o arrastar-e-soltar no WebView2 precisam ser testados em PC real (ver `docs/testes-manuais.md`).
- `dragDropEnabled: false` foi definido para o arrastar e soltar funcionar no Windows; não confirmado lá.
- Redimensionar a janela sem decoração, nos três sistemas, não foi testado.
- Players reais no Linux (Spotify, VLC, navegadores); macOS; instaladores em máquina limpa; execução prolongada; release (só medimos debug).
- O MSI usa a versão `0.3.0.1` (numérica); o NSIS usa `0.3.0-beta.1`. Não gerado aqui.

## Fora desta build (spec exige para "pronto", ainda faltam)
Internacionalização (6 idiomas; a interface está só em português), histórico SQLite, fonte remota, acesso LAN com token, exportação de diagnóstico (hoje: `/api/v1/status` + logs), ESLint/Vitest, notificações, assinatura de código/notarização, licença (`LICENSE`).

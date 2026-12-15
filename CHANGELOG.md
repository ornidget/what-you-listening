# Changelog

## 0.4.0-beta.1 (correção de privacidade na exportação de diagnósticos)
- **Corrigido:** o diagnóstico exportado ainda expunha subdiretórios pessoais (`~\private-user-dir/spotify` no Windows). Agora **nenhum caminho é exportado**: o executável sai como `{ "name": "spotify.exe", "location": "user_profile" }` (categorias: `user_profile`, `program_files`, `system`, `other`). Textos de erro (incluindo `/api/v1/status → recentErrors`) têm caminhos pessoais substituídos por `[redacted-path]`. Identificadores de app que são caminhos viram só o nome do arquivo. Quando não há como sanitizar com segurança, o valor é `[redacted]`.
- O campo `exePath` do diagnóstico exportado foi substituído por `exe`. Os caminhos usados internamente pela detecção e pelos adaptadores não mudaram.

## 0.4.0-beta.1
**Novo**
- **Compatibility Engine** (tela *Compatibility*): descobre aplicativos em execução (Linux: `/proc` + arquivos `.desktop`; Windows: processos e atividade de áudio — ainda não validado no Windows), cruza com as sessões observadas e com um catálogo local, e classifica cada app (Supported / Requires configuration / Missing plugin / Partial support / Not tested…), mostrando evidências (confirmadas ou hipóteses), requisitos, passos e limitações. "Verificar novamente" reexamina; nada é instalado nem executado.
- **Alertas contextuais**: banner (e contador no menu) só quando um app aberto tem um impedimento concreto, ex.: plugin necessário não encontrado. Agrupados, dispensáveis e removidos sozinhos quando o problema some.
- **Seis idiomas** (en, pt-BR, pt-PT, es-ES, ja, ko) em toda a interface e na bandeja, troca imediata, detecção do idioma do sistema. Verificador `npm run i18n:check` impede chaves visíveis.
- **Origem oficial do overlay autorizada por padrão** (`https://music-widget.netlify.app`, comparação exata, sem curingas e fora das configurações do usuário).
- **Texto/codificação**: limpeza de NUL/controles, decodificador estrito para fontes que entreguem bytes (Shift-JIS, EUC-KR, GBK… só quando a origem declara o encoding), diagnóstico de texto suspeito (U+FFFD, UTF-8 lido como Latin-1) sem alterar o conteúdo.
- Descrição dos adaptadores e capacidades em `/api/v1/status`; **diagnóstico exportável** (Configurações → Copiar diagnóstico) sem títulos, artistas, tokens nem nomes de usuário.

**Mudou**
- `/api/v1/status` ganhou `adapters` e `compatibility` (sem caminhos de arquivo).

**Ainda não existe**: histórico, fonte remota, acesso pela rede com token, ESLint/Vitest, notificações do sistema, consulta online a documentação, detecção de versão dos apps.

## 0.3.0-beta.2
- O Socket.IO agora também aceita o namespace `/api/v1/playing`, que é o que o overlay existente usa (`io(baseURL + "/api/v1/playing")`). Antes respondia `Invalid namespace`. A URL base continua funcionando. O `state-update` é enviado nos dois.
- Novo: `docs/overlay.md` (como ligar o overlay) e o conector corrigido em `tests/overlay-harness/universal.patched.js`, com teste automatizado contra o servidor real.

## 0.3.0-beta.1
Primeira build pensada para testes Beta.

**Novo**
- Endpoint `/api/v1/playing` (contrato compatível com o overlay) e `/api/v1/status` completo com clientes conectados.
- **Socket.IO real** com o evento `state-update` (substitui o WebSocket puro da build anterior), validado com o `socket.io-client` oficial.
- Detecção simultânea de **todas** as sessões de mídia (Windows: GSMTC; Linux: MPRIS).
- Seleção manual e automática, prioridades (arrastar e soltar) e lista de aplicativos ignorados.
- Now Playing com a fonte principal e as demais em destaque menor; clique para trocar.
- Tela Endpoint com tabela de clientes (origem, endereço, tempo conectado).
- Barra de título personalizada, iniciar com o sistema (em segundo plano), identificação "Beta".

**Mudou**
- Rota `/ws` e a API `/api/v1/state` antiga: `/ws` foi removida; `/state` virou complementar.
- `artists` no contrato do overlay só é preenchido quando a fonte separa os artistas.

**Ainda não existe** (próximas builds): idiomas além do português, histórico, fontes remotas, acesso pela rede (token), suporte a macOS para leitura de mídia (sem API pública).

## 0.2.0
Endpoint HTTP/WebSocket, GSMTC, bandeja. 

## 0.1.0
Fundação (Fase 0).

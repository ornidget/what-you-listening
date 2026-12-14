# Relatório — Build 4 (0.4.0-beta.1)

Base: especificação "Nova implementação / Beta público" (Compatibility Discovery Engine, codificação, origem oficial, seis idiomas).

## Implementado
1. **Origem oficial do overlay** autorizada por padrão (lista interna, comparação exata, fora das configurações).
2. **Texto/codificação** (`text.rs`): limpeza (NUL, controles, BOM), `decode_bytes` estrito (UTF-8, UTF-16 com BOM, Shift-JIS, EUC-JP, EUC-KR, GBK, Big5, Windows-1252 **somente se declarados**; nunca adivinha), `assess` que sinaliza U+FFFD e UTF-8-lido-como-Latin-1 **sem alterar** e registra um diagnóstico por player (sem conteúdo).
3. **Adapter Registry** (`media/adapters.rs`): descritor e capacidades reais de cada adaptador, em `/status`.
4. **Compatibility Engine** (`compat/`): catálogo local embutido, descoberta (Linux: /proc + .desktop; Windows: processos + atividade de áudio), verificação de plugins por arquivo, classificação com evidências confirmadas/hipóteses, requisitos, passos e limitações, verificação sob demanda e após mudança de sessões.
5. **Interface**: tela Compatibility, banner de alertas (só impedimentos concretos, agrupado, dispensável, auto-resolvido), contador no menu, diagnóstico copiável.
6. **i18n**: en, pt-BR, pt-PT, es-ES, ja, ko (224 chaves) em toda a interface e na bandeja; detecção do sistema; troca imediata; `npm run i18n:check`.

## Verificado (Linux, Ubuntu 24.04)
- `cargo test -- --include-ignored`: **70 testes** passando (inclui D-Bus real com texto japonês/coreano/chinês, `socket.io-client` real, harness do overlay); `clippy` limpo em Linux **e** no alvo `x86_64-pc-windows-msvc` (compila, sem executar).
- Teste de mutação do verificador de traduções: apagar chaves → o verificador falha.
- App rodando: Spotify/Firefox (players de teste) **Supported** por observação; `mpv` real (processo) sem plugin → **Missing plugin** + banner + contador; `/status` traz o resumo; telas conferidas em inglês, japonês e coreano.
- Diagnóstico exportado: teste confirma que não vaza título/artista/álbum/id de faixa/pasta do usuário.

## NÃO verificado
- **Windows: nada executado.** Descoberta de processos e de áudio (Core Audio), GSMTC multi-sessão, bandeja, autostart e instalador seguem só compilando. A busca do plugin do VLC procura `*smtc*` em `plugins\` (até 3 níveis) por não termos como confirmar o caminho exato do arquivo.
- Catálogo (Spotify, Chrome/Chromium, Edge, Firefox, VLC, mpv, Rhythmbox, Apple Music): nível **documentação**, não testado com os apps reais. Mecanismos MPRIS/AppleScript citados vêm da documentação dos projetos.
- **Traduções**: escritas por mim; ja, ko, pt-PT e es-ES precisam de revisão por falantes nativos. Textos longos conferidos só em ja/ko/en (Xvfb). A bandeja traduzida não pôde ser vista (sem área de notificação no ambiente de teste).
- **Codificação**: os adaptadores atuais recebem Unicode (GSMTC: UTF-16; MPRIS: UTF-8 obrigatório); o decodificador de encodings legados está pronto e testado, mas **nenhuma integração entrega bytes ainda**. Não investigamos uma fonte real que entregue Shift-JIS; se você tiver um caso, envie o player e a versão.
- Origem oficial: testada no servidor, **não** contra o site real; o Chrome recente pode pedir permissão de "rede local" ao overlay hospedado.
- Descoberta de áudio é só do dispositivo de saída padrão; sem detecção de versão; sem PipeWire/PulseAudio; macOS sem adaptador nem descoberta.

## Fora desta build
Histórico SQLite, fonte remota, acesso LAN com token, ESLint/Vitest, notificações do sistema, consulta online à documentação, extensões de navegador/Native Messaging, UI Automation, instaladores testados, assinatura de código, `LICENSE`.

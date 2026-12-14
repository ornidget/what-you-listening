# Compatibilidade: como o Ornidget investiga cada app

O Ornidget não depende de uma lista fixa de players. Para cada aplicativo ele combina três coisas:

| Fonte | O que é | Peso |
|---|---|---|
| **Observação** | Uma sessão de mídia do app foi vista nesta máquina (GSMTC/MPRIS) | Prova. É a única que gera **Supported** |
| **Verificação local** | Processo em execução, atividade de áudio (Windows), arquivo de plugin no disco | Evidência confirmada do que existe agora |
| **Catálogo** (`src-tauri/knowledge/players.json`) | O que a documentação do player/projeto diz (mecanismo, plugin necessário, limitações) | Orientação: **nunca** conta como "testado" |

## Estados
`Supported`, `Requires configuration`, `Missing dependency`, `Missing plugin`, `Permission required`, `Partial support`, `Experimental`, `Not supported`, `Not tested`.
Hoje o motor produz **Supported, Partial support, Requires configuration, Missing plugin e Not tested**. Os demais estão reservados para integrações que ainda não existem (permissões do macOS, dependências de sistema, integrações experimentais) e para a conclusão "nenhuma integração viável", que exige investigação completa.

Regras:
- Sem sessão agora **não** é incompatível: o app pode só estar parado. Fica `Not tested` com a orientação "toque algo para confirmar".
- Só há alerta (banner) quando o app está **aberto** e há um impedimento concreto (ex.: o plugin exigido não foi encontrado). Apps fechados ou parados não geram alerta.
- Cada evidência é marcada como **confirmada** (fato verificado aqui) ou **não confirmada** (hipótese/documentação).
- Depois que você resolve o problema, **Verificar novamente** reexamina de verdade. Encontrar o arquivo do plugin vira "plugin encontrado, aguardando uma sessão" e só vira `Supported` quando a sessão aparece.

## Exemplo: VLC no Windows
O VLC não publica sessão GSMTC sozinho. O catálogo registra o plugin comunitário [vlc-win10smtc](https://github.com/spmn/vlc-win10smtc). Com o VLC aberto, o motor procura (somente leitura) um arquivo `*smtc*` dentro da pasta `plugins` ao lado do `vlc.exe`:
- não achou → **Missing plugin** (causa confirmada: arquivo ausente nos locais verificados; "provável" quanto ao motivo de não haver sessão), com passos: instalar, ativar, reiniciar o VLC, verificar de novo;
- achou, sem sessão → **Not tested** ("toque algo para confirmar");
- sessão observada → **Supported**.
O catálogo também avisa que a versão do plugin precisa casar com a versão e a arquitetura do VLC. A pasta exata dentro de `plugins` varia, por isso a busca é por nome, em até 3 níveis.

## O que a descoberta cobre hoje
| | Linux | Windows | macOS |
|---|---|---|---|
| Processos em execução | `/proc` (testado) | ToolHelp (só checado em compilação) | — |
| Apps instalados | arquivos `.desktop` (testado) | — | — |
| Atividade de áudio | — | Core Audio, sessões do dispositivo padrão (só checado em compilação) | — |
| Versão do app | — | — | — |
| Sessões de mídia | MPRIS (testado) | GSMTC (só checado em compilação) | — |

macOS: o catálogo lista Spotify e Music com AppleScript, mas **não há adaptador**: o estado é `Not tested` ("adaptador ausente"). Não há API pública geral para ler a mídia de outros apps e o Ornidget não usa APIs privadas (MediaRemote).

## Adicionando um player ao catálogo
Edite `src-tauri/knowledge/players.json` (nome do processo, trecho do id do app/sessão, mecanismo, nível 1–5, requisitos e limitações). Textos são **chaves de tradução** (`compat.limit.*`): crie-as em `scripts/locales-source.mjs` e rode `npm run locales && npm run i18n:check`. Só afirme no catálogo o que a documentação do projeto confirma; se não tem certeza, não inclua.

## Limites desta versão
Sem consulta online à documentação (tudo é local), sem detecção de versão dos apps, sem notificações do sistema (os alertas são dentro do app), sem PipeWire/PulseAudio, sem UI Automation/Accessibility, sem extensões de navegador/Native Messaging.

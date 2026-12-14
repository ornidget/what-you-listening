# Testes manuais — checklist do Beta

Marque somente o que você de fato testou, indicando versão do Ornidget, sistema e
player. Esta lista começa **vazia de resultados reais no Windows**: ela existe para
ser preenchida pelos testadores.

## Já verificado automaticamente (Linux, build 0.3.0-beta.1)
- Servidor real: `/playing`, `/status`, `/health`, capa (ETag/304/302/404), Host/Origin/CORS.
- Socket.IO com o `socket.io-client` oficial: conexão, estado inicial, troca de faixa, reconexão após reiniciar o servidor, desconexão ao encerrar.
- MPRIS contra um D-Bus real com dois players **de teste** (não são players reais).
- Seleção: manual, prioridades, ignorados, tolerância, empates.

## Verificado automaticamente na build 0.4.0-beta.1 (Linux)
- Compatibility Engine: classificação (VLC sem plugin, plugin encontrado, app desconhecido com áudio, sem adaptador…), descoberta real de processos e `.desktop`.
- App completo: Spotify/Firefox (players de teste) **Supported** por observação; `mpv` (processo real, sem plugin) **Missing plugin** com banner de alerta; idiomas en/ja/ko conferidos visualmente.
- Texto internacional (日本語, 한국어, 中文, acentos) íntegro pelo D-Bus real e pelo endpoint; decodificação estrita de encodings legados quando declarados.
- Origem oficial do overlay autorizada por padrão; variações (http, subdomínio, sufixo, porta) recusadas.

## A validar por pessoas (marque ✔ com data/ambiente)
### Windows 10/11
- [ ] Spotify (app desktop): faixa, pausa, capa, posição; Compatibility mostra **Supported**.
- [ ] VLC sem o plugin vlc-win10smtc: Compatibility mostra **Missing plugin** e o banner; instalar o plugin, reiniciar o VLC, **Verificar novamente** → sessão observada → **Supported**.
- [ ] Um app desconhecido que toque áudio (ex.: outro player): aparece em *Other detected apps* como "audio without session" (a descoberta de áudio do Windows nunca foi executada).
- [ ] Trocar o idioma em Settings: interface, bandeja (clique-direito) e tela Compatibility mudam na hora; revisar ja/ko/pt-PT/es-ES.
- [ ] YouTube/YouTube Music no Chrome / Edge / Firefox: título, artista, capa.
- [ ] Duas fontes ao mesmo tempo (ex.: Spotify + navegador): ambas em Sources.
- [ ] Prioridades: Spotify acima do navegador; trocar a ordem.
- [ ] Ignorar o navegador: some da seleção automática.
- [ ] Fechar a janela: endpoint segue ativo; bandeja reabre; "Sair" libera a porta.
- [ ] Iniciar com o sistema: abre sem janela, endpoint ativo.
- [ ] Segunda execução: traz a janela existente.
- [ ] Overlay oficial (https://music-widget.netlify.app) lê o endpoint sem cadastrar nada.
- [ ] OBS Browser Source com o overlay: atualiza ao trocar de faixa.
- [ ] Porta 1997 ocupada: mensagem clara; trocar de porta funciona.
### Linux
- [ ] Spotify / VLC / navegador reais; bandeja no GNOME (extensão AppIndicator) e KDE.
- [ ] AppImage / .deb em ambiente limpo.
### Instalação
- [ ] Instalador em máquina limpa (sem Node/Python); desinstalação.

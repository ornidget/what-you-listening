// Executa um conector do overlay (arquivo passado em argv[2]) e imprime cada
// estado que ele entregaria à interface (uma linha JSON por atualização).
const mod = await import(new URL(process.argv[2], import.meta.url));
let state = null;
const out = (o) => console.log(JSON.stringify(o));
const stop = mod.default.connect({
  onConnect: () => out({ ev: 'connect' }),
  onDisconnect: () => out({ ev: 'disconnect' }),
  onData: (updater) => {
    const next = typeof updater === 'function' ? updater(state) : updater;
    if (next !== state) {
      state = next;
      out({ ev: 'state', state: next && { id: next._id, title: next.title, artist: next.artist, cover: next.albumCover, playing: next.isPlaying, elapsed: next.duration?.elapsed } });
    }
  },
});
setTimeout(() => { stop?.(); process.exit(0); }, 15000);
process.stdin.on('end', () => process.exit(0));
process.stdin.resume();

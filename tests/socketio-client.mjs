// Cliente de teste que imita o overlay: socket.io-client real, somente WebSocket.
// Imprime uma linha JSON por evento para o teste em Rust conferir.
import { io } from 'socket.io-client';

const url = process.argv[2];
const socket = io(url, {
  transports: ['websocket'],
  autoConnect: false,
  reconnectionDelay: 200,
  reconnectionDelayMax: 500,
});
const out = (o) => console.log(JSON.stringify(o));

socket.on('connect', () => out({ ev: 'connect' }));
socket.on('disconnect', (reason) => out({ ev: 'disconnect', reason }));
socket.on('connect_error', (e) => out({ ev: 'connect_error', message: String(e.message) }));
socket.on('state-update', (data) => out({ ev: 'state-update', data }));
socket.connect();

setTimeout(() => process.exit(0), 20000);
process.stdin.on('end', () => process.exit(0));
process.stdin.resume();

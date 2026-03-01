// Stand-in for OpenFunscripter's WebSocket API: one 10-minute video with six
// axis scripts that alternate between 5 and 95 every 250 ms, playing at 1x.
// Usage: node ofs-server.mjs <port>
import crypto from 'node:crypto';
import http from 'node:http';

const port = Number(process.argv[2] ?? 18095);
const duration = 600;
const script = (phase) => ({
  version: '1.0',
  range: 100,
  inverted: false,
  actions: Array.from({ length: duration * 4 }, (_, i) => ({
    at: i * 250,
    pos: (i + phase) % 2 ? 95 : 5,
  })),
});
const names = ['bench', 'bench.surge', 'bench.sway', 'bench.twist', 'bench.roll', 'bench.pitch'];

function frame(text) {
  const body = Buffer.from(text);
  let head;
  if (body.length < 126) {
    head = Buffer.from([0x81, body.length]);
  } else if (body.length < 65536) {
    head = Buffer.alloc(4);
    head[0] = 0x81;
    head[1] = 126;
    head.writeUInt16BE(body.length, 2);
  } else {
    head = Buffer.alloc(10);
    head[0] = 0x81;
    head[1] = 127;
    head.writeBigUInt64BE(BigInt(body.length), 2);
  }
  return Buffer.concat([head, body]);
}
const event = (name, data) => frame(JSON.stringify({ type: 'event', name, data }));

const start = Date.now();
const server = http.createServer((_, response) => response.writeHead(426).end());
server.on('upgrade', (request, socket) => {
  const accept = crypto
    .createHash('sha1')
    .update(`${request.headers['sec-websocket-key']}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`)
    .digest('base64');
  socket.write(
    'HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n' +
      `Sec-WebSocket-Accept: ${accept}\r\n\r\n`,
  );
  socket.on('data', () => {});
  socket.on('error', () => {});
  socket.write(event('media_change', { path: 'C:\\bench\\bench.mp4' }));
  socket.write(event('duration_change', { duration }));
  names.forEach((name, i) => socket.write(event('funscript_change', { name, funscript: script(i) })));
  socket.write(event('playbackspeed_change', { speed: 1 }));
  socket.write(event('play_change', { playing: true }));
  const timer = setInterval(() => {
    if (socket.destroyed) return clearInterval(timer);
    socket.write(event('time_change', { time: ((Date.now() - start) / 1000) % duration }));
  }, 100);
});
server.listen(port, '127.0.0.1');

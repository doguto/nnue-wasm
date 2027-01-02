// node server.js [port]
const fs = require('fs');
const http = require('http');
const path = require('path');
const network = require('./network.js');

const port = Number(process.argv[2] ?? 8000);
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.wasm': 'application/wasm' };
const FILES = ['index.html', 'eval/nn.bin', 'eval/progress.bin'];
for (const target of ['relaxed', 'simd128']) FILES.push(`wasm/${target}/yaneuraou.js`, `wasm/${target}/yaneuraou.wasm`);

const server = http.createServer((request, response) => {
  const name = request.url.split('?')[0].slice(1) || 'index.html';
  if (!FILES.includes(name)) return response.writeHead(404).end();
  response.writeHead(200, {
    'Content-Type': TYPES[path.extname(name)] ?? 'application/octet-stream',
    // Threads need SharedArrayBuffer, which needs these two headers.
    'Cross-Origin-Opener-Policy': 'same-origin',
    'Cross-Origin-Embedder-Policy': 'require-corp',
  });
  fs.createReadStream(path.join(__dirname, name)).pipe(response);
});

network().then(() => server.listen(port, '127.0.0.1', () => console.log(`http://localhost:${port}`)));

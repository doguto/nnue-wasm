// node browser.js <chromium|firefox|webkit>
//   prints the version of the browser and whether it supports relaxed SIMD
// node browser.js <browser> evaluate.js <yaneuraou.js> <network dir>
// node browser.js <browser> search.js <engine dir> <network dir>
//   print the same as these scripts do in node
const fs = require('fs');
const http = require('http');
const path = require('path');
const playwright = require('playwright');

const [name, script, target, network] = process.argv.slice(2);
const TIMEOUT_MS = 300000;
// The engines of the browsers may take longer than V8 to finish optimizing.
const WARMUP_MS = 2000;
const WARMUP_SEARCHES = 16;

// (module (func (result v128) (i8x16.relaxed_swizzle (i8x16.splat (i32.const 1)) (i8x16.splat (i32.const 2)))))
const RELAXED_SIMD = [0, 97, 115, 109, 1, 0, 0, 0, 1, 5, 1, 96, 0, 1, 123, 3, 2, 1, 0, 10, 15, 1, 13, 0, 65, 1, 253, 15, 65, 2, 253, 15, 253, 128, 2, 11];

function serve() {
  const files = { '/measure.js': path.join(__dirname, 'measure.js') };
  if (script) {
    const engine = script === 'search.js' ? target : path.dirname(target);
    for (const file of ['yaneuraou.js', 'yaneuraou.wasm']) files[`/${file}`] = path.join(engine, file);
    for (const file of fs.readdirSync(network)) files[`/eval/${file}`] = path.join(network, file);
    files['/eval/games.txt'] = path.join(__dirname, 'games.txt');
  }
  const types = { '.js': 'text/javascript', '.wasm': 'application/wasm' };
  const server = http.createServer((request, response) => {
    // Threads need SharedArrayBuffer, which needs these two headers. They also make performance.now() precise.
    const headers = { 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp' };
    if (request.url === '/') return response.writeHead(200, { ...headers, 'Content-Type': 'text/html' }).end('<!doctype html>');
    const file = files[request.url];
    if (!file) return response.writeHead(404, headers).end();
    response.writeHead(200, { ...headers, 'Content-Type': types[path.extname(file)] ?? 'application/octet-stream' });
    fs.createReadStream(file).pipe(response);
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve([`http://localhost:${server.address().port}/`, Object.keys(files)])));
}

// Runs in the page.
async function run({ evaluation, files, positions, warmup }) {
  if (!crossOriginIsolated) throw new Error('not cross-origin isolated');
  const engine = await YaneuraOu({ mainScriptUrlOrBlob: '/yaneuraou.js', locateFile: (file) => `/${file}` });
  engine.FS.mkdir('/eval');
  for (const file of files) engine.FS.writeFile(file, new Uint8Array(await (await fetch(file)).arrayBuffer()));
  if (!evaluation) return measure.search(engine, positions, warmup);
  const wasm = await measure.prepare(engine);
  return measure.evaluate(wasm, wasm.bench_load(), warmup);
}

async function main() {
  const [url, files] = await serve();
  const browser = await playwright[name].launch();
  const page = await browser.newPage();
  page.on('pageerror', (error) => console.error(error));
  await page.goto(url);
  let result;
  if (script) {
    await page.addScriptTag({ url: '/measure.js' });
    await page.addScriptTag({ url: '/yaneuraou.js' });
    const evaluation = script === 'evaluate.js';
    result = await page.evaluate(run, {
      evaluation,
      files: files.filter((file) => file.startsWith('/eval/')),
      positions: fs.readFileSync(path.join(__dirname, 'positions.txt'), 'utf8').trim().split('\n'),
      warmup: evaluation ? WARMUP_MS : WARMUP_SEARCHES,
    });
  } else {
    const relaxed = await page.evaluate((bytes) => WebAssembly.validate(new Uint8Array(bytes)), RELAXED_SIMD);
    result = { version: browser.version(), relaxed };
  }
  fs.writeSync(1, JSON.stringify(result));
  await browser.close();
  process.exit(0);
}

setTimeout(() => {
  console.error('timeout');
  process.exit(1);
}, TIMEOUT_MS);
main().catch((error) => {
  console.error(error);
  process.exit(1);
});

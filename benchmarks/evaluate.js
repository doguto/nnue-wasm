// node evaluate.js <module> <network dir> [games]
// Runs one implementation and prints its scores and the time per evaluation as JSON.
const fs = require('fs');
const path = require('path');

const WARMUP_MS = 500;
const MEASURE_MS = 700;

const [script, network, gamesFile = path.join(__dirname, 'games.txt')] = process.argv.slice(2);
const read = (file) => (fs.existsSync(file) ? fs.readFileSync(file) : Buffer.alloc(0));  // only some networks have progress.bin
const inputs = [path.join(network, 'nn.bin'), path.join(network, 'progress.bin'), gamesFile].map(read);

function loadRust() {
  const module = new WebAssembly.Module(fs.readFileSync(script));
  // The evaluation of haitaka calls none of its wasm-bindgen imports.
  const imports = {};
  for (const { module: from, name } of WebAssembly.Module.imports(module)) (imports[from] ??= {})[name] = () => { throw new Error(name); };
  const wasm = new WebAssembly.Instance(module, imports).exports;
  const buffers = inputs.flatMap((bytes) => {
    const pointer = wasm.bench_alloc(bytes.length);
    new Uint8Array(wasm.memory.buffer).set(bytes, pointer);
    return [pointer, bytes.length];
  });
  return [wasm, wasm.bench_load(...buffers)];
}

async function loadEmscripten() {
  const file = path.resolve(script);
  const directory = path.dirname(file);
  const module = await require(file)({
    wasmBinary: fs.readFileSync(file.replace(/js$/, 'wasm')),
    mainScriptUrlOrBlob: file,
    locateFile: (name) => path.join(directory, name),
  });
  module.FS.mkdir('/eval');
  ['nn.bin', 'progress.bin', 'games.txt'].forEach((name, i) => module.FS.writeFile(`/eval/${name}`, inputs[i]));
  if (module.addMessageListener) {
    await new Promise((resolve) => {
      module.addMessageListener((line) => line === 'readyok' && resolve());
      const options = { Threads: 1, USI_Hash: 1, USI_OwnBook: false, BookFile: 'no_book', EvalDir: '/eval', FV_SCALE: 24 };
      for (const [name, value] of Object.entries(options)) module.postMessage(`setoption name ${name} value ${value}`);
      module.postMessage('isready');
    });
  }
  const wasm = Object.fromEntries(['load', 'length', 'score', 'reset', 'run'].map((name) => [`bench_${name}`, module[`_bench_${name}`]]));
  return [wasm, wasm.bench_load()];
}

async function main() {
  const [wasm, games] = await (script.endsWith('.wasm') ? loadRust() : loadEmscripten());
  if (!games) throw new Error('bench_load failed');
  const measure = (limit) => {
    let time = 0;
    let evaluations = 0;
    while (time < limit) {
      for (let game = 0; game < games; ++game) {
        wasm.bench_reset(game);
        const start = performance.now();
        wasm.bench_run(game);
        time += performance.now() - start;
        evaluations += wasm.bench_length(game);
      }
    }
    return (time / evaluations) * 1e6;
  };
  measure(WARMUP_MS);
  const ns = measure(MEASURE_MS);
  const scores = Array.from({ length: games }, (_, game) =>
    Array.from({ length: wasm.bench_length(game) }, (_, ply) => wasm.bench_score(game, ply)));
  fs.writeSync(1, JSON.stringify({ ns, scores }));
  process.exit(0);
}

setInterval(() => {}, 1000);
main().catch((error) => {
  console.error(error);
  process.exit(1);
});

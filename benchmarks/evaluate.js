// node evaluate.js <module> <network dir> [games]
// Runs one implementation and prints its scores and the time per evaluation as JSON.
const fs = require('fs');
const path = require('path');
const { measure } = require('./measure.js');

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
  const wasm = await measure.prepare(module);
  return [wasm, wasm.bench_load()];
}

async function main() {
  const [wasm, games] = await (script.endsWith('.wasm') ? loadRust() : loadEmscripten());
  fs.writeSync(1, JSON.stringify(measure.evaluate(wasm, games)));
  process.exit(0);
}

setInterval(() => {}, 1000);
main().catch((error) => {
  console.error(error);
  process.exit(1);
});

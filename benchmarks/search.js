// node search.js <engine dir> <network dir>
// Searches the positions of positions.txt to a fixed depth and prints the nodes and the speed as JSON.
const fs = require('fs');
const path = require('path');
const { measure } = require('./measure.js');

const [engineDir, network] = process.argv.slice(2);
const script = path.resolve(engineDir, 'yaneuraou.js');
const positions = fs.readFileSync(path.join(__dirname, 'positions.txt'), 'utf8').trim().split('\n');

async function main() {
  const engine = await require(script)({
    wasmBinary: fs.readFileSync(path.resolve(engineDir, 'yaneuraou.wasm')),
    mainScriptUrlOrBlob: script,
    locateFile: (file) => path.resolve(engineDir, file),
  });
  engine.FS.mkdir('/eval');
  for (const file of fs.readdirSync(network)) engine.FS.writeFile(`/eval/${file}`, fs.readFileSync(path.join(network, file)));

  fs.writeSync(1, JSON.stringify(await measure.search(engine, positions)));
  process.exit(0);
}

setInterval(() => {}, 1000);
main().catch((error) => {
  console.error(error);
  process.exit(1);
});

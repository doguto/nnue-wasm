// node search.js <engine dir> <network dir>
// Searches the positions of positions.txt to a fixed depth and prints the nodes and the speed as JSON.
const fs = require('fs');
const path = require('path');

const DEPTH = 12;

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

  let waiting = null;
  let nodes = 0;
  engine.addMessageListener((line) => {
    nodes = Number(line.match(/^info .* nodes (\d+)/)?.[1] ?? nodes);
    if (line.startsWith(waiting?.prefix)) waiting.resolve();
  });
  const ask = (command, prefix) =>
    new Promise((resolve) => {
      waiting = { prefix, resolve };
      engine.postMessage(command);
    });

  const options = { Threads: 1, USI_Hash: 64, USI_OwnBook: false, BookFile: 'no_book', EvalDir: '/eval', FV_SCALE: 24 };
  for (const [name, value] of Object.entries(options)) engine.postMessage(`setoption name ${name} value ${value}`);

  const search = async (position) => {
    await ask('isready', 'readyok');
    engine.postMessage('usinewgame');
    engine.postMessage(`position ${position}`);
    const start = performance.now();
    await ask(`go depth ${DEPTH}`, 'bestmove');
    return [nodes, performance.now() - start];
  };
  for (const position of positions.slice(0, 4)) await search(position);  // warm-up
  const counts = [];
  let time = 0;
  for (const position of positions) {
    const [count, ms] = await search(position);
    counts.push(count);
    time += ms;
  }
  fs.writeSync(1, JSON.stringify({ nps: (counts.reduce((a, b) => a + b) / time) * 1000, nodes: counts }));
  process.exit(0);
}

setInterval(() => {}, 1000);
main().catch((error) => {
  console.error(error);
  process.exit(1);
});

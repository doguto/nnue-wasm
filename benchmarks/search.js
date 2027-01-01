// node search.js <engine dir> <network dir>
// Searches positions of games.txt to a fixed depth and prints the nodes and the speed as JSON.
const fs = require('fs');
const path = require('path');

const DEPTH = 12;

const [engineDir, network] = process.argv.slice(2);
const script = path.resolve(engineDir, 'yaneuraou.js');
const games = fs.readFileSync(path.join(__dirname, 'games.txt'), 'utf8').trim().split('\n').map((line) => line.split(' '));

async function main() {
  const engine = await require(script)({
    wasmBinary: fs.readFileSync(path.resolve(engineDir, 'yaneuraou.wasm')),
    mainScriptUrlOrBlob: script,
    locateFile: (file) => path.resolve(engineDir, file),
  });
  engine.FS.mkdir('/eval');
  for (const file of ['nn.bin', 'progress.bin']) engine.FS.writeFile(`/eval/${file}`, fs.readFileSync(path.join(network, file)));

  let waiting = null;
  let last = null;
  engine.addMessageListener((line) => {
    last = line.match(/ nodes (\d+) nps \d+ .*time (\d+)/) ?? last;
    if (line.startsWith(waiting?.prefix)) waiting.resolve();
  });
  const ask = (command, prefix) =>
    new Promise((resolve) => {
      waiting = { prefix, resolve };
      engine.postMessage(command);
    });

  const options = { Threads: 1, USI_Hash: 64, USI_OwnBook: false, BookFile: 'no_book', EvalDir: '/eval', FV_SCALE: 24 };
  for (const [name, value] of Object.entries(options)) engine.postMessage(`setoption name ${name} value ${value}`);

  const search = async (moves) => {
    await ask('isready', 'readyok');
    engine.postMessage('usinewgame');
    engine.postMessage(`position startpos moves ${moves.join(' ')}`);
    await ask(`go depth ${DEPTH}`, 'bestmove');
    return [Number(last[1]), Number(last[2])];
  };
  await search(games[0].slice(0, 20));  // warm-up
  const nodes = [];
  let time = 0;
  for (const moves of games) {
    const [count, ms] = await search(moves.slice(0, moves.length >> 1));
    nodes.push(count);
    time += ms;
  }
  fs.writeSync(1, JSON.stringify({ nps: (nodes.reduce((a, b) => a + b) / time) * 1000, nodes }));
  process.exit(0);
}

setInterval(() => {}, 1000);
main().catch((error) => {
  console.error(error);
  process.exit(1);
});

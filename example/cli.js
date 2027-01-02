// node cli.js [relaxed|simd128] [position] [go options]
// node cli.js relaxed "startpos moves 7g7f" "movetime 3000"
const fs = require('fs');
const path = require('path');
const network = require('./network.js');

const [target = 'relaxed', position = 'startpos', limit = 'movetime 1000'] = process.argv.slice(2);
const directory = path.join(__dirname, 'wasm', target);

async function main() {
  const evaluation = await network();
  const script = path.join(directory, 'yaneuraou.js');
  const engine = await require(script)({
    wasmBinary: fs.readFileSync(path.join(directory, 'yaneuraou.wasm')),
    mainScriptUrlOrBlob: script,
    locateFile: (file) => path.join(directory, file),
  });
  engine.FS.mkdir('/eval');
  for (const file of fs.readdirSync(evaluation)) engine.FS.writeFile(`/eval/${file}`, fs.readFileSync(path.join(evaluation, file)));

  const finished = new Promise((resolve) => {
    engine.addMessageListener((line) => {
      if (/^(info depth|bestmove)/.test(line)) console.log(line);
      if (line.startsWith('bestmove')) resolve();
    });
  });
  const options = { Threads: 1, USI_Hash: 64, USI_OwnBook: false, BookFile: 'no_book', EvalDir: '/eval', FV_SCALE: 24 };
  for (const [name, value] of Object.entries(options)) engine.postMessage(`setoption name ${name} value ${value}`);
  for (const command of ['isready', 'usinewgame', `position ${position}`, `go ${limit}`]) engine.postMessage(command);
  await finished;
  process.exit(0);
}

// The engine has no main loop, so node would exit while waiting for its threads.
setInterval(() => {}, 1000);
main().catch((error) => {
  console.error(error);
  process.exit(1);
});

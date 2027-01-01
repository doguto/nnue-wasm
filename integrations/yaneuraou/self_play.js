// node self_play.js <engine dir> <eval dir> <games> [threads] [profile]
// Plays the engine against itself. With NNUE_WASM_VERIFY every evaluation is compared with the original one.
// With NNUE_WASM_PROFILE the active features of sampled positions are written to the profile.
const fs = require('fs');
const path = require('path');

const [engineDir, evalDir, games, threads = '2', profile] = process.argv.slice(2);
const script = path.resolve(engineDir, 'yaneuraou.js');
const NODES = 3000;
const MAX_MOVES = 200;

// The engine has no main loop, so node would exit while waiting for its threads.
setInterval(() => {}, 1000);

function fail(message) {
  console.error(message);
  process.exit(1);
}
process.on('uncaughtException', (error) => fail(String(error)));
process.on('unhandledRejection', (error) => fail(String(error)));

async function main() {
  const engine = await require(script)({
    wasmBinary: fs.readFileSync(path.resolve(engineDir, 'yaneuraou.wasm')),
    mainScriptUrlOrBlob: script,
    locateFile: (file) => path.resolve(engineDir, file),
  });
  engine.FS.mkdir('/eval');
  for (const file of ['nn.bin', 'progress.bin']) {
    engine.FS.writeFile(`/eval/${file}`, fs.readFileSync(path.resolve(evalDir, file)));
  }

  let waiting = null;
  const samples = [];
  engine.addMessageListener((line) => {
    if (/Error/.test(line)) fail(line);
    const sample = line.match(/^info string profile (.*)/);
    if (sample) samples.push(sample[1]);
    if (waiting && line.startsWith(waiting.prefix)) {
      const { resolve } = waiting;
      waiting = null;
      resolve(line);
    }
  });
  const send = (command) => engine.postMessage(command);
  const ask = (command, prefix) =>
    new Promise((resolve) => {
      waiting = { prefix, resolve };
      send(command);
    });

  await ask('usi', 'usiok');
  const options = { Threads: threads, USI_Hash: 64, USI_OwnBook: false, BookFile: 'no_book', EvalDir: '/eval', MultiPV: 3 };
  for (const [name, value] of Object.entries(options)) send(`setoption name ${name} value ${value}`);

  let random = 1;
  const next = (bound) => {
    random = (random * 48271) % 2147483647;
    return random % bound;
  };

  let searched = 0;
  for (let game = 0; game < Number(games); ++game) {
    await ask('isready', 'readyok');
    send('usinewgame');
    const moves = [];
    while (moves.length < MAX_MOVES) {
      send(`position startpos${moves.length ? ` moves ${moves.join(' ')}` : ''}`);
      const candidates = moves.length < 24 ? 1 + next(3) : 1;
      let choice = null;
      const listener = (line) => {
        const match = line.match(/ multipv (\d) .* pv (\S+)/);
        if (match && Number(match[1]) === candidates) choice = match[2];
      };
      engine.addMessageListener(listener);
      const best = (await ask(`go nodes ${NODES}`, 'bestmove')).split(' ')[1];
      engine.removeMessageListener(listener);
      ++searched;
      if (best === 'resign' || best === 'win') break;
      moves.push(choice ?? best);
    }
  }
  if (searched < Number(games) * 20) fail(`only ${searched} positions were searched`);
  if (profile) fs.writeFileSync(profile, samples.join('\n') + '\n');
  console.log(`ok  ${searched} positions`);
  process.exit(0);
}

main();

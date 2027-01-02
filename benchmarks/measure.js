// What node and the browsers share: evaluate.js, search.js and browser.js call this.
(function (root) {
  const DEPTH = 10;

  const setOptions = (engine, hash) => {
    const options = { Threads: 1, USI_Hash: hash, USI_OwnBook: false, BookFile: 'no_book', EvalDir: '/eval', FV_SCALE: 24 };
    for (const [name, value] of Object.entries(options)) engine.postMessage(`setoption name ${name} value ${value}`);
  };

  // Returns the exports of benchmarks/adapters.
  async function prepare(module) {
    if (module.addMessageListener) {
      await new Promise((resolve) => {
        module.addMessageListener((line) => line === 'readyok' && resolve());
        setOptions(module, 1);
        module.postMessage('isready');
      });
    }
    return Object.fromEntries(['load', 'length', 'score', 'reset', 'run'].map((name) => [`bench_${name}`, module[`_bench_${name}`]]));
  }

  function evaluate(wasm, games, warmup = 500, duration = 700) {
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
    measure(warmup);
    const ns = measure(duration);
    const scores = Array.from({ length: games }, (_, game) =>
      Array.from({ length: wasm.bench_length(game) }, (_, ply) => wasm.bench_score(game, ply)));
    return { ns, scores };
  }

  async function search(engine, positions, warmup = 16) {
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
    setOptions(engine, 64);

    const run = async (position) => {
      await ask('isready', 'readyok');
      engine.postMessage('usinewgame');
      engine.postMessage(`position ${position}`);
      const start = performance.now();
      await ask(`go depth ${DEPTH}`, 'bestmove');
      return [nodes, performance.now() - start];
    };
    for (const position of positions.slice(0, warmup)) await run(position);
    const counts = [];
    let time = 0;
    for (const position of positions) {
      const [count, ms] = await run(position);
      counts.push(count);
      time += ms;
    }
    return { nps: (counts.reduce((a, b) => a + b) / time) * 1000, nodes: counts };
  }

  root.measure = { prepare, evaluate, search };
})(typeof module === 'undefined' ? globalThis : module.exports);

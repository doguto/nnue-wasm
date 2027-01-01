// node run.js <build dir> <networks dir> <result.json> [rounds]
// Checks that all implementations return the same scores, then compares their speed.
const fs = require('fs');
const os = require('os');
const path = require('path');
const { execFileSync } = require('child_process');

const [build, networks, output, rounds = '5'] = process.argv.slice(2);
const NETWORKS = ['micro', 'mini'];
const EVALUATION = {
  'nnue-wasm-relaxed': (network) => `evaluate-nnue-wasm-relaxed-${network}/yaneuraou.js`,
  'nnue-wasm-simd128': (network) => `evaluate-nnue-wasm-simd128-${network}/yaneuraou.js`,
  'yaneuraou-relaxed': (network) => `evaluate-yaneuraou-relaxed-${network}/yaneuraou.js`,
  yaneuraou: (network) => `evaluate-yaneuraou-${network}/yaneuraou.js`,
  chinpansy: (network) => (network === 'mini' ? 'chinpansy.js' : null),
  haitaka: () => 'haitaka.wasm',
  ahoshogi: () => 'ahoshogi.wasm',
};
const SEARCH = ['nnue-wasm-relaxed', 'nnue-wasm-simd128', 'yaneuraou-relaxed', 'yaneuraou'];

const median = (values) => values.sort((a, b) => a - b)[values.length >> 1];
const node = (script, ...args) =>
  JSON.parse(execFileSync(process.execPath, [path.join(__dirname, script), ...args], { stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 1 << 26 }));

// Every round runs all implementations, so that a change in the speed of the machine affects them equally.
function compare(names, run, value) {
  const samples = Object.fromEntries(names.map((name) => [name, []]));
  let expected = null;
  for (let round = 0; round < Number(rounds); ++round) {
    for (const name of names) {
      const { check, ...result } = run(name);
      expected ??= check;
      if (JSON.stringify(check) !== JSON.stringify(expected)) throw new Error(`${name}: the results differ`);
      samples[name].push(result[value]);
    }
  }
  return Object.fromEntries(names.map((name) => [name, Math.round(median(samples[name]))]));
}

const result = { cpu: os.cpus()[0].model, arch: process.arch, node: process.version, evaluation: {}, search: {} };
for (const network of NETWORKS) {
  const directory = path.join(networks, network);
  const names = Object.keys(EVALUATION).filter((name) => EVALUATION[name](network));
  result.evaluation[network] = compare(names, (name) => {
    const { ns, scores } = node('evaluate.js', path.join(build, EVALUATION[name](network)), directory);
    return { ns, check: scores };
  }, 'ns');
  result.search[network] = compare(SEARCH, (name) => {
    const { nps, nodes } = node('search.js', path.join(build, `search-${name}-${network}`), directory);
    return { nps, check: nodes };
  }, 'nps');
}
fs.writeFileSync(output, `${JSON.stringify(result, null, 2)}\n`);
console.log(result);

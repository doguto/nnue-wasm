// node run.js <build dir> <networks dir> <result.json> [rounds] [network...]
// Checks that all implementations return the same results, then compares their speed.
// The result holds the samples of every round.
// BROWSER=chromium|firefox|webkit runs the YaneuraOu builds there instead of node. It needs Playwright.
const fs = require('fs');
const os = require('os');
const path = require('path');
const { execFileSync } = require('child_process');

const [build, networks, output, rounds = '7', ...selected] = process.argv.slice(2);
const known = fs.readFileSync(path.join(__dirname, 'networks.txt'), 'utf8').trim().split('\n').map((line) => line.split(' ')[0]);
const { BROWSER } = process.env;
const OTHERS = BROWSER ? {} : {
  chinpansy: ['chinpansy.js', ['mini']],
  haitaka: ['haitaka.wasm', ['micro', 'mini']],
  ahoshogi: ['ahoshogi.wasm', ['micro', 'mini']],
};

const run = (script, ...args) => node(...(BROWSER ? ['browser.js', BROWSER] : []), script, ...args);
const median = (values) => [...values].sort((a, b) => a - b)[values.length >> 1];
const node = (script, ...args) =>
  JSON.parse(execFileSync(process.execPath, [path.join(__dirname, script), ...args], { stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 1 << 26 }));

const browser = BROWSER && node('browser.js', BROWSER);
const TARGETS = !browser || browser.relaxed ? ['relaxed', 'simd128'] : ['simd128'];
const ENGINES = ['nnue-wasm-relaxed', 'nnue-wasm-simd128', 'yaneuraou-relaxed', 'yaneuraou']
  .filter((name) => TARGETS.includes('relaxed') || !name.endsWith('-relaxed'));

// Every round runs all implementations, each time in another order, so that the state of the machine affects them equally.
function compare(names, measure, value) {
  const samples = Object.fromEntries(names.map((name) => [name, []]));
  let expected = null;
  for (let round = 0; round < Number(rounds); ++round) {
    const first = round % names.length;
    for (const name of [...names.slice(first), ...names.slice(0, first)]) {
      const { check, ...result } = measure(name);
      expected ??= check;
      if (JSON.stringify(check) !== JSON.stringify(expected)) throw new Error(`${name}: the results differ`);
      samples[name].push(Math.round(result[value]));
    }
  }
  return samples;
}

// How many times as fast as the baseline: the median of the rounds, and their range.
function ratio(samples, name, baseline, lowerIsBetter) {
  const ratios = samples[name].map((value, i) => (lowerIsBetter ? samples[baseline][i] / value : value / samples[baseline][i]));
  return [median(ratios), Math.min(...ratios), Math.max(...ratios)].map((r) => r.toFixed(2)).join(' ').replace(/ (\S+) (\S+)/, ' ($1-$2)');
}

const result = { cpu: os.cpus()[0].model, arch: process.arch, ...(browser ? { browser: `${BROWSER} ${browser.version}` } : { node: process.version }), evaluation: {}, search: {} };
for (const network of selected.length ? selected : known) {
  const directory = path.join(networks, network);
  const others = Object.keys(OTHERS).filter((name) => OTHERS[name][1].includes(network));
  const file = (name) => OTHERS[name]?.[0] ?? `${name}-${network}/yaneuraou.js`;
  result.evaluation[network] = compare([...ENGINES, ...others], (name) => {
    const { ns, scores } = run('evaluate.js', path.join(build, file(name)), directory);
    return { ns, check: scores };
  }, 'ns');
  result.search[network] = compare(ENGINES, (name) => {
    const { nps, nodes } = run('search.js', path.join(build, `${name}-${network}`), directory);
    return { nps, check: nodes };
  }, 'nps');
  fs.writeFileSync(output, `${JSON.stringify(result, null, 1).replace(/\n\s+(\d+,?)(?=\n)/g, ' $1').replace(/(\d)\n\s+\]/g, '$1 ]')}\n`);
  for (const [metric, lower] of [['evaluation', true], ['search', false]]) {
    for (const target of TARGETS) {
      const baseline = target === 'relaxed' ? 'yaneuraou-relaxed' : 'yaneuraou';
      console.log(`${network}  ${metric}  ${target}: ${ratio(result[metric][network], `nnue-wasm-${target}`, baseline, lower)}`);
    }
  }
}

// node chart.js <results dir>
// Draws evaluation-*.svg and search-*.svg from x64.json and arm64.json.
const fs = require('fs');
const path = require('path');

const directory = process.argv[2];
const results = ['x64', 'arm64'].map((arch) => JSON.parse(fs.readFileSync(path.join(directory, `${arch}.json`))));

const LABELS = {
  'nnue-wasm-relaxed': 'nnue-wasm (relaxed)',
  'nnue-wasm-simd128': 'nnue-wasm (simd128)',
  'yaneuraou-relaxed': 'YaneuraOu (relaxed)',
  yaneuraou: 'YaneuraOu',
  chinpansy: 'chinpansy',
  haitaka: 'haitaka-variants',
  ahoshogi: 'ahoshogi',
};
const NETWORKS = {
  mini: 'つようら王11mini (4096)',
  micro: 'つようら王11micro (2048)',
  'tanuki-wcsc33': 'tanuki- WCSC33 (1024)',
  suisho5: '水匠5 (256)',
  'tanuki-denryu2': 'tanuki- 電竜戦2 (256)',
  halfkpe9: 'HalfKPE9 (256)',
  kp: 'K-P (256)',
};
const median = (samples) => [...samples].sort((a, b) => a - b)[samples.length >> 1];
const THEMES = {
  light: { surface: '#ffffff', text: '#191919', muted: '#666666', axis: '#c2c2c2', own: '#257de0', other: '#b4b4b4' },
  dark: { surface: '#191919', text: '#efefef', muted: '#9c9c9c', axis: '#474747', own: '#338ced', other: '#6a6a6a' },
};
const PANEL = 445;
const LABEL = 158;
const BAR = 215;
const ROW = 26;
const HEADER = 34;

function draw({ metric, unit, better, format }, theme) {
  // A row for every network, a column for every machine.
  const panels = Object.keys(NETWORKS).map((network) =>
    results.map((result) => ({
      title: `${NETWORKS[network]} · ${result.arch}`,
      bars: Object.entries(result[metric][network])
        .map(([name, samples]) => [name, median(samples)])
        .sort((a, b) => (better === 'lower' ? a[1] - b[1] : b[1] - a[1])),
    })));
  const body = [`<text x="0" y="16" fill="${theme.muted}">${unit}, ${better} is better</text>`];
  let top = 30;
  for (const row of panels) {
    const max = Math.max(...row.flatMap((panel) => panel.bars.map((bar) => bar[1])));
    row.forEach(({ title, bars }, column) => {
      const left = column * (PANEL + 20);
      const axis = left + LABEL;
      body.push(`<text x="${left}" y="${top + 18}" fill="${theme.text}" font-weight="600">${title}</text>`);
      bars.forEach(([name, value], i) => {
        const y = top + HEADER + i * ROW;
        const width = (value / max) * BAR;
        const own = name.startsWith('nnue-wasm');
        body.push(
          `<text x="${axis - 8}" y="${y + 13}" text-anchor="end" fill="${own ? theme.text : theme.muted}"${own ? ' font-weight="600"' : ''}>${LABELS[name]}</text>`,
          `<path d="M${axis} ${y}h${(width - 4).toFixed(1)}a4 4 0 0 1 4 4v10a4 4 0 0 1 -4 4H${axis}z" fill="${own ? theme.own : theme.other}"/>`,
          `<text x="${(axis + width + 6).toFixed(1)}" y="${y + 13}" fill="${theme.text}">${format(value)}</text>`,
        );
      });
      body.push(`<path d="M${axis} ${top + HEADER - 4}v${bars.length * ROW}" stroke="${theme.axis}"/>`);
    });
    top += HEADER + Math.max(...row.map((panel) => panel.bars.length)) * ROW + 14;
  }
  const width = PANEL * 2 + 20;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width + 32}" height="${top + 16}" viewBox="-16 -8 ${width + 32} ${top + 16}" font-family="system-ui, sans-serif" font-size="13">
<rect x="-16" y="-8" width="100%" height="100%" fill="${theme.surface}"/>
${body.join('\n')}
</svg>
`;
}

const CHARTS = {
  evaluation: { metric: 'evaluation', unit: 'µs per evaluation', better: 'lower', format: (ns) => (ns / 1000).toFixed(2) },
  search: { metric: 'search', unit: 'Search speed in nodes per second', better: 'higher', format: (nps) => `${Math.round(nps / 1000)}k` },
};
for (const [name, chart] of Object.entries(CHARTS)) {
  for (const [mode, theme] of Object.entries(THEMES)) fs.writeFileSync(path.join(directory, `${name}-${mode}.svg`), draw(chart, theme));
}

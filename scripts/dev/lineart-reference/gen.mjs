// CFA4-LINEART-001, L0: reference data generator (development only, not part of the product).
//
// Runs the ORIGINAL TypeScript `lib/` of jdhruv14/line-art-animation (MIT, Copyright (c) 2026
// JDhruv14) at the pinned commit and writes its numeric output to JSON. The Rust port (L1,
// crates/lineart) must reproduce it to 1e-6. The original sources are NOT copied into this repo.
//
//   git clone https://github.com/jdhruv14/line-art-animation.git /tmp/lad
//   git -C /tmp/lad checkout f9be468823ce9efa763be038dca1a90077d2404e
//   node scripts/dev/lineart-reference/gen.mjs /tmp/lad docs/plans/CFA4-LINEART-001/lineart-reference.json
//
// Needs Node >= 22.18 (runs .ts files directly). Output is deterministic.
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { join } from 'node:path';

const [src, out] = process.argv.slice(2);
if (!src || !out) { console.error('usage: gen.mjs <line-art-animation checkout> <out.json>'); process.exit(2); }

const COMMIT = 'f9be468823ce9efa763be038dca1a90077d2404e';
const sha = (f) => createHash('sha256').update(readFileSync(join(src, f))).digest('hex');

// Minimal DOM stub: ink.ts builds SVG nodes; we only need the attributes it sets (the `d` strings).
const node = (tag) => ({ tag, attrs: {}, children: [],
  setAttribute(k, v) { this.attrs[k] = String(v); }, getAttribute(k) { return this.attrs[k]; },
  classList: { add() {} }, appendChild(c) { this.children.push(c); return c; }, querySelector() { return this.children[0] ?? null; } });
globalThis.document = { createElementNS: (_ns, tag) => node(tag) };

const load = (f) => import(pathToFileURL(join(src, 'lib', f)).href);
const motion = await load('motion.ts');
const { gait, GAIT_PRESETS } = await load('gait.ts');
const day = await load('daynight.ts');
const ink = await load('ink.ts');

const range = (n, f) => Array.from({ length: n }, (_, i) => f(i));
const DT = 1 / 240;

// ---- motion -------------------------------------------------------------------------------
const scalars = {
  smooth: range(21, (i) => { const x = -0.25 + i * 0.075; return { x, v: motion.smooth(0, 1, x) }; }),
  ease: range(11, (i) => ({ x: i / 10, v: motion.ease(i / 10) })),
  minJerk: range(11, (i) => ({ x: i / 10, v: motion.minJerk(i / 10) })),
  lerp: [[0, 10, 0.25], [-3, 3, 0.5], [2, 2, 0.9]].map(([a, b, t]) => ({ a, b, t, v: motion.lerp(a, b, t) })),
  clamp: [[-2, 0, 1], [0.4, 0, 1], [7, 0, 1]].map(([x, a, b]) => ({ x, a, b, v: motion.clamp(x, a, b) })),
};
const wobble = range(41, (i) => { const t = i * 0.5; return { t, k: 1, v: motion.wobble(t, 1) }; })
  .concat([0.25, 2.5, 9.75].map((t) => ({ t, k: 2.5, v: motion.wobble(t, 2.5) })));

const seededCase = (seed, n) => { const r = motion.seeded(seed); return { seed, a: 0, b: 1, values: range(n, () => r()) }; };
const seededRange = (seed, a, b, n) => { const r = motion.seeded(seed); return { seed, a, b, values: range(n, () => r(a, b)) }; };
const seeded = [seededCase(11, 16), seededCase(1, 8), seededCase(2147483646, 8), seededRange(7, -5, 5, 8)];

// Fixed 1/240 s steps from t = 0; the forcing term is a closed formula so Rust can repeat it.
const springRun = (stiffness, damping, x0, targetOf, kicks) => {
  const s = motion.spring(stiffness, damping, x0), steps = 480, samples = [];
  for (let i = 0; i < steps; i++) {
    const t = i * DT;
    if (kicks[i] !== undefined) s.kick(kicks[i]);
    const x = s.step(targetOf(t), DT);
    if (i % 24 === 23) samples.push({ step: i + 1, x, v: s.v });
  }
  return { stiffness, damping, x0, dt: DT, steps, samples };
};
const pendRun = (stiffness, damping, a0, forceOf, kicks) => {
  const p = motion.pendulum(stiffness, damping, a0), steps = 720, samples = [];
  for (let i = 0; i < steps; i++) {
    const t = i * DT;
    if (kicks[i] !== undefined) p.kick(kicks[i]);
    const a = p.step(forceOf(t), DT);
    if (i % 36 === 35) samples.push({ step: i + 1, a, v: p.v });
  }
  return { stiffness, damping, a0, dt: DT, steps, samples };
};
const springs = [
  { target: 'const 1', ...springRun(40, 6, 0, () => 1, {}) },
  { target: 'sin(3t)', ...springRun(40, 6, 0.2, (t) => Math.sin(3 * t), { 100: 2.5 }) },
  { target: 'const -0.5', ...springRun(120, 9, 1, () => -0.5, { 0: -4, 200: 3 }) },
];
const pendulums = [
  { force: '0', ...pendRun(10, 1.1, 0.3, () => 0, {}) },
  { force: '2*sin(2t)', ...pendRun(10, 1.1, 0, (t) => 2 * Math.sin(2 * t), { 240: 1.5 }) },
  { force: '0.8', ...pendRun(25, 2.4, -0.1, () => 0.8, { 60: -2 }) },
];

const seqSteps = [['sleep', 1.5], ['sit', 0.8], ['stretch', 2]];
const seq = (() => { const f = motion.sequence(seqSteps); return { steps: seqSteps, samples: [-0.1, 0, 0.7, 1.5, 2.2, 2.3, 3.0, 4.2, 4.29, 4.3, 5].map((t) => ({ t, v: f(t) })) }; })();
const keys = [[0, 0], [0.25, 1], [0.5, 0], [0.75, -1]];
const curveRef = (() => { const f = ink.curve(keys, 1); return { keys, period: 1, samples: range(41, (i) => { const x = -0.2 + i * 0.03; return { x, v: f(x) }; }) }; })();
const keys2 = [[0, 2], [1, 5], [2.5, 3], [4, 8]];
const curveRef2 = (() => { const f = ink.curve(keys2, 4); return { keys: keys2, period: 4, samples: range(33, (i) => { const x = i * 0.15 - 0.3; return { x, v: f(x) }; }) }; })();

// ---- gait ---------------------------------------------------------------------------------
const gaitCases = [];
const optionSets = [
  { kind: 'walk' }, { kind: 'shuffle' }, { kind: 'run' },
  { kind: 'walk', period: 1.2, stride: 20, lift: 4 }, { kind: 'run', period: 0.45, duty: 0.3, heelKick: 5 },
];
for (const opts of optionSets) {
  const g = gait(opts);
  const options = Object.fromEntries(Object.entries(g).filter(([k]) => k !== 'pose' && k !== 'speed'));
  const poses = [];
  for (const go of [1, 0.5, 0]) for (let i = 0; i < 64; i++) {
    const phase = i / 64, p = g.pose(phase, go);
    poses.push({ phase, go, hip: p.hip, front: p.front, bob: p.bob,
      feet: p.feet.map((f) => ({ ankle: f.ankle, knee: f.knee, pitch: f.pitch, stance: f.stance })) });
  }
  for (const phase of [-0.3, 1.37, 5.5]) { // wrap-around
    const p = g.pose(phase);
    poses.push({ phase, go: 1, hip: p.hip, front: p.front, bob: p.bob,
      feet: p.feet.map((f) => ({ ankle: f.ankle, knee: f.knee, pitch: f.pitch, stance: f.stance })) });
  }
  gaitCases.push({ opts, options, speed: g.speed, poses });
}

// ---- daynight -----------------------------------------------------------------------------
const palettes = range(97, (i) => { const tau = i / 96; const P = day.palette(tau); return { tau, ...P }; })
  .concat([-0.1, 1.0, 1.37, 2.5].map((tau) => ({ tau, ...day.palette(tau) })));
const ramps = ['SKY_TOP', 'SKY_BOTTOM', 'PAPERS'].map((name) => ({
  name, samples: range(49, (i) => ({ u: i / 48, v: day.ramp(day[name], i / 48) })),
}));
const nightTints = [0, 0.1, 0.5, 0.8, 0.95].map((tau) => ({ tau, colour: '#c04030', amount: 0.55, v: day.nightTint('#c04030', day.palette(tau), 0.55) }));
const colourFns = {
  toRGB: ['#1c1c1c', '#efe6cf', '#fdfcf8'].map((h) => ({ hex: h, v: day.toRGB(h) })),
  rgb: [[28, 28, 28], [239.5, 230.4, 207.49]].map((c) => ({ c, v: day.rgb(c) })),
  mix: [[[0, 0, 0], [255, 100, 50], 0.3], [[10, 20, 30], [200, 150, 100], 1]].map(([a, b, t]) => ({ a, b, t, v: day.mix(a, b, t) })),
};

// ---- ink (geometry only; drawing is checked through the generated path data) ---------------
const joints = [];
for (const [a, b, l1, l2] of [[[40, 80], [44, 118], 23, 23], [[40, 80], [40, 126.5], 23, 23], [[10, 10], [30, 40], 15, 20], [[0, 0], [100, 0], 10, 10]])
  for (const bend of [1, -1]) joints.push({ a, b, l1, l2, bend, v: ink.joint(a, b, l1, l2, bend) });
const hangs = [[[40, 50], 20, 0], [[40, 50], 20, 30], [[0, 0], 5, -45], [[10, 10], 12, 180]].map(([from, len, deg]) => ({ from, len, deg, v: ink.hang(from, len, deg) }));
const toScene = [[100, 200, 1, 40, 120, 0.5], [100, 200, -1, 60, 30, 0.5], [0, 0, 1, 40, 120, 1.25]]
  .map(([x, y, dir, lx, ly, s]) => ({ x, y, dir, lx, ly, s, v: ink.toScene(x, y, dir, lx, ly, s) }));
const places = [[100, 200, 1, 0.5], [100, 200, -1, 0.5], [-3.456, 7.891, 1, 1.25]].map(([x, y, dir, s]) => {
  const g = node('g'); ink.place(g, x, y, dir, s); return { x, y, dir, s, transform: g.attrs.transform };
});
const limbs = [];
for (const [width, js, gap] of [
  [5, [[40, 80], [60, 100]], undefined], [5, [[40, 80], [44, 100], [40, 118]], [0.4, 0.9]],
  [7, [[10, 10], [30, 40], [20, 70]], [2, 3]], [3.2, [[0, 0], [0, 30]], [0, 0]],
]) {
  const parent = node('g'), l = ink.limb(parent, width); l.draw(js, gap);
  const paths = l.g.children.map((c) => c.attrs.d);
  limbs.push({ width, joints: js, endGap: gap ?? null, paths });
}
const shoes = [[[40, 118.4], 0], [[40, 118.4], 15], [[55.5, 110], -12.5]].map(([ankle, toe]) => {
  const n = node('path'); ink.shoe(n, ankle, toe); return { ankle, toe, d: n.attrs.d };
});
const fmt = [0, 1.005, -3.14159, 12.3456, 1e-7].map((n) => ({ n, f: ink.f(n) }));
const pts = [[1, 2], [3.14159, -2.71828]].map((p) => ({ p, v: ink.pt(p) }));
const constants = { PEN: ink.PEN, PAPER: ink.PAPER, INK_DAY: ink.INK_DAY, INK: ink.INK };

const data = {
  source: {
    repository: 'https://github.com/jdhruv14/line-art-animation',
    commit: COMMIT,
    licence: 'MIT, Copyright (c) 2026 JDhruv14',
    sha256: Object.fromEntries(['lib/motion.ts', 'lib/gait.ts', 'lib/daynight.ts', 'lib/ink.ts', 'LICENSE'].map((f) => [f, sha(f)])),
  },
  generator: 'scripts/dev/lineart-reference/gen.mjs',
  tolerance: 1e-6,
  motion: { scalars, wobble, seeded, springs, pendulums, sequence: seq, curve: [curveRef, curveRef2] },
  gait: { presets: GAIT_PRESETS, cases: gaitCases },
  daynight: { palettes, ramps, nightTints, colour: colourFns },
  ink: { constants, joints, hangs, toScene, places, limbs, shoes, fmt, pts },
};
writeFileSync(out, JSON.stringify(data) + '\n');
console.log(`wrote ${out}`);

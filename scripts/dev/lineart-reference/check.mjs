// CFA4-LINEART-001, L0: measurement kit. Checks the reference JSON against the plan's L1 acceptance
// rules, independently of the original code, so a bad generation (or a later Rust regression
// against bad data) is caught. Needs Node >= 22.
//   node scripts/dev/lineart-reference/check.mjs docs/plans/CFA4-LINEART-001/lineart-reference.json
import { readFileSync } from 'node:fs';

const d = JSON.parse(readFileSync(process.argv[2], 'utf8'));
let failed = 0;
const ok = (cond, msg) => { if (!cond) { failed++; console.error('FAIL:', msg); } };
const near = (a, b, eps) => Math.abs(a - b) <= eps;

ok(d.source.commit === 'f9be468823ce9efa763be038dca1a90077d2404e', 'pinned commit');
ok(Object.keys(d.source.sha256).length === 5 && Object.values(d.source.sha256).every((h) => /^[0-9a-f]{64}$/.test(h)), 'source hashes');

// every number finite (JSON.stringify turns NaN/Infinity into null)
const nulls = [];
(function walk(x, p) {
  if (typeof x === 'number') ok(Number.isFinite(x), `finite ${p}`);
  else if (Array.isArray(x)) x.forEach((v, i) => walk(v, `${p}[${i}]`));
  else if (x && typeof x === 'object') for (const [k, v] of Object.entries(x)) walk(v, `${p}/${k}`);
  else if (x === null) nulls.push(p);
})(d, '');
const allowedNull = /(\/sequence\/samples\[\d+\]\/v|\/limbs\[\d+\]\/endGap)$/;
for (const p of nulls) ok(allowedNull.test(p), `unexpected null ${p}`);

// gait: the planted foot must move back at exactly the travel speed (rule 1), no sine bobbing (rule 4)
for (const c of d.gait.cases) {
  const { period, duty, stride, ground, toe } = c.options;
  ok(near(c.speed, stride / (duty * period), 1e-12), `speed formula ${JSON.stringify(c.opts)}`);
  const full = c.poses.slice(0, 64); // go = 1, phase i/64
  for (let i = 0; i < 64; i++) {
    const a = full[i], b = full[(i + 1) % 64];
    for (let k = 0; k < 2; k++) {
      // both samples well inside stance, before the heel starts to peel (u < duty - 0.14)
      const ua = (((a.phase + k * 0.5) % 1) + 1) % 1, ub = ua + 1 / 64;
      if (ub < duty - 0.14 - 1e-9) {
        ok(a.feet[k].stance && b.feet[k].stance, `stance flag ${c.opts.kind} ${i}/${k}`);
        const v = (b.feet[k].ankle[0] - a.feet[k].ankle[0]) / ((1 / 64) * period); // figure units / s
        ok(near(v, -c.speed, 1e-6), `planted foot speed ${c.opts.kind} ${i}/${k}: ${v} vs ${-c.speed}`);
        ok(near(a.feet[k].ankle[1], c.options.ankleY, 1e-9), `planted foot height ${c.opts.kind} ${i}/${k}`);
      }
    }
  }
  // knees always bend forward (+x of the hip-ankle midpoint); the thigh keeps its length
  // (the shin may stretch when a swinging foot is out of reach: the original clamps the knee solve)
  for (const p of c.poses) for (const f of p.feet) {
    ok(near(Math.hypot(f.knee[0] - p.hip[0], f.knee[1] - p.hip[1]), c.options.thigh, 1e-6), `thigh length ${c.opts.kind}`);
    ok(f.knee[0] >= (p.hip[0] + f.ankle[0]) / 2 - 1e-6, `knee forward ${c.opts.kind}`);
  }
  // go = 0: both feet at standstill, identical for every phase
  const g0 = c.poses.slice(128, 192);
  ok(g0.every((p) => near(p.feet[0].ankle[0], g0[0].feet[0].ankle[0], 1e-9) && near(p.feet[1].ankle[1], c.options.ankleY, 1e-9)), `go=0 standstill ${c.opts.kind}`);
  // phase wraps with period 1 (phase -0.3 == 0.7, 1.37 == 0.37)
  const [m, n] = [c.poses[192], c.poses[193]];
  ok(m.phase === -0.3 && n.phase === 1.37, 'wrap samples present');
}
// walk hip stays within a few units of rest (no big sine bob)
const walk = d.gait.cases[0];
ok(walk.poses.slice(0, 64).every((p) => Math.abs(p.bob) < 3), 'walk bob small');

// daynight: tau is periodic, ink flips from dark to light across the evening, indices in [0,1]
const pal = d.daynight.palettes;
const at = (tau) => pal.find((p) => near(p.tau, tau, 1e-12));
ok(near(at(0).paper[0], at(1).paper[0], 1e-9), 'palette periodic (0 vs 1)');
ok(at(0.5).inkT === 0 && at(0).inkT === 1, 'noon ink is day ink, midnight is night ink');
for (const p of pal) for (const k of ['inkT', 'lamp', 'night', 'sunset']) ok(p[k] >= 0 && p[k] <= 1, `${k} in [0,1] at ${p.tau}`);

// motion: damped systems settle, seeded values stay in range
ok(near(d.motion.springs[0].samples.at(-1).x, 1, 0.05), 'spring settles at target 1');
ok(Math.abs(d.motion.pendulums[0].samples.at(-1).a) < Math.abs(d.motion.pendulums[0].samples[0].a), 'free pendulum decays');
for (const s of d.motion.seeded) ok(s.values.every((v) => v >= s.a && v <= s.b), `seeded ${s.seed} in range`);

if (failed) { console.error(`${failed} check(s) failed`); process.exit(1); }
console.log('reference data OK');

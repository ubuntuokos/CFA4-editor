# cfa4-motion

F2 of `CFA4-FINAL-PLAN`: motion primitives, mapped onto the editor that already exists. Rule C-6: only what
is missing is built. Pure Rust (layer L2), no UI, no file or clock access; all time is `cfa4_time::Tick`.

## What the editor already has (not rebuilt)

| Primitive | Where it lives | Note |
|---|---|---|
| anchor, position, scale (uniform or width/height), rotation | effect `motion` and effect `transform` (`crates/project/src/effect.rs`) | keyframed; position is a point, `NaN` means "centre" |
| opacity | effect `opacity` (0–100 %) and `transform` | |
| motion blur | `transform` effect, `shutter_angle` / `shutter_override` | shutter-angle blur |
| easing | `Interpolation` (`crates/project/src/keyframe.rs`): Linear, Hold, Bezier (influence handles), AutoBezier, ContinuousBezier, EaseIn, EaseOut, Sine, Expo, Circ, Overshoot, Elastic, Bounce, Curve (free cubic Bézier, y handles in thousandths) | the curve of a segment is set by the key it *leaves* (and, for ease-in, by the key it arrives at) |
| mask | `crates/project/src/mask.rs`, keyframed path values | |
| layer order, blend mode | tracks and `opacity` effect | |
| 2.5D tilt | effect `basic_3d` (swivel, tilt, distance) | one plane only, no camera |
| text reveal | `text_animator` (Counter, Typewriter, Word by Word, Scramble) | whole-text reveal, no per-unit transform |
| blur | effect `gaussian_blur`, parameter `blurriness` | |

## What this crate adds

1. **Curved motion path** (`path`): waypoints with automatic smooth (Catmull-Rom) or explicit Bézier handles;
   constant speed along the arc length; `bake` / `bake_within` turn the path into position keys. The keys are
   written with the existing `put_keyframe`, so the result is native, editable keyframes and neither the
   project model nor the renderer changes (old projects open unchanged). `bake_within(tolerance)` picks the
   fewest keys (2, 3, 5, 9, …) whose chords stay within the tolerance of the curve.
2. **Stagger timing** (`stagger`): `unit_rank` (forward, reverse, from the centre, to the centre) and
   `unit_progress` in exact ticks. Drawing per-character motion is the typography phase (F6b); this is only the
   timing it will need.
3. **Repeater (Cloner)** (`repeater`): `count` copies by a layout (line, grid, circle/arc) with compounding scale and
   opacity steps, additive rotation, and a per-copy start delay in exact ticks (`Repeater::progress`, reusing the
   stagger ranks). Output is a list of `Instance` values; drawing them is the caller's job.
4. **Effector** (`effector`): a field (linear, radial, copy index, repeatable random from a seed) shaped by a falloff
   (linear, smooth, sharp, step) gives a weight `0..=1`; `weight * strength * delta` changes position, rotation, scale
   and opacity of each copy. `phase_at` sweeps the field in exact ticks.
5. **Trim path** (`trim`): start, end and offset (fractions of the length) over a `MotionPath`; on a closed path the
   window wraps into two spans. `TrimPath::blend` animates between two settings; `sample` gives the visible polylines.
6. **Golden tests** of the existing easing curves (`tests/golden/easing_curves.txt`) and of a baked path
   (`tests/golden/motion_path_s_curve.txt`). Re-bless with `CFA4_BLESS=1 cargo test -p cfa4-motion` and review
   the diff.

## Mapping: recipe (`cfa4-recipe`, F1) → native parameters

A recipe step animates one property of one slot; each key has a time relative to the step start, a value and
an easing "from the previous key to this one". The native target is a clip effect parameter.

| Recipe property | Native parameter | Conversion |
|---|---|---|
| `position_x`, `position_y` | `transform`/`motion` effect, `position` (one point) | the two properties of a target are combined into one point; a missing axis keeps its static value |
| `scale_x`, `scale_y` | `scale_width` and `scale` (height) with `uniform_scale` off; one axis only → keep the other | recipe 1.0 = 100 % (×100) |
| `rotation` | `rotation` | degrees, unchanged |
| `opacity` | `opacity` | recipe 0–1 → 0–100 % (×100) |
| `blur` | `gaussian_blur`, `blurriness` | unchanged |
| `anchor_x`, `anchor_y` (schema 2) | `motion`, `anchor` (one point) | pixels, unchanged; an axis with no track stays "auto" |
| `shutter_angle` (schema 2) | `transform`, `shutter_angle` (with `shutter_override` on) | degrees, unchanged |
| `swivel`, `tilt`, `distance` (schema 2) | `basic_3d`, same names | degrees, degrees, pixels; unchanged |
| `position_path` (schema 2) | `motion`, `position`, baked keys | `MotionPath::bake_within`, 0.5 px |
| key time | keyframe time | `step.start + key.at`, ticks, exact; clip time = recipe time + placement offset |
| curved path (new) | `position`, baked keys | `MotionPath::bake_within` |

Easing of the recipe key arriving at a value (recipe wording: `ease_in` = slow start, `ease_out` = slow end,
the CSS reading; the F1 schema names the curves but does not define the direction, so this mapping fixes it):

| Recipe easing | Native keyframes of the segment (from key *a* to key *b*) |
|---|---|
| `linear` | *a* = `Linear` |
| `ease_in` (slow start) | *a* = `EaseOut` (the key leaves slowly) |
| `ease_out` (slow end) | *a* = `Linear`, *b* = `EaseIn` (the key arrives slowly) |
| `ease_in_out` | *a* = `Bezier` (smooth both ends; verified symmetric in the golden file) |
| `hold` | *a* = `Hold` |
| `sine`, `expo`, `circ` (schema 2) | *a* = `Sine`, `Expo`, `Circ` (shapes the whole segment) |
| `back`, `elastic`, `bounce` (schema 2) | *a* = `Overshoot`, `Elastic`, `Bounce` (leave the value range on purpose) |
| `ease_in_out` with `influence [o, i]` (schema 2) | as `ease_in_out`, with *a* `out_influence` = o and *b* `in_influence` = i |

The mapping rule is documented here and checked on the native side by the easing golden; the executable
adapter that applies a recipe to a clip is an F4/F5 step (it needs the Timeline Adapter and the approval core
from F4, and `cfa4-recipe` itself, which F1 delivers in its own pull request).

## Cloner and Effector in the editor (`motion.cloner`)

`crates/engine/src/cloner.rs` calls the repeater and the effector: `motion.cloner` (Clip ▸ Motion ▸ Cloner…)
turns one video clip into `count` ordinary clips, each on a new video track above the others, with the Motion
position, rotation, scale and the Opacity the repeater (and the optional effector) gives it. Copy 0 is the
original. A value the clip already animates stays animated (every keyframe gets the change). The copies are plain
clips, so the render, the export and the undo stack need no change. The trim path is not wired: the editor has no
path or shape layer to draw it on (it waits for the VFX-001 shape layer).

## Not built here, and why (registered, not forgotten)

| Primitive | Status | Reason |
|---|---|---|
| per-character transform and opacity (text motion rendering) | open → F6b | needs the text layout and render path of the typography phase; the timing is done here |
| 2.5D camera and depth layers (parallax) | open, needs an owner decision | touches `crates/render` and may overlap VFX-001 (rule R1.4): the owner of that project must be asked before it is built |
| automatic repeat and loop-point detection (MoviePy principle) | open, optional | the plan requires a separate approval first |
| layer parenting (a null object that moves its children) | not found in the editor | to be confirmed against the project model before a decision |

No donor code or runtime is used (F2 acceptance).

## Basic particle emitter (`particles`, N-7)

`ParticleEmitter::particles_at(tick, limit)` returns the particles alive at one instant: particle `i` is born at
`i / rate` seconds and its place, size and colour are closed-form functions of the emitter's numbers, a seed and
its age, so a frame needs no earlier frame and every machine draws the same one. It has a speed with a random
share, a direction cone, gravity and wind (a vector), a size curve and a colour curve (start → end, optional
fade) and two shapes (soft sprite, one-pixel point). At most `MAX_PARTICLES` (20 000) particles per frame, the
newest ones; every number is validated and a bad one is an error, never a panic. There is no module graph and no
event system. `cfa4_render` draws it as the `particles` effect (new parameters: Wind, Size at End of Life, Shape,
Change Color Over Life, End Color; the defaults keep old projects as they were), and `motion.particles`
(Clip ▸ Motion ▸ Particle Emitter…) puts the effect on a clip with the given numbers in one undo step.

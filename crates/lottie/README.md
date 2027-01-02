# cfa4-lottie

Lottie animations for CFA4's graphic layers (credits plan CFA4-TITLE-CREDITS-001, chapter 21, C26a).

- `parse` reads Lottie JSON (the Lottie Animation Community format, as written by Glaxnimate and
  other tools) into a bounded model. Every input is hostile: sizes, counts, nesting and numbers are
  checked, and what is not supported is reported as a `Warning`, never silently dropped.
- `dotlottie::pick` picks the animation of a dotLottie package from its `manifest.json`;
  the caller opens the ZIP (the engine uses its own bounded reader).
- `eval::frame` evaluates the animation at a frame into a tree of layers with transformed paths and
  paints (solid colours, gradients, strokes), masks, mattes and blend modes, plus image and text
  placements. Rasterising is the renderer's job (`cfa4-render`).

Never run: expressions (`x`) and effects (`ef`) are ignored with a warning; external and network
asset paths are never opened (only embedded `data:` images are kept, undecoded).

Source: the public Lottie specification (lottie.github.io/lottie-spec); no other implementation's
code was read.

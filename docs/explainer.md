# Explainer videos

`explainer.build` makes a narrated explainer video from a scene list in one undo step, and
`explainer.update` follows a changed list (CFA4-EXPLAINER-VIDEO-001 EX3). In the Qt6 GUI:
**Graphics and Titles ▸ Build Explainer Video** opens the script window: choose the JSON file,
check the preview, then **Build** (a new video) or **Update** (one the sequence already has).

## Scene list

```json
{
  "version": 1,
  "name": "Intro",
  "captions": true,
  "scenes": [
    {"id": "hello", "narration": "Meet CFA4. [cue name] It edits video.",
     "template": "builtin:lower-third-slab", "values": {"name": "CFA4"},
     "reveal": [{"layer": "Name", "cue": "name"}], "tailSeconds": 0.5}
  ]
}
```

Optional: `voice`, `pace` (0.5–2), `videoTrack` (`V1`), `audioTrack` (`A1`), and per scene
`transition: {"recipe": id, "params": {}}` (not on the first scene; a transition recipe loaded with
`recipe.loadDir`). At most 200 scenes and 4 MiB; an unknown key, template, layer or cue is refused
and nothing changes. A scene lasts as long as its speech plus `tailSeconds`.

Cues (`reveal`) and captions need word times, which the natural voices give; the built-in formant
voices do not, so such a list is refused with them.

## Templates

Six built-in scenes, each with a landscape (16:9) and a portrait (9:16) layout chosen by the frame:

| `template` | Items (`values`) | Layers to `reveal` |
|---|---|---|
| `builtin:explain-process` | `title`, `step_1`…`step_6`, `show_1`…`show_6` (1–3 shown) | `Step 1`…`Step 6` |
| `builtin:explain-comparison` | `title`, `left_heading`, `left_1`…`left_3`, the same for `right` | `Left`, `Right`, `Left 1`…`Right 3` |
| `builtin:explain-timeline` | `title`, `event_1`…`event_5`, `show_1`…`show_5` (1–3 shown) | `Event 1`…`Event 5` |
| `builtin:explain-number` | `title`, `number`, `caption` | `Title`, `Number`, `Caption` |
| `builtin:explain-list` | `title`, `point_1`…`point_5`, `show_1`…`show_5` (1–3 shown) | `Point 1`…`Point 5` |
| `builtin:explain-architecture` | `title`, `box_1`…`box_4`, `show_1`…`show_4` | `Box 1`…`Box 4` |

An item is a group, so revealing `Step 2` or `Box 3` also brings the arrow that leads to it. The
fields hold about 40 characters; check longer text with **Check Text Legibility**.

## Commands

- `explainer.build {"script": {…} | "path": str, "time": ticks?, "dryRun": bool?}`
- `explainer.update {"script" | "path", "dryRun": bool?}`: scenes are matched by `id`. A changed
  narration is spoken again and the later scenes move; a template property changed by hand is kept
  (with a warning); another template for a scene, or a changed transition, needs a new build.
- `explainer.cancel {}` (the window's **Cancel** button): stops a running build or update between
  two scenes; nothing it made stays. Only `cfa4-cli serve`, which the Qt6 GUI drives, reads it
  while the other command is still running.

The reply lists each scene's start, duration, clip ids and warnings.

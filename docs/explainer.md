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

## Commands

- `explainer.build {"script": {…} | "path": str, "time": ticks?, "dryRun": bool?}`
- `explainer.update {"script" | "path", "dryRun": bool?}`: scenes are matched by `id`. A changed
  narration is spoken again and the later scenes move; a template property changed by hand is kept
  (with a warning); another template for a scene, or a changed transition, needs a new build.

The reply lists each scene's start, duration, clip ids and warnings.

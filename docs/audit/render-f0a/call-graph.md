# Render-terület: géppel generált call graph és típustérkép (F0a)

> **Generált fájl, kézzel ne szerkeszd.** Forrás: `python/cfa4_devtools/render_inventory.py`
> (`CFA4-RENDER-INTEGRATION-PLAN-001`, F0a 4. feladat). Újragenerálás:
> `python3 python/cfa4_devtools/render_inventory.py`; frissesség: `--check`.
> Statikus, modulszintű gráf: egy másik crate elemére való hivatkozás él, függetlenül attól,
> hogy egy adott úton meghívódik-e. Tesztek, benchek, példák és kommentsorok kimaradnak.

## 1. Crate-függőségek (workspace-en belül, a render-területen)

```mermaid
graph LR
  cfa4_cli --> cfa4_audio_dsp
  cfa4_cli --> cfa4_engine
  cfa4_cli --> cfa4_export
  cfa4_cli --> cfa4_ffmpeg
  cfa4_cli --> cfa4_frame
  cfa4_cli --> cfa4_gpu
  cfa4_cli --> cfa4_gstreamer
  cfa4_cli --> cfa4_media
  cfa4_cli --> cfa4_project
  cfa4_cli --> cfa4_qc
  cfa4_cli --> cfa4_render
  cfa4_cli --> cfa4_route
  cfa4_cli --> cfa4_time
  cfa4_engine --> cfa4_audio_dsp
  cfa4_engine --> cfa4_color
  cfa4_engine --> cfa4_export
  cfa4_engine --> cfa4_frame
  cfa4_engine --> cfa4_geom
  cfa4_engine --> cfa4_media
  cfa4_engine --> cfa4_project
  cfa4_engine --> cfa4_qc
  cfa4_engine --> cfa4_render
  cfa4_engine --> cfa4_route
  cfa4_engine --> cfa4_smart_edit
  cfa4_engine --> cfa4_time
  cfa4_export --> cfa4_audio_dsp
  cfa4_export --> cfa4_color
  cfa4_export --> cfa4_frame
  cfa4_export --> cfa4_geom
  cfa4_export --> cfa4_media
  cfa4_export --> cfa4_project
  cfa4_export --> cfa4_render
  cfa4_export --> cfa4_smart_edit
  cfa4_export --> cfa4_time
  cfa4_ffmpeg --> cfa4_audio_dsp
  cfa4_ffmpeg --> cfa4_color
  cfa4_ffmpeg --> cfa4_export
  cfa4_ffmpeg --> cfa4_frame
  cfa4_ffmpeg --> cfa4_media
  cfa4_ffmpeg --> cfa4_qc
  cfa4_ffmpeg --> cfa4_route
  cfa4_ffmpeg --> cfa4_time
  cfa4_frame --> cfa4_color
  cfa4_frame --> cfa4_time
  cfa4_golden --> cfa4_metrics
  cfa4_gpu --> cfa4_color
  cfa4_gpu --> cfa4_frame
  cfa4_gpu --> cfa4_geom
  cfa4_gpu --> cfa4_project
  cfa4_gpu --> cfa4_render
  cfa4_gpu --> cfa4_time
  cfa4_gstreamer --> cfa4_color
  cfa4_gstreamer --> cfa4_frame
  cfa4_gstreamer --> cfa4_media
  cfa4_gstreamer --> cfa4_time
  cfa4_media --> cfa4_color
  cfa4_media --> cfa4_frame
  cfa4_media --> cfa4_time
  cfa4_metrics --> cfa4_color
  cfa4_project --> cfa4_color
  cfa4_project --> cfa4_geom
  cfa4_project --> cfa4_media
  cfa4_project --> cfa4_time
  cfa4_qc --> cfa4_audio_dsp
  cfa4_qc --> cfa4_color
  cfa4_qc --> cfa4_frame
  cfa4_qc --> cfa4_media
  cfa4_qc --> cfa4_time
  cfa4_render --> cfa4_audio_dsp
  cfa4_render --> cfa4_color
  cfa4_render --> cfa4_frame
  cfa4_render --> cfa4_geom
  cfa4_render --> cfa4_media
  cfa4_render --> cfa4_project
  cfa4_render --> cfa4_time
  cfa4_smart_edit --> cfa4_route
  cfa4_smart_edit --> cfa4_time
```

| Crate | Könyvtár | Leírás |
|---|---|---|
| `cfa4-audio-dsp` | `crates/audio-dsp` | Real-time audio DSP for CFA4: BS.1770 / EBU R128 loudness metering and audio effects |
| `cfa4-cli` | `apps/cfa4-cli` | CFA4 headless CLI and MCP server |
| `cfa4-color` | `crates/color` |  |
| `cfa4-engine` | `crates/engine` | CFA4 engine façade: session, command registry, history, media pool |
| `cfa4-export` | `crates/export` | Export pipeline: parallel render → encode → mux, presets, progress/cancel |
| `cfa4-ffmpeg` | `crates/ffmpeg` | FFmpeg supplementary media backend for CFA4 (layer L5): probes the FFmpeg the build links, opens media the Rust engine cannot open and decodes it at its native bit depth, as a fallback behind the own engine (ADR 0005) |
| `cfa4-frame` | `crates/frame` | Video frames and audio buffers with explicit colour metadata |
| `cfa4-geom` | `crates/geom` |  |
| `cfa4-golden` | `crates/golden` | Golden-image tests for the CPU renderer/compositor and GPU-vs-CPU parity (test-only crate) |
| `cfa4-gpu` | `crates/gpu` | wgpu compositor: YUV/RGB layer sampling, linear-light premultiplied compositing in WGSL |
| `cfa4-gstreamer` | `crates/gstreamer` | Optional GStreamer backend for CFA4 (layer L5): probes the system's GStreamer installation and reads media information through it, as a supplement to the Rust media engine |
| `cfa4-media` | `crates/media` | Media sources: probing, decoding traits, frame cache, generators, stills |
| `cfa4-metrics` | `crates/metrics` |  |
| `cfa4-project` | `crates/project` | CFA4 document model: projects, bins, clips, sequences, tracks, effects, keyframes, markers |
| `cfa4-qc` | `crates/qc` | CFA4 media quality control (layer L3): versioned QC report schema, QC profiles with thresholds, file hashing, verdicts that never pass a skipped or missing mandatory check |
| `cfa4-render` | `crates/render` | Sequence evaluation and CPU reference compositor (linear-light premultiplied f32) |
| `cfa4-route` | `crates/route` | CFA4 compute router (layer L1): per-task choice of GPU, NPU or CPU backend from a routing table, the device inventory and user preferences, with recorded reasons and fallback order |
| `cfa4-smart-edit` | `crates/smart-edit` | CFA4 Smart Cut / Smart Render planning (layer L3): media capability registry, GOP indexing and render plans for lossless packet-copy and boundary re-encode exports |
| `cfa4-testkit` | `crates/testkit` | Test-only helpers: ffmpeg/ffprobe and AVM (AV2) oracle discovery, fixture directories, golden-image comparison |
| `cfa4-time` | `crates/time` |  |

## 2. Modulszintű hivatkozások crate-ek között

| Modul | Hivatkozott crate | Elemek |
|---|---|---|
| `cfa4-cli/binaural.rs` | `cfa4-engine` | `Session` |
| `cfa4-cli/binaural.rs` | `cfa4-export` | `SampleFormat`, `write_wav` |
| `cfa4-cli/binaural.rs` | `cfa4-project` | `ItemId` |
| `cfa4-cli/camera_host.rs` | `cfa4-engine` | `camera_hw` |
| `cfa4-cli/codecs_cmd.rs` | `cfa4-export` | `Format`, `available` |
| `cfa4-cli/codecs_cmd.rs` | `cfa4-gstreamer` | `compiled_in`, `probe` |
| `cfa4-cli/engine_log.rs` | `cfa4-engine` | `settings` |
| `cfa4-cli/ff_args.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-cli/ff_cmd.rs` | `cfa4-time` | `TICKS_PER_SECOND`, `Tick` |
| `cfa4-cli/gpu_multi.rs` | `cfa4-gpu` | `export_renderer`, `multi`, `transfer` |
| `cfa4-cli/gpu_transfer.rs` | `cfa4-gpu` | `export_renderer`, `transfer` |
| `cfa4-cli/main.rs` | `cfa4-engine` | `Session`, `agent_host`, `autosave`, `caption_revision`, `media_pool`, `render`, `render_sliced`, `security` |
| `cfa4-cli/main.rs` | `cfa4-export` | `FrameRenderer`, `register_frame_renderer` |
| `cfa4-cli/main.rs` | `cfa4-ffmpeg` | `EXTRA_AUDIO_EXTENSIONS`, `EXTRA_VIDEO_EXTENSIONS`, `register`, `register_status` |
| `cfa4-cli/main.rs` | `cfa4-frame` | `PixelData`, `VideoFrame` |
| `cfa4-cli/main.rs` | `cfa4-gpu` | `ExportRenderer`, `multi`, `register_adapter_selector` |
| `cfa4-cli/main.rs` | `cfa4-gstreamer` | `EXTRA_AUDIO_EXTENSIONS`, `EXTRA_VIDEO_EXTENSIONS`, `register`, `register_status` |
| `cfa4-cli/main.rs` | `cfa4-media` | `FrameRequest` |
| `cfa4-cli/main.rs` | `cfa4-project` | `ItemId`, `Project` |
| `cfa4-cli/main.rs` | `cfa4-render` | `Image`, `RenderOptions`, `SourceProvider` |
| `cfa4-cli/main.rs` | `cfa4-time` | `Tick` |
| `cfa4-cli/media_ops.rs` | `cfa4-ffmpeg` | `MIN_VERSION` |
| `cfa4-cli/probe.rs` | `cfa4-media` | `MediaInfo`, `MediaSource`, `encrypted`, `open_with_fallback`, `reader`, `sequence`, `wav` |
| `cfa4-cli/probe.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-cli/qc.rs` | `cfa4-qc` | `Checkpoint`, `Expectation`, `check_file_resumable`, `profile`, `report`, `userdir` |
| `cfa4-cli/serve.rs` | `cfa4-audio-dsp` | `LoudnessMeter`, `channels` |
| `cfa4-cli/serve.rs` | `cfa4-engine` | `DisplayRenderer`, `Event`, `Lut`, `clip_ops`, `hardware_prefs`, `mixer`, `voiceover` |
| `cfa4-cli/serve.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-cli/serve.rs` | `cfa4-gpu` | `ExportRenderer` |
| `cfa4-cli/serve.rs` | `cfa4-media` | `cancel`, `wav` |
| `cfa4-cli/serve.rs` | `cfa4-project` | `ItemId`, `ItemKind`, `Project`, `par_ratio` |
| `cfa4-cli/serve.rs` | `cfa4-render` | `Image`, `RenderOptions`, `SourceProvider`, `assist`, `audio`, `mixer`, `render_item` |
| `cfa4-cli/serve.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND`, `Tick`, `parse_time_display` |
| `cfa4-cli/serve_feedback.rs` | `cfa4-engine` | `control_surfaces`, `surface_runtime` |
| `cfa4-cli/serve_feedback.rs` | `cfa4-time` | `FrameRate`, `frames_to_fields` |
| `cfa4-cli/serve_graphics.rs` | `cfa4-engine` | `Session`, `graphic_manual_of` |
| `cfa4-cli/serve_graphics.rs` | `cfa4-project` | `ClipId`, `EffectInstance`, `TrackItem`, `effect`, `graphic`, `gtemplate` |
| `cfa4-cli/serve_graphics.rs` | `cfa4-time` | `Tick` |
| `cfa4-cli/serve_live.rs` | `cfa4-engine` | `Session`, `live`, `studio` |
| `cfa4-cli/serve_live.rs` | `cfa4-project` | `SourceKind`, `studio` |
| `cfa4-cli/serve_lumetri.rs` | `cfa4-engine` | `Session`, `grade_exchange` |
| `cfa4-cli/serve_lumetri.rs` | `cfa4-project` | `ClipId`, `Param` |
| `cfa4-cli/serve_lumetri.rs` | `cfa4-render` | `effects`, `lumetri_presets`, `luts` |
| `cfa4-cli/serve_lumetri.rs` | `cfa4-time` | `Tick` |
| `cfa4-cli/serve_media_browser.rs` | `cfa4-engine` | `Session`, `media_browser` |
| `cfa4-cli/serve_media_browser.rs` | `cfa4-media` | `MediaInfo` |
| `cfa4-cli/serve_media_browser.rs` | `cfa4-project` | `ItemId` |
| `cfa4-cli/serve_media_browser.rs` | `cfa4-render` | `render_item` |
| `cfa4-cli/serve_media_browser.rs` | `cfa4-testkit` | `fixtures_dir`, `golden` |
| `cfa4-cli/serve_media_browser.rs` | `cfa4-time` | `Tick` |
| `cfa4-cli/serve_monitor.rs` | `cfa4-media` | `MediaSource` |
| `cfa4-cli/serve_multicam.rs` | `cfa4-engine` | `Session`, `multicam` |
| `cfa4-cli/serve_multicam.rs` | `cfa4-project` | `ItemId` |
| `cfa4-cli/serve_multicam.rs` | `cfa4-render` | `multicam` |
| `cfa4-cli/serve_multicam.rs` | `cfa4-time` | `Tick` |
| `cfa4-cli/serve_project.rs` | `cfa4-engine` | `Session`, `keyboard`, `project_panel`, `saved_colors` |
| `cfa4-cli/serve_project.rs` | `cfa4-media` | `Generator`, `MediaKind` |
| `cfa4-cli/serve_project.rs` | `cfa4-project` | `Bin` |
| `cfa4-cli/serve_project.rs` | `cfa4-render` | `offline` |
| `cfa4-cli/serve_project.rs` | `cfa4-time` | `Tick` |
| `cfa4-cli/serve_record.rs` | `cfa4-engine` | `Session` |
| `cfa4-cli/serve_scopes.rs` | `cfa4-engine` | `Session`, `scopes` |
| `cfa4-cli/serve_scopes.rs` | `cfa4-time` | `Tick` |
| `cfa4-cli/serve_shuttle.rs` | `cfa4-audio-dsp` | `AudioEffect` |
| `cfa4-cli/serve_surface.rs` | `cfa4-engine` | `EngineError`, `Session`, `control_surfaces`, `gesture_evdev`, `surface_osc_lan`, `surface_project` |
| `cfa4-cli/serve_tcsync.rs` | `cfa4-engine` | `Session` |
| `cfa4-cli/serve_tcsync.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-cli/serve_text.rs` | `cfa4-engine` | `Session`, `transcript` |
| `cfa4-cli/serve_text.rs` | `cfa4-project` | `CaptionFormat`, `graphic` |
| `cfa4-cli/serve_text.rs` | `cfa4-time` | `Tick` |
| `cfa4-cli/serve_tts.rs` | `cfa4-engine` | `Session` |
| `cfa4-cli/serve_viewport3d.rs` | `cfa4-engine` | `Session`, `viewport3d`, `viewport3d_geometry` |
| `cfa4-cli/serve_viewport3d.rs` | `cfa4-gpu` | `Orbit` |
| `cfa4-cli/serve_viewport3d.rs` | `cfa4-time` | `Tick` |
| `cfa4-cli/settings_cmd.rs` | `cfa4-engine` | `Session`, `autosave` |
| `cfa4-cli/settings_cmd.rs` | `cfa4-media` | `set_backend_enabled` |
| `cfa4-cli/settings_cmd.rs` | `cfa4-route` | `Backend`, `DeviceId`, `Error`, `Preferences`, `catalog`, `coverage`, `gpu_unlock`, `memory`, `probe`, `rocm`, `tablets`, `usb` |
| `cfa4-cli/studio_feeds.rs` | `cfa4-media` | `FrameRequest`, `MediaSource` |
| `cfa4-cli/studio_feeds.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND`, `Tick` |
| `cfa4-engine/aaf_omf.rs` | `cfa4-export` | `ExportSettings`, `Format`, `OutputSink`, `export` |
| `cfa4-engine/aaf_omf.rs` | `cfa4-project` | `BinId`, `ClipId` |
| `cfa4-engine/aaf_omf.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/adm_swap.rs` | `cfa4-media` | `adm` |
| `cfa4-engine/as02_import.rs` | `cfa4-project` | `BinId` |
| `cfa4-engine/as02_import.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/atrac_convert.rs` | `cfa4-export` | `Progress`, `Report`, `write_wav` |
| `cfa4-engine/atrac_convert.rs` | `cfa4-media` | `open_path` |
| `cfa4-engine/atrac_convert.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-engine/auto_previews.rs` | `cfa4-render` | `preview` |
| `cfa4-engine/auto_previews.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-engine/autosave.rs` | `cfa4-media` | `reader` |
| `cfa4-engine/autosave.rs` | `cfa4-project` | `AudioType`, `EssentialSound`, `Project` |
| `cfa4-engine/background_fx.rs` | `cfa4-project` | `ClipId` |
| `cfa4-engine/beat_markers.rs` | `cfa4-audio-dsp` | `remix` |
| `cfa4-engine/beat_markers.rs` | `cfa4-project` | `ClipId`, `TrackItem` |
| `cfa4-engine/beat_markers.rs` | `cfa4-render` | `remix` |
| `cfa4-engine/beat_markers.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/calibration_noise.rs` | `cfa4-qc` | `pink2095` |
| `cfa4-engine/caption_revision.rs` | `cfa4-project` | `Caption`, `ClipId` |
| `cfa4-engine/captions.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/captions.rs` | `cfa4-media` | `SharedReader` |
| `cfa4-engine/captions.rs` | `cfa4-project` | `Caption`, `CaptionAlign`, `ItemId`, `Keyframe`, `ReviewState`, `Track`, `TrackId`, `resolve_auto_points` |
| `cfa4-engine/captions.rs` | `cfa4-time` | `FrameRate`, `Tick`, `TimeRange` |
| `cfa4-engine/captions_titles.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/clip_ops.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/clip_ops.rs` | `cfa4-media` | `AudioStreamInfo`, `Generator`, `MediaInfo`, `MediaKind`, `VideoStreamInfo`, `wav` |
| `cfa4-engine/clip_ops.rs` | `cfa4-project` | `Bin`, `EffectInstance`, `HexColor`, `Marker`, `Param`, `graphic`, `resolve_auto_points` |
| `cfa4-engine/clip_ops.rs` | `cfa4-render` | `source_size` |
| `cfa4-engine/clip_ops.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/cloner.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/cloner.rs` | `cfa4-project` | `ClipId`, `Track`, `TrackId`, `TrackItem` |
| `cfa4-engine/cloner.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-engine/color.rs` | `cfa4-color` | `ColorSpace`, `Transfer`, `clf_broadcast` |
| `cfa4-engine/color.rs` | `cfa4-export` | `encode_png` |
| `cfa4-engine/color.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/color.rs` | `cfa4-media` | `AudioStreamInfo`, `camera_meta` |
| `cfa4-engine/color.rs` | `cfa4-project` | `ClipId`, `DnxConventions`, `EffectInstance`, `MAX_LUT_TEXT_BYTES`, `MAX_PIXEL_ASPECT`, `MediaClip`, `MediaRef`, `Param`, `TrackItem`, `checked_par` |
| `cfa4-engine/color.rs` | `cfa4-render` | `RenderOptions`, `color_match`, `colorman`, `lumetri_cube`, `lumetri_presets`, `luts`, `render_clip`, `render_sequence` |
| `cfa4-engine/color.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/commands.rs` | `cfa4-color` | `WorkingSpace`, `parse_hex`, `to_hex` |
| `cfa4-engine/commands.rs` | `cfa4-export` | `frame_span` |
| `cfa4-engine/commands.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/commands.rs` | `cfa4-media` | `DemoScene`, `Generator`, `MAX_AUDIO_STREAMS`, `MediaKind`, `SharedSource`, `backend_reports`, `fallbacks`, `generators`, `importable_extensions`, `is_importable`, `sequence` |
| `cfa4-engine/commands.rs` | `cfa4-project` | `Bin`, `BinEntry`, `BinId`, `EffectDef`, `EffectInstance`, `EffectKind`, `HexColor`, `IngestAction`, `IngestSettings`, `Interpolation`, `ItemId`, `Keyframe`, `MediaIdentity`, `Param`, `ParamDef`, `ParamKind`, `ParamValue`, `Project`, `ProjectItem`, `Sequence`, `Shared`, `TimeInterpolation`, `Track`, `TrackItem`, `Transition`, `TransitionId`, `conformed_size`, `effect`, `effect_defs`, `find_effect`, `graphic`, `graphic_design`, `keyframe`, `mask`, `mixer`, `plain_text`, `remap_parents`, `sane_par`, `vtransition` |
| `cfa4-engine/commands.rs` | `cfa4-render` | `luts`, `source_size` |
| `cfa4-engine/commands.rs` | `cfa4-route` | `report` |
| `cfa4-engine/commands.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND`, `TimeDisplay`, `TimeRange` |
| `cfa4-engine/contact_sheet.rs` | `cfa4-media` | `pending` |
| `cfa4-engine/contact_sheet.rs` | `cfa4-project` | `ItemId`, `ItemKind` |
| `cfa4-engine/contact_sheet.rs` | `cfa4-qc` | `picture` |
| `cfa4-engine/contact_sheet.rs` | `cfa4-render` | `RenderOptions`, `render_item`, `render_sequence` |
| `cfa4-engine/contact_sheet.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/copy_commands.rs` | `cfa4-export` | `Progress`, `atomic`, `copy`, `mpegts_profile` |
| `cfa4-engine/credits.rs` | `cfa4-audio-dsp` | `remix` |
| `cfa4-engine/credits.rs` | `cfa4-export` | `encode_png` |
| `cfa4-engine/credits.rs` | `cfa4-geom` | `Affine`, `Vec2` |
| `cfa4-engine/credits.rs` | `cfa4-media` | `open_path`, `still` |
| `cfa4-engine/credits.rs` | `cfa4-project` | `ClipId`, `EffectKind`, `GraphicMeta`, `ItemKind`, `Label`, `Param`, `ParamValue`, `Project`, `Track`, `TrackId`, `TrackItem`, `TrackKind`, `Transition`, `TransitionId`, `find_effect`, `graphic`, `graphic_design`, `gtemplate`, `vtransition` |
| `cfa4-engine/credits.rs` | `cfa4-render` | `SourceProvider`, `audio`, `graphic_clip`, `image` |
| `cfa4-engine/credits.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND`, `Tick`, `TimeRange` |
| `cfa4-engine/dcp_export.rs` | `cfa4-export` | `DcpAspect`, `DcpStereo`, `dcp_export_rate`, `export_range` |
| `cfa4-engine/dcp_export.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/dcp_export.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/dcp_import.rs` | `cfa4-project` | `BinId`, `MediaRef` |
| `cfa4-engine/dcp_import.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/dcp_repair.rs` | `cfa4-export` | `Progress`, `Report` |
| `cfa4-engine/dcp_validation.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/dcpomatic.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/dcpomatic_export.rs` | `cfa4-export` | `DcpAspect`, `DcpImmersive`, `DcpResolution`, `DcpStereo`, `ExportSettings`, `Progress`, `Report`, `dcp_content_kind`, `dcp_language`, `dcp_subtitle_language`, `export`, `export_range`, `format_bytes` |
| `cfa4-engine/dcpomatic_export.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/delivery_check.rs` | `cfa4-geom` | `Rect` |
| `cfa4-engine/delivery_check.rs` | `cfa4-project` | `ItemKind`, `graphic` |
| `cfa4-engine/delivery_check.rs` | `cfa4-render` | `graphic_clip`, `placement_matrix`, `source_par` |
| `cfa4-engine/delivery_check.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/demo.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/demo.rs` | `cfa4-media` | `DemoScene`, `MediaKind`, `generators` |
| `cfa4-engine/demo.rs` | `cfa4-project` | `ClipId` |
| `cfa4-engine/demo.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/dialog_defaults.rs` | `cfa4-color` | `ColorPipeline`, `WorkingSpace`, `to_hex` |
| `cfa4-engine/dialog_defaults.rs` | `cfa4-media` | `Generator` |
| `cfa4-engine/dialog_defaults.rs` | `cfa4-project` | `AudioChannelMap`, `EffectInstance`, `FieldProcessing`, `FindOp`, `MediaRef`, `TimeInterpolation`, `find` |
| `cfa4-engine/dialog_defaults.rs` | `cfa4-time` | `TimeDisplay`, `format_time`, `format_timecode_frames` |
| `cfa4-engine/essential_sound.rs` | `cfa4-audio-dsp` | `LoudnessMeter`, `ducking`, `normalize_gain_db` |
| `cfa4-engine/essential_sound.rs` | `cfa4-project` | `ClipId`, `essential` |
| `cfa4-engine/essential_sound.rs` | `cfa4-render` | `SourceProvider`, `audio` |
| `cfa4-engine/essential_sound.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/explainer.rs` | `cfa4-project` | `ClipId`, `TrackItem`, `graphic`, `gtemplate` |
| `cfa4-engine/explainer.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/export_queue_store.rs` | `cfa4-export` | `ExportSettings` |
| `cfa4-engine/export_queue_store.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/export_tools.rs` | `cfa4-export` | `BitrateMode`, `DCP_CONTENT_KINDS`, `DcpAspect`, `DcpClosedText`, `DcpImmersive`, `DcpResolution`, `DcpStereo`, `Encryption`, `Exporter`, `HardwareQualityTuning`, `HlsAudioRendition`, `HlsRung`, `IMF_CONTENT_KINDS`, `IMF_TIMED_TEXT_KINDS`, `IabFallback`, `Mpeg2Container`, `OutputSink`, `Progress`, `Report`, `available`, `builtin_presets`, `dcp_content_kind`, `dcp_isdcf_date`, `dcp_isdcf_name`, `dcp_language`, `dcp_subtitle_language`, `default_hls_ladder`, `export`, `export_range`, `frame_span`, `hardware_caps`, `hls_rung_kbps`, `imf_content_kind`, `presets`, `probe_iab_source`, `stepped`, `unavailable_reason`, `validate_range` |
| `cfa4-engine/export_tools.rs` | `cfa4-project` | `ItemId`, `Sequence`, `legacy` |
| `cfa4-engine/export_tools.rs` | `cfa4-qc` | `QcProfile` |
| `cfa4-engine/export_tools.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/expr.rs` | `cfa4-project` | `expr` |
| `cfa4-engine/expr.rs` | `cfa4-qc` | `hash` |
| `cfa4-engine/external_import.rs` | `cfa4-project` | `ExternalRecord`, `Project`, `external` |
| `cfa4-engine/external_import.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/eyedropper.rs` | `cfa4-color` | `WorkingSpace`, `linear_to_srgb_u8`, `srgb_u8_to_linear_table` |
| `cfa4-engine/eyedropper.rs` | `cfa4-project` | `ClipId`, `ItemId`, `ParamValue`, `mask` |
| `cfa4-engine/eyedropper.rs` | `cfa4-render` | `Image`, `RenderOptions`, `render_sequence` |
| `cfa4-engine/eyedropper.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/fx_editor.rs` | `cfa4-project` | `EffectInstance`, `Param`, `effect` |
| `cfa4-engine/fx_editor.rs` | `cfa4-render` | `audio_fx` |
| `cfa4-engine/fx_editor.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/gate.rs` | `cfa4-media` | `MediaKind` |
| `cfa4-engine/gate.rs` | `cfa4-project` | `ItemId`, `ItemKind` |
| `cfa4-engine/gate.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/gesture_ui.rs` | `cfa4-project` | `ClipId`, `ItemId`, `TransitionId`, `find_effect` |
| `cfa4-engine/gesture_ui.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/grade_exchange.rs` | `cfa4-color` | `Lut`, `cdl` |
| `cfa4-engine/grade_exchange.rs` | `cfa4-project` | `ClipId`, `Sequence`, `TrackItem`, `find_effect` |
| `cfa4-engine/grade_exchange.rs` | `cfa4-render` | `bake` |
| `cfa4-engine/grade_exchange.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/graphic_describe.rs` | `cfa4-project` | `ClipId`, `graphic`, `graphic_design` |
| `cfa4-engine/graphic_frames.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/graphic_frames.rs` | `cfa4-media` | `cancel`, `pending` |
| `cfa4-engine/graphic_frames.rs` | `cfa4-project` | `ClipId`, `ItemKind`, `Shared`, `graphic` |
| `cfa4-engine/graphic_frames.rs` | `cfa4-qc` | `picture` |
| `cfa4-engine/graphic_frames.rs` | `cfa4-render` | `RenderOptions`, `graphic_clip`, `output_size`, `render_sequence` |
| `cfa4-engine/graphic_frames.rs` | `cfa4-time` | `FrameRate`, `format_timecode_frames` |
| `cfa4-engine/graphic_lines.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/graphic_lines.rs` | `cfa4-project` | `ClipId`, `Param`, `graphic`, `graphic_design`, `gtemplate` |
| `cfa4-engine/graphic_lines.rs` | `cfa4-render` | `graphic_clip`, `line` |
| `cfa4-engine/graphic_lines.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/graphic_merge.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/graphic_merge.rs` | `cfa4-project` | `ClipId`, `ItemId`, `graphic`, `graphic_design`, `gtemplate`, `resolve_auto_points` |
| `cfa4-engine/graphic_merge.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/graphic_templates.rs` | `cfa4-export` | `encode_png` |
| `cfa4-engine/graphic_templates.rs` | `cfa4-geom` | `Affine` |
| `cfa4-engine/graphic_templates.rs` | `cfa4-project` | `CaptionAlign`, `CaptionAnchor`, `ClipId`, `Param`, `ParamKind`, `StyleRun`, `TrackKind`, `find_effect`, `graphic`, `graphic_design`, `gtemplate` |
| `cfa4-engine/graphic_templates.rs` | `cfa4-render` | `graphic_clip`, `image` |
| `cfa4-engine/graphic_templates.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND`, `Tick`, `TimeRange` |
| `cfa4-engine/graphics.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/graphics.rs` | `cfa4-project` | `ClipId`, `EffectInstance`, `Project`, `Track`, `TrackId`, `TrackItem`, `effect`, `find_effect`, `graphic`, `graphic_design`, `graphic_ink`, `gtemplate`, `resolve_auto_points`, `text_animator` |
| `cfa4-engine/graphics.rs` | `cfa4-render` | `graphic_clip`, `placement_matrix` |
| `cfa4-engine/graphics.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-engine/hardware_prefs.rs` | `cfa4-route` | `Vendor` |
| `cfa4-engine/hdr_vivid_analyze.rs` | `cfa4-color` | `REFERENCE_WHITE_NITS` |
| `cfa4-engine/hdr_vivid_analyze.rs` | `cfa4-media` | `FrameRequest` |
| `cfa4-engine/hdr_vivid_analyze.rs` | `cfa4-project` | `TrackKind` |
| `cfa4-engine/hdr_vivid_analyze.rs` | `cfa4-render` | `scene` |
| `cfa4-engine/hdr_vivid_analyze.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/hfr_timecode.rs` | `cfa4-time` | `FrameRate`, `hfr` |
| `cfa4-engine/hte.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/humanize.rs` | `cfa4-project` | `ClipId` |
| `cfa4-engine/humanize.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/ingest.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/interchange.rs` | `cfa4-project` | `BinId`, `ProjectItem` |
| `cfa4-engine/keyboard.rs` | `cfa4-export` | `still` |
| `cfa4-engine/keyboard.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/keyboard.rs` | `cfa4-media` | `pending` |
| `cfa4-engine/keyboard.rs` | `cfa4-project` | `ClipId`, `ItemId`, `ProjectItem`, `Track`, `TrackItem`, `graphic`, `validate_frame_size` |
| `cfa4-engine/keyboard.rs` | `cfa4-render` | `RenderOptions`, `render_item`, `render_sequence` |
| `cfa4-engine/keyboard.rs` | `cfa4-time` | `TICKS_PER_SECOND`, `Tick` |
| `cfa4-engine/keyframe_clip.rs` | `cfa4-project` | `ClipId`, `find_effect` |
| `cfa4-engine/keyframe_clip.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/keyframe_move.rs` | `cfa4-project` | `ClipId`, `Interpolation` |
| `cfa4-engine/keyframe_move.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/layer_ids.rs` | `cfa4-project` | `EffectInstance`, `gtemplate` |
| `cfa4-engine/layered_import.rs` | `cfa4-color` | `Transfer`, `to_linear` |
| `cfa4-engine/layered_import.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/layered_import.rs` | `cfa4-media` | `MediaError`, `MediaKind`, `layered`, `still` |
| `cfa4-engine/layered_import.rs` | `cfa4-project` | `BinId`, `Interpretation`, `Label`, `MediaIdentity`, `ParamValue`, `Project`, `effect`, `resolve_auto_points`, `validate_frame_size` |
| `cfa4-engine/layered_import.rs` | `cfa4-render` | `blend`, `image` |
| `cfa4-engine/layered_import.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/legibility.rs` | `cfa4-project` | `ItemKind`, `graphic`, `validate_frame_size` |
| `cfa4-engine/legibility.rs` | `cfa4-render` | `RenderOptions`, `graphic_clip`, `output_size`, `render_sequence` |
| `cfa4-engine/legibility.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/lib.rs` | `cfa4-color` | `Lut` |
| `cfa4-engine/lib.rs` | `cfa4-export` | `Exporter`, `Progress`, `Report`, `Step` |
| `cfa4-engine/lib.rs` | `cfa4-media` | `MediaError`, `MediaKind`, `SharedReader`, `SharedSource`, `reader`, `sequence` |
| `cfa4-engine/lib.rs` | `cfa4-project` | `AutomationMode`, `Caption`, `ClipId`, `EffectInstance`, `HexColor`, `ItemKind`, `Label`, `Marker`, `MediaIdentity`, `ProjectView`, `SequenceView`, `TrackItem`, `Transition`, `TransitionId`, `validate_frame_size` |
| `cfa4-engine/lib.rs` | `cfa4-render` | `Image`, `RenderOptions`, `SourceProvider`, `assist`, `luts`, `output_size`, `render_sequence`, `render_sequence_rgba8` |
| `cfa4-engine/lib.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/live.rs` | `cfa4-export` | `encode_png` |
| `cfa4-engine/live.rs` | `cfa4-geom` | `Affine` |
| `cfa4-engine/live.rs` | `cfa4-media` | `still` |
| `cfa4-engine/live.rs` | `cfa4-project` | `ClipId`, `graphic_design`, `gtemplate` |
| `cfa4-engine/live.rs` | `cfa4-render` | `graphic_clip`, `image` |
| `cfa4-engine/live.rs` | `cfa4-time` | `TICKS_PER_SECOND`, `Tick` |
| `cfa4-engine/live_data.rs` | `cfa4-project` | `TrackItem`, `graphic`, `graphic_design`, `gtemplate` |
| `cfa4-engine/live_data.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/ltc_read.rs` | `cfa4-render` | `SourceProvider` |
| `cfa4-engine/ltc_read.rs` | `cfa4-time` | `FrameRate`, `fields_to_frames` |
| `cfa4-engine/marker_edit.rs` | `cfa4-project` | `ItemId`, `ItemKind`, `marker_web_url` |
| `cfa4-engine/marker_edit.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/marker_export.rs` | `cfa4-project` | `HexColor`, `ItemId`, `Label`, `Marker` |
| `cfa4-engine/marker_export.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-engine/marker_exports.rs` | `cfa4-project` | `Marker` |
| `cfa4-engine/marker_exports.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/masks.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/masks.rs` | `cfa4-geom` | `Affine` |
| `cfa4-engine/masks.rs` | `cfa4-media` | `FrameRequest` |
| `cfa4-engine/masks.rs` | `cfa4-project` | `EffectKind`, `ItemId`, `ItemKind`, `Param`, `Project`, `object`, `vtransition` |
| `cfa4-engine/masks.rs` | `cfa4-render` | `cftrack`, `source_size`, `template`, `track` |
| `cfa4-engine/masks.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/media_browser.rs` | `cfa4-media` | `MediaInfo`, `STILL_EXTENSIONS`, `audio_extensions`, `importable_extensions`, `sequence`, `video_extensions` |
| `cfa4-engine/media_browser.rs` | `cfa4-project` | `BinId`, `ItemId`, `MediaRef` |
| `cfa4-engine/media_browser.rs` | `cfa4-time` | `TimeDisplay`, `format_time` |
| `cfa4-engine/media_pool.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-engine/media_pool.rs` | `cfa4-media` | `DemoScene`, `FrameRequest`, `Generator`, `MediaKind`, `ObjectAudio`, `Result`, `SharedReader`, `generators`, `open_bytes`, `open_with_fallback`, `pending`, `reader`, `sequence`, `validate_audio_buffer_shape`, `wav` |
| `cfa4-engine/media_pool.rs` | `cfa4-project` | `DnxConventions`, `ItemId`, `ItemKind`, `Label`, `LayerRef` |
| `cfa4-engine/media_pool.rs` | `cfa4-render` | `SourceProvider`, `colorman`, `offline`, `source_size` |
| `cfa4-engine/media_pool.rs` | `cfa4-testkit` | `fixtures`, `fixtures_dir`, `oracle` |
| `cfa4-engine/media_pool.rs` | `cfa4-time` | `FrameRate`, `Tick`, `TimeRange` |
| `cfa4-engine/media_route.rs` | `cfa4-media` | `set_fallback_order` |
| `cfa4-engine/media_route.rs` | `cfa4-route` | `Backend`, `Reason`, `report` |
| `cfa4-engine/media_test_util.rs` | `cfa4-export` | `ExportSettings`, `Format`, `export` |
| `cfa4-engine/media_test_util.rs` | `cfa4-media` | `DemoScene`, `SharedSource`, `generators` |
| `cfa4-engine/media_test_util.rs` | `cfa4-project` | `ItemId`, `resolve_auto_points` |
| `cfa4-engine/media_test_util.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/media_watch.rs` | `cfa4-media` | `MediaKind` |
| `cfa4-engine/media_watch.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/mixer.rs` | `cfa4-project` | `AudioChannels`, `ClipId`, `EffectInstance`, `EffectKind`, `Interpolation`, `Param`, `effect_defs`, `mixer`, `vtransition` |
| `cfa4-engine/mixer.rs` | `cfa4-render` | `SourceProvider`, `audio`, `mixer` |
| `cfa4-engine/mixer.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-engine/multicam.rs` | `cfa4-project` | `BinId` |
| `cfa4-engine/multicam.rs` | `cfa4-render` | `multicam` |
| `cfa4-engine/multicam.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/multicam_auto.rs` | `cfa4-audio-dsp` | `sync` |
| `cfa4-engine/multicam_auto.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/multicam_auto.rs` | `cfa4-media` | `DemoScene` |
| `cfa4-engine/multicam_auto.rs` | `cfa4-project` | `ClipId`, `ItemId`, `SequenceSettings` |
| `cfa4-engine/multicam_auto.rs` | `cfa4-render` | `SourceProvider` |
| `cfa4-engine/multicam_auto.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND` |
| `cfa4-engine/mxf_labels.rs` | `cfa4-media` | `SharedReader` |
| `cfa4-engine/narration.rs` | `cfa4-audio-dsp` | `resample` |
| `cfa4-engine/narration.rs` | `cfa4-export` | `Progress`, `Report` |
| `cfa4-engine/narration.rs` | `cfa4-project` | `CaptionFormat`, `TrackItem` |
| `cfa4-engine/narration.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/objects.rs` | `cfa4-geom` | `Rect` |
| `cfa4-engine/objects.rs` | `cfa4-project` | `ClipId`, `ItemId`, `object` |
| `cfa4-engine/objects.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/objects_track.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/objects_track.rs` | `cfa4-geom` | `Affine` |
| `cfa4-engine/objects_track.rs` | `cfa4-media` | `FrameRequest` |
| `cfa4-engine/objects_track.rs` | `cfa4-project` | `ItemId`, `object` |
| `cfa4-engine/objects_track.rs` | `cfa4-render` | `cftrack`, `source_size`, `template`, `track` |
| `cfa4-engine/objects_track.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/opatom.rs` | `cfa4-media` | `SharedReader` |
| `cfa4-engine/paint.rs` | `cfa4-project` | `ClipId`, `find_effect`, `paint` |
| `cfa4-engine/paint.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/palette.rs` | `cfa4-project` | `HexColor`, `Project` |
| `cfa4-engine/panels.rs` | `cfa4-color` | `ColorSpace` |
| `cfa4-engine/panels.rs` | `cfa4-project` | `ClipId`, `HexColor`, `ItemId`, `ItemKind`, `find` |
| `cfa4-engine/panels.rs` | `cfa4-render` | `colorman` |
| `cfa4-engine/panels.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-engine/parenting.rs` | `cfa4-project` | `ClipId` |
| `cfa4-engine/parenting.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/particle_emitter.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/particle_emitter.rs` | `cfa4-project` | `ClipId` |
| `cfa4-engine/paste_media.rs` | `cfa4-project` | `BinId` |
| `cfa4-engine/paste_media.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/perf.rs` | `cfa4-export` | `hw_encode_stats`, `stage_times` |
| `cfa4-engine/perf.rs` | `cfa4-frame` | `pool` |
| `cfa4-engine/perf.rs` | `cfa4-media` | `animated` |
| `cfa4-engine/perf.rs` | `cfa4-route` | `report` |
| `cfa4-engine/plan.rs` | `cfa4-project` | `Project` |
| `cfa4-engine/plane_track.rs` | `cfa4-export` | `Progress`, `Report` |
| `cfa4-engine/plane_track.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/plane_track.rs` | `cfa4-media` | `FrameRequest` |
| `cfa4-engine/plane_track.rs` | `cfa4-project` | `ClipId` |
| `cfa4-engine/plane_track.rs` | `cfa4-render` | `plane`, `source_size`, `track` |
| `cfa4-engine/plane_track.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/presets.rs` | `cfa4-geom` | `Affine` |
| `cfa4-engine/presets.rs` | `cfa4-project` | `ClipId`, `EffectKind`, `ParamKind`, `find_effect`, `graphic`, `legacy` |
| `cfa4-engine/presets.rs` | `cfa4-render` | `source_size` |
| `cfa4-engine/presets.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-engine/previews.rs` | `cfa4-audio-dsp` | `channels` |
| `cfa4-engine/previews.rs` | `cfa4-export` | `ExportSettings`, `Format`, `Report`, `export` |
| `cfa4-engine/previews.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-engine/previews.rs` | `cfa4-media` | `FrameRequest`, `reader` |
| `cfa4-engine/previews.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/previews.rs` | `cfa4-render` | `SourceProvider`, `audio`, `mixer`, `preview` |
| `cfa4-engine/previews.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/prfpset.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/prfpset.rs` | `cfa4-project` | `EffectDef`, `EffectInstance`, `effect`, `effect_defs`, `graphic` |
| `cfa4-engine/prfpset.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-engine/program_overlay.rs` | `cfa4-geom` | `Affine` |
| `cfa4-engine/program_overlay.rs` | `cfa4-project` | `ClipId`, `Mask`, `graphic` |
| `cfa4-engine/program_overlay.rs` | `cfa4-render` | `graphic_clip`, `line`, `placement_matrix`, `source_par`, `source_size` |
| `cfa4-engine/program_overlay.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/project_check.rs` | `cfa4-media` | `MediaKind` |
| `cfa4-engine/project_check.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/project_id.rs` | `cfa4-project` | `Project` |
| `cfa4-engine/project_manager.rs` | `cfa4-export` | `Format`, `Progress`, `Report`, `prores_profile` |
| `cfa4-engine/project_manager.rs` | `cfa4-media` | `MediaKind`, `SharedSource`, `open_bytes` |
| `cfa4-engine/project_manager.rs` | `cfa4-project` | `ItemId`, `MediaClip` |
| `cfa4-engine/project_manager.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-engine/project_panel.rs` | `cfa4-color` | `ColorSpace` |
| `cfa4-engine/project_panel.rs` | `cfa4-project` | `Bin`, `MediaClip` |
| `cfa4-engine/project_panel.rs` | `cfa4-render` | `colorman` |
| `cfa4-engine/project_panel.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/project_tools.rs` | `cfa4-export` | `Format`, `available` |
| `cfa4-engine/project_tools.rs` | `cfa4-media` | `MediaInfo`, `MediaKind`, `is_importable` |
| `cfa4-engine/project_tools.rs` | `cfa4-project` | `Bin`, `BinEntry`, `BinId`, `ClipId`, `MarkerId`, `MediaClip`, `ProjectItem`, `ProjectSettings`, `graphic` |
| `cfa4-engine/project_tools.rs` | `cfa4-time` | `Tick`, `format_timecode_frames` |
| `cfa4-engine/proxies.rs` | `cfa4-export` | `ExportSettings`, `export` |
| `cfa4-engine/proxies.rs` | `cfa4-media` | `MediaKind`, `opened_by_fallback` |
| `cfa4-engine/proxies.rs` | `cfa4-project` | `IngestAction`, `Label` |
| `cfa4-engine/proxies.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/qc.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/qc.rs` | `cfa4-media` | `SharedReader`, `reader` |
| `cfa4-engine/qc.rs` | `cfa4-qc` | `Expectation`, `captions`, `catalog`, `check_with_outputs`, `expect`, `profile`, `report`, `run`, `userdir` |
| `cfa4-engine/quick_clip.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/quick_clip_captions.rs` | `cfa4-project` | `Caption`, `CaptionAlign`, `CaptionTrack` |
| `cfa4-engine/quick_clip_captions.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/quick_clip_dub.rs` | `cfa4-project` | `ItemId`, `essential` |
| `cfa4-engine/quick_clip_dub.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/quick_clip_fit.rs` | `cfa4-project` | `ClipId`, `Sequence` |
| `cfa4-engine/quick_clip_fit.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/quick_clip_reframe.rs` | `cfa4-color` | `linear_to_srgb` |
| `cfa4-engine/quick_clip_reframe.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/quick_clip_reframe.rs` | `cfa4-project` | `ClipId`, `EffectInstance`, `Sequence`, `TrackItem`, `find_effect`, `par_ratio`, `sane_par` |
| `cfa4-engine/quick_clip_reframe.rs` | `cfa4-render` | `image`, `source_par`, `source_size`, `vfx` |
| `cfa4-engine/quick_clip_reframe.rs` | `cfa4-time` | `TimeRange` |
| `cfa4-engine/quick_clip_reveal.rs` | `cfa4-project` | `ClipId`, `essential`, `graphic` |
| `cfa4-engine/quick_clip_reveal.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/quick_clip_suggest.rs` | `cfa4-project` | `ClipId`, `transcript` |
| `cfa4-engine/quick_clip_suggest.rs` | `cfa4-render` | `SourceProvider` |
| `cfa4-engine/quick_clip_suggest.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/quick_clip_template.rs` | `cfa4-project` | `ClipId` |
| `cfa4-engine/quick_clip_template.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/quick_clip_variants.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/quick_clip_variants.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/recipes.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/recipes.rs` | `cfa4-project` | `ClipId`, `EffectInstance`, `TrackItem`, `TrackKind`, `find_effect`, `mask` |
| `cfa4-engine/recipes.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-engine/recon.rs` | `cfa4-project` | `reconstruction` |
| `cfa4-engine/redline.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/relink.rs` | `cfa4-media` | `MediaInfo`, `SharedSource`, `is_importable` |
| `cfa4-engine/relink.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/relink.rs` | `cfa4-render` | `offline` |
| `cfa4-engine/relink.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/remix.rs` | `cfa4-audio-dsp` | `remix` |
| `cfa4-engine/remix.rs` | `cfa4-project` | `ClipId`, `ItemKind` |
| `cfa4-engine/remix.rs` | `cfa4-render` | `SourceProvider`, `remix` |
| `cfa4-engine/remix.rs` | `cfa4-time` | `Tick`, `parse_timecode` |
| `cfa4-engine/render_events.rs` | `cfa4-export` | `Progress` |
| `cfa4-engine/render_job.rs` | `cfa4-export` | `ExportError`, `Progress`, `Report` |
| `cfa4-engine/render_sliced.rs` | `cfa4-export` | `ExportSettings`, `export_range` |
| `cfa4-engine/render_sliced.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-engine/route_cmd.rs` | `cfa4-route` | `Device`, `DeviceId`, `report` |
| `cfa4-engine/scene3d.rs` | `cfa4-project` | `Project`, `scene3d` |
| `cfa4-engine/scene3d_core.rs` | `cfa4-project` | `scene3d` |
| `cfa4-engine/scene3d_core.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/scene3d_validate.rs` | `cfa4-project` | `scene3d` |
| `cfa4-engine/scene_detect.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/scene_detect.rs` | `cfa4-media` | `FrameRequest`, `SharedSource` |
| `cfa4-engine/scene_detect.rs` | `cfa4-project` | `ClipId`, `Project` |
| `cfa4-engine/scene_detect.rs` | `cfa4-render` | `scene` |
| `cfa4-engine/scene_detect.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/scopes.rs` | `cfa4-render` | `RenderOptions`, `render_sequence` |
| `cfa4-engine/scopes.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/score.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/score.rs` | `cfa4-time` | `TICKS_PER_SECOND`, `Tick` |
| `cfa4-engine/script_commands.rs` | `cfa4-media` | `Generator`, `generators` |
| `cfa4-engine/script_commands.rs` | `cfa4-project` | `MediaClip`, `ProjectItem`, `ScriptLineId` |
| `cfa4-engine/script_commands.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-engine/security.rs` | `cfa4-project` | `MediaRef` |
| `cfa4-engine/segment_detect.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/segment_detect.rs` | `cfa4-media` | `FrameRequest`, `SharedSource` |
| `cfa4-engine/segment_detect.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/segment_detect.rs` | `cfa4-render` | `scene` |
| `cfa4-engine/segment_detect.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/segment_io.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/segment_io.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/segments.rs` | `cfa4-project` | `ItemId` |
| `cfa4-engine/segments.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/sequence_extras.rs` | `cfa4-project` | `ClipId`, `Project`, `TrackItem`, `graphic` |
| `cfa4-engine/sequence_extras.rs` | `cfa4-render` | `audio` |
| `cfa4-engine/sequence_extras.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/sequence_profiles.rs` | `cfa4-color` | `WorkingSpace` |
| `cfa4-engine/sequence_profiles.rs` | `cfa4-project` | `checked_par` |
| `cfa4-engine/sequence_profiles.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/sequence_tools.rs` | `cfa4-media` | `MediaKind` |
| `cfa4-engine/sequence_tools.rs` | `cfa4-project` | `AudioChannels`, `HexColor`, `ItemKind`, `Sequence`, `Shared`, `Track`, `Transition`, `TransitionId`, `remap_parents` |
| `cfa4-engine/sequence_tools.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/settings.rs` | `cfa4-media` | `MediaKind`, `backend_enabled`, `registered_fallbacks`, `set_backend_enabled` |
| `cfa4-engine/settings.rs` | `cfa4-project` | `Label`, `Param`, `ParamValue`, `SequenceSettings`, `TrackItem` |
| `cfa4-engine/settings.rs` | `cfa4-render` | `vfx` |
| `cfa4-engine/settings.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/short_clips.rs` | `cfa4-project` | `ClipId` |
| `cfa4-engine/shortcuts.rs` | `cfa4-project` | `legacy` |
| `cfa4-engine/shots.rs` | `cfa4-project` | `MarkerKind`, `Sequence` |
| `cfa4-engine/shots.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/silence.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/silence.rs` | `cfa4-project` | `ClipId`, `ItemId`, `ItemKind` |
| `cfa4-engine/silence.rs` | `cfa4-render` | `SourceProvider`, `remix` |
| `cfa4-engine/silence.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND` |
| `cfa4-engine/slip.rs` | `cfa4-project` | `ClipId` |
| `cfa4-engine/slip.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/smart_cut.rs` | `cfa4-export` | `Progress`, `audio_copy`, `boundary_reencode`, `smart_cut` |
| `cfa4-engine/smart_cut.rs` | `cfa4-media` | `SharedReader`, `reader` |
| `cfa4-engine/smart_cut.rs` | `cfa4-project` | `ItemKind` |
| `cfa4-engine/smart_cut.rs` | `cfa4-smart-edit` | `av1_index`, `capabilities`, `copy_planner`, `h264_index`, `hevc_index`, `media_index`, `plan`, `timestamp` |
| `cfa4-engine/smart_cut.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/smart_cut_mkv.rs` | `cfa4-export` | `audio_copy`, `boundary_reencode`, `boundary_reencode_mkv`, `mkv_source`, `smart_cut`, `smart_cut_cross`, `smart_cut_mkv` |
| `cfa4-engine/smart_cut_mkv.rs` | `cfa4-media` | `SharedReader` |
| `cfa4-engine/smart_cut_mkv.rs` | `cfa4-smart-edit` | `capabilities`, `copy_planner`, `media_index`, `plan`, `timestamp` |
| `cfa4-engine/smart_cut_mkv.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/smart_cut_mpeg.rs` | `cfa4-export` | `boundary_reencode`, `boundary_reencode_mpeg`, `smart_cut`, `smart_cut_mpeg` |
| `cfa4-engine/smart_cut_mpeg.rs` | `cfa4-media` | `SharedReader` |
| `cfa4-engine/smart_cut_mpeg.rs` | `cfa4-smart-edit` | `capabilities`, `copy_planner`, `media_index`, `timestamp` |
| `cfa4-engine/smart_cut_mpeg.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/smart_render.rs` | `cfa4-color` | `ColorSpace` |
| `cfa4-engine/smart_render.rs` | `cfa4-export` | `ExportSettings`, `Pipeline`, `audio_copy`, `boundary_reencode`, `rgba_to_yuv420_8`, `smart_cut`, `timeline_audio`, `timeline_render` |
| `cfa4-engine/smart_render.rs` | `cfa4-project` | `EffectInstance`, `ItemId`, `resolve_auto_points` |
| `cfa4-engine/smart_render.rs` | `cfa4-smart-edit` | `capabilities`, `edit_decision`, `plan`, `smart_render`, `timestamp` |
| `cfa4-engine/smart_render.rs` | `cfa4-time` | `FrameRate`, `TimeRange` |
| `cfa4-engine/social.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/social.rs` | `cfa4-project` | `ClipId`, `Project`, `find_effect`, `par_ratio`, `sane_par` |
| `cfa4-engine/social.rs` | `cfa4-render` | `source_par`, `source_size` |
| `cfa4-engine/source_monitor.rs` | `cfa4-project` | `ClipId`, `HexColor`, `ItemKind` |
| `cfa4-engine/source_monitor.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/spatial.rs` | `cfa4-project` | `object` |
| `cfa4-engine/spatial.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/spatial_analysis.rs` | `cfa4-geom` | `Affine`, `Rect` |
| `cfa4-engine/spatial_analysis.rs` | `cfa4-project` | `ClipId`, `object`, `zone` |
| `cfa4-engine/spatial_analysis.rs` | `cfa4-render` | `placement_matrix`, `source_par`, `source_size` |
| `cfa4-engine/spatial_analysis.rs` | `cfa4-time` | `TICKS_PER_SECOND`, `Tick` |
| `cfa4-engine/spatial_apply.rs` | `cfa4-project` | `Label`, `mask`, `object` |
| `cfa4-engine/spatial_apply.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/spatial_zones.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-engine/spatial_zones.rs` | `cfa4-project` | `zone` |
| `cfa4-engine/spectrogram.rs` | `cfa4-audio-dsp` | `spectrogram` |
| `cfa4-engine/spectrogram.rs` | `cfa4-render` | `audio` |
| `cfa4-engine/stabilizer_analyze.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/stabilizer_analyze.rs` | `cfa4-media` | `cancel` |
| `cfa4-engine/stabilizer_analyze.rs` | `cfa4-render` | `RenderOptions`, `render_sequence`, `vfx` |
| `cfa4-engine/studio.rs` | `cfa4-geom` | `Affine`, `Vec2` |
| `cfa4-engine/studio.rs` | `cfa4-media` | `still` |
| `cfa4-engine/studio.rs` | `cfa4-project` | `Param`, `Project`, `graphic`, `studio` |
| `cfa4-engine/studio.rs` | `cfa4-render` | `graphic_clip`, `image` |
| `cfa4-engine/studio.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/sync.rs` | `cfa4-audio-dsp` | `sync` |
| `cfa4-engine/sync.rs` | `cfa4-media` | `AudioStreamInfo`, `MAX_AUDIO_BUFFER_BYTES` |
| `cfa4-engine/sync.rs` | `cfa4-project` | `ItemId`, `MediaClip` |
| `cfa4-engine/sync.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/tacks.rs` | `cfa4-geom` | `Affine` |
| `cfa4-engine/tacks.rs` | `cfa4-project` | `ClipId`, `Shared`, `graphic` |
| `cfa4-engine/tacks.rs` | `cfa4-render` | `graphic_clip`, `placement_matrix`, `source_par`, `source_size` |
| `cfa4-engine/tacks.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/task_host.rs` | `cfa4-route` | `Vendor` |
| `cfa4-engine/texture_cmds.rs` | `cfa4-export` | `Report` |
| `cfa4-engine/timecode_sync.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/timeline_adapter.rs` | `cfa4-time` | `Tick`, `TimeRange` |
| `cfa4-engine/tlx_inspect.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-engine/track_apply.rs` | `cfa4-geom` | `Rect`, `Vec2` |
| `cfa4-engine/track_apply.rs` | `cfa4-project` | `ClipId`, `find_effect` |
| `cfa4-engine/track_apply.rs` | `cfa4-render` | `source_size` |
| `cfa4-engine/track_apply.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/transcript.rs` | `cfa4-project` | `CaptionFormat` |
| `cfa4-engine/transcript.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-engine/trim.rs` | `cfa4-project` | `ClipId`, `Track` |
| `cfa4-engine/trim.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/user_luts.rs` | `cfa4-color` | `LutFormat` |
| `cfa4-engine/variants.rs` | `cfa4-project` | `ItemId`, `Sequence`, `graphic`, `graphic_design` |
| `cfa4-engine/vdb.rs` | `cfa4-media` | `sequence` |
| `cfa4-engine/vdb.rs` | `cfa4-project` | `BinId`, `ItemId` |
| `cfa4-engine/viewport3d.rs` | `cfa4-project` | `scene3d` |
| `cfa4-engine/viewport3d.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/viewport3d_geometry.rs` | `cfa4-project` | `scene3d` |
| `cfa4-engine/viewport3d_geometry.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/voiceover.rs` | `cfa4-project` | `ItemId`, `Sequence`, `gtemplate` |
| `cfa4-engine/voiceover.rs` | `cfa4-time` | `Tick` |
| `cfa4-engine/youtube_chapters.rs` | `cfa4-project` | `MarkerKind` |
| `cfa4-engine/youtube_chapters.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-export/aac_out.rs` | `cfa4-project` | `ItemId` |
| `cfa4-export/aac_out.rs` | `cfa4-render` | `SourceProvider` |
| `cfa4-export/aac_out.rs` | `cfa4-time` | `TimeRange` |
| `cfa4-export/as02_share.rs` | `cfa4-project` | `ItemId` |
| `cfa4-export/as02_share.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-export/audio_copy.rs` | `cfa4-smart-edit` | `audio_index` |
| `cfa4-export/audio_out.rs` | `cfa4-audio-dsp` | `AudioEffect`, `LoudnessMeter`, `channels`, `effects`, `normalize_gain_db` |
| `cfa4-export/audio_out.rs` | `cfa4-project` | `ItemId`, `TrackId` |
| `cfa4-export/audio_out.rs` | `cfa4-render` | `SourceProvider`, `audio` |
| `cfa4-export/audio_out.rs` | `cfa4-time` | `TimeRange` |
| `cfa4-export/bd_subtitle.rs` | `cfa4-project` | `Caption` |
| `cfa4-export/bd_subtitle.rs` | `cfa4-time` | `TICKS_PER_SECOND`, `Tick` |
| `cfa4-export/boundary_reencode.rs` | `cfa4-smart-edit` | `capabilities`, `media_index`, `plan` |
| `cfa4-export/boundary_reencode_av1.rs` | `cfa4-smart-edit` | `av1_index`, `media_index`, `plan` |
| `cfa4-export/boundary_reencode_hevc.rs` | `cfa4-smart-edit` | `capabilities`, `media_index`, `plan` |
| `cfa4-export/boundary_reencode_mkv.rs` | `cfa4-smart-edit` | `capabilities`, `h264_index`, `hevc_index`, `media_index`, `plan`, `timestamp` |
| `cfa4-export/boundary_reencode_mpeg.rs` | `cfa4-smart-edit` | `capabilities`, `media_index`, `plan`, `timestamp` |
| `cfa4-export/dcp_iab.rs` | `cfa4-audio-dsp` | `channels` |
| `cfa4-export/dcp_out.rs` | `cfa4-color` | `srgb_to_linear` |
| `cfa4-export/dcp_out.rs` | `cfa4-project` | `gtemplate` |
| `cfa4-export/dcp_out.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-export/dsd_out.rs` | `cfa4-project` | `ItemId` |
| `cfa4-export/dsd_out.rs` | `cfa4-render` | `SourceProvider` |
| `cfa4-export/dsd_out.rs` | `cfa4-time` | `TimeRange` |
| `cfa4-export/dv_out.rs` | `cfa4-media` | `FrameRequest` |
| `cfa4-export/dv_out.rs` | `cfa4-testkit` | `ffprobe_or_skip` |
| `cfa4-export/dv_out.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND`, `fields_to_frames`, `frames_to_fields` |
| `cfa4-export/dvd_subtitle.rs` | `cfa4-project` | `Caption` |
| `cfa4-export/dvd_subtitle.rs` | `cfa4-time` | `TICKS_PER_SECOND`, `Tick` |
| `cfa4-export/hls_out.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND`, `Tick` |
| `cfa4-export/hls_vtt.rs` | `cfa4-time` | `TICKS_PER_SECOND`, `Tick` |
| `cfa4-export/imf_out.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-export/job.rs` | `cfa4-color` | `WorkingSpace` |
| `cfa4-export/job.rs` | `cfa4-media` | `pending` |
| `cfa4-export/job.rs` | `cfa4-project` | `CaptionFormat`, `ItemId` |
| `cfa4-export/job.rs` | `cfa4-render` | `SourceProvider` |
| `cfa4-export/job.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-export/lib.rs` | `cfa4-project` | `ItemId`, `Marker`, `MarkerKind`, `TrackId`, `validate_frame_size` |
| `cfa4-export/lib.rs` | `cfa4-render` | `Image`, `RenderOptions`, `SourceProvider` |
| `cfa4-export/lib.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND` |
| `cfa4-export/mkv_source.rs` | `cfa4-smart-edit` | `av1_index`, `capabilities`, `h264_index`, `hevc_index`, `media_index`, `mpeg2_index`, `timestamp` |
| `cfa4-export/mp3_out.rs` | `cfa4-project` | `ItemId` |
| `cfa4-export/mp3_out.rs` | `cfa4-render` | `SourceProvider` |
| `cfa4-export/mp3_out.rs` | `cfa4-time` | `TimeRange` |
| `cfa4-export/mpeg_out.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-export/mxf_out.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-export/opus_out.rs` | `cfa4-project` | `ItemId` |
| `cfa4-export/opus_out.rs` | `cfa4-render` | `SourceProvider` |
| `cfa4-export/opus_out.rs` | `cfa4-time` | `TimeRange` |
| `cfa4-export/pipeline.rs` | `cfa4-color` | `OutputTransform`, `linear_to_srgb`, `srgb_to_linear` |
| `cfa4-export/pipeline.rs` | `cfa4-frame` | `pool` |
| `cfa4-export/pipeline.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-export/pipeline.rs` | `cfa4-project` | `ItemId`, `validate_frame_size` |
| `cfa4-export/pipeline.rs` | `cfa4-render` | `Image`, `graph`, `graphics`, `output_size`, `plan`, `render_sequence` |
| `cfa4-export/pipeline.rs` | `cfa4-time` | `FrameRate`, `Tick`, `format_timecode_frames` |
| `cfa4-export/presets.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-export/raster.rs` | `cfa4-color` | `Primaries`, `srgb_to_linear`, `srgb_u8_to_linear_table` |
| `cfa4-export/raster.rs` | `cfa4-frame` | `PixelData` |
| `cfa4-export/raster.rs` | `cfa4-media` | `FrameRequest`, `dpx`, `open_bytes`, `still` |
| `cfa4-export/raster.rs` | `cfa4-testkit` | `ffmpeg_or_skip`, `ffprobe`, `fixtures` |
| `cfa4-export/raster.rs` | `cfa4-time` | `FrameRate`, `Tick`, `frames_to_fields` |
| `cfa4-export/settings.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-export/smart_cut.rs` | `cfa4-smart-edit` | `av1_index`, `capabilities`, `media_index`, `plan`, `timestamp` |
| `cfa4-export/smart_cut_cross.rs` | `cfa4-smart-edit` | `audio_index`, `av1_index`, `capabilities`, `media_index`, `plan` |
| `cfa4-export/smart_cut_mkv.rs` | `cfa4-smart-edit` | `audio_index`, `av1_index`, `capabilities`, `media_index`, `plan`, `timestamp` |
| `cfa4-export/smart_cut_mpeg.rs` | `cfa4-smart-edit` | `capabilities`, `media_index`, `mpeg2_index`, `plan`, `timestamp` |
| `cfa4-export/still.rs` | `cfa4-color` | `linear_to_srgb` |
| `cfa4-export/still.rs` | `cfa4-media` | `still` |
| `cfa4-export/still.rs` | `cfa4-project` | `validate_frame_size` |
| `cfa4-export/still.rs` | `cfa4-render` | `Image` |
| `cfa4-export/still.rs` | `cfa4-testkit` | `oracle` |
| `cfa4-export/still_gainmap.rs` | `cfa4-color` | `REFERENCE_WHITE_NITS`, `ToneMap`, `linear_to_srgb`, `srgb_to_linear` |
| `cfa4-export/still_gainmap.rs` | `cfa4-frame` | `PixelData` |
| `cfa4-export/still_gainmap.rs` | `cfa4-media` | `FrameRequest`, `open_bytes`, `still` |
| `cfa4-export/still_gainmap.rs` | `cfa4-render` | `Image` |
| `cfa4-export/still_gainmap.rs` | `cfa4-time` | `Tick` |
| `cfa4-export/still_resume.rs` | `cfa4-project` | `ItemId`, `Project` |
| `cfa4-export/still_resume.rs` | `cfa4-render` | `checkpoint`, `graph` |
| `cfa4-export/timeline_audio.rs` | `cfa4-project` | `ItemId` |
| `cfa4-export/timeline_audio.rs` | `cfa4-render` | `SourceProvider` |
| `cfa4-export/timeline_audio.rs` | `cfa4-time` | `TimeRange` |
| `cfa4-export/timeline_render.rs` | `cfa4-smart-edit` | `capabilities`, `media_index`, `plan`, `smart_render`, `timestamp` |
| `cfa4-export/timeline_render.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-export/webm_out.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-ffmpeg/amf.rs` | `cfa4-route` | `BackendId`, `Family`, `Table`, `TaskId`, `Vendor`, `probe` |
| `cfa4-ffmpeg/backend.rs` | `cfa4-time` | `Tick` |
| `cfa4-ffmpeg/crosscheck.rs` | `cfa4-audio-dsp` | `loudness` |
| `cfa4-ffmpeg/crosscheck.rs` | `cfa4-media` | `SharedReader`, `reader` |
| `cfa4-ffmpeg/crosscheck.rs` | `cfa4-qc` | `crosscheck` |
| `cfa4-ffmpeg/crosscheck.rs` | `cfa4-time` | `Tick` |
| `cfa4-ffmpeg/lib.rs` | `cfa4-media` | `BackendEntry`, `BackendReport`, `Fallback`, `MediaError`, `RestrictedItem`, `Result`, `SharedSource`, `backend_enabled`, `backend_reports`, `register_backend`, `register_fallback`, `set_backend_enabled` |
| `cfa4-ffmpeg/lib.rs` | `cfa4-qc` | `crosscheck` |
| `cfa4-ffmpeg/lib.rs` | `cfa4-time` | `Tick` |
| `cfa4-ffmpeg/route.rs` | `cfa4-route` | `Backend`, `DeviceId`, `Preferences`, `Table`, `TaskId`, `Vendor` |
| `cfa4-ffmpeg/rw2.rs` | `cfa4-media` | `FrameRequest`, `SharedSource`, `still` |
| `cfa4-ffmpeg/rw2.rs` | `cfa4-metrics` | `delta_e_srgb8` |
| `cfa4-ffmpeg/rw2.rs` | `cfa4-testkit` | `oracle` |
| `cfa4-ffmpeg/rw2.rs` | `cfa4-time` | `Tick` |
| `cfa4-ffmpeg/source.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-ffmpeg/source.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-ffmpeg/source.rs` | `cfa4-media` | `AudioStreamInfo`, `Result` |
| `cfa4-ffmpeg/source.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-ffmpeg/vvc_export.rs` | `cfa4-export` | `BitrateMode`, `ColorSignal`, `register_encoder`, `register_format_probe`, `rgba_to_yuv420_8`, `rgbf_to_yuv420_10` |
| `cfa4-ffmpeg/vvc_export.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-frame/biplanar.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-frame/biplanar.rs` | `cfa4-time` | `Tick` |
| `cfa4-frame/convert.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-frame/gpu.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-frame/gpu.rs` | `cfa4-time` | `Tick` |
| `cfa4-frame/lib.rs` | `cfa4-color` | `ColorInfo`, `DecodeTable`, `Primaries`, `Transfer` |
| `cfa4-frame/lib.rs` | `cfa4-time` | `Tick` |
| `cfa4-frame/pool.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-frame/pool.rs` | `cfa4-time` | `Tick` |
| `cfa4-frame/side.rs` | `cfa4-color` | `ColorInfo`, `HdrMetadata` |
| `cfa4-frame/side.rs` | `cfa4-time` | `Tick` |
| `cfa4-golden/validation.rs` | `cfa4-metrics` | `MetricError` |
| `cfa4-gpu/assist.rs` | `cfa4-color` | `Lut` |
| `cfa4-gpu/assist.rs` | `cfa4-render` | `assist` |
| `cfa4-gpu/export_renderer.rs` | `cfa4-color` | `Lut` |
| `cfa4-gpu/export_renderer.rs` | `cfa4-export` | `FrameRenderer` |
| `cfa4-gpu/export_renderer.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-gpu/export_renderer.rs` | `cfa4-media` | `DemoScene`, `Generator`, `generators` |
| `cfa4-gpu/export_renderer.rs` | `cfa4-project` | `ItemId`, `ItemKind`, `ParamValue` |
| `cfa4-gpu/export_renderer.rs` | `cfa4-render` | `Image`, `SourceMap`, `assist`, `plan`, `render_sequence` |
| `cfa4-gpu/export_renderer.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND`, `Tick` |
| `cfa4-gpu/fx.rs` | `cfa4-render` | `gpufx`, `plan` |
| `cfa4-gpu/lib.rs` | `cfa4-color` | `ColorInfo`, `GpuCurve`, `GpuInputParams`, `Matrix`, `REFERENCE_WHITE_NITS` |
| `cfa4-gpu/lib.rs` | `cfa4-frame` | `Chroma`, `gpu`, `pool` |
| `cfa4-gpu/lib.rs` | `cfa4-geom` | `Affine` |
| `cfa4-gpu/lib.rs` | `cfa4-render` | `Blend`, `plan` |
| `cfa4-gpu/lut.rs` | `cfa4-color` | `Lut3d` |
| `cfa4-gpu/mask.rs` | `cfa4-render` | `mask` |
| `cfa4-gpu/objmask.rs` | `cfa4-render` | `mask` |
| `cfa4-gpu/shared.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-gpu/shared.rs` | `cfa4-frame` | `Chroma`, `biplanar`, `gpu` |
| `cfa4-gpu/shared.rs` | `cfa4-time` | `Tick` |
| `cfa4-gpu/transition.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-gpu/viewport3d.rs` | `cfa4-project` | `scene3d` |
| `cfa4-gpu/viewport3d.rs` | `cfa4-time` | `Tick` |
| `cfa4-gstreamer/lib.rs` | `cfa4-media` | `BackendEntry`, `BackendReport`, `Fallback`, `MediaError`, `Result`, `SharedSource`, `backend_enabled`, `register_backend`, `register_fallback` |
| `cfa4-gstreamer/lib.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND` |
| `cfa4-gstreamer/source.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-gstreamer/source.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-gstreamer/source.rs` | `cfa4-media` | `AudioStreamInfo`, `MAX_AUDIO_STREAMS`, `Result` |
| `cfa4-gstreamer/source.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-media/aea.rs` | `cfa4-time` | `Tick` |
| `cfa4-media/animated.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-media/animated.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-media/animated.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-media/auro.rs` | `cfa4-time` | `Tick` |
| `cfa4-media/cache.rs` | `cfa4-frame` | `VideoFrame` |
| `cfa4-media/camera_meta.rs` | `cfa4-color` | `ColorSpace` |
| `cfa4-media/cancel.rs` | `cfa4-time` | `Tick` |
| `cfa4-media/dpx.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-media/dpx.rs` | `cfa4-frame` | `Chroma`, `default_matrix` |
| `cfa4-media/dpx.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-media/fallback.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-media/fallback.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-media/generators.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-media/generators.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-media/generators.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-media/lib.rs` | `cfa4-color` | `ColorInfo`, `HdrMetadata` |
| `cfa4-media/lib.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-media/lib.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-media/oma.rs` | `cfa4-time` | `Tick` |
| `cfa4-media/reader.rs` | `cfa4-time` | `Tick` |
| `cfa4-media/sequence.rs` | `cfa4-frame` | `AudioBuffer`, `PixelData` |
| `cfa4-media/sequence.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-media/still.rs` | `cfa4-color` | `ColorInfo`, `Transfer`, `from_linear` |
| `cfa4-media/still.rs` | `cfa4-frame` | `AudioBuffer`, `PixelData`, `VideoFrame` |
| `cfa4-media/still.rs` | `cfa4-time` | `FrameRate`, `fields_to_frames` |
| `cfa4-media/still/dng.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-media/still/dng.rs` | `cfa4-frame` | `PixelData`, `VideoFrame` |
| `cfa4-media/still/dng.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-media/still/exr.rs` | `cfa4-color` | `ColorInfo`, `spaces` |
| `cfa4-media/still/exr.rs` | `cfa4-frame` | `VideoFrame` |
| `cfa4-media/still/exr.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-media/still/gainmap.rs` | `cfa4-color` | `ColorInfo`, `to_linear` |
| `cfa4-media/still/gainmap.rs` | `cfa4-frame` | `VideoFrame` |
| `cfa4-media/still/gainmap.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-media/still/hdr.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-media/still/hdr.rs` | `cfa4-frame` | `VideoFrame` |
| `cfa4-media/still/hdr.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-media/still/heic.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-media/still/heic.rs` | `cfa4-frame` | `Chroma` |
| `cfa4-media/still/heic.rs` | `cfa4-time` | `Tick` |
| `cfa4-media/still/jxl.rs` | `cfa4-color` | `ColorInfo`, `to_linear` |
| `cfa4-media/still/jxl.rs` | `cfa4-frame` | `VideoFrame` |
| `cfa4-media/still/jxl.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-media/still/rw2.rs` | `cfa4-color` | `ColorInfo` |
| `cfa4-media/still/rw2.rs` | `cfa4-frame` | `VideoFrame` |
| `cfa4-media/still/rw2.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-media/wav.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-media/wav.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-metrics/lab.rs` | `cfa4-color` | `Gamut` |
| `cfa4-project/caption.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/caption_model.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/effect.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-project/effect.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/essential.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/explainer.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/find.rs` | `cfa4-time` | `format_timecode_frames` |
| `cfa4-project/graphic.rs` | `cfa4-geom` | `Affine`, `Vec2` |
| `cfa4-project/graphic.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/graphic_design.rs` | `cfa4-time` | `TICKS_PER_SECOND`, `Tick` |
| `cfa4-project/graphic_ink.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/gtemplate.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-project/gtemplate.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-project/gtemplate/explainer.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-project/keyframe.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-project/keyframe.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/lib.rs` | `cfa4-color` | `ColorPipeline`, `ColorSpace` |
| `cfa4-project/lib.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-project/lib.rs` | `cfa4-media` | `DemoScene`, `Generator`, `MediaKind`, `generators` |
| `cfa4-project/lib.rs` | `cfa4-time` | `FrameRate`, `TimeDisplay` |
| `cfa4-project/mask.rs` | `cfa4-geom` | `Affine` |
| `cfa4-project/mask.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/mixer.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/narration.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/object.rs` | `cfa4-geom` | `Rect` |
| `cfa4-project/object.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/paint.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/scene3d.rs` | `cfa4-time` | `FrameRate`, `TICKS_PER_SECOND` |
| `cfa4-project/script.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/transcript.rs` | `cfa4-time` | `Tick` |
| `cfa4-project/zone.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-qc/audio.rs` | `cfa4-audio-dsp` | `loudness` |
| `cfa4-qc/captions.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-qc/checks.rs` | `cfa4-color` | `ColorInfo`, `Transfer` |
| `cfa4-qc/checks.rs` | `cfa4-media` | `AudioStreamInfo`, `MediaInfo`, `MediaKind` |
| `cfa4-qc/checks.rs` | `cfa4-time` | `FrameRate`, `Tick`, `format_timecode_frames` |
| `cfa4-qc/crosscheck.rs` | `cfa4-media` | `SharedReader` |
| `cfa4-qc/hash.rs` | `cfa4-media` | `ByteReader`, `reader` |
| `cfa4-qc/inspect.rs` | `cfa4-frame` | `PixelData` |
| `cfa4-qc/inspect.rs` | `cfa4-media` | `FrameRequest`, `MediaInfo`, `MediaSource`, `reader` |
| `cfa4-qc/mxf.rs` | `cfa4-media` | `SharedReader`, `reader` |
| `cfa4-qc/patterns.rs` | `cfa4-audio-dsp` | `loudness` |
| `cfa4-qc/picture.rs` | `cfa4-color` | `ColorInfo`, `Range` |
| `cfa4-qc/picture.rs` | `cfa4-frame` | `Chroma`, `FieldOrder`, `PixelData` |
| `cfa4-qc/picture.rs` | `cfa4-time` | `Tick` |
| `cfa4-qc/run.rs` | `cfa4-media` | `SharedReader`, `reader` |
| `cfa4-qc/target.rs` | `cfa4-media` | `AudioStreamInfo` |
| `cfa4-render/assist.rs` | `cfa4-color` | `ColorPipeline`, `Lut3d`, `spaces` |
| `cfa4-render/audio.rs` | `cfa4-audio-dsp` | `channels` |
| `cfa4-render/audio.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-render/audio.rs` | `cfa4-project` | `AudioChannels` |
| `cfa4-render/audio.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/audio_fx.rs` | `cfa4-audio-dsp` | `AudioEffect`, `Unit`, `create_effect`, `effect_info` |
| `cfa4-render/audio_fx.rs` | `cfa4-project` | `EffectInstance`, `EffectKind`, `ParamValue`, `effect`, `find_effect` |
| `cfa4-render/audio_fx.rs` | `cfa4-time` | `TICKS_PER_SECOND`, `Tick` |
| `cfa4-render/bake.rs` | `cfa4-color` | `GradeSpace`, `Lut` |
| `cfa4-render/bake.rs` | `cfa4-metrics` | `delta_e_srgb8` |
| `cfa4-render/bake.rs` | `cfa4-project` | `EffectInstance`, `ItemKind`, `graphic` |
| `cfa4-render/bake.rs` | `cfa4-time` | `FrameRate`, `Tick` |
| `cfa4-render/blend.rs` | `cfa4-color` | `linear_to_srgb` |
| `cfa4-render/camera_path.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-render/camera_warp.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-render/cftrack.rs` | `cfa4-geom` | `Affine` |
| `cfa4-render/cftrack.rs` | `cfa4-project` | `TrackMethod` |
| `cfa4-render/color_match.rs` | `cfa4-color` | `WorkingSpace` |
| `cfa4-render/color_match.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-render/color_match.rs` | `cfa4-project` | `EffectInstance`, `Param`, `find_effect` |
| `cfa4-render/color_match.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/colorman.rs` | `cfa4-color` | `ColorInfo`, `ColorPipeline`, `HdrMetadata`, `pq_inverse_eotf` |
| `cfa4-render/colorman.rs` | `cfa4-frame` | `PixelData`, `VideoFrame` |
| `cfa4-render/colorman.rs` | `cfa4-media` | `Generator`, `MediaSource`, `generators`, `still` |
| `cfa4-render/colorman.rs` | `cfa4-project` | `Interpretation`, `ItemId`, `ItemKind`, `MediaClip` |
| `cfa4-render/colorman.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/effects.rs` | `cfa4-color` | `GradeSpace`, `Matrix`, `WorkingSpace`, `hsl_to_rgb`, `rgb_to_ycbcr`, `srgb_to_linear` |
| `cfa4-render/effects.rs` | `cfa4-geom` | `Affine` |
| `cfa4-render/effects.rs` | `cfa4-project` | `EffectInstance`, `EffectKind`, `ParamKind`, `ParamValue`, `Project`, `effect_defs`, `find_effect` |
| `cfa4-render/effects.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/epipolar.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-render/gpufx.rs` | `cfa4-color` | `Matrix`, `WorkingSpace`, `hsl_to_rgb`, `linear_to_srgb`, `rgb_to_ycbcr`, `srgb_to_linear` |
| `cfa4-render/gpufx.rs` | `cfa4-geom` | `Affine`, `Rect`, `Vec2` |
| `cfa4-render/gpufx.rs` | `cfa4-project` | `EffectInstance`, `ParamValue` |
| `cfa4-render/gpufx.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/graph.rs` | `cfa4-project` | `ClipId` |
| `cfa4-render/graph.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/graphic_clip.rs` | `cfa4-color` | `srgb_to_linear` |
| `cfa4-render/graphic_clip.rs` | `cfa4-geom` | `Affine` |
| `cfa4-render/graphic_clip.rs` | `cfa4-project` | `EffectInstance`, `ItemId`, `ItemKind`, `Label`, `Param`, `ParamValue`, `Project`, `RollMode`, `TrackKind`, `effect`, `graphic`, `graphic_design` |
| `cfa4-render/graphic_clip.rs` | `cfa4-time` | `FrameRate`, `Tick`, `TimeRange` |
| `cfa4-render/graphics.rs` | `cfa4-color` | `srgb_to_linear` |
| `cfa4-render/graphics.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-render/homography.rs` | `cfa4-geom` | `Affine` |
| `cfa4-render/image.rs` | `cfa4-color` | `linear_to_srgb_index`, `linear_to_srgb_u8_table` |
| `cfa4-render/image.rs` | `cfa4-frame` | `linear_premul_to_srgb8` |
| `cfa4-render/image.rs` | `cfa4-geom` | `Affine`, `Rect` |
| `cfa4-render/lib.rs` | `cfa4-color` | `ColorPipeline` |
| `cfa4-render/lib.rs` | `cfa4-frame` | `PixelData` |
| `cfa4-render/lib.rs` | `cfa4-geom` | `Affine` |
| `cfa4-render/lib.rs` | `cfa4-media` | `FrameRequest`, `MediaKind`, `MediaSource`, `cancel` |
| `cfa4-render/lib.rs` | `cfa4-project` | `ClipId`, `ItemId`, `TimeInterpolation`, `graphic`, `par_ratio`, `sane_par` |
| `cfa4-render/lib.rs` | `cfa4-time` | `FrameRate`, `Tick`, `format_time` |
| `cfa4-render/line.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-render/line.rs` | `cfa4-project` | `graphic`, `graphic_design` |
| `cfa4-render/lumas.rs` | `cfa4-project` | `vtransition` |
| `cfa4-render/lumetri_cube.rs` | `cfa4-color` | `ColorPipeline` |
| `cfa4-render/lumetri_cube.rs` | `cfa4-project` | `EffectInstance`, `find_effect` |
| `cfa4-render/lumetri_cube.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/lumetri_presets.rs` | `cfa4-color` | `WorkingSpace`, `srgb_to_linear` |
| `cfa4-render/lumetri_presets.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-render/lumetri_presets.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/lumetri_presets.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/luts.rs` | `cfa4-color` | `ColorPipeline`, `ColorSpace`, `InputTransform`, `linear_to_srgb` |
| `cfa4-render/luts.rs` | `cfa4-project` | `ItemId`, `ParamKind`, `ProjectLut`, `find_effect` |
| `cfa4-render/mask.rs` | `cfa4-color` | `WorkingSpace` |
| `cfa4-render/mask.rs` | `cfa4-geom` | `Rect`, `Vec2` |
| `cfa4-render/mask.rs` | `cfa4-project` | `EffectInstance`, `MaskPath`, `ParamValue`, `TrackItem`, `find_effect`, `object` |
| `cfa4-render/mask.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/mixer.rs` | `cfa4-audio-dsp` | `AudioEffect`, `channels`, `create_effect` |
| `cfa4-render/mixer.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-render/mixer.rs` | `cfa4-project` | `AudioChannels`, `mixer` |
| `cfa4-render/mixer.rs` | `cfa4-time` | `Tick`, `TimeRange` |
| `cfa4-render/multicam.rs` | `cfa4-project` | `ItemId` |
| `cfa4-render/multicam.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/offline.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-render/paint.rs` | `cfa4-project` | `EffectInstance`, `paint` |
| `cfa4-render/plan.rs` | `cfa4-color` | `InputTransform` |
| `cfa4-render/plan.rs` | `cfa4-frame` | `VideoFrame` |
| `cfa4-render/plan.rs` | `cfa4-geom` | `Affine` |
| `cfa4-render/plan.rs` | `cfa4-media` | `FrameRequest`, `cancel` |
| `cfa4-render/plan.rs` | `cfa4-project` | `EffectInstance`, `ItemId`, `MaskMode`, `find_effect`, `graphic` |
| `cfa4-render/plan.rs` | `cfa4-time` | `Tick`, `TimeDisplay`, `format_time` |
| `cfa4-render/plane.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-render/preview.rs` | `cfa4-media` | `MediaKind` |
| `cfa4-render/preview.rs` | `cfa4-project` | `ClipId`, `Label`, `MediaRef`, `ParamValue` |
| `cfa4-render/preview.rs` | `cfa4-time` | `FrameRate` |
| `cfa4-render/remix.rs` | `cfa4-audio-dsp` | `remix` |
| `cfa4-render/remix.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-render/remix.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/remix.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/scheduler.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/shape_trim.rs` | `cfa4-project` | `graphic` |
| `cfa4-render/stretch.rs` | `cfa4-audio-dsp` | `stretch` |
| `cfa4-render/stretch.rs` | `cfa4-frame` | `AudioBuffer` |
| `cfa4-render/stretch.rs` | `cfa4-project` | `TrackItem` |
| `cfa4-render/stretch.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/subspace.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-render/template.rs` | `cfa4-geom` | `Affine` |
| `cfa4-render/track.rs` | `cfa4-geom` | `Affine` |
| `cfa4-render/track.rs` | `cfa4-project` | `TrackMethod` |
| `cfa4-render/trajectories.rs` | `cfa4-geom` | `Affine`, `Vec2` |
| `cfa4-render/transitions/legacy.rs` | `cfa4-geom` | `Affine` |
| `cfa4-render/transitions/legacy.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/transitions/legacy.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/transitions/mod.rs` | `cfa4-color` | `srgb_to_linear` |
| `cfa4-render/transitions/mod.rs` | `cfa4-geom` | `Vec2` |
| `cfa4-render/transitions/mod.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/transitions/mod.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/transitions/mosh.rs` | `cfa4-geom` | `Affine` |
| `cfa4-render/transitions/mosh.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/transitions/mosh.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/transitions/special.rs` | `cfa4-project` | `vtransition` |
| `cfa4-render/transitions/wipe.rs` | `cfa4-project` | `MaskMode` |
| `cfa4-render/transitions/wipe.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/vfx/adaptive_sharpen.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/auto.rs` | `cfa4-color` | `luma709` |
| `cfa4-render/vfx/auto.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/blur.rs` | `cfa4-color` | `linear_to_srgb` |
| `cfa4-render/vfx/blur.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/catcher.rs` | `cfa4-color` | `luma709` |
| `cfa4-render/vfx/catcher.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/color.rs` | `cfa4-color` | `Matrix`, `linear_to_srgb`, `srgb_to_linear` |
| `cfa4-render/vfx/color.rs` | `cfa4-project` | `EffectInstance`, `effect` |
| `cfa4-render/vfx/color_looks.rs` | `cfa4-color` | `linear_to_srgb` |
| `cfa4-render/vfx/color_looks.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/denoise.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/distort.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/glitch.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/glitch/tv.rs` | `cfa4-color` | `WorkingSpace` |
| `cfa4-render/vfx/glitch/tv.rs` | `cfa4-project` | `EffectInstance`, `ParamValue`, `effect` |
| `cfa4-render/vfx/glitch/tv.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/vfx/immersive.rs` | `cfa4-color` | `srgb_to_linear` |
| `cfa4-render/vfx/immersive.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/light_looks.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/lights.rs` | `cfa4-color` | `linear_to_srgb` |
| `cfa4-render/vfx/lights.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/mod.rs` | `cfa4-geom` | `Affine` |
| `cfa4-render/vfx/mod.rs` | `cfa4-project` | `EffectInstance`, `ItemKind`, `TrackItem`, `effect`, `graphic` |
| `cfa4-render/vfx/mod.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/vfx/mosh.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/perspective.rs` | `cfa4-color` | `linear_to_srgb` |
| `cfa4-render/vfx/perspective.rs` | `cfa4-media` | `cancel` |
| `cfa4-render/vfx/perspective.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/pixelate.rs` | `cfa4-color` | `WorkingSpace` |
| `cfa4-render/vfx/pixelate.rs` | `cfa4-project` | `EffectInstance`, `ParamValue`, `effect` |
| `cfa4-render/vfx/pixelate.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/vfx/quick_fx.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/stylize.rs` | `cfa4-color` | `linear_to_srgb`, `luma709`, `rgb_to_hsl`, `srgb_to_linear` |
| `cfa4-render/vfx/stylize.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/stylize.rs` | `cfa4-time` | `Tick` |
| `cfa4-render/vfx/subspace_warp.rs` | `cfa4-color` | `linear_to_srgb` |
| `cfa4-render/vfx/subspace_warp.rs` | `cfa4-media` | `cancel` |
| `cfa4-render/vfx/subspace_warp.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/temporal.rs` | `cfa4-color` | `linear_to_srgb`, `luma709` |
| `cfa4-render/vfx/temporal.rs` | `cfa4-media` | `cancel` |
| `cfa4-render/vfx/temporal.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/text.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-render/vfx/text.rs` | `cfa4-time` | `TimeDisplay` |
| `cfa4-render/vfx/tone_map.rs` | `cfa4-color` | `REFERENCE_WHITE_NITS` |
| `cfa4-render/vfx/tone_map.rs` | `cfa4-project` | `EffectInstance` |
| `cfa4-smart-edit/capabilities.rs` | `cfa4-route` | `Family`, `Table`, `TaskId` |
| `cfa4-smart-edit/copy_planner.rs` | `cfa4-time` | `Tick` |
| `cfa4-smart-edit/edit_decision.rs` | `cfa4-time` | `Tick` |
| `cfa4-smart-edit/smart_render.rs` | `cfa4-time` | `TICKS_PER_SECOND` |
| `cfa4-smart-edit/timestamp.rs` | `cfa4-time` | `TICKS_PER_SECOND` |

## 3. Belépési pontok (nyilvános render/export/preview/proxy függvények)

| Crate | Modul | Függvény |
|---|---|---|
| `cfa4-audio-dsp` | `remix.rs` | `render` |
| `cfa4-audio-dsp` | `sync.rs` | `mixdown` |
| `cfa4-cli` | `serve_monitor.rs` | `render` |
| `cfa4-cli` | `serve_monitor.rs` | `render_objects` |
| `cfa4-cli` | `serve_shuttle.rs` | `mix_rate` |
| `cfa4-cli` | `serve_tts.rs` | `preview_audio` |
| `cfa4-cli` | `serve_viewport3d.rs` | `render` |
| `cfa4-color` | `log.rs` | `apple_log_encode` |
| `cfa4-color` | `log.rs` | `clog2_encode` |
| `cfa4-color` | `log.rs` | `clog3_encode` |
| `cfa4-color` | `log.rs` | `dlog_encode` |
| `cfa4-color` | `log.rs` | `log3g10_encode` |
| `cfa4-color` | `log.rs` | `logc3_encode` |
| `cfa4-color` | `log.rs` | `logc4_encode` |
| `cfa4-color` | `log.rs` | `slog3_encode` |
| `cfa4-color` | `log.rs` | `vlog_encode` |
| `cfa4-color` | `transform.rs` | `encode_channel` |
| `cfa4-engine` | `aaf_omf.rs` | `export_aaf` |
| `cfa4-engine` | `aaf_omf.rs` | `export_omf` |
| `cfa4-engine` | `commands.rs` | `preview_transition` |
| `cfa4-engine` | `export_tools.rs` | `default_export_dir` |
| `cfa4-engine` | `export_tools.rs` | `export_media` |
| `cfa4-engine` | `export_tools.rs` | `spawn_export` |
| `cfa4-engine` | `interchange.rs` | `export` |
| `cfa4-engine` | `keyboard.rs` | `frame_export_target` |
| `cfa4-engine` | `perf.rs` | `export_json` |
| `cfa4-engine` | `previews.rs` | `render` |
| `cfa4-engine` | `previews.rs` | `render_audio` |
| `cfa4-engine` | `project_tools.rs` | `previews_dir` |
| `cfa4-engine` | `project_tools.rs` | `previews_dir_for` |
| `cfa4-engine` | `proxies.rs` | `proxy_dir` |
| `cfa4-engine` | `remix.rs` | `remixed_clips` |
| `cfa4-engine` | `sequence_extras.rs` | `mix_peak_db` |
| `cfa4-engine` | `settings.rs` | `previews_root` |
| `cfa4-engine` | `slip.rs` | `preview` |
| `cfa4-engine` | `studio.rs` | `render_source` |
| `cfa4-engine` | `surface_edit.rs` | `cmd_export` |
| `cfa4-engine` | `surface_edit.rs` | `export` |
| `cfa4-engine` | `voiceover.rs` | `mix_cues` |
| `cfa4-export` | `audio_copy.rs` | `mux_audio_tracks` |
| `cfa4-export` | `audio_copy.rs` | `mux_with_audio` |
| `cfa4-export` | `boundary_reencode.rs` | `check_mp4_boundary_reencode` |
| `cfa4-export` | `boundary_reencode.rs` | `execute_mp4_boundary_reencode` |
| `cfa4-export` | `boundary_reencode.rs` | `verify_mp4_boundary_reencode` |
| `cfa4-export` | `boundary_reencode_mkv.rs` | `check_mkv_boundary_reencode` |
| `cfa4-export` | `boundary_reencode_mkv.rs` | `execute_mkv_boundary_reencode` |
| `cfa4-export` | `boundary_reencode_mkv.rs` | `mkv_reencode_interval` |
| `cfa4-export` | `boundary_reencode_mkv.rs` | `plan_mkv_reencode_audio` |
| `cfa4-export` | `boundary_reencode_mpeg.rs` | `check_mpeg_boundary_reencode` |
| `cfa4-export` | `boundary_reencode_mpeg.rs` | `execute_mpeg_boundary_reencode` |
| `cfa4-export` | `boundary_reencode_mpeg.rs` | `verify_mpeg_boundary_reencode` |
| `cfa4-export` | `dcp_out.rs` | `dcp_export_rate` |
| `cfa4-export` | `lib.rs` | `encode_png` |
| `cfa4-export` | `lib.rs` | `encode_still` |
| `cfa4-export` | `lib.rs` | `encode_still_timed` |
| `cfa4-export` | `lib.rs` | `encode_still_with` |
| `cfa4-export` | `lib.rs` | `encode_still_with_quality` |
| `cfa4-export` | `lib.rs` | `encoder_registered` |
| `cfa4-export` | `lib.rs` | `export` |
| `cfa4-export` | `lib.rs` | `export_as11_parts` |
| `cfa4-export` | `lib.rs` | `export_chapters` |
| `cfa4-export` | `lib.rs` | `export_lock_wait` |
| `cfa4-export` | `lib.rs` | `export_range` |
| `cfa4-export` | `lib.rs` | `frame_renderer_registered` |
| `cfa4-export` | `lib.rs` | `gpu_render_stats` |
| `cfa4-export` | `lib.rs` | `hw_encode_stats` |
| `cfa4-export` | `lib.rs` | `note_hw_encode_declined` |
| `cfa4-export` | `lib.rs` | `note_hw_encode_frame` |
| `cfa4-export` | `lib.rs` | `note_hw_encode_session` |
| `cfa4-export` | `lib.rs` | `register_audio_encoder` |
| `cfa4-export` | `lib.rs` | `register_encoder` |
| `cfa4-export` | `lib.rs` | `register_frame_renderer` |
| `cfa4-export` | `lib.rs` | `reset_export_lock_wait` |
| `cfa4-export` | `pcm.rs` | `encode` |
| `cfa4-export` | `still.rs` | `encode` |
| `cfa4-export` | `still.rs` | `encode_with` |
| `cfa4-export` | `still_gainmap.rs` | `encode` |
| `cfa4-export` | `timeline_audio.rs` | `encode_sequence_audio` |
| `cfa4-media` | `generators.rs` | `render` |
| `cfa4-media` | `still/gainmap/write.rs` | `encode` |
| `cfa4-media` | `still/heif.rs` | `encode_png` |
| `cfa4-project` | `gtemplate.rs` | `base64_encode` |
| `cfa4-render` | `audio.rs` | `mix_sequence` |
| `cfa4-render` | `audio.rs` | `mix_sequence_layout` |
| `cfa4-render` | `blend.rs` | `composite` |
| `cfa4-render` | `blend.rs` | `composite_at` |
| `cfa4-render` | `blend.rs` | `mix_px` |
| `cfa4-render` | `checkpoint.rs` | `encode` |
| `cfa4-render` | `graphic_clip.rs` | `composite_raster` |
| `cfa4-render` | `graphic_clip.rs` | `composite_raster_blend` |
| `cfa4-render` | `graphic_clip.rs` | `render_graphic` |
| `cfa4-render` | `graphic_clip.rs` | `render_graphic_layers` |
| `cfa4-render` | `graphic_clip.rs` | `render_graphic_tight` |
| `cfa4-render` | `graphic_clip.rs` | `render_graphic_tight_with` |
| `cfa4-render` | `graphic_clip.rs` | `render_graphic_with` |
| `cfa4-render` | `lib.rs` | `render_clip` |
| `cfa4-render` | `lib.rs` | `render_item` |
| `cfa4-render` | `lib.rs` | `render_sequence` |
| `cfa4-render` | `lib.rs` | `render_sequence_rgba8` |
| `cfa4-render` | `lumetri_presets.rs` | `preview_image` |
| `cfa4-render` | `mask.rs` | `mix` |
| `cfa4-render` | `mixer.rs` | `mix_graph` |
| `cfa4-render` | `multicam.rs` | `render_angle` |
| `cfa4-render` | `multicam.rs` | `render_angle_thumbnail` |
| `cfa4-render` | `multicam.rs` | `render_grid` |
| `cfa4-render` | `multicam.rs` | `render_grid_page` |
| `cfa4-render` | `remix.rs` | `is_remixed` |
| `cfa4-smart-edit` | `smart_render.rs` | `plan_smart_render` |
| `cfa4-testkit` | `golden.rs` | `encode_png` |
| `cfa4-testkit` | `oracle.rs` | `encoders_or_skip` |
| `cfa4-testkit` | `oracle.rs` | `ffmpeg_has_encoder` |
| `cfa4-testkit` | `oracle.rs` | `fixture_encoders_or_skip` |
| `cfa4-testkit` | `oracle.rs` | `missing_fixture_encoder` |
| `cfa4-testkit` | `wav.rs` | `encode_f32` |

## 4. Nyilvános típusok osztályonként

A többi 1020 nyilvános típus („other” osztály) csak a `call-graph.json`-ban szerepel.

### Képkocka, kép, pixel (44)

| Crate | Modul | Fajta | Típus |
|---|---|---|---|
| `cfa4-audio-dsp` | `channels.rs` | enum | `Layout` |
| `cfa4-cli` | `serve_keyimg.rs` | struct | `KeyImageError` |
| `cfa4-cli` | `serve_surface.rs` | struct | `SurfaceError` |
| `cfa4-engine` | `control_surfaces.rs` | struct | `ControlSurfacePrefs` |
| `cfa4-engine` | `keyboard.rs` | struct | `FrameExportTarget` |
| `cfa4-engine` | `lib.rs` | struct | `AssistFrame` |
| `cfa4-engine` | `sequence_tools.rs` | struct | `DuplicateFrames` |
| `cfa4-engine` | `texture_cmds.rs` | struct | `PendingTexture` |
| `cfa4-engine` | `texture_cmds.rs` | struct | `TextureSession` |
| `cfa4-export` | `lib.rs` | struct | `EncoderFrame` |
| `cfa4-export` | `lib.rs` | trait | `FrameRenderer` |
| `cfa4-export` | `lib.rs` | type | `FrameRendererFactory` |
| `cfa4-export` | `settings.rs` | struct | `ImageOverlay` |
| `cfa4-export` | `timeline_render.rs` | trait | `RenderedFrames` |
| `cfa4-frame` | `convert.rs` | enum | `PixelFormat` |
| `cfa4-frame` | `gpu.rs` | struct | `GpuFrame` |
| `cfa4-frame` | `lib.rs` | enum | `Chroma` |
| `cfa4-frame` | `lib.rs` | enum | `ChromaLocation` |
| `cfa4-frame` | `lib.rs` | struct | `FrameLayout` |
| `cfa4-frame` | `lib.rs` | enum | `PixelData` |
| `cfa4-frame` | `lib.rs` | struct | `Region` |
| `cfa4-frame` | `lib.rs` | struct | `VideoFrame` |
| `cfa4-frame` | `side.rs` | struct | `FrameSideData` |
| `cfa4-golden` | `range_meter.rs` | struct | `RangeFrame` |
| `cfa4-golden` | `validation.rs` | struct | `FrameCapture` |
| `cfa4-gpu` | `shared.rs` | struct | `Planes` |
| `cfa4-gpu` | `shared.rs` | struct | `SharedLayout` |
| `cfa4-media` | `cache.rs` | struct | `FrameCache` |
| `cfa4-media` | `layered/mod.rs` | struct | `Pixels` |
| `cfa4-media` | `lib.rs` | struct | `FrameRequest` |
| `cfa4-media` | `sequence.rs` | type | `FrameLoader` |
| `cfa4-media` | `sequence.rs` | struct | `ImageSequenceSource` |
| `cfa4-media` | `still.rs` | struct | `Raster` |
| `cfa4-metrics` | `psnr.rs` | struct | `PlaneDiff` |
| `cfa4-qc` | `patterns.rs` | type | `Planes` |
| `cfa4-qc` | `target.rs` | struct | `PixelFormat` |
| `cfa4-render` | `graphic_clip.rs` | struct | `LayerRaster` |
| `cfa4-render` | `image.rs` | struct | `Image` |
| `cfa4-render` | `mask.rs` | struct | `ObjectRaster` |
| `cfa4-render` | `multicam.rs` | struct | `PageLayout` |
| `cfa4-render` | `plan.rs` | enum | `FramePlan` |
| `cfa4-render` | `scheduler.rs` | struct | `FrameCache` |
| `cfa4-render` | `scheduler.rs` | struct | `FrameKey` |
| `cfa4-smart-edit` | `media_index.rs` | struct | `FrameIndexEntry` |

### Idő (12)

| Crate | Modul | Fajta | Típus |
|---|---|---|---|
| `cfa4-cli` | `serve_feedback.rs` | struct | `TimecodeBase` |
| `cfa4-engine` | `media_queue.rs` | struct | `Ticket` |
| `cfa4-engine` | `timecode_sync.rs` | struct | `TimecodeSyncPrefs` |
| `cfa4-ffmpeg` | `vvenc.rs` | enum | `Rate` |
| `cfa4-qc` | `expect.rs` | struct | `Rate` |
| `cfa4-qc` | `inspect.rs` | struct | `TimecodeFacts` |
| `cfa4-render` | `remix.rs` | struct | `TickPiece` |
| `cfa4-time` | `hfr.rs` | struct | `HfrTimecode` |
| `cfa4-time` | `lib.rs` | struct | `FrameRate` |
| `cfa4-time` | `lib.rs` | struct | `Tick` |
| `cfa4-time` | `lib.rs` | enum | `TimeDisplay` |
| `cfa4-time` | `lib.rs` | struct | `TimeRange` |

### Job, sor, folyamat, megszakítás (46)

| Crate | Modul | Fajta | Típus |
|---|---|---|---|
| `cfa4-cli` | `ff_args.rs` | struct | `FfJob` |
| `cfa4-engine` | `ai_jobs_approval.rs` | struct | `AiJobAudit` |
| `cfa4-engine` | `ai_jobs_commands.rs` | struct | `AiJobs` |
| `cfa4-engine` | `ai_jobs_commands.rs` | struct | `JobRecord` |
| `cfa4-engine` | `autosave.rs` | struct | `Status` |
| `cfa4-engine` | `autosave.rs` | enum | `WorkerEvent` |
| `cfa4-engine` | `dcp_export.rs` | enum | `DcpStatus` |
| `cfa4-engine` | `dcpomatic_export.rs` | struct | `QueueDcpomatic` |
| `cfa4-engine` | `export_queue_store.rs` | struct | `QueueStore` |
| `cfa4-engine` | `export_tools.rs` | struct | `ExportQueue` |
| `cfa4-engine` | `export_tools.rs` | struct | `QueueItem` |
| `cfa4-engine` | `export_tools.rs` | enum | `QueueStatus` |
| `cfa4-engine` | `lib.rs` | struct | `Job` |
| `cfa4-engine` | `lib.rs` | struct | `SteppedJob` |
| `cfa4-engine` | `media_pool.rs` | struct | `OfflineStatus` |
| `cfa4-engine` | `media_queue.rs` | struct | `Queue` |
| `cfa4-engine` | `plane_track.rs` | struct | `PlaneJob` |
| `cfa4-engine` | `proxies.rs` | struct | `PendingJob` |
| `cfa4-engine` | `qc.rs` | enum | `QcStatus` |
| `cfa4-engine` | `task_host.rs` | struct | `TaskHost` |
| `cfa4-export` | `job.rs` | struct | `Exporter` |
| `cfa4-export` | `job.rs` | enum | `Step` |
| `cfa4-export` | `lib.rs` | struct | `Progress` |
| `cfa4-ffmpeg` | `amf.rs` | struct | `AmfStatus` |
| `cfa4-ffmpeg` | `lib.rs` | struct | `RestrictedStatus` |
| `cfa4-ffmpeg` | `lib.rs` | struct | `Status` |
| `cfa4-golden` | `validation.rs` | enum | `Status` |
| `cfa4-gpu` | `multi/mod.rs` | struct | `Job` |
| `cfa4-gstreamer` | `lib.rs` | struct | `ElementStatus` |
| `cfa4-gstreamer` | `lib.rs` | struct | `Status` |
| `cfa4-qc` | `report.rs` | enum | `RenderStatus` |
| `cfa4-qc` | `report.rs` | enum | `Status` |
| `cfa4-render` | `camera_path.rs` | struct | `Step` |
| `cfa4-render` | `cftrack.rs` | struct | `CorrStep` |
| `cfa4-render` | `plan.rs` | enum | `PlanStep` |
| `cfa4-render` | `plane.rs` | struct | `PlaneStep` |
| `cfa4-render` | `scheduler.rs` | struct | `CancelToken` |
| `cfa4-render` | `scheduler.rs` | struct | `Job` |
| `cfa4-render` | `scheduler.rs` | struct | `JobId` |
| `cfa4-render` | `template.rs` | struct | `TemplateStep` |
| `cfa4-render` | `track.rs` | struct | `Step` |
| `cfa4-route` | `gpu_unlock.rs` | enum | `Status` |
| `cfa4-route` | `lib.rs` | struct | `Task` |
| `cfa4-route` | `table.rs` | struct | `TaskRule` |
| `cfa4-smart-edit` | `media_index.rs` | enum | `DependencyStatus` |
| `cfa4-testkit` | `fixtures.rs` | enum | `Status` |

### Hang (63)

| Crate | Modul | Fajta | Típus |
|---|---|---|---|
| `cfa4-audio-dsp` | `channels.rs` | struct | `Pan51` |
| `cfa4-audio-dsp` | `effects/channel.rs` | struct | `ChannelVolume` |
| `cfa4-audio-dsp` | `effects/special.rs` | struct | `AmbisonicsPanner` |
| `cfa4-audio-dsp` | `effects/special.rs` | struct | `ChannelMixer` |
| `cfa4-audio-dsp` | `effects/special.rs` | struct | `LoudnessMeterFx` |
| `cfa4-audio-dsp` | `lib.rs` | trait | `AudioEffect` |
| `cfa4-audio-dsp` | `loudness.rs` | struct | `LoudnessMeter` |
| `cfa4-audio-dsp` | `loudness.rs` | struct | `LoudnessSummary` |
| `cfa4-engine` | `aaf_omf.rs` | enum | `AudioMode` |
| `cfa4-engine` | `aaf_omf.rs` | struct | `AudioPlan` |
| `cfa4-engine` | `autosave.rs` | struct | `AudioPrefs` |
| `cfa4-engine` | `project_panel.rs` | struct | `ProjectPanelPrefs` |
| `cfa4-engine` | `settings.rs` | struct | `AudioHardwarePrefs` |
| `cfa4-engine` | `studio.rs` | enum | `AudioDirection` |
| `cfa4-engine` | `studio.rs` | struct | `ProgramAudio` |
| `cfa4-engine` | `task_host.rs` | type | `Sampler` |
| `cfa4-engine` | `voiceover.rs` | trait | `AudioInput` |
| `cfa4-export` | `audio_copy.rs` | struct | `AudioDrop` |
| `cfa4-export` | `audio_copy.rs` | struct | `AudioPlan` |
| `cfa4-export` | `audio_copy.rs` | struct | `AudioTrackCopy` |
| `cfa4-export` | `audio_copy.rs` | struct | `AudioTrackInput` |
| `cfa4-export` | `audio_copy.rs` | struct | `AudioTrackReport` |
| `cfa4-export` | `audio_out.rs` | struct | `LoudnessReport` |
| `cfa4-export` | `lib.rs` | trait | `AudioEncoder` |
| `cfa4-export` | `lib.rs` | type | `AudioEncoderFactory` |
| `cfa4-export` | `lib.rs` | struct | `HlsAudioRendition` |
| `cfa4-export` | `settings.rs` | enum | `AudioCodec` |
| `cfa4-export` | `settings.rs` | struct | `AudioSettings` |
| `cfa4-export` | `settings.rs` | struct | `LoudnessNormalization` |
| `cfa4-export` | `settings.rs` | enum | `SampleFormat` |
| `cfa4-export` | `smart_cut_mkv.rs` | struct | `MkvAudio` |
| `cfa4-export` | `smart_cut_mkv.rs` | struct | `MkvAudioCopy` |
| `cfa4-export` | `smart_cut_mpeg.rs` | struct | `MpegAudioDrop` |
| `cfa4-export` | `smart_cut_mpeg.rs` | struct | `MpegAudioReport` |
| `cfa4-export` | `smart_cut_mpeg.rs` | struct | `MpegAudioTrack` |
| `cfa4-frame` | `lib.rs` | struct | `AudioBuffer` |
| `cfa4-media` | `lib.rs` | struct | `AudioStreamInfo` |
| `cfa4-media` | `lib.rs` | struct | `ObjectAudio` |
| `cfa4-media` | `still/exr/piz.rs` | struct | `PizChannel` |
| `cfa4-media` | `still/gainmap.rs` | struct | `Channel` |
| `cfa4-metrics` | `audio.rs` | struct | `AudioNull` |
| `cfa4-metrics` | `audio.rs` | struct | `ChannelNull` |
| `cfa4-metrics` | `resource.rs` | struct | `MemSample` |
| `cfa4-project` | `essential.rs` | enum | `AudioType` |
| `cfa4-project` | `essential.rs` | struct | `Loudness` |
| `cfa4-project` | `essential.rs` | struct | `Pan` |
| `cfa4-project` | `lib.rs` | struct | `AudioChannelMap` |
| `cfa4-project` | `lib.rs` | enum | `AudioChannels` |
| `cfa4-project` | `mixer.rs` | struct | `MixerStrip` |
| `cfa4-project` | `multicam.rs` | enum | `MulticamAudio` |
| `cfa4-project` | `object.rs` | struct | `ObjectSample` |
| `cfa4-project` | `studio.rs` | struct | `AudioMix` |
| `cfa4-qc` | `audio.rs` | struct | `AudioFacts` |
| `cfa4-qc` | `target.rs` | struct | `AudioTarget` |
| `cfa4-qc` | `target.rs` | struct | `LoudnessTarget` |
| `cfa4-render` | `lumetri_cube.rs` | struct | `CubeSample` |
| `cfa4-render` | `preview.rs` | struct | `AudioSegment` |
| `cfa4-smart-edit` | `audio_index.rs` | enum | `AudioCodec` |
| `cfa4-smart-edit` | `audio_index.rs` | struct | `AudioConfig` |
| `cfa4-smart-edit` | `audio_index.rs` | struct | `AudioIndex` |
| `cfa4-smart-edit` | `audio_index.rs` | enum | `AudioIndexError` |
| `cfa4-smart-edit` | `audio_index.rs` | struct | `AudioUnit` |
| `cfa4-testkit` | `smk.rs` | enum | `AudioKind` |

### Szín (36)

| Crate | Modul | Fajta | Típus |
|---|---|---|---|
| `cfa4-color` | `lib.rs` | struct | `ColorInfo` |
| `cfa4-color` | `lib.rs` | struct | `HdrMetadata` |
| `cfa4-color` | `lib.rs` | enum | `Matrix` |
| `cfa4-color` | `lib.rs` | enum | `Primaries` |
| `cfa4-color` | `lib.rs` | enum | `Transfer` |
| `cfa4-color` | `lut.rs` | struct | `Lut` |
| `cfa4-color` | `lut.rs` | struct | `Lut1d` |
| `cfa4-color` | `lut.rs` | struct | `Lut3d` |
| `cfa4-color` | `lut.rs` | enum | `LutFormat` |
| `cfa4-color` | `spaces.rs` | struct | `ColorPipeline` |
| `cfa4-color` | `spaces.rs` | enum | `ColorSpace` |
| `cfa4-color` | `transform.rs` | struct | `ToneMap` |
| `cfa4-engine` | `settings.rs` | struct | `ColorPrefs` |
| `cfa4-engine` | `settings.rs` | struct | `LabelColor` |
| `cfa4-engine` | `surface_feedback.rs` | enum | `TallyColor` |
| `cfa4-engine` | `user_luts.rs` | struct | `UserLut` |
| `cfa4-export` | `lib.rs` | struct | `ColorSignal` |
| `cfa4-ffmpeg` | `vvenc.rs` | struct | `Hdr` |
| `cfa4-frame` | `side.rs` | enum | `DynamicHdr` |
| `cfa4-gpu` | `lut.rs` | struct | `GpuLut` |
| `cfa4-gpu` | `transfer/device.rs` | struct | `TransferDevice` |
| `cfa4-gpu` | `transfer/mod.rs` | trait | `GpuTransfer` |
| `cfa4-gpu` | `transfer/mod.rs` | enum | `TransferError` |
| `cfa4-gpu` | `transfer/mod.rs` | struct | `TransferReport` |
| `cfa4-gpu` | `transfer/mod.rs` | struct | `TransferRequest` |
| `cfa4-media` | `camera_meta.rs` | struct | `CameraColor` |
| `cfa4-project` | `lib.rs` | struct | `ProjectLut` |
| `cfa4-project` | `marker_color.rs` | struct | `HexColor` |
| `cfa4-project` | `script.rs` | enum | `ScriptColor` |
| `cfa4-project` | `script.rs` | struct | `ScriptLineColor` |
| `cfa4-qc` | `target.rs` | struct | `ColorTarget` |
| `cfa4-render` | `luts.rs` | enum | `LutKind` |
| `cfa4-render` | `luts.rs` | struct | `LutMeta` |
| `cfa4-render` | `luts.rs` | struct | `LutWarning` |
| `cfa4-render` | `luts.rs` | enum | `LutWarningCode` |
| `cfa4-render` | `vfx/tone_map.rs` | struct | `ToneParams` |

### Render, kompozíció, előnézet, proxy (79)

| Crate | Modul | Fajta | Típus |
|---|---|---|---|
| `cfa4-audio-dsp` | `effects/mod.rs` | struct | `EffectInfo` |
| `cfa4-audio-dsp` | `remix.rs` | struct | `Plan` |
| `cfa4-engine` | `auto_previews.rs` | struct | `AutoPreviews` |
| `cfa4-engine` | `clip_ops.rs` | struct | `SourceView` |
| `cfa4-engine` | `external_fetch_plan.rs` | enum | `FetchPlanError` |
| `cfa4-engine` | `gesture_evdev.rs` | enum | `HandSource` |
| `cfa4-engine` | `lib.rs` | trait | `DisplayRenderer` |
| `cfa4-engine` | `lib.rs` | struct | `EffectSel` |
| `cfa4-engine` | `masks.rs` | struct | `TransitionMaskSel` |
| `cfa4-engine` | `media_pool.rs` | struct | `ProxySource` |
| `cfa4-engine` | `media_pool.rs` | struct | `SlateSource` |
| `cfa4-engine` | `plan.rs` | struct | `PlanStore` |
| `cfa4-engine` | `presets.rs` | struct | `EffectPreset` |
| `cfa4-engine` | `previews.rs` | struct | `PreviewStore` |
| `cfa4-engine` | `previews.rs` | enum | `RenderMode` |
| `cfa4-engine` | `settings.rs` | struct | `ProxyPrefs` |
| `cfa4-engine` | `surface_out.rs` | struct | `Plan` |
| `cfa4-engine` | `task_host.rs` | struct | `Preview` |
| `cfa4-engine` | `timeline_adapter.rs` | trait | `ArtifactSource` |
| `cfa4-export` | `as02_share.rs` | struct | `Plan` |
| `cfa4-export` | `as02_share.rs` | struct | `VersionPlan` |
| `cfa4-export` | `dcp_iab.rs` | struct | `IabSourceInfo` |
| `cfa4-export` | `lib.rs` | struct | `GpuRenderStats` |
| `cfa4-export` | `mkv_source.rs` | enum | `MkvSourceError` |
| `cfa4-export` | `settings.rs` | struct | `ExportEffects` |
| `cfa4-export` | `settings.rs` | enum | `GpuRendering` |
| `cfa4-export` | `smart_cut.rs` | struct | `Mp4CopySource` |
| `cfa4-export` | `smart_cut_mkv.rs` | struct | `MkvCopySource` |
| `cfa4-export` | `smart_cut_mpeg.rs` | struct | `MpegCopySource` |
| `cfa4-export` | `timeline_render.rs` | struct | `RenderedPicture` |
| `cfa4-export` | `timeline_render.rs` | struct | `TimelineSource` |
| `cfa4-gpu` | `export_renderer.rs` | struct | `ExportRenderer` |
| `cfa4-gpu` | `lib.rs` | struct | `GpuCompositor` |
| `cfa4-gpu` | `lib.rs` | struct | `PreparedPlan` |
| `cfa4-media` | `animated.rs` | struct | `AnimatedSource` |
| `cfa4-media` | `auro.rs` | struct | `AuroSource` |
| `cfa4-media` | `generators.rs` | struct | `GeneratorSource` |
| `cfa4-media` | `lib.rs` | trait | `MediaSource` |
| `cfa4-media` | `lib.rs` | struct | `OfflineSource` |
| `cfa4-media` | `lib.rs` | type | `SharedSource` |
| `cfa4-media` | `still.rs` | struct | `StillSource` |
| `cfa4-media` | `wav.rs` | struct | `WavSource` |
| `cfa4-project` | `effect.rs` | struct | `EffectDef` |
| `cfa4-project` | `effect.rs` | struct | `EffectInstance` |
| `cfa4-project` | `effect.rs` | enum | `EffectKind` |
| `cfa4-project` | `graphic_design.rs` | struct | `SourceGraphic` |
| `cfa4-project` | `graphic_design.rs` | type | `SourceGraphics` |
| `cfa4-project` | `lib.rs` | struct | `Transition` |
| `cfa4-project` | `lib.rs` | enum | `TransitionAlign` |
| `cfa4-project` | `mask.rs` | enum | `MaskSource` |
| `cfa4-project` | `multicam.rs` | struct | `MulticamSource` |
| `cfa4-project` | `object.rs` | enum | `ObjectSource` |
| `cfa4-project` | `paint.rs` | struct | `CloneSource` |
| `cfa4-project` | `studio.rs` | enum | `SourceKind` |
| `cfa4-project` | `studio.rs` | struct | `SourceTransform` |
| `cfa4-project` | `studio.rs` | struct | `StudioSource` |
| `cfa4-qc` | `report.rs` | struct | `RenderOutcome` |
| `cfa4-render` | `blend.rs` | enum | `Blend` |
| `cfa4-render` | `graph.rs` | struct | `RenderGraph` |
| `cfa4-render` | `lib.rs` | struct | `RenderOptions` |
| `cfa4-render` | `lib.rs` | struct | `SourceMap` |
| `cfa4-render` | `lib.rs` | trait | `SourceProvider` |
| `cfa4-render` | `plan.rs` | struct | `PlanLayer` |
| `cfa4-render` | `transitions/mosh.rs` | struct | `MoshSource` |
| `cfa4-route` | `gpu_unlock.rs` | enum | `Source` |
| `cfa4-smart-edit` | `capabilities.rs` | struct | `CompositeDecision` |
| `cfa4-smart-edit` | `copy_planner.rs` | enum | `PlanRefusal` |
| `cfa4-smart-edit` | `copy_planner.rs` | struct | `SmartCutPlan` |
| `cfa4-smart-edit` | `edit_decision.rs` | enum | `RenderCause` |
| `cfa4-smart-edit` | `media_index.rs` | struct | `SourceFingerprint` |
| `cfa4-smart-edit` | `plan.rs` | struct | `ExportExecutionPlan` |
| `cfa4-smart-edit` | `plan.rs` | struct | `PlanSegment` |
| `cfa4-smart-edit` | `plan.rs` | struct | `SegmentSource` |
| `cfa4-smart-edit` | `render_slices.rs` | struct | `RenderSlice` |
| `cfa4-smart-edit` | `render_slices.rs` | struct | `SlicePlan` |
| `cfa4-smart-edit` | `smart_render.rs` | enum | `RenderRefusal` |
| `cfa4-smart-edit` | `smart_render.rs` | struct | `SmartRenderPlan` |
| `cfa4-smart-edit` | `smart_render.rs` | struct | `SmartRenderRequest` |
| `cfa4-testkit` | `av2.rs` | struct | `Source` |

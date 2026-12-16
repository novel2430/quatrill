# Background media and video playback

> Quatrill v1.0.0 development cycle · Phase 02 · Historical engineering record.

## Outcome
Read song-level BACKGROUND and supported first-layer BGCHANGES/BGCHANGES1/ANIMATIONS. Resolve exact or unique case-insensitive paths inside the song root; reject absolute paths, parent traversal, external symlinks and scripts. Interpret song timing (offset/BPM/stops/delays/warps); last same-time cue wins, allow simple cuts, positive rates and explicit loop flags. No arbitrary video discovery, multilayer effects, secondary resources, Lua or transitions. Unsupported/missing cues fall back to still image or solid background.

An independent muted FFmpeg process produces normalized 30 fps CFR frames, maximum 960×540 RGBA, preserving display aspect including sample aspect ratio. Presentation timestamp is frame index / 30, not original packet PTS. Bounded queue (3) and latest-due frame selection prevent unbounded history; retain future frame. Eight pulls per render, fall back when >300 ms late, cancel after five seconds without needed progress. Non-loop EOF holds last frame. Pause/rate/restart follow source clock/epoch. Upload on render thread, one present; cancellation/reaping outside frame hot path.

## Evidence and limits
FFmpeg 7.1.5 command fixtures: VFR → 30 frames/s, anamorphic 4:3 SAR → 426×240, 1200×800 image → 810×540, looping 0.5 s clip → 40 frames, missing file rejected. Initial Rust/SDL runtime checks were pending. Decoder lag is decoder PTS vs estimated source clock, not measured physical A/V sync. Phase 03 unified frame parsing and worker ownership; current presentation defaults evolved after this delivery.

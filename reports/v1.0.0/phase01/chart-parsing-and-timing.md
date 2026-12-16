# Chart parsing and timing

> Quatrill v1.0.0 development cycle · Phase 01 · Historical engineering record.

## Outcome
Vendored RSSP core 0.4.292 with MIT notice, keeping its source unchanged at this stage. SM/SSC dance-single charts compile to native note events in source-audio microseconds. Retain musical row, lane, kind, head/tail time, judgability and optional keysound index. RSSP resolves split timing, BPM, stop, delay, warp, fake, speed and scroll segments. Quatrill does not play keysounds.

C-style rendering used time-indexed visibility; the actual audio clock replaced synthetic time. Chart loading resolves `#MUSIC` relative to the simfile (or explicit override). Negative-time and chart/audio-end transport were addressed during engine integration.

## Validation and limits
Headless chart listing, dump and scan were introduced to separate parser validation from rendering. Parser normalization/repair follows RSSP (including invalid hold removal); a successful parse does not establish exact Etterna parity. Golden timing/real-corpus regression evolved later, with the final sampled coverage in [release validation](../phase03/release-candidate-validation.md).

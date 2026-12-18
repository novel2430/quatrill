# Engineering reports

These are historical engineering records, not current implementation specifications. The target release version defines the development cycle; Phase numbering starts again for a new cycle when phases are useful.

## Report policy

- Place reports under `reports/vX.Y.Z/phaseNN/` (or directly under the version for work without phases). Use the intended release version even before Cargo metadata is bumped.
- Use descriptive lowercase kebab-case filenames, one coherent engineering topic per report, not one report per patch, Round, fix, or routine UI change. Prefer updating the existing topic within the active phase; small fixes may need only a commit or changelog entry.
- Keep objectives, consequential decisions and rationale, implemented outcomes, reproducible evidence and limitations. Distinguish planned tests, authored tests, actual execution and operator observations. Do not turn incomplete verification into a pass.
- At phase close consolidate intermediate reports; remove obsolete plans, repeated logs and patch commands. Store raw captures and private data outside Git. The original report history remains in Git commits.
- Freeze released-version reports; use `docs/` and source for current behavior. Read historical reports only when relevant to the task, not as default agent context. Do not create reports merely because an agent made a change.

## v1.0.0 — first release cycle

### Phase 01

- [Audio foundation and clock mapping](v1.0.0/phase01/audio-foundation.md)
- [Chart parsing and timing](v1.0.0/phase01/chart-parsing-and-timing.md)
- [Workspace and rendering foundation](v1.0.0/phase01/foundation-and-rendering.md)
- [Judgment and engine integration](v1.0.0/phase01/judgment-and-engine-integration.md)
- [MinaCalc difficulty integration](v1.0.0/phase01/minacalc-integration.md)

### Phase 02

- [Background media and video playback](v1.0.0/phase02/background-media.md)
- [Frame pacing and diagnostics](v1.0.0/phase02/frame-pacing-and-diagnostics.md)
- [Gameplay presentation and hit feedback](v1.0.0/phase02/gameplay-presentation-and-feedback.md)
- [Library UI and media preview](v1.0.0/phase02/library-ui-and-media-preview.md)
- [Local library, cache and chart identity](v1.0.0/phase02/local-library.md)
- [Results and basic score persistence](v1.0.0/phase02/results-and-score-persistence.md)

### Phase 03

- [Application lifecycle refactoring](v1.0.0/phase03/application-lifecycle-refactoring.md)
- [Benchmark infrastructure and measured performance](v1.0.0/phase03/benchmark-and-performance.md)
- [Timing offsets and calibration](v1.0.0/phase03/calibration.md)
- [Component and domain consolidation](v1.0.0/phase03/component-and-domain-consolidation.md)
- [Configuration system and avatar loading](v1.0.0/phase03/configuration-and-avatar.md)
- [Developer tooling and regression consolidation](v1.0.0/phase03/developer-tooling-and-regression.md)
- [Keyboard navigation and input ownership](v1.0.0/phase03/keyboard-navigation.md)
- [Cross-pack search and design system](v1.0.0/phase03/library-search-and-design-system.md)
- [Source provenance and license audit](v1.0.0/phase03/license-audit.md)
- [NoteSkin and hit feedback development](v1.0.0/phase03/noteskins-and-hit-feedback.md)
- [Pattern, timing and progression analytics](v1.0.0/phase03/pattern-timing-and-progression-analytics.md)
- [Player Profile, activity and skill rating](v1.0.0/phase03/player-profile-and-analytics.md)
- [Release candidate validation](v1.0.0/phase03/release-candidate-validation.md)
- [Scores, replay and history](v1.0.0/phase03/scores-and-replay.md)

The reports were consolidated before the first release; older Phase/Round files remain in the pre-consolidation Git history. The release-candidate and license audit preserve primary evidence identities and limitations. No runtime verification was performed as part of this editorial change.

# RuStudio Background — cloud migration

Status: bootstrap only. Upstream v0.10.4, commit 3a2451053f0f9ad53fabc99cb82fa96d197a3f7f.
This branch is NOT the installed V18 or a V19 release.

Recovered from the previous verified Windows build procedure:
- Explicit C++ shared runtime dependency in the Android cdylib build.
- Retain upstream no-undefined and 16 KiB ELF alignment checks.
- Use 16 KiB APK zip alignment.

Pending: retrieve the original V18 integrated patch from the PC:
Documents/RuStudioBackground/checks/v18/v18-integrated.patch.
The 25 custom source changes (including scoped background grants, checkpoints,
bulk edits, local preview, input, and encrypted storage) are not present yet.
Compare the patch against this branch, avoid duplicate linker flags, run the
six policy tests and a full Android build, then test on the physical device.

The original Android Actions workflow is manually triggered. It generates a
debug-signed APK; this cannot update an existing V18 signed by a different key.
Do not uninstall or erase existing app data. Do not upload signing keys,
passwords, MCP tokens or local credentials to this repository. The release
signing process needs a separately authorized secure setup.

The branch is named background to avoid automatic main-branch CI on pushes.
Preserve upstream license and attribution. Keep the repository private.

## V19 preparation (before V18 patch recovery)
- Android's default Auto-Recovery interval is now one minute instead of five.
  An explicitly saved setting still takes precedence. This does not publish
  or overwrite the user's original place. Upstream suspend-save is unchanged.
- Candidate session lifetime helper: tools/migration/v19_session_policy.rs.
  No fixed time limit, following the user's revised requirement. An explicitly
  approved in-memory local session stays valid until revoked or its existing
  security/lifecycle conditions fail. No persistent approval or auto-renewal.
  This is NOT connected to the runtime yet. Recover V18's Grant and permission
  UI first; remove its time-only expiry and countdown, preserve separate edit
  and Play grants, document/token scope, lock/service checks, command allowlists,
  revocation epochs and local-only scope. Never authorize from network calls.
  Test with elapsed time exceeding 30 minutes on the physical device.
- Confirm actual relay disconnect reasons separately; session duration is
  not the same as the cloud relay or connector transport lifetime.
- After migration, test dirty revision recovery while minimized, process
  termination and restore, repeated save failures, and document switching.
  No claim of successful physical tests or final APK until performed.

## Stability round
- Native relay: release shared mutex before register-failure backoff;
  failed resume probes and keepalive timeouts now use the existing retry
  path and display Reconnecting rather than stale Connected. Local listener
  status is still reported separately in the tooltip. Authentication unchanged.
- Android hidden recovery: CPU-only periodic autosave tick every five seconds
  while MCP is active and the app is suspended. New snapshots are deferred
  when RAM is unknown or below 1024 MiB or the OS reports low memory.
  The existing revision checks and one-minute default determine actual saves.
  No new background grants, cloud saves, or renderer calls are introduced.
- Manual and path-filtered lightweight policy CI; no automatic APK builds.
- Reconcile overlapping files with the original V18 patch before release.
  Full compilation, relay integration tests and physical recovery tests pending.

## Recovery integrity round
- Each autosave uses a fresh data/metadata generation. Only a successfully
  committed replacement retires the previous generation. A failed worker or
  failed metadata write cleans up the new pair, not the old committed pair.
- Mobile suspend processes the completed worker result before deciding
  whether the latest revision still requires a synchronous snapshot.
- Added an actual filesystem-failure regression test for a blocked metadata
  destination and a successful retry. It requires the full workspace build.
- Added manual targeted recovery CI; smoke-test run 48771269263 passed the
  separate session-policy and shell-syntax checks. No physical Android
  validation or full V18 migration yet.

## V18 update compatibility gate
- Original V18 APK located in Android Downloads; SHA-256 matched the recorded release. No source patch found in the searched phone directories.
- `bash tools/migration/verify-v18-upgrade.sh ORIGINAL_V18.apk CANDIDATE.apk` verifies the known baseline hash, actual APK signatures/certificate digests, package ID, increased versionCode, ARM64 libraries and 16 KiB zip alignment using Android SDK Build Tools. A different certificate or unchanged version is rejected. The gate does not establish feature parity or data retention.
- On the phone, shell syntax and rejection of identical candidate / wrong baseline were tested. Android SDK verification tools are absent there; full verification must run with the SDK against a real signed candidate. The original integrated V18 patch remains required. Do not distribute the diagnostic APK as an update.

## Integration round: recovery polling and patch import
- Split autosave result polling from permission to start a new snapshot. On Android, an in-flight write may finish after MCP stops or background pause is selected, but memory pressure or disabled new work must not start another DOM clone. Foreground autosave behavior remains unchanged.
- Added `tools/migration/integrate-v18.sh` to stage the original patch on an isolated Git worktree with three-way merging and explicit conflict review. Fixture tests passed for preserving both changes and rejecting a missing patch. No real V18 patch was available.
- Rust syntax parsing passed for both modified source files; six isolated session-policy tests passed. Full Cargo tests blocked by missing offline blake2 dependency; no SDK on phone. Android runtime and V18 feature parity remain unverified.

## Manual reconstruction round 1 (not original V18 source)
- Added MCP `bulk_set_properties`, local BaseParts only, max 256 distinct targets, common geometry/material properties only, preview default, full validation before one document-history operation. Existing edit permission and confirmation gate apply; cloud/live places rejected. It does not reproduce every original bulk-edit capability.
- Added read-only `recovery_status` to report current/committed revisions and save progress without returning file contents. Existing undo/redo, insert_model, screenshot, play, stop and send_input are present in upstream, but V18-specific background behavior remains unverified.
- Added real workspace regression tests for bulk validation, undo/redo and recovery document scope, plus CI steps. Rust syntax and JSON schema checks passed locally; Cargo compilation is blocked by missing offline dependencies. No APK or runtime verification yet.

## Manual reconstruction round 2 — named checkpoints
- Added checkpoint_create/list/restore through existing Places permissions. Immutable local place snapshots, no arbitrary path, 20 entries max, 64 MiB each. Foreground only, no live/cloud/project-linked places. Restore refuses dirty current places and decodes first, installs unsaved copy, never intentionally overwrites checkpoint. Mobile memory gate: 1024 MiB available; storage is not encrypted by this feature.
- Three actual filesystem tests passed on Termux (immutability/path validation, incomplete/limit cases, symlink rejection); six isolated session-policy tests passed again. Rust syntax parsed; full workspace compile and Android restoration test remain pending. No V18 original patch or compatible release signing key available on the phone.

## Manual reconstruction round 3 — native preview and play status
- Added `viewport_preview`: reads the app's own 3D render target in foreground only, bounded to 640 pixels on either axis, no file writes or OS screen capture. Cancels if the document changes, MCP/read permission is unavailable, or the app suspends. Existing full screenshot retained.
- Added read-only `play_status`. Upstream already provides `play`, `stop`, `send_input`, `set_camera` and `insert_model`; these are not new V18 reconstructions and their specialized background variants remain unverified.
- Rust parsing and 53 unique tool definitions verified. Preview regression test added to manual workspace CI; not yet executed locally. Full runtime and release signing remain blocked.

## Manual reconstruction round 4 — scoped Android background session and import review
- Wired in-memory, no fixed duration background authorization to Android permissions UI and MCP dispatch. Explicit local approval, authenticated transport, local edit document, visible service and unlocked interactive device required; invalid context revokes approval. Only session/tree/recovery/play status and bounded bulk edit requests are allowed in suspended mode, existing group and confirmation checks retained. Background writes requiring another confirmation are rejected rather than silently accepted. This does not reproduce the original V18 Playtest/rendering background implementation; no GPU readbacks were enabled without a surface.
- Added model import preview, script count and explicit script opt-in parameter, 64 MiB file cap, regular file and extension validation, mobile RAM check. Import remains foreground only. These are design decisions, not measured mobile performance improvements.
- Seven standalone scope tests and three checkpoint storage tests passed on Termux; Rust parsing and diff checks passed. Full Android JNI/build/runtime verification, background screenshot/Playtest, encrypted credential migration, original feature parity and release signature still pending.

## Manual reconstruction round 5 — protected MCP token and bounded cached preview
- Android Keystore AES-256-GCM encrypts the MCP bearer token before writing settings; existing plaintext settings are migrated on initialization. Missing keys or encryption failures disable startup or refuse the write; no plaintext fallback in new Android saves. Android runtime cryptography and V18 credential parity remain untested. This is MCP-token protection, not a general encrypted vault.
- Added cached_viewport_preview for approved local background sessions: reuses only the explicitly requested foreground image for the same document revision, labels age and stale origin, clears on revocation/document change/memory pressure. It is not a live background render. Existing simulation CPU loop remains unchanged; full background Playtest and live GPU preview still require Android-specific implementation and testing.
- Rust syntax and isolated scope tests pass. Full ARM64 build requested as a diagnostic only, not an installable V18 upgrade.

## Manual reconstruction round 6 — separate local Playtest observation
- Background approval now binds to both the saved edit document and current Play DataModel; start/stop or replacement revokes approval. Explicit local approval while playing permits status and Output reads only. No remote input or arbitrary script evaluation was enabled while suspended. Upstream already implements a CPU-only hidden simulation tick; added a memory-pressure delay on Android. Eight isolated session tests passed; Android runtime and live background GPU rendering remain unverified.
- Original V18 source/patch and signing material remain inaccessible (Windows offline). This branch cannot be declared V18-equivalent.

## Manual reconstruction round 7 — Android private credential vault
- Android private account store now seals entries with a separate non-exportable Android Keystore AES-256-GCM key and entry-name authenticated data. Existing private store files migrate on read, only returning the data after an atomic sealed replacement. Failure leaves the original entry intact; no plaintext write fallback. No MCP credential-export tools added. The MCP token remains protected by its separate key. User-supplied import files are not migrated or deleted.
- Two actual filesystem tests using synthetic sealed envelopes passed on Termux; they verify atomic replacement, rejected unsealed writes, temporary cleanup and file permissions, not Android cryptography. Rust parsing passed. Android runtime tests still required.
- Earlier diagnostic build (04dfa5c) and regression suite (62b08d6) succeeded; policy workflow at 1309f4c succeeded. These do not establish the latest commit or V18 release parity. Original Windows PC remains offline. Live offscreen rendering has not been implemented: Android suspends the native surface and evicts assets; current cached preview is deliberately labeled as not live.

## Mobile-only continuation — isolated QA APK
- Verified GitHub Actions success for ARM64 diagnostic and policy tests at a557099, and recovery regressions at 62b08d6. No desktop access requested.
- Added explicit --isolated-v19-qa packaging mode with separate fixed application ID, label, private data and Keystore namespace; original Java/JNI class names retained. Uses dedicated debug signer, disables Android backups and installer permission, removes external file intent handlers. Default packaging stays unchanged. Two manifest tests passed on Termux; actual isolated package is not yet verified until CI completes.
- Original V18-compatible signature is still unavailable on this route. An isolated QA package enables testing without uninstalling V18, not migration of V18 data. Live GPU rendering under Android suspension and measured device performance remain pending.

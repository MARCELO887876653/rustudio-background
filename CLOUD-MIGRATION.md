# RuStudio Background — cloud migration

Status: V19 mobile migration in progress; NOT V18-equivalent and NOT a releasable update.
Upstream v0.10.4, commit 3a2451053f0f9ad53fabc99cb82fa96d197a3f7f.
The original V18 source patch is still missing from this phone:
Documents/RuStudioBackground/checks/v18/v18-integrated.patch was previously
located on the Windows PC. The V18 APK itself is present in Android Downloads.

Verified V18 baseline:
- File: Download/RuStudio-V18-arm64-signed.apk
- SHA-256: af24f4819f6e326525a3c24cedcdd0451591c2736424cacac87f564fca4fb50f
- Package: io.github.rippelz.rustudio
- Version: 0.10.4-v18, versionCode 1004015
- V2 signing certificate SHA-256:
  dcd87dc6a78746efccc91687441358fc3e662f67dd070781780513f638b0a56e

The V18 APK and certificate can verify identity, but cannot recreate its private
signing key. No .jks, .keystore, .p12 or .pfx was found in the searched
phone storage (/sdcard, /storage/emulated/0, Termux $HOME). The separate
V2.1 experimental pilot keystore/password is not the V18 signing key.

Reconstructed in this branch (not proof of parity with the missing 25-change patch):
- Recovery integrity, background autosave polling, reconnect/keepalive retry.
- Bounded local bulk property edits with validation and one undo-history step.
- Immutable local checkpoints in private `MCP-Checkpoints`, with SHA-256
  verification before restore; missing/tampered hashes are refused.
- Dead-session local Place recoveries and legacy raw .rbxl / .rbxlx files
  can be exported immutably to private MCP-Recovered storage and restored as
  verified unsaved copies. Background list/export has a separate opt-in.
- Explicit no-timeout in-memory Android local-session grant bound to document,
  Play DataModel and MCP token; invalid context revokes it.
- Background tree/property/source/output reads, scoped local edits, Undo/Redo,
  and explicitly approved staged visual `.rbxmx` import from `MCP-Imports`
  (4 MiB, no scripts, allowlisted visual classes).
- Foreground viewport capture cached for the same document revision; background
  requests return that cached image only, clearly labelled as not live.
- Explicitly approved remote Explorer row map and 30-second revision-bound
  remote-click selection; it does not expose arbitrary screen clicks.
- MCP bearer-token and private account vault encryption using Android Keystore.
- Isolated V19 QA package with separate application ID and debug signing.

Still missing or not proven:
- Reconciliation against the original 25-change V18 source patch.
- V18 experimental world capture and live GPU rendering while Android is suspended.
- Background Playtest movement keys, relative mouse motion, wheel and normalized
  world_click are reconstructed behind separate in-memory opt-ins. Arbitrary
  pixel clicks and text remain disabled; physical Samsung testing is pending.
- Targeted Cargo regression suite (31 tests) and isolated Android ARM64 diagnostic build passed on commit f9546ca; physical Android runtime tests remain pending.
- A production APK signed by the exact V18 private key and a real in-place
  upgrade/data-retention test.

Never install the diagnostic/isolated QA APK over V18. Never uninstall V18 or
clear its app data as a workaround. A definitive update requires the original
V18 private keystore and its password to be supplied through GitHub Actions
Secrets (not chat or repository files), then certificate/package/version
checks and an on-device in-place upgrade test.

Recovered from the previous verified Windows build procedure:
- Explicit C++ shared runtime dependency in the Android cdylib build.
- Retain upstream no-undefined and 16 KiB ELF alignment checks.
- Use 16 KiB APK zip alignment.

The Android Actions diagnostic workflow uses a temporary debug key and is not
a production release workflow. Its successful build proves packaging only, not
V18 signature compatibility or complete feature parity.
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
- Three actual filesystem tests passed on Termux (immutability/path validation, incomplete/limit cases, symlink rejection); eight isolated session-policy tests pass. Approved background local sessions now support checkpoint create/list/restore, subject to the existing local-place, clean-document and memory gates. Full workspace compile and Android restoration test remain pending. No V18 original patch or compatible release signing key available on the phone.

## Manual reconstruction round 3 — native preview and play status
- Added `viewport_preview`: reads the app's own 3D render target in foreground only, bounded to 640 pixels on either axis, no file writes or OS screen capture. Cancels if the document changes, MCP/read permission is unavailable, or the app suspends. Existing full screenshot retained.
- Added read-only `play_status`. Upstream already provides `play`, `stop`, `send_input`, `set_camera` and `insert_model`; these are not new V18 reconstructions and their specialized background variants remain unverified.
- Rust parsing and 53 unique tool definitions verified. Preview regression test added to manual workspace CI; not yet executed locally. Full runtime and release signing remain blocked.

## Manual reconstruction round 4 — scoped Android background session and import review
- Wired in-memory, no fixed duration background authorization to Android permissions UI and MCP dispatch. Explicit local approval, authenticated transport, local edit document, visible service and unlocked interactive device required; invalid context revokes approval. Suspended edit mode permits a strict allowlist of local reads, app-private checkpoint create/list, bounded local edits and Undo/Redo. Checkpoint restore and model import remain foreground-only until V18's private-checkpoint and staged-visual-import approval flows are reconciled. Play mode is separately bound to its DataModel and permits status/Output reads, stop and revision-bound cached previews. send_input is intentionally refused while suspended: upstream play_tick_hidden currently constructs a blocked keyboard and the hidden tick does not drain the harness input queue, so claiming background controls would be false. No arbitrary Luau, cloud writes or live GPU readbacks.
- Added model import preview, script count and explicit script opt-in parameter, 64 MiB file cap, regular file and extension validation, mobile RAM check. All model imports are currently foreground-only. V17/V18 binary strings confirm a separate staged_visual_import workflow: background imports must use an approved staged visual model from the MCP-Imports folder. That approval flow is not present in this reconstruction and must not be bypassed.
- Seven standalone scope tests and three checkpoint storage tests passed on Termux; Rust parsing and diff checks passed. Full Android JNI/build/runtime verification, background screenshot/Playtest, encrypted credential migration, original feature parity and release signature still pending.

## Manual reconstruction round 5 — protected MCP token and bounded cached preview
- Android Keystore AES-256-GCM encrypts the MCP bearer token before writing settings; existing plaintext settings are migrated on initialization. Missing keys or encryption failures disable startup or refuse the write; no plaintext fallback in new Android saves. Android runtime cryptography and V18 credential parity remain untested. This is MCP-token protection, not a general encrypted vault.
- Added cached_viewport_preview for approved local background sessions: reuses only the explicitly requested foreground image for the same document revision, labels age and stale origin, clears on revocation/document change/memory pressure. It is not a live background render. Existing simulation CPU loop remains unchanged; full background Playtest and live GPU preview still require Android-specific implementation and testing.
- Rust syntax and isolated scope tests pass. Full ARM64 build requested as a diagnostic only, not an installable V18 upgrade.

## Manual reconstruction round 6 — separate local Playtest observation
- At this stage, background approval bound to both the saved edit document and current Play DataModel; start/stop or replacement revoked approval. Background send_input was still refused because hidden Play input injection had not yet been reconstructed. Round 10 later adds bounded movement/pointer injection behind separate opt-ins. Arbitrary script evaluation remains disabled while suspended. Android runtime and live background GPU rendering remain unverified.
- Original V18 source/patch and private signing material remain unavailable on the phone. V17, V17.1 and V18 APKs are present and share the same public certificate fingerprint, but the private key is not recoverable from an APK. Binary-string inspection identified remote Explorer interaction, staged visual import, private checkpoints, experimental world capture/preview and normalized Playtest input. Remote Explorer, staged visual import and private checkpoints have partial reconstructions; experimental world capture/preview remains unimplemented. Bounded movement, pointer, wheel and normalized world_click are reconstructed but not physically verified. The current branch is not V18-equivalent.

## Manual reconstruction round 7 — Android private credential vault
- Android private account store now seals entries with a separate non-exportable Android Keystore AES-256-GCM key and entry-name authenticated data. Existing private store files migrate on read, only returning the data after an atomic sealed replacement. Failure leaves the original entry intact; no plaintext write fallback. No MCP credential-export tools added. The MCP token remains protected by its separate key. User-supplied import files are not migrated or deleted.
- Two actual filesystem tests using synthetic sealed envelopes passed on Termux; they verify atomic replacement, rejected unsealed writes, temporary cleanup and file permissions, not Android cryptography. Rust parsing passed. Android runtime tests still required.
- Earlier diagnostic build (04dfa5c) and regression suite (62b08d6) succeeded; policy workflow at 1309f4c succeeded. These do not establish the latest commit or V18 release parity. Original Windows PC remains offline. Live offscreen rendering has not been implemented: Android suspends the native surface and evicts assets; current cached preview is deliberately labeled as not live.

## Mobile-only continuation — isolated QA APK
- Verified GitHub Actions success for ARM64 diagnostic and policy tests at a557099, and recovery regressions at 62b08d6. No desktop access requested.
- Added explicit --isolated-v19-qa packaging mode with separate fixed application ID, label, private data and Keystore namespace; original Java/JNI class names retained. Uses dedicated debug signer, disables Android backups and installer permission, removes external file intent handlers. Default packaging stays unchanged. Two manifest tests passed on Termux; actual isolated package is not yet verified until CI completes.
- Original V18-compatible signature is still unavailable on this route. An isolated QA package enables testing without uninstalling V18, not migration of V18 data. Live GPU rendering under Android suspension and measured device performance remain pending.


## Manual reconstruction round 8 — V17/V18 background capabilities (partial)
- Restored granular, in-memory opt-ins for `private_checkpoint`, `staged_visual_import` and `experimental_remote_preview`; all default off and are bound to the local session grant. Changing a permission revokes the grant.
- Checkpoints now use private `MCP-Checkpoints` storage with SHA-256 sidecars; restore rejects missing or mismatched hashes.
- Added `MCP-Imports` staging for direct `.rbxmx` files only (4 MiB, XML UTF-8, no DTD/entities/external declarations, scripts rejected, visual allowlist, 2,048-instance cap, restricted parent classes).
- Reconstructed a row-only `remote-view` frame and `remote-click` selection. Frames expire after 30 seconds and bind to document ID/revision; only existing Explorer rows can be selected. This is not a screenshot or arbitrary screen input.
- Added CI tests for checkpoint integrity, staged-import path/XML/allowlist checks and remote-frame expiry/revision binding. These do not replace physical Samsung runtime validation.
- Still not restored: experimental live world capture and live GPU preview while suspended. Bounded background Playtest input has separate key and pointer opt-ins but still needs physical Samsung testing.

## Manual reconstruction round 9 — private recovered-place export
- Added recovery_list, recovery_export and foreground-only recovery_restore.
- The source scan includes dead-session local Place autosaves and legacy raw .rbxl / .rbxlx files without metadata; active-session, cloud and project-linked entries are excluded.
- Exports are immutable under private MCP-Recovered/<id>/, include a manifest and SHA-256, and are never overwritten. Restore verifies the hash and opens an unsaved local copy.
- Android background list/export requires a separate opt-in; restore remains foreground-only.
- CI includes legacy export, tamper rejection and symlink-source tests. Physical Samsung runtime validation remains pending.


## Manual reconstruction round 10 — bounded background Playtest pointer
- Added a second, independent in-memory permission for Playtest viewport pointer input. Movement keys and pointer input can be enabled separately; changing either revokes the session grant and clears queued input.
- Reconstructed bounded relative mouse motion, wheel and normalized world_click coordinates mapped to the last known game viewport. Background arbitrary pixel clicks and text remain rejected.
- Hidden Play now consumes only the approved key/pointer/wheel events; stale pointer, GUI, touch and text state is cleared before each hidden step.
- CI adds viewport-coordinate boundary tests. Physical Samsung runtime testing remains pending.


## Latest V19 validation — f9546ca (Samsung/Termux + GitHub Actions)
- Policy workflow 48827924233: 13/13 tests passed.
- Recovery workflow 48827930592: all 10 targeted test steps passed (31 tests,
  zero failures), including normalized Play viewport clicks, bulk property
  planning/Undo, MCP schema consistency and bounded native preview.
- Diagnostic ARM64 APK workflow 48827937862: build and package checks passed,
  V3 signature verification passed, 16 KiB ZIP alignment passed, artifact
  16545348504 uploaded.
- QA APK copied to Download/RuStudio-V19-QA-f9546ca.apk; SHA-256
  14e3431619178949df94981aa82d70307f5e37f05c8cac74710dc94bc8b7074d.
  Separate package io.github.rippelz.rustudio.v19qa, versionCode 1004016.
  Not installed; original V18 package remains present.
- No desktop/PC used.

Release status remains blocked by both the missing original 25-change V18
source patch and the unavailable V18 private signing key. GitHub repository
Secrets and variables are empty. The public V18 certificate is not a private
key. Physical Samsung runtime/upgrade/data-retention validation remains
pending. Live GPU/world capture while suspended is not implemented; background
preview remains cached. The QA APK is not a V18 update and must not be installed
over V18.

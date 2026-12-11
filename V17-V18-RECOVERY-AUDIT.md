# RuStudio V17/V18 recovery audit

Audit performed from the authorized Samsung SM-A155M using Termux only.
No desktop/PC was used.

## Verified release artifacts on the phone

| APK | SHA-256 | Native ARM64 library | Signing certificate SHA-256 |
|---|---|---:|---|
| V17 | 44e4c49dafd281183dac12eef05e2788ca87e25eb07c0ff0ce17f6e7d612cf7e | 84,814,872 bytes | dcd87dc6a78746efccc91687441358fc3e662f67dd070781780513f638b0a56e |
| V17.1 | cf89fe4699d780b94efee209ba36d7eeee9e2eb385fef6824935bfbd2521d2d1 | 84,814,888 bytes | dcd87dc6a78746efccc91687441358fc3e662f67dd070781780513f638b0a56e |
| V18 | af24f4819f6e326525a3c24cedcdd0451591c2736424cacac87f564fca4fb50f | 85,696,320 bytes | dcd87dc6a78746efccc91687441358fc3e662f67dd070781780513f638b0a56e |

V17, V17.1 and V18 have the same V2 signing-certificate fingerprint. This
confirms signer identity, not possession of the private signing key.

V18 package: io.github.rippelz.rustudio; versionName 0.10.4-v18;
versionCode 1004015.

## Previously recorded V18 device-test evidence

- Remote read/edit, bulk_set_properties, Undo/Redo, 640×360 screenshot and
  a checkpoint of 89,415 bytes / 940 instances were reported as passed.
- Viewport preview was inconclusive.
- Playtest, model import and checkpoint restore were not fully validated.

These results are historical test records, not tests rerun during this audit.

## Features recovered from V17/V18 APK binary strings

The APKs contain evidence of these V17/V18 capabilities:

- src/mcp/remote_view.rs, remote-view and remote-click for remote Explorer
  interaction; only existing Explorer rows are selectable and stale frame/map
  references are rejected.
- staged_visual_import; background model imports must use an approved staged
  visual model prepared in the MCP-Imports folder.
- private_checkpoint; background saves must use private local checkpoints.
- experimental_world_capture and experimental_remote_preview.
- Local Playtest controls: movement keys, bounded mouse movement/wheel and
  world_click [x,y] normalized to the game viewport. The tool reports queued
  steps rather than claiming execution.

Binary strings are not source code and do not reproduce the original 25-file
patch or its exact control flow.

## Current V19 reconstruction status

Present or reconstructed in `v19-manual-migration`:
- No-fixed-duration Android local grant, explicit local approval, authenticated
  transport, edit/Play DataModel and token binding, and revocation on context,
  service, lock or optional-permission change.
- Separate in-memory opt-ins (default OFF) for private checkpoints, staged
  visual import and experimental remote preview.
- Private `MCP-Checkpoints` snapshots now carry SHA-256 sidecars. Restore
  verifies the hash and refuses missing/tampered integrity metadata. Legacy
  un-hashed checkpoint folders remain listed as unverified and cannot restore
  through this MCP path.
- Private MCP-Recovered now lists dead-session local Place recoveries,
  including legacy raw .rbxl/.rbxlx files without metadata. Explicit export
  creates an immutable private copy with a SHA-256 manifest; foreground restore
  opens only a verified export as an unsaved copy. Active-session, cloud and
  project-linked sources are excluded. Background list/export requires its
  own separate opt-in; restore is foreground-only.
- Staged background visual import from a direct `.rbxmx` in `MCP-Imports`:
  4 MiB maximum, XML UTF-8 only, no DTD/entities/external declarations,
  no scripts, visual-class allowlist, 2,048-instance ceiling and restricted
  parents. Requires the separate explicit permission.
- `remote-view` returns a short-lived (30-second) map of existing Explorer
  row rectangles; `remote-click:FRAME:X:Y` can select only a row from that
  exact document revision. It is row geometry, not a screenshot or arbitrary
  screen-click facility. Requires the separate experimental permission.
- Foreground viewport capture plus revision-bound cached preview; background
  preview requests return the cache only, never a live GPU capture.
- Relay reconnect diagnostics/retry, Android hidden autosave polling,
  dirty-revision safeguards, low-memory deferral, bounded bulk edits,
  Undo/Redo and recovery status.
- Android Keystore protection for MCP token and private account vault.
- Isolated V19 QA package with a separate application ID and debug signer.

Still missing or not proven equivalent to V18:
- Original `v18-integrated.patch` (25 changes) and complete file-by-file parity.
- Experimental live world capture and live remote GPU preview while suspended.
- Background Playtest now reconstructs bounded movement keys, relative mouse
  motion, wheel and normalized world_click behind separate in-memory opt-ins.
  Arbitrary pixel clicks and text remain disabled in background. Physical
  Samsung runtime validation of these hidden input paths is still pending.
- Physical Samsung runtime tests for staged import, remote row selection,
  checkpoint tamper rejection, Keystore crypto and data retention. CI source
  tests/builds are not substitutes for those device tests.

## Current GitHub Actions result for commit 7745800e77ffda7dcf0ebe0e11b26ab9b0f50cc2

- Policy workflow 48803591622: success.
- Recovery regression workflow 48803598245: success.
- Isolated ARM64 diagnostic APK workflow 48803604934: success.

QA artifact from that earlier run:
- Package: io.github.rippelz.rustudio.v19qa
- VersionCode: 1004016
- APK SHA-256: e6f5afe116b0dcbb23a217e2e5642264599e07eaa8a1e4aec7e02f6944afa613
- Debug certificate SHA-256: 8263804074f5b23192568584321f58c053caf12e06812d5e318512b33b9f0c45
- Artifact is isolated QA only; it cannot update V18.

## Remaining hard blockers

1. Documents/RuStudioBackground/checks/v18/v18-integrated.patch was not found
   in shared storage or Termux home, and no unreachable Git objects remain in
   this clone. The original 25-file source changes cannot be faithfully
   reconciled from binary strings alone.
2. No V18 signing key is verified. The only similarly named candidate,
   Termux `$HOME/bluecord-enhanced.jks` (2,702 bytes), has ASN.1/PKCS#12
   encoding, not JKS magic; it is not referenced by Rustudio signing config.
   Its certificate cannot be compared without its correct password. Only an
   empty-password read was attempted; no password guessing was done. GitHub
   repository Secrets, environment Secrets and variables are empty. The V18
   APK's public certificate cannot recreate the private key.

A separate Termux worktree named rustudio-background-v1 was also inspected. It is
an experimental branch of GoyDevv/Rustudio-Android v1.1.2-r2; its own design
note says it is not an installable APK and does not enable background calls.
It has no V18 patch or remote_view.rs module and was not merged.

Do not uninstall V18, clear its app data, or install the isolated QA APK over
it. A production update still needs a verified V18 private keystore and a
recovered/reconciled V17/V18 source patch, followed by signature/package/version
checks and a real in-place upgrade test.


## Latest V19 validation — commit f9546cab011f15eb5dbb872bdff18bf164aacb3b

All work in this round was performed from the authorized Samsung SM-A155M
through Termux and GitHub Actions. No computer was used.

GitHub Actions, all completed successfully on the exact commit:
- Policy smoke tests, run 48827924233: 11 session-policy tests and 2
  synthetic vault-persistence tests passed (13/13).
- Recovery regressions, run 48827930592: 10 targeted test steps passed,
  covering 31 tests total: autosave generation (8), recovery integration (6),
  private checkpoint integrity (4), recovered export/legacy recovery (3),
  staged visual import guards (4), remote Explorer expiry/revision binding (2),
  normalized Play viewport click mapping (1), bulk property planning/Undo (1),
  MCP schema consistency (1), and native preview bounds (1). Zero failures.
- ARM64 diagnostic APK, run 48827937862: build, package checks, V3 signature
  verification, 16 KiB ZIP alignment and artifact upload passed.

Verified diagnostic artifact:
- Artifact: isolated-v19-qa-arm64 (ID 16545348504).
- Package: io.github.rippelz.rustudio.v19qa, label RuStudio V19 QA.
- Version: 0.10.4 / versionCode 1004016.
- APK size: 34,856,063 bytes.
- APK SHA-256:
  14e3431619178949df94981aa82d70307f5e37f05c8cac74710dc94bc8b7074d.
- V3 signature verified; V1/V2 are not present in this isolated debug package.
- zipalign -c -P 16 4 passed; local ZIP integrity check passed.
- Downloaded on the Samsung to
  Download/RuStudio-V19-QA-f9546ca.apk.
- The isolated QA package was not installed. The original
  io.github.rippelz.rustudio package remains present; V18 data was not
  uninstalled, cleared or overwritten.

Additional source-recovery check:
- Both remote heads (background and v19-manual-migration) were searched;
  neither contains v18-integrated.patch or another integrated V18 patch.
- No new V18 source patch or private signing key was recovered.

## Definitive V18 release blockers

There are two independent source/release blockers, not just the keystore:
1. The original 25-change v18-integrated.patch is unavailable in the phone
   storage and the inspected GitHub branches. Reconstructed code is not proof
   of exact V18 parity.
2. The original V18 private signing key is not available or verified.
   Repository Secrets and variables are empty. The V18 APK's public
   certificate fingerprint cannot recreate its private key.

Physical Samsung runtime validation is also still outstanding for background
Play input, staged visual import, remote Explorer selection, checkpoint
tamper rejection, Android Keystore crypto and data retention. Experimental
live world capture/live GPU preview while suspended remains unimplemented;
the current background preview is deliberately cached, not live.

The downloaded V19 QA APK is diagnostic-only and cannot update V18. Do not
install it over V18, uninstall V18, or clear V18 data. No keystore password
was requested or placed in chat or repository files.

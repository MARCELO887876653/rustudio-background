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

Present in v19-manual-migration:
- No fixed-duration Android local session grant, explicit local approval,
  document/Play DataModel/token binding and revocation on context change.
- Relay reconnect diagnostics and retry path without holding the shared mutex
  during backoff.
- Android hidden autosave polling, dirty-revision safeguards and low-memory
  deferral.
- Recovery status, bounded local bulk edits, Undo/Redo and immutable local
  checkpoints in app-private storage.
- Foreground viewport capture plus revision-bound cached preview; background
  returns the cache only, not a live GPU capture.
- Android Keystore protection for the MCP token and private account vault.
- Isolated V19 QA package with a separate application ID and debug signer.

Not restored or not proven equivalent to V18:
- Original v18-integrated.patch (25 changes) and full file-by-file parity.
- remote_view.rs / remote Explorer view and click.
- Staged visual import and explicit approval workflow.
- Exact V18 private-checkpoint workflow.
- Experimental live world capture / remote preview.
- Background Playtest input and normalized world-click. The current upstream
  hidden Play tick uses a blocked keyboard and does not drain the harness input
  queue; V19 therefore refuses send_input while suspended instead of
  advertising a nonfunctional capability.
- Android runtime verification of Keystore crypto, Playtest input, staged
  imports, restore and data retention.

## Current GitHub Actions result for commit 7745800e77ffda7dcf0ebe0e11b26ab9b0f50cc2

- Policy workflow 48803591622: success.
- Recovery regression workflow 48803598245: success.
- Isolated ARM64 diagnostic APK workflow 48803604934: success.

QA artifact:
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
2. No V18 signing keystore (.jks, .keystore, .p12, .pfx) was found in
   /storage/emulated/0 or Termux $HOME. GitHub Actions Secrets are empty.
   The APK's certificate cannot recreate the private key.

Do not uninstall V18, clear its app data, or install the isolated QA APK over
it. A production update still needs the original V18 private keystore and a
recovered/reconciled V18 source patch, followed by signature/package/version
checks and a real in-place upgrade test.

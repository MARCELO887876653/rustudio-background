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

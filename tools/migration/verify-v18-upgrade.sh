#!/usr/bin/env bash
# Verify an APK is eligible to update the known V18; not a functional QA test.
set -euo pipefail
die() { printf 'REJECTED: %s\n' "$*" >&2; exit 1; }
[[ $# -eq 2 ]] || die "usage: $0 ORIGINAL_V18.apk CANDIDATE.apk"
old=$1; new=$2
[[ -f "$old" && -f "$new" ]] || die "Both APKs must exist"
oldhash=$(sha256sum "$old" | cut -d' ' -f1)
[[ "$oldhash" == af24f4819f6e326525a3c24cedcdd0451591c2736424cacac87f564fca4fb50f ]] || die "Baseline is not the known V18 APK"
newhash=$(sha256sum "$new" | cut -d' ' -f1)
[[ "$oldhash" != "$newhash" ]] || die "Candidate is identical to V18"
sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}
bin=${ANDROID_BUILD_TOOLS:-${sdk:+$sdk/build-tools/35.0.0}}
signer=${APKSIGNER:-${bin:+$bin/apksigner}}
aapt=${AAPT2:-${bin:+$bin/aapt2}}
align=${ZIPALIGN:-${bin:+$bin/zipalign}}
signer=${signer:-apksigner}; aapt=${aapt:-aapt2}; align=${align:-zipalign}
for t in "$signer" "$aapt" "$align" unzip; do command -v "$t" >/dev/null || die "Required tool unavailable: $t"; done
certs() {
  local result
  result=$("$signer" verify --print-certs "$1") || return 1
  printf '%s\n' "$result" | sed -nE 's/^Signer #[0-9]+ certificate SHA-256 digest: ([0-9a-fA-F]+)$/\1/p' | tr 'A-F' 'a-f' | sort -u
}
oldcert=$(certs "$old") || die "V18 signature invalid"
newcert=$(certs "$new") || die "Candidate signature invalid"
[[ -n "$oldcert" && "$oldcert" == "$newcert" ]] || die "Signing certificate mismatch"
metadata() { "$aapt" dump badging "$1" | sed -n '/^package: /p'; }
om=$(metadata "$old") || die "Cannot read V18 manifest"
nm=$(metadata "$new") || die "Cannot read candidate manifest"
package() { printf '%s\n' "$1" | sed -nE "s/^package: name='([^']+)'.*/\1/p"; }
version() { printf '%s\n' "$1" | sed -nE "s/.* versionCode='([0-9]+)'.*/\1/p"; }
op=$(package "$om"); np=$(package "$nm")
ov=$(version "$om"); nv=$(version "$nm")
[[ -n "$op" && "$op" == "$np" ]] || die "Package ID mismatch"
[[ "$ov" == 1004015 && "$nv" =~ ^[0-9]+$ ]] || die "Invalid version code"
(( 10#$nv > 10#$ov )) || die "Candidate versionCode must exceed V18"
entries=$(unzip -Z1 "$new") || die "Cannot read candidate archive"
for entry in classes.dex lib/arm64-v8a/librustudio_android.so lib/arm64-v8a/libc++_shared.so; do
  grep -Fxq "$entry" <<< "$entries" || die "Missing $entry"
done
"$align" -c -P 16 4 "$new" || die "APK alignment verification failed"
printf 'PASS: package=%s versionCode=%s -> %s\nCandidate SHA-256: %s\n' "$op" "$ov" "$nv" "$newhash"
printf '%s\n' 'APK identity checks only; V18 feature migration and physical upgrade/data retention tests are still required.'

#!/usr/bin/env bash
# Stage a recovered patch in an isolated worktree. Never publish or sign here.
set -euo pipefail
[[ $# -eq 3 ]] || { echo "Usage: $0 V18.patch NEW_BRANCH NEW_WORKTREE" >&2; exit 2; }
patch=$(realpath "$1")
branch=$2
dest=$(realpath -m "$3")
repo=$(git rev-parse --show-toplevel)
[[ -s "$patch" ]] || { echo "Original V18 patch missing or empty" >&2; exit 2; }
[[ ! -e "$dest" ]] || { echo "Worktree destination already exists" >&2; exit 2; }
[[ -z "$(git -C "$repo" status --porcelain)" ]] || { echo "Commit or preserve local changes first" >&2; exit 2; }
git check-ref-format --branch "$branch" >/dev/null
git -C "$repo" apply --stat "$patch"
git -C "$repo" apply --numstat "$patch"
git -C "$repo" worktree add -b "$branch" "$dest" HEAD
if ! git -C "$dest" apply --3way --index "$patch"; then
    echo "Patch requires manual review. Worktree retained: $dest" >&2
    git -C "$dest" status --short
    exit 1
fi
git -C "$dest" diff --cached --check
git -C "$dest" diff --cached --stat
echo "Patch staged in $dest; review every file and run tests before committing."
echo "Original branch and installed APK are unchanged. No release approval implied."

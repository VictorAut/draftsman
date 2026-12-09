#!/bin/sh
# Publishes an assembled Claude Code plugin tree as a single-commit
# distribution branch.
#
# Usage:
#   push-dist-branch.sh --tree <dir> --branch <name> --version <version> \
#       --contract-range <min>..<max> --source-commit <sha> \
#       --remote <name-or-path-or-url>
#
# The tree becomes the root of a parentless commit, and the branch is force
# updated to it, so each release replaces the branch with exactly one commit.
# The working tree, the real index and the checked-out branch are untouched.
#
# --remote takes a remote name (a workflow checkout's stored credentials then
# apply) or any path or URL git accepts.
#
# POSIX sh + git only. Exit codes: 0 pushed; 1 precondition or git failure;
# 2 usage error.
set -eu

fail() {
    printf 'push-dist-branch: %s\n' "$1" >&2
    exit 1
}

tree=
branch=
version=
range=
source_commit=
remote=
while [ "$#" -gt 0 ]; do
    case $1 in
        --tree|--branch|--version|--contract-range|--source-commit|--remote)
            [ "$#" -ge 2 ] || { printf 'push-dist-branch: %s needs a value\n' "$1" >&2; exit 2; }
            case $1 in
                --tree) tree=$2 ;;
                --branch) branch=$2 ;;
                --version) version=$2 ;;
                --contract-range) range=$2 ;;
                --source-commit) source_commit=$2 ;;
                --remote) remote=$2 ;;
            esac
            shift 2 ;;
        *)
            printf 'push-dist-branch: unknown argument: %s\n' "$1" >&2
            exit 2 ;;
    esac
done
[ -n "$tree" ] || { printf 'push-dist-branch: --tree <dir> is required\n' >&2; exit 2; }
[ -n "$branch" ] || { printf 'push-dist-branch: --branch <name> is required\n' >&2; exit 2; }
[ -n "$version" ] || { printf 'push-dist-branch: --version <version> is required\n' >&2; exit 2; }
[ -n "$range" ] || { printf 'push-dist-branch: --contract-range <min>..<max> is required\n' >&2; exit 2; }
[ -n "$source_commit" ] || { printf 'push-dist-branch: --source-commit <sha> is required\n' >&2; exit 2; }
[ -n "$remote" ] || { printf 'push-dist-branch: --remote <name-or-url> is required\n' >&2; exit 2; }

# The contents of the branch are exactly the assembled plugin tree.
[ -d "$tree" ] || fail "not a directory: $tree"
[ -f "$tree/.claude-plugin/plugin.json" ] \
    || fail "missing $tree/.claude-plugin/plugin.json: is this an assembled plugin?"
[ -x "$tree/core/draftsman" ] || fail "missing executable $tree/core/draftsman"
if [ -e "$tree/marketplace.json" ]; then
    fail "refusing to publish $tree/marketplace.json: the marketplace manifest is out of scope"
fi
grep -Fq "\"version\": \"$version\"" "$tree/.claude-plugin/plugin.json" \
    || fail "plugin.json version is not $version"
grep -Fq "\"core-contract-range\": \"$range\"" "$tree/.claude-plugin/plugin.json" \
    || fail "plugin.json core-contract-range is not $range"

repo_root=$(git -C "$tree" rev-parse --show-toplevel) \
    || fail "the plugin tree must be inside a git checkout"
git_dir=$(git -C "$repo_root" rev-parse --absolute-git-dir) \
    || fail "could not resolve the git directory"
work_tree=$(CDPATH= cd -- "$tree" && pwd)

case $branch in
    main|master) fail "refusing to force-push $branch" ;;
esac
current=$(GIT_DIR="$git_dir" git symbolic-ref --quiet --short HEAD || true)
if [ -n "$current" ] && [ "$branch" = "$current" ]; then
    fail "refusing to force-push the checked-out branch: $branch"
fi

# Reserve a private index path, then unlink it: git treats an existing empty
# file as a corrupt index, and the first staging command creates the file.
index=$(mktemp)
rm -f "$index"
cleanup() { rm -f "$index"; }
trap cleanup EXIT INT TERM

# Stage the tree into a throwaway index. The tree is made the work-tree root, so
# the recorded paths are root-relative (no target/claude-code-plugin/ prefix);
# -f keeps any ignored name out of the ignore rules' reach. The real index is
# never read or written.
(
    cd "$work_tree"
    GIT_DIR="$git_dir" GIT_WORK_TREE="$work_tree" GIT_INDEX_FILE="$index" \
        git add -A -f -- .
) || fail "could not stage the plugin tree"
tree_sha=$(GIT_DIR="$git_dir" GIT_INDEX_FILE="$index" git write-tree) \
    || fail "could not write the plugin tree object"

commit=$(
    GIT_DIR="$git_dir" \
    GIT_AUTHOR_NAME='github-actions[bot]' \
    GIT_AUTHOR_EMAIL='41898282+github-actions[bot]@users.noreply.github.com' \
    GIT_COMMITTER_NAME='github-actions[bot]' \
    GIT_COMMITTER_EMAIL='41898282+github-actions[bot]@users.noreply.github.com' \
    git commit-tree "$tree_sha" \
        -m "Release v$version" \
        -m "Plugin version: $version
Core contract range: $range
Source commit: $source_commit"
) || fail "could not create the release commit"

git --git-dir="$git_dir" push --force "$remote" "$commit:refs/heads/$branch"

printf 'commit=%s\n' "$commit"
printf 'branch=%s\n' "$branch"

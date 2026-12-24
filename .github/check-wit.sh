#!/bin/sh
# Checks that the module's copy of the kernel's WIT (ops/wit/module.wit) belongs to the kernel the
# module declares:
#   1. kernel-ref in .github/workflows/ci.yml is v<minKernel> from i3cm/module.ts, or a pre-release of
#      it (v<minKernel>-…): minKernel names no pre-release, and a pre-release kernel counts as its
#      release;
#   2. the kernel checkout is a git checkout that has the tag <kernel-ref>, and its HEAD is the
#      commit of that tag (a missing tag fails the check);
#   3. the copy names that tag in its header comment, and from its `package i3cm:module@…` line on
#      it equals the kernel's wit/module.wit (same package line, same interface).
# CI runs it as the lint command of the shared push workflow of i3cm-org/.github, from the
# repository root. That workflow checks out the kernel repository at kernel-ref (a tag fetch with
# depth 1, which keeps the tag) into .i3cm-kernel before the lint step, also when typecat is off;
# it names that path in no variable or input, so it is the default here.
# Usage: sh .github/check-wit.sh [kernel-checkout]   (default .i3cm-kernel)
set -eu

kernel=${1:-.i3cm-kernel}
copy=ops/wit/module.wit
upstream=$kernel/wit/module.wit
fail() { echo "::error::check-wit: $*"; exit 1; }

min=$(sed -n 's/.*minKernel: *"\([^"]*\)".*/\1/p' i3cm/module.ts)
[ "$(printf '%s\n' "$min" | grep -c .)" = 1 ] || fail "expected exactly one minKernel in i3cm/module.ts"
ref=$(sed -n 's/^ *kernel-ref: *\([^ #]*\).*/\1/p' .github/workflows/ci.yml)
[ "$(printf '%s\n' "$ref" | grep -c .)" = 1 ] || fail "expected exactly one kernel-ref in .github/workflows/ci.yml"
case $ref in
  "v$min" | "v$min"-*) ;;
  *) fail "kernel-ref is '$ref' but minKernel is '$min' (expected kernel-ref v$min or a pre-release of it)" ;;
esac

[ -f "$upstream" ] || fail "no $upstream (kernel checkout missing)"
tag=$(git -C "$kernel" rev-parse -q --verify "refs/tags/$ref^{commit}" 2>/dev/null) ||
  fail "kernel checkout $kernel has no tag $ref"
head=$(git -C "$kernel" rev-parse HEAD)
[ "$tag" = "$head" ] || fail "kernel checkout $kernel is at $head, not at $ref ($tag)"

grep -Fq "at tag $ref " "$copy" || fail "header comment of $copy does not name kernel tag $ref"
pkg_copy=$(grep -m 1 '^package i3cm:module@' "$copy" || true)
pkg_kernel=$(grep -m 1 '^package i3cm:module@' "$upstream" || true)
[ -n "$pkg_kernel" ] || fail "no package line in $upstream"
[ "$pkg_copy" = "$pkg_kernel" ] || fail "$copy has '$pkg_copy', kernel $ref has '$pkg_kernel'"

body=$(mktemp)
trap 'rm -f "$body"' EXIT
sed -n '/^package i3cm:module@/,$p' "$copy" > "$body"
if ! sed -n '/^package i3cm:module@/,$p' "$upstream" | diff -u - "$body"; then
  fail "$copy differs from wit/module.wit of kernel $ref (apart from the header comment)"
fi
echo "check-wit: $copy is wit/module.wit of kernel $ref ($pkg_kernel), minKernel $min"

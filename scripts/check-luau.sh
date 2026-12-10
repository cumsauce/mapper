#!/bin/sh
# Type-checks the shipped Luau against the definitions generated from the
# source (types/*.d.luau). Needs luau-lsp: set LUAU_LSP, or have nix fetch it.
set -eu
cd "$(dirname "$0")/.."
lsp=${LUAU_LSP:-$(nix build --no-link --print-out-paths nixpkgs#luau-lsp)/bin/luau-lsp}
check() {
    definitions=$1
    shift
    # Lints (unused names) are advice; type errors fail.
    out=$("$lsp" analyze --definitions="$definitions" "$@" 2>&1 | grep -v '^\[INFO\]' || true)
    printf '%s\n' "$out" | grep -v 'Unused' | grep . && failed=1
    return 0
}
failed=0
check types/script.d.luau builtin/city/ops/*.luau builtin/city/tools/*.luau \
    builtin/city/reports/*.luau examples/plugins/houses/terrace.luau \
    examples/plugins/houses/detached.luau
check types/generator.d.luau builtin/city/building.luau builtin/city/lot.luau \
    builtin/city/roads.luau builtin/city/stunt.luau builtin/city/planting.luau builtin/city/jetty.luau
check types/ui.d.luau examples/plugins/houses/ui.luau crates/mapper_desktop/src/ui/*.luau
exit "$failed"

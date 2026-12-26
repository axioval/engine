#!/usr/bin/env bash
# Repository gate.
#
# Usage: scripts/check.sh [section...]
#
# With no argument every section runs, in order: this is the full gate. CI
# runs each section as its own parallel job and passes only when all of them
# pass, so the union is identical:
#
#   deny   dependency policy (cargo-deny)
#   lint   architecture, package contract and packaging checks, formatting,
#          clippy
#   test   workspace tests, the IDS corpus when IDS_TEST_CASES is set, the
#          public parity models and the determinism gate over them when
#          AXIOVAL_PARITY_MODELS names their cache (scripts/parity_models.py
#          fetch), and private parity cases when AXIOVAL_PARITY_CASES is set
#   docs   rustdoc and the mdBook
set -euo pipefail

export RUSTFLAGS=""

require() {
  if ! command -v "$1" >/dev/null 2>&1; then
    printf 'required tool not found: %s\n' "$1" >&2
    exit 1
  fi
}

check_deny() {
  if [[ "${AXIOVAL_DEPENDENCY_AUDIT_COMPLETE:-0}" != "1" ]]; then
    require cargo-deny
    cargo deny check
  fi
}

check_lint() {
  python3 scripts/architecture.py --self-test
  python3 scripts/staging_isolation.py
  python3 scripts/migration.py
  # The engine reads and writes the package format as MCS states it.
  python3 scripts/mcs_contract.py check
  python3 scripts/test_check_package_contents.py
  python3 scripts/test_publish_workspace.py
  python3 scripts/test_not_evaluated_inventory.py
  python3 scripts/test_parity_models.py
  python3 scripts/test_bench.py
  python3 scripts/test_messages.py
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets --all-features -- -D warnings
  # Tests turn `parity-reference` on through dev-dependencies, so the build
  # above never sees the libraries as a release does. Lint them without it:
  # code only the parity references read must be compiled only with them.
  cargo clippy --workspace --lib --bins -- -D warnings
}

check_test() {
  # cargo-nextest, where installed, runs the test binaries in parallel
  # (cargo test runs them one after another); it runs no doctests, so those
  # run apart. CI and machines without it use cargo test.
  if cargo nextest --version >/dev/null 2>&1; then
    cargo nextest run --workspace --all-features --no-fail-fast
    cargo test --workspace --all-features --doc
  else
    cargo test --workspace --all-features
  fi
  # The buildingSMART IDS corpus is CC BY-ND 4.0 and is not vendored, so its
  # conformance test is ignored by default and runs only where a maintainer
  # points IDS_TEST_CASES at a checkout of it.
  if [[ -n "${IDS_TEST_CASES:-}" ]]; then
    cargo test -p axioval-ids -- --ignored corpus
  fi
  # Parity of re-expressions on the pinned public models, which are not
  # vendored, and the determinism gate over them (#441: the same result in
  # any rule order, on any threads, with or without reuse): CI fetches them
  # into a cache and runs this in its own job.
  if [[ -n "${AXIOVAL_PARITY_MODELS:-}" ]]; then
    cargo test -p axioval-cli --test parity --test determinism -- --ignored --nocapture
    # Every message of those reports from its catalogue, and no English in a
    # German one (docs/src/contributing.md, "Messages").
    cargo test -p axioval-cli --test messages --test german -- --ignored
  fi
  # Parity of expression rewrites on private models, likewise opt-in.
  if [[ -n "${AXIOVAL_PARITY_CASES:-}" ]]; then
    cargo test -p axioval --features ifc --test ifc_parity -- --ignored --nocapture
  fi
}

check_docs() {
  require mdbook
  RUSTDOCFLAGS="${RUSTDOCFLAGS:--D warnings}" cargo doc --workspace --all-features --no-deps
  mdbook build docs
}

sections=("$@")
if [[ ${#sections[@]} -eq 0 ]]; then
  sections=(deny lint test docs)
fi
for section in "${sections[@]}"; do
  case "$section" in
    deny | lint | test | docs) ;;
    *) printf 'unknown check section: %s (deny, lint, test, docs)\n' "$section" >&2; exit 2 ;;
  esac
done
for section in "${sections[@]}"; do
  printf '== check: %s\n' "$section"
  "check_$section"
done

printf 'all checks passed: %s\n' "${sections[*]}"

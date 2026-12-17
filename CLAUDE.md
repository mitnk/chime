# CLAUDE.md — Wubi branch

Wubi 86 extension on top of upstream Chime, which is a Pinyin IME. Read `docs/wubi.md` first. It holds the current state, design, invariants, and known limits, and it is the doc to update as things change. Also follow `AGENTS.md`.

## Hard rules

- **License policy (chime-style).** Project code is `MIT OR Apache-2.0`; `data/wubi86/` is LGPL-3.0 (pristine `rime/rime-wubi` table). Never merge rows from sources without a clear license. Every bundle/package on this branch must ship `wubi86.imedict`, root `NOTICE`, and `Contents/Resources/Licenses/` (MIT/Apache/LGPL texts, `AUTHORS-Wubi86`, `NOTICE-Wubi86.md`, and `wubi86.dict.yaml` corresponding source). `origin` is upstream `tyrchen/chime`; use your own fork remote/tag when releasing this branch.
- **Pinyin must not regress.** Compare `chime bench --dump-cands` output before and after a change, with candidates sorted by score. Equal-score order is already nondeterministic, so ignore it.
- **Gate Pinyin behavior explicitly** with `InputScheme::pinyin()`, `uses_full_pinyin()`, or `shuangpin()`. Never compare `pinyin_or_full()` against `Full`: that treats pure Wubi as Full Pinyin.
- **Route A never handles Wubi.** Wubi codes stay out of the Pinyin skeleton index.
- **All bundle targets (`macos-bundle`, `macos-lite-bundle`, `local-pkg`, `release-artifacts`, `release-notarize`) include the Wubi table and its license files.** `DEV_BUNDLE=1` only relaxes the missing-neural-model check for local Stage-1 builds.

## Gates

```bash
rustfmt +nightly $(git ls-files '*.rs' | grep -v '^ios/vendor')   # `cargo +nightly fmt` may fail on an old nightly
cargo clippy --workspace --all-targets --no-default-features -- -D warnings
cargo test --workspace --no-default-features
make wubi-bench                                                    # wubi smoke set must stay 42/42
make wubi-pin-bench                                                # pinned-block match must stay 100%
```

## Notes

- The Wubi code lives in `crates/wubi`, `crates/decoder` (`populate_wubi_edges`, `wubi_pin.rs`), `crates/phonetics/src/scheme.rs`, and `crates/lexicon/src/importers.rs`.
- Commit messages carry no AI attribution (an `AGENTS.md` rule).
- `docs/` and `CLAUDE.md` are excluded by the user's global gitignore. Use `git add -f` to commit them locally.
- Any new code that rewrites `InputSession::all_candidates` must call `seal_wubi_pin()` before the list is shown (Wubi Pin Invariant, `docs/wubi.md` §3.2).

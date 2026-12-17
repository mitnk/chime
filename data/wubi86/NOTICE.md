# Vendored Wubi 86 code table

Source: <https://github.com/rime/rime-wubi> (`rime-wubi86`), file `wubi86.dict.yaml`,
schema version `0.7` / `wubi86.schema.yaml` `0.21`.

* Upstream authors: 王永民 (inventor of 五笔字型), table conversion by Gong Chen, Yu Yuwei,
  Chen Xing; originally from ibus-table.
* License: **LGPL-3.0** (see `LICENSE` and `AUTHORS` in this directory).

This table is **data**, not code. It is imported at build time by
`chime_lexicon::parse_wubi_rime_yaml` (see `crates/lexicon/src/importers.rs`) and compiled into
`wubi86.imedict`; no Chime source code is derived from it.

The vendored table is the pristine `rime/rime-wubi` `wubi86.dict.yaml` (no rows merged from
other tables with unclear licensing).

Distribution note: Chime itself is MIT/Apache-2.0. Because this table is LGPL-3.0, keep the
`LICENSE`/`AUTHORS` files next to it and do not strip its provenance if you redistribute a
package that bundles the compiled `.imedict`. On the Wubi branch, `make macos-bundle`,
`make local-pkg`, `make release-artifacts` and `make release-notarize` all ship this `LICENSE`,
`AUTHORS`, this notice, and the corresponding source `wubi86.dict.yaml` inside
`Chime.app/Contents/Resources/Licenses/` (plus root `NOTICE`).

Build:

```bash
make build-wubi-dict          # uses data/wubi86/wubi86.dict.yaml by default
make install-wubi-dict        # copies dist/wubi86.imedict into Chime's dicts directory
make macos-bundle             # bundles wubi86.imedict + NOTICE + Licenses/
```

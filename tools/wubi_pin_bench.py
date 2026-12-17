#!/usr/bin/env python3
"""Wubi Pin Invariant benchmark (docs/design-on-wubi-fixed-position.md §7.4).

`gen` builds `benchmarks/wubi_pin.tsv` from the Rime table with an *independent* oracle for the
pinned set P of each code: entries in table order (calibrated log_prob descending, file order on
ties, exactly as `parse_wubi_rime_yaml` + `Lexicon::upsert_sorted` order them), keeping only
entries made of GB2312 level-1/2 hanzi (Python's built-in codec, not the Rust bitmap).

`check` reads that TSV plus a `chime bench --dump-cands` JSONL and verifies that the first |P|
full-span candidates equal P for every row.

    python3 tools/wubi_pin_bench.py gen [--table data/wubi86/wubi86.dict.yaml] [--out ...]
    chime bench benchmarks/wubi_pin.tsv --dict dist/core.imedict \
        --wubi-dict dist/wubi86.imedict --dump-cands /tmp/wubi_pin.jsonl
    python3 tools/wubi_pin_bench.py check --dump /tmp/wubi_pin.jsonl

The expected column holds P joined by `|`, so `chime bench` Acc@1 counts P[0] at #1 (any P
member at #1 counts as a hit there; `check` is the strict, positional test).
"""

import argparse
import json
import math
import random
import struct
import sys
from collections import OrderedDict

LEFT_CONTEXTS = ["", "今天", "我们", "他说"]
APP = "com.apple.TextEdit"
SAMPLE_PER_LEVEL = 500
SEED = 20261205

# Canonical Full-Pinyin syllables (enough to classify codes; mirrors chime_phonetics' table).
INITIALS = ["zh", "ch", "sh", "b", "p", "m", "f", "d", "t", "n", "l", "g", "k", "h", "j", "q",
            "x", "r", "z", "c", "s", "y", "w", ""]
FINALS = ["iang", "iong", "uang", "ang", "eng", "ing", "ong", "ian", "iao", "uai", "uan", "van",
          "ai", "ei", "ao", "ou", "an", "en", "er", "ia", "ie", "in", "iu", "ua", "uo", "ui", "un",
          "ue", "ve", "a", "o", "e", "i", "u", "v"]


def f32(x):
    return struct.unpack("f", struct.pack("f", x))[0]


def is_common_hanzi(ch):
    try:
        b = ch.encode("gb2312")
    except UnicodeEncodeError:
        return False
    return len(b) == 2 and 0xB0 <= b[0] <= 0xF7


def is_common_text(text):
    return bool(text) and all(is_common_hanzi(c) for c in text)


def parse_table(path):
    """Returns OrderedDict code -> [(surface, log_prob)] in table order (all entries)."""
    rows = []
    in_header = False
    with open(path, encoding="utf-8") as fh:
        for raw in fh:
            line = raw.strip()
            if not line or line.startswith("#"):
                continue
            if line == "---":
                in_header = True
                continue
            if in_header:
                if line == "...":
                    in_header = False
                continue
            cols = [c.strip() for c in line.split("\t")]
            if len(cols) < 2 or not cols[0]:
                continue
            code = cols[1].lower()
            if not (1 <= len(code) <= 4) or any(not ("a" <= c <= "y") for c in code):
                continue
            try:
                weight = float(cols[2]) if len(cols) > 2 else 1.0
            except ValueError:
                weight = 1.0
            rows.append((code, cols[0], max(weight, 1.0)))

    bucket_max = {}
    for code, _, w in rows:
        bucket_max[code] = max(bucket_max.get(code, w), w)

    buckets = OrderedDict()
    for code, surface, w in rows:
        local = min(max(math.log(f32(w) / f32(bucket_max[code])), -9.0), 0.0)
        lp = f32(-2.30 + 0.40 * local)
        bucket = buckets.setdefault(code, [])
        for i, (s, old) in enumerate(bucket):
            if s == surface:
                bucket[i] = (s, max(old, lp))
                break
        else:
            bucket.append((surface, lp))
        bucket.sort(key=lambda e: -e[1])  # stable, like `upsert_sorted`
    return buckets


def is_syllable(s):
    return any(s == i + f for i in INITIALS for f in FINALS)


def splits_two_syllables(s):
    return any(is_syllable(s[:k]) and is_syllable(s[k:]) for k in range(1, len(s)))


def all_initials(s):
    return all(c in "bpmfdtnlgkhjqxrzcsyw" for c in s)


def pinned(buckets):
    out = OrderedDict()
    for code, entries in buckets.items():
        p = [s for s, _ in entries if is_common_text(s)][:64]
        if p:
            out[code] = p
    return out


def cmd_gen(args):
    buckets = parse_table(args.table)
    pins = pinned(buckets)
    rng = random.Random(SEED)
    by_len = {n: [c for c in pins if len(c) == n] for n in range(1, 5)}
    chosen = by_len[1] + by_len[2]
    for n in (3, 4):
        codes = by_len[n]
        hard = [c for c in codes if is_syllable(c) or splits_two_syllables(c) or all_initials(c)
                or len(pins[c]) > 1]
        hard_set = set(hard)
        rest = [c for c in codes if c not in hard_set]
        rng.shuffle(hard)
        rng.shuffle(rest)
        take_hard = hard[: SAMPLE_PER_LEVEL * 3 // 4]
        chosen += take_hard + rest[: SAMPLE_PER_LEVEL - len(take_hard)]
    with open(args.out, "w", encoding="utf-8") as fh:
        fh.write("# Wubi Pin Invariant benchmark, generated by tools/wubi_pin_bench.py gen.\n")
        fh.write("# Derived from data/wubi86 (LGPL-3.0); see NOTICE and data/wubi86/NOTICE.md.\n")
        fh.write("# Columns: category\tscheme\tapp\tleft_ctx\tkeys\tpinned_block (`|`, in order)\n")
        for code in chosen:
            for left in LEFT_CONTEXTS:
                fh.write(f"wubi_pin_L{len(code)}\twubi-pinyin\t{APP}\t{left}\t{code}\t"
                         f"{'|'.join(pins[code])}\n")
    stats = {n: (len(by_len[n]), sum(1 for c in by_len[n] if len(pins[c]) > 1)) for n in by_len}
    print(f"wrote {args.out}: {len(chosen)} codes x {len(LEFT_CONTEXTS)} contexts", file=sys.stderr)
    for n, (count, multi) in stats.items():
        typeable = sum(1 for c in buckets if len(c) == n)
        print(f"  L{n}: typeable={typeable} pinned={count} |P|>1={multi}", file=sys.stderr)


def cmd_check(args):
    rows = []
    with open(args.tsv, encoding="utf-8") as fh:
        for line in fh:
            if line.startswith("#") or not line.strip():
                continue
            cols = line.rstrip("\n").split("\t")
            rows.append((cols[0], cols[3], cols[4], cols[5].split("|")))
    dumps = [json.loads(l) for l in open(args.dump, encoding="utf-8") if l.strip()]
    if len(dumps) != len(rows):
        sys.exit(f"row count mismatch: tsv={len(rows)} dump={len(dumps)}")
    fails = []
    per_cat = {}
    for (cat, left, keys, want), d in zip(rows, dumps):
        assert d["keys"] == keys and d["left_ctx"] == left, (keys, d["keys"])
        got = [c["text"] for c in d["cands"]]
        ok = got[: len(want)] == want
        tot, good = per_cat.get(cat, (0, 0))
        per_cat[cat] = (tot + 1, good + int(ok))
        if not ok:
            fails.append((cat, left, keys, want, got[:8]))
    for cat in sorted(per_cat):
        tot, good = per_cat[cat]
        print(f"{cat:<14} {good:>5}/{tot:<5} {100.0 * good / tot:6.2f}%")
    tot = sum(t for t, _ in per_cat.values())
    good = sum(g for _, g in per_cat.values())
    print(f"{'TOTAL':<14} {good:>5}/{tot:<5} {100.0 * good / tot:6.2f}%")
    for f in fails[:30]:
        print("FAIL", *f)
    sys.exit(1 if fails else 0)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    sub = ap.add_subparsers(dest="cmd", required=True)
    g = sub.add_parser("gen")
    g.add_argument("--table", default="data/wubi86/wubi86.dict.yaml")
    g.add_argument("--out", default="benchmarks/wubi_pin.tsv")
    c = sub.add_parser("check")
    c.add_argument("--tsv", default="benchmarks/wubi_pin.tsv")
    c.add_argument("--dump", required=True)
    args = ap.parse_args()
    {"gen": cmd_gen, "check": cmd_check}[args.cmd](args)


if __name__ == "__main__":
    main()

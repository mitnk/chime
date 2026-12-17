//! End-to-end acceptance tests for the Wubi input schemes.
//!
//! These run the real `LatticeDecoder` over an in-memory lexicon built from a Rime-style
//! `wubi86.dict.yaml` fragment plus a couple of Pinyin entries for the fallback track. No MLX /
//! Metal / neural model is involved: Stage-1 is pure CPU.

use chime_decoder::{Candidate, DecodeContext, InputScheme, LatticeDecoder, MatchKind};
use chime_lexicon::{Lexicon, UserStore};

const WUBI_YAML: &str = "\
---
name: wubi86
sort: by_weight
columns:
  - text
  - code
  - weight
...
一\tg\t2015124793\tgg
工\ta\t99454797\taa
是\tj\t1632303407\tjg
日\tjjjj\t2380000000
晃\tji\t8675012
中\tk\t563673763\tkh
中\tkh\t563673763\tkh
中\tkhk\t2720000000
国\tl\t410863159\tlg
中国\tkhlg\t1220000000
的\tr\t4220000000
和\tt\t427734734
拼音\truuj\t21700000
最爱\tjbep\t65900000
";

fn lexicon() -> Lexicon {
    let mut lex = Lexicon::new();
    let _ = chime_lexicon::parse_wubi_rime_yaml(WUBI_YAML, &mut lex);
    // Minimal Full-Pinyin fallback vocabulary.
    for (surface, pinyin, log_prob) in [
        ("及", "ji", -2.05),
        ("几", "ji", -2.20),
        ("机", "ji", -2.35),
        ("我", "wo", -1.60),
        ("是", "shi", -1.80),
        ("的", "de", -1.70),
        ("你好", "ni hao", -2.10),
        ("中国", "zhong guo", -2.00),
        ("今天", "jin tian", -2.00),
        ("天气", "tian qi", -1.95),
    ] {
        lex.insert_pinyin_word(surface, pinyin, log_prob, false);
    }
    lex
}

fn decode(scheme: InputScheme, keys: &str) -> Vec<Candidate> {
    let lex = lexicon();
    let store = UserStore::new();
    let ctx = DecodeContext {
        scheme,
        ..Default::default()
    };
    LatticeDecoder::new().decode(keys, &lex, &store, &ctx)
}

fn texts(cands: &[Candidate]) -> Vec<String> {
    cands.iter().map(|c| c.text.clone()).collect()
}

#[test]
fn wubi_level1_short_code_is_top_candidate() {
    let cands = decode(InputScheme::Wubi86, "j");
    assert_eq!(cands[0].text, "是", "got {:?}", texts(&cands));
    assert_eq!(cands[0].kind, MatchKind::Shape);

    let cands = decode(InputScheme::Wubi86, "g");
    assert_eq!(cands[0].text, "一", "got {:?}", texts(&cands));
}

#[test]
fn wubi_level2_code_hits_its_character() {
    let cands = decode(InputScheme::Wubi86, "ji");
    assert_eq!(cands[0].text, "晃", "got {:?}", texts(&cands));
}

#[test]
fn wubi_full_code_and_phrase() {
    let cands = decode(InputScheme::Wubi86, "khk");
    assert_eq!(cands[0].text, "中", "got {:?}", texts(&cands));

    let cands = decode(InputScheme::Wubi86, "khlg");
    assert_eq!(cands[0].text, "中国", "got {:?}", texts(&cands));
}

#[test]
fn wubi_pinyin_mixed_sentence_is_top_candidate() {
    let cands = decode(InputScheme::WubiPinyin, "ruujshiwodejbep");
    assert_eq!(cands[0].text, "拼音是我的最爱", "got {:?}", texts(&cands));
}

#[test]
fn wubi_only_mode_does_not_fall_back_to_pinyin() {
    let cands = decode(InputScheme::Wubi86, "nihao");
    assert!(
        !texts(&cands).iter().any(|t| t == "你好"),
        "pure wubi must not decode pinyin: {:?}",
        texts(&cands)
    );
}

#[test]
fn wubi_pinyin_fallback_shows_both_shape_and_homophone() {
    // Acceptance criterion: typing `ji` surfaces the Wubi character `晃` and the Pinyin
    // homophone `及` in the same candidate bar, with the shape hit first.
    let cands = decode(InputScheme::WubiPinyin, "ji");
    let all = texts(&cands);
    let wubi_pos = all.iter().position(|t| t == "晃");
    let pinyin_pos = all.iter().position(|t| t == "及");
    assert!(wubi_pos.is_some(), "missing 晃: {all:?}");
    assert!(pinyin_pos.is_some(), "missing 及: {all:?}");
    assert!(
        wubi_pos < pinyin_pos,
        "shape hit should outrank the pinyin fallback: {all:?}"
    );
}

#[test]
fn wubi_pinyin_fallback_still_types_plain_pinyin() {
    let cands = decode(InputScheme::WubiPinyin, "nihao");
    assert_eq!(cands[0].text, "你好", "got {:?}", texts(&cands));

    let cands = decode(InputScheme::WubiPinyin, "wo");
    assert_eq!(cands[0].text, "我", "got {:?}", texts(&cands));
}

#[test]
fn wubi_pinyin_fallback_keeps_short_wubi_hits_on_top() {
    let cands = decode(InputScheme::WubiPinyin, "j");
    assert_eq!(cands[0].text, "是", "got {:?}", texts(&cands));
    assert_eq!(cands[0].kind, MatchKind::Shape);

    let cands = decode(InputScheme::WubiPinyin, "khlg");
    assert_eq!(cands[0].text, "中国", "got {:?}", texts(&cands));
}

#[test]
fn wubi_pinyin_sentences_stay_pinyin_clean() {
    // A canonical Pinyin sentence must not pick up `Shape` noise from a 4-letter Wubi code that
    // happens to prefix it (`niha` in `nihao`, `jint` in `jintian...`).
    let cands = decode(InputScheme::WubiPinyin, "jintiantianqi");
    assert_eq!(cands[0].text, "今天天气", "got {:?}", texts(&cands));
    assert!(
        !cands.iter().any(|c| c.kind == MatchKind::Shape),
        "no shape edges expected for a canonical pinyin sentence: {:?}",
        cands.iter().map(|c| (&c.text, c.kind)).collect::<Vec<_>>()
    );
}

#[test]
fn valid_next_keys_dispatch() {
    let all = (1u32 << 26) - 1;
    assert_eq!(
        chime_decoder::valid_next_keys("khl", InputScheme::Wubi86),
        all
    );
    // Pure Wubi composes multi-word runs past four keys (`khlgwwww` -> `中国人`), and the
    // hybrid Pinyin fallback may extend arbitrarily: never grey out letters in either mode.
    assert_eq!(
        chime_decoder::valid_next_keys("khlg", InputScheme::Wubi86),
        all
    );
    assert_eq!(
        chime_decoder::valid_next_keys("khlgw", InputScheme::WubiPinyin),
        all
    );
    assert_eq!(
        chime_decoder::valid_next_keys("kh'", InputScheme::Wubi86),
        0
    );
    assert_eq!(chime_decoder::valid_next_keys("K", InputScheme::Wubi86), 0);
}

// ---------------------------------------------------------------------------------------------
// Wubi Pin Invariant (docs/design-on-wubi-fixed-position.md §7.2): an adversarial reranker that
// rewards every non-pinned candidate by +20 nat and punishes every pinned one by -20 nat must not
// move the pinned block. This proves the model cannot reorder exact code-table hits without
// depending on a real model.
// ---------------------------------------------------------------------------------------------

const PIN_YAML: &str = "\
---
name: wubi86
...
工\ta\t99454797
晚\tjq\t30000000
伙\two\t20000000
晃\tjiq\t8675012
是\tj\t1632303407
光\tiq\t300000000
有情\tdeng\t2000000
陈情\tbang\t2100000
中国\tkhlg\t1220000000
跨国\tkhlg\t200000000
跑车\tkhlg\t150000000
䟧\tkhlg\t100
中\tkh\t563673763
国\tlg\t410863159
车\tlg\t30000000
";

/// (code, pinned block in table order for `wubi-pinyin`).
const PIN_CASES: &[(&str, &[&str])] = &[
    ("jq", &["晚"]),
    ("a", &["工"]),
    ("wo", &["伙"]),
    ("jiq", &["晃"]),
    ("deng", &["有情"]),
    ("bang", &["陈情"]),
    ("khlg", &["中国", "跨国", "跑车"]),
];

fn pin_lexicon() -> Lexicon {
    let mut lex = Lexicon::new();
    let _ = chime_lexicon::parse_wubi_rime_yaml(PIN_YAML, &mut lex);
    for (surface, pinyin, log_prob) in [
        ("啊", "a", -1.90),
        ("阿", "a", -2.40),
        ("我", "wo", -1.60),
        ("我们", "wo men", -1.70),
        ("等", "deng", -2.00),
        ("等待", "deng dai", -2.60),
        ("帮", "bang", -2.10),
        ("帮助", "bang zhu", -2.40),
        ("机器", "ji qi", -2.50),
        ("进去", "jin qu", -2.40),
        ("加强", "jia qiang", -2.60),
        ("激情", "ji qing", -2.70),
        ("中国", "zhong guo", -2.00),
    ] {
        lex.insert_pinyin_word(surface, pinyin, log_prob, false);
    }
    lex
}

#[derive(Debug)]
struct HostileReranker;

impl HostileReranker {
    fn score(cands: &[Candidate]) -> Vec<f32> {
        let pinned: Vec<&str> = PIN_CASES
            .iter()
            .flat_map(|(_, p)| p.iter().copied())
            .collect();
        cands
            .iter()
            .map(|c| {
                if pinned.contains(&c.text.as_str()) {
                    -20.0
                } else {
                    20.0
                }
            })
            .collect()
    }
}

impl chime_decoder::NeuralReranker for HostileReranker {
    fn score_batch(&self, _: &str, _: &str, candidates: &[Candidate]) -> Vec<f32> {
        Self::score(candidates)
    }

    fn score_open_prefix_batch(&self, _: &str, _: &str, candidates: &[Candidate]) -> Vec<f32> {
        Self::score(candidates)
    }
}

fn decode_pin(
    decoder: &LatticeDecoder,
    scheme: InputScheme,
    keys: &str,
    left: &str,
    wubi_pin: bool,
) -> Vec<Candidate> {
    let lex = pin_lexicon();
    let store = UserStore::new();
    let ctx = DecodeContext {
        scheme,
        left_context: left,
        wubi_pin,
        ..Default::default()
    };
    decoder.decode(keys, &lex, &store, &ctx)
}

#[test]
fn hostile_reranker_cannot_move_pinned_block() {
    let hostile = LatticeDecoder::new().with_reranker(Box::new(HostileReranker));
    let plain = LatticeDecoder::new();
    for scheme in [InputScheme::WubiPinyin, InputScheme::Wubi86] {
        for &(code, pinned) in PIN_CASES {
            // `wubi86` does not filter rare characters, so `䟧` joins the `khlg` block.
            let want: Vec<&str> = if scheme == InputScheme::Wubi86 && code == "khlg" {
                vec!["中国", "跨国", "跑车", "䟧"]
            } else {
                pinned.to_vec()
            };
            for left in ["", "今天", "我们"] {
                for decoder in [&plain, &hostile] {
                    let cands = decode_pin(decoder, scheme, code, left, true);
                    let head: Vec<&str> = cands
                        .iter()
                        .take(want.len())
                        .map(|c| c.text.as_str())
                        .collect();
                    assert_eq!(
                        head,
                        want,
                        "{scheme:?} {code:?} left={left:?}: {:?}",
                        texts(&cands)
                    );
                    for c in &cands[..want.len()] {
                        assert_eq!(c.kind, MatchKind::Shape);
                        assert_eq!(c.consumed_bytes, code.len());
                    }
                    // No pinned surface appears twice as a full-span candidate.
                    for p in &want {
                        let dupes = cands
                            .iter()
                            .filter(|c| c.text == *p && c.consumed_bytes == code.len())
                            .count();
                        assert_eq!(dupes, 1, "{code:?}: duplicate {p}: {:?}", texts(&cands));
                    }
                }
            }
        }
    }
}

#[test]
fn hostile_reranker_does_move_shape_hits_without_the_pin() {
    // Sensitivity check for the test above: with the pin off, the same model does reorder.
    let hostile = LatticeDecoder::new().with_reranker(Box::new(HostileReranker));
    let cands = decode_pin(&hostile, InputScheme::WubiPinyin, "jq", "我们", false);
    assert_ne!(cands[0].text, "晚", "got {:?}", texts(&cands));
}

#[test]
fn pin_injects_four_key_phrases_dropped_by_the_single_syllable_filter() {
    // `deng` / `bang` are Pinyin syllables: the single-syllable filter removes every multi-char
    // full-span beam, so without the pin the Wubi phrase never reaches the list.
    let plain = LatticeDecoder::new();
    for (code, phrase, pinyin_top) in [("deng", "有情", "等"), ("bang", "陈情", "帮")] {
        let off = decode_pin(&plain, InputScheme::WubiPinyin, code, "", false);
        assert!(
            !texts(&off).iter().any(|t| t == phrase),
            "{:?}",
            texts(&off)
        );
        let on = decode_pin(&plain, InputScheme::WubiPinyin, code, "", true);
        assert_eq!(on[0].text, phrase, "{:?}", texts(&on));
        assert_eq!(on[1].text, pinyin_top, "{:?}", texts(&on));
    }
}

#[test]
fn pin_never_triggers_for_pinyin_schemes() {
    let plain = LatticeDecoder::new();
    for scheme in [InputScheme::Full, InputScheme::Xiaohe] {
        for (code, _) in PIN_CASES {
            let cands = decode_pin(&plain, scheme, code, "", true);
            assert!(
                cands.iter().all(|c| c.kind != MatchKind::Shape),
                "{scheme:?} {code:?}: {:?}",
                texts(&cands)
            );
        }
    }
}

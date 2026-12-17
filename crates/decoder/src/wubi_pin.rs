//! Hard top-of-list pinning for exact Wubi code-table hits ("Wubi Pin Invariant").
//!
//! When the *whole* buffer (1..=4 keys, `a..=y`) is a code in the Wubi table, that code's table
//! entries occupy candidate slots `1..=k` in table order. Nothing downstream (language model,
//! left context, habits, async rerank timing, entity/emoji insertion) may move them. See
//! `docs/design-on-wubi-fixed-position.md`.
//!
//! Scores are deliberately left alone: position, not score, carries the guarantee. Several
//! rerank windows downstream are anchored on the first full-span candidate's score
//! (`best_non_comp - 5.4 / 6.8 / 8.5`), and inflating the pinned scores would shrink them.

use chime_lexicon::Lexicon;
use chime_phonetics::InputScheme;
use smallvec::SmallVec;

use crate::{Candidate, MatchKind};

/// Maximum table entries read for one pinned code. The largest typeable bucket in the Rime
/// `wubi86` table has 45 entries, so the edge generator's 24 is not enough here.
const PIN_LOOKUP_LIMIT: usize = 64;

/// Exact-code Wubi table hits that must occupy slots `1..=k`, in table order.
#[derive(Debug, Clone, PartialEq)]
pub struct WubiPin {
    code: String,
    entries: SmallVec<[Candidate; 4]>,
}

impl WubiPin {
    /// Resolves the pinned set for `raw`, or `None` unless every trigger holds:
    ///
    /// 1. `scheme` is a Wubi scheme;
    /// 2. `raw` is 1..=4 bytes of lowercase `a..=y` (no uppercase, digits, `'`, or `z`);
    /// 3. the code has at least one table entry;
    /// 4. in `wubi-pinyin`, at least one entry is made only of GB2312 everyday hanzi. Rare-only
    ///    codes (`ang` -> `𦏼`) are left to the Pinyin fallback. Pure `wubi86` does not filter.
    ///
    /// Entries come back in table order (import `log_prob` descending, file order on ties).
    /// User habits and models play no part in that order.
    #[must_use]
    pub fn resolve(raw: &str, lexicon: &Lexicon, scheme: InputScheme) -> Option<Self> {
        if !scheme.is_wubi()
            || raw.is_empty()
            || raw.len() > chime_wubi::MAX_CODE_LEN
            || !raw.bytes().all(|b| (b'a'..=b'y').contains(&b))
        {
            return None;
        }
        let ids = chime_wubi::encode_code(raw).ok()?;
        let filter_rare = scheme.wubi_pinyin_fallback();
        let len = raw.len();
        let mut entries: SmallVec<[Candidate; 4]> = SmallVec::new();
        for entry in lexicon.lookup_exact_with_limit(&ids, PIN_LOOKUP_LIMIT) {
            if (filter_rare && !chime_wubi::is_common_text(&entry.surface))
                || entries.iter().any(|c| c.text == entry.surface)
            {
                continue;
            }
            entries.push(Candidate {
                score: static_shape_score(entry.log_prob, len, entry.surface.chars().count()),
                text: entry.surface,
                kind: MatchKind::Shape,
                consumed_bytes: len,
            });
        }
        if entries.is_empty() {
            return None;
        }
        Some(Self {
            code: raw.to_string(),
            entries,
        })
    }

    /// The code this pin was resolved for (the whole raw buffer).
    #[must_use]
    pub fn code(&self) -> &str {
        &self.code
    }

    /// The pinned entries, in the order they must appear.
    #[must_use]
    pub fn entries(&self) -> &[Candidate] {
        &self.entries
    }

    /// Whether `cands[0..k]` already equals the pinned entries (text and full-span consumption).
    #[must_use]
    pub fn holds(&self, cands: &[Candidate]) -> bool {
        let n = self.code.len();
        cands.len() >= self.entries.len()
            && self
                .entries
                .iter()
                .zip(cands)
                .all(|(p, c)| c.text == p.text && c.consumed_bytes == n)
    }

    /// Moves the pinned entries to the front of `cands`, in table order. Idempotent.
    ///
    /// Every candidate whose text is pinned is pulled out of wherever it sits. The first
    /// full-span copy keeps its current score (model and habit bonuses included) and becomes
    /// [`MatchKind::Shape`]; other copies, including partial-span ones that would show the same
    /// text twice, are dropped. Pinned entries missing from `cands` (removed upstream by the
    /// single-syllable filter or by truncation) are injected with their static table score.
    /// Everything else keeps its relative order behind the pinned block.
    pub fn enforce(&self, cands: &mut Vec<Candidate>) {
        if self.holds(cands)
            && !cands[self.entries.len()..]
                .iter()
                .any(|c| self.entries.iter().any(|p| p.text == c.text))
        {
            return;
        }
        let n = self.code.len();
        let mut found: SmallVec<[Option<Candidate>; 4]> = SmallVec::new();
        found.resize(self.entries.len(), None);
        cands.retain(|c| {
            let Some(slot) = self.entries.iter().position(|p| p.text == c.text) else {
                return true;
            };
            if c.consumed_bytes == n && found[slot].is_none() {
                found[slot] = Some(c.clone());
            }
            false
        });
        let block = self.entries.iter().zip(found).map(|(p, f)| {
            f.map_or_else(
                || p.clone(),
                |mut c| {
                    c.kind = MatchKind::Shape;
                    c
                },
            )
        });
        cands.splice(0..0, block);
    }
}

/// Habit-free static score of a Wubi table edge. Same formula as `populate_wubi_edges`:
/// `log_prob + specificity 0.04·(keys−1) + cohesion 0.55·(chars−1)`.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn static_shape_score(log_prob: f32, keys: usize, chars: usize) -> f32 {
    log_prob + 0.04 * (keys.saturating_sub(1) as f32) + 0.55 * (chars.saturating_sub(1) as f32)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const YAML: &str = "\
---
name: wubi86
...
工\ta\t99454797
晚\tjq\t30000000
晃\tji\t8675012
苦\tadf\t9000000
苷\tadf\t5000000
𦏼\tang\t100
拒\trang\t10000000
詎\trang\t900000
陈情\tbang\t2000000
中国\tkhlg\t1220000000
跨国\tkhlg\t200000000
䟧\tkhlg\t100
";

    fn lex() -> Lexicon {
        let mut lex = Lexicon::new();
        let _ = chime_lexicon::parse_wubi_rime_yaml(YAML, &mut lex);
        lex.insert_pinyin_word("我", "wo", -1.6, false);
        lex
    }

    fn cand(text: &str, score: f32, kind: MatchKind, consumed: usize) -> Candidate {
        Candidate {
            text: text.to_string(),
            score,
            kind,
            consumed_bytes: consumed,
        }
    }

    fn texts(c: &[Candidate]) -> Vec<&str> {
        c.iter().map(|c| c.text.as_str()).collect()
    }

    fn pin(raw: &str, scheme: InputScheme) -> Option<WubiPin> {
        WubiPin::resolve(raw, &lex(), scheme)
    }

    #[test]
    fn resolve_covers_every_code_length() {
        let p = pin("a", InputScheme::WubiPinyin).unwrap();
        assert_eq!(texts(p.entries()), ["工"]);
        assert_eq!(p.entries()[0].kind, MatchKind::Shape);
        assert_eq!(p.entries()[0].consumed_bytes, 1);
        assert_eq!(
            texts(pin("jq", InputScheme::WubiPinyin).unwrap().entries()),
            ["晚"]
        );
        assert_eq!(
            texts(pin("adf", InputScheme::WubiPinyin).unwrap().entries()),
            ["苦", "苷"]
        );
        let p = pin("khlg", InputScheme::WubiPinyin).unwrap();
        assert_eq!(texts(p.entries()), ["中国", "跨国"]);
        assert_eq!(p.code(), "khlg");
        assert_eq!(p.entries()[0].consumed_bytes, 4);
    }

    #[test]
    fn resolve_rejects_non_codes() {
        for raw in [
            "", "J", "Jq", "jq'", "zz", "jz", "j1", "khlgw", "wo", "qqqq",
        ] {
            assert!(
                pin(raw, InputScheme::WubiPinyin).is_none(),
                "{raw:?} must not pin"
            );
        }
        assert!(pin("jq", InputScheme::Full).is_none());
        assert!(pin("jq", InputScheme::Xiaohe).is_none());
    }

    #[test]
    fn common_hanzi_filter_applies_only_to_wubi_pinyin() {
        // Rare-only code: no pin in wubi-pinyin, pinned in pure wubi86.
        assert!(pin("ang", InputScheme::WubiPinyin).is_none());
        assert_eq!(
            texts(pin("ang", InputScheme::Wubi86).unwrap().entries()),
            ["𦏼"]
        );
        // Mixed code: rare / traditional entries drop out of P only in wubi-pinyin.
        assert_eq!(
            texts(pin("rang", InputScheme::WubiPinyin).unwrap().entries()),
            ["拒"]
        );
        assert_eq!(
            texts(pin("rang", InputScheme::Wubi86).unwrap().entries()),
            ["拒", "詎"]
        );
        assert_eq!(
            texts(pin("khlg", InputScheme::Wubi86).unwrap().entries()),
            ["中国", "跨国", "䟧"]
        );
    }

    #[test]
    fn enforce_reorders_keeps_scores_and_is_idempotent() {
        let p = pin("khlg", InputScheme::WubiPinyin).unwrap();
        let mut c = vec![
            cand("中车", 9.0, MatchKind::Shape, 4),
            cand("跨国", 8.0, MatchKind::Shape, 4),
            cand("䟧", 7.0, MatchKind::Shape, 4),
            cand("中国", 1.5, MatchKind::Exact, 4),
            cand("中", 0.5, MatchKind::Shape, 2),
        ];
        p.enforce(&mut c);
        assert_eq!(texts(&c), ["中国", "跨国", "中车", "䟧", "中"]);
        // Original scores survive; kind is normalised to Shape.
        assert!((c[0].score - 1.5).abs() < f32::EPSILON);
        assert_eq!(c[0].kind, MatchKind::Shape);
        assert!((c[1].score - 8.0).abs() < f32::EPSILON);
        assert!(p.holds(&c));
        let once = c.clone();
        p.enforce(&mut c);
        assert_eq!(c, once);
    }

    #[test]
    fn enforce_injects_missing_entries() {
        let p = pin("bang", InputScheme::WubiPinyin).unwrap();
        let mut c = vec![
            cand("帮", -4.5, MatchKind::Exact, 4),
            cand("帮助", -5.0, MatchKind::Completion, 4),
        ];
        p.enforce(&mut c);
        assert_eq!(texts(&c), ["陈情", "帮", "帮助"]);
        assert_eq!(c[0].kind, MatchKind::Shape);
        assert_eq!(c[0].consumed_bytes, 4);
        let mut empty = Vec::new();
        p.enforce(&mut empty);
        assert_eq!(texts(&empty), ["陈情"]);
    }

    #[test]
    fn enforce_heals_a_split_block_and_drops_duplicates() {
        let p = pin("adf", InputScheme::WubiPinyin).unwrap();
        // An emoji/entity was inserted inside the pinned block, and a stray copy sits later.
        let mut c = vec![
            cand("苦", -2.3, MatchKind::Shape, 3),
            cand("😀", -2.3, MatchKind::Emoji, 3),
            cand("苷", -2.9, MatchKind::Shape, 3),
            cand("苦", -9.0, MatchKind::Exact, 3),
        ];
        assert!(!p.holds(&c));
        p.enforce(&mut c);
        assert_eq!(texts(&c), ["苦", "苷", "😀"]);
        assert!((c[0].score + 2.3).abs() < f32::EPSILON);
        // A pinned prefix followed by a stray duplicate is still cleaned up.
        let mut c = vec![
            cand("苦", -2.3, MatchKind::Shape, 3),
            cand("苷", -2.9, MatchKind::Shape, 3),
            cand("苦", -9.0, MatchKind::Exact, 3),
        ];
        p.enforce(&mut c);
        assert_eq!(texts(&c), ["苦", "苷"]);
        // A partial-span copy (`苦` from a shorter prefix code) would show the text twice.
        let mut c = vec![
            cand("苷", -2.9, MatchKind::Shape, 3),
            cand("苦", -4.0, MatchKind::Shape, 2),
            cand("艾", -5.0, MatchKind::Shape, 2),
        ];
        p.enforce(&mut c);
        assert_eq!(texts(&c), ["苦", "苷", "艾"]);
        assert_eq!(c[0].consumed_bytes, 3);
        // The partial copy is not reused: the injected entry carries the static table score.
        assert!((c[0].score - p.entries()[0].score).abs() < f32::EPSILON);
    }

    #[test]
    fn injected_score_matches_edge_formula() {
        let p = pin("khlg", InputScheme::WubiPinyin).unwrap();
        let lp = lex()
            .lookup_exact_with_limit(&chime_wubi::encode_code("khlg").unwrap(), 4)
            .into_iter()
            .find(|e| e.surface == "中国")
            .unwrap()
            .log_prob;
        let want = lp + 0.04 * 3.0 + 0.55;
        assert!((p.entries()[0].score - want).abs() < 1e-5);
    }
}

//! Wubi (五笔字形) code-table primitives for Chime.
//!
//! Wubi is a *shape* input method: every Chinese character/word is typed as a deterministic
//! sequence of `1..=4` keys drawn from `a..=y` (`z` is the wildcard / reverse-lookup key).
//! Unlike Pinyin there is no syllable algebra, no fuzzy equivalence, and no homophone density.
//!
//! This crate only provides the scheme-agnostic pieces the rest of Chime needs:
//!
//! * a stable mapping from Wubi keys to `SyllableId` labels in a range that never collides with
//!   Pinyin syllables ([`WUBI_ID_BASE`]`..`[`WUBI_ID_LIMIT`]);
//! * ASCII code normalisation/validation ([`encode_code`], [`normalize_code`]);
//! * bounded code-length probing policy for lattice edge generation ([`probe_lengths`]);
//! * a GB2312 level-1 + level-2 "everyday hanzi" predicate ([`is_common_hanzi`],
//!   [`is_common_text`]) used to keep rare/variant code-table entries out of the pinned slots.
//!
//! The authoritative code table itself (short codes, full codes, phrases) is *data*, imported
//! from a Rime `wubi86.dict.yaml`-style source (`chime_lexicon::parse_wubi_rime_yaml`). We do not
//! re-derive 五笔 rules in code: a single wrong 识别码 would silently corrupt a whole dictionary.

#![forbid(unsafe_code)]

mod common_hanzi;

use chime_phonetics::SyllableId;
use smallvec::SmallVec;
use thiserror::Error;

/// First [`SyllableId`] reserved for Wubi code keys (`'a'..='y'`).
///
/// Pinyin occupies `0..~420`; Wubi uses `1024..=1048`. The two ranges are disjoint so a single
/// `.imedict` can carry both a Pinyin and a Wubi code table and be mounted at the same time.
pub const WUBI_ID_BASE: u16 = 1024;

/// One past the last reserved Wubi [`SyllableId`] (`'y'` => `1024 + 24 = 1048`).
pub const WUBI_ID_LIMIT: u16 = WUBI_ID_BASE + 25;

/// Maximum number of keys in a Wubi code (four-code words / phrases).
pub const MAX_CODE_LEN: usize = 4;

/// Error returned when an ASCII code cannot be interpreted as a Wubi code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum WubiCodeError {
    /// The code was empty.
    #[error("empty wubi code")]
    Empty,
    /// The code exceeded [`MAX_CODE_LEN`] keys.
    #[error("wubi code longer than {MAX_CODE_LEN} keys")]
    TooLong,
    /// The code contained a byte outside `a..=y` (e.g. `z`, digits, or `'`).
    #[error("invalid wubi key `{0}`")]
    InvalidKey(char),
}

/// Maps a single Wubi key (`'a'..='y'`) to its reserved [`SyllableId`].
#[must_use]
pub const fn code_key_to_id(byte: u8) -> Option<SyllableId> {
    if byte.is_ascii_lowercase() && byte != b'z' {
        Some(SyllableId(WUBI_ID_BASE + (byte - b'a') as u16))
    } else {
        None
    }
}

/// Maps a reserved Wubi [`SyllableId`] back to its key byte.
#[must_use]
pub const fn id_to_code_key(id: SyllableId) -> Option<u8> {
    let off = id.0.wrapping_sub(WUBI_ID_BASE);
    if off < 25 {
        // `off < 25` guarantees the cast cannot truncate.
        #[allow(clippy::cast_possible_truncation)]
        let delta = off as u8;
        Some(b'a' + delta)
    } else {
        None
    }
}

/// Whether `id` belongs to the reserved Wubi key range.
#[must_use]
pub const fn is_wubi_id(id: SyllableId) -> bool {
    id.0 >= WUBI_ID_BASE && id.0 < WUBI_ID_LIMIT
}

/// Normalises a raw ASCII code: trims, lowercases, and validates it as a Wubi code.
///
/// Returns `None` on empty input, keys outside `a..=y`, or codes longer than [`MAX_CODE_LEN`].
/// Use [`encode_code`] when you need the [`SyllableId`] form.
#[must_use]
pub fn normalize_code(raw: &str) -> Option<String> {
    let raw = raw.trim();
    encode_code(raw).ok().map(|_| raw.to_ascii_lowercase())
}

/// Encodes an ASCII Wubi code (case-insensitive) into reserved [`SyllableId`] labels.
///
/// # Errors
///
/// Returns [`WubiCodeError`] when the code is empty, contains a non-`a..=y` key, or is longer
/// than [`MAX_CODE_LEN`] keys. Keys are validated before length, so a non-ASCII or `z` key is
/// always reported as [`WubiCodeError::InvalidKey`].
pub fn encode_code(raw: &str) -> Result<SmallVec<[SyllableId; MAX_CODE_LEN]>, WubiCodeError> {
    if raw.is_empty() {
        return Err(WubiCodeError::Empty);
    }
    let mut out: SmallVec<[SyllableId; MAX_CODE_LEN]> = SmallVec::new();
    for ch in raw.chars() {
        let id = u8::try_from(ch)
            .ok()
            .and_then(|b| code_key_to_id(b.to_ascii_lowercase()))
            .ok_or(WubiCodeError::InvalidKey(ch))?;
        if out.len() == MAX_CODE_LEN {
            return Err(WubiCodeError::TooLong);
        }
        out.push(id);
    }
    Ok(out)
}

/// Code lengths that should be probed in the lexicon at `start` for a buffer of `n` bytes.
///
/// Policy:
/// * While the whole remaining query still fits in one code (`n - start <= 4`), every length is a
///   legitimate interpretation (`j`, `ji`, `khk`, `khlg`) and must be offered.
/// * Mid-sentence (`n - start > 4`) only a *complete* four-key code is an unambiguous word
///   boundary. Shorter prefixes are ambiguous (`kh` can be `中` or the start of `khk`), so we do
///   not generate them — this is what keeps Wubi fan-out at `<= 4` edges per position instead of
///   the exponential blow-up a Pinyin-style syllable stack would produce.
#[must_use]
pub fn probe_lengths(start: usize, n: usize) -> SmallVec<[usize; MAX_CODE_LEN]> {
    let mut out = SmallVec::new();
    if start >= n {
        return out;
    }
    let remaining = n - start;
    if remaining <= MAX_CODE_LEN {
        for len in 1..=remaining {
            out.push(len);
        }
    } else {
        out.push(MAX_CODE_LEN);
    }
    out
}

/// Whether `ch` is one of the 6,763 GB2312 level-1 + level-2 hanzi (simplified everyday set).
///
/// Backed by a 2.6 KB bitmap over U+4E00..=U+9FFF generated by `tools/gen_wubi_common_hanzi.py`.
/// Anything outside that block (extension planes, compatibility ideographs, ASCII) is `false`.
#[must_use]
pub const fn is_common_hanzi(ch: char) -> bool {
    let cp = ch as u32;
    if cp < common_hanzi::COMMON_HANZI_BASE || cp > common_hanzi::COMMON_HANZI_LAST {
        return false;
    }
    let off = (cp - common_hanzi::COMMON_HANZI_BASE) as usize;
    (common_hanzi::COMMON_HANZI_BITS[off / 64] >> (off % 64)) & 1 == 1
}

/// Whether `text` is non-empty and every character is [`is_common_hanzi`].
///
/// A phrase counts as common only when *all* of its characters are (`有情` yes, `盅一` yes,
/// `䟧` no).
#[must_use]
pub fn is_common_text(text: &str) -> bool {
    !text.is_empty() && text.chars().all(is_common_hanzi)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn key_ids_round_trip_and_stay_disjoint_from_pinyin() {
        for (i, byte) in (b'a'..=b'y').enumerate() {
            let id = code_key_to_id(byte).expect("code key");
            assert_eq!(id.0, WUBI_ID_BASE + u16::try_from(i).unwrap());
            assert!(is_wubi_id(id));
            assert_eq!(id_to_code_key(id), Some(byte));
        }
        assert_eq!(code_key_to_id(b'z'), None);
        assert_eq!(code_key_to_id(b'A'), None);
        assert_eq!(id_to_code_key(SyllableId(0)), None);
        assert_eq!(id_to_code_key(SyllableId(WUBI_ID_BASE - 1)), None);
        assert_eq!(id_to_code_key(SyllableId(WUBI_ID_LIMIT)), None);
        assert!(!is_wubi_id(SyllableId(420)));
        assert_eq!(WUBI_ID_LIMIT, WUBI_ID_BASE + 25);
    }

    #[test]
    fn normalize_code_accepts_short_codes_and_uppercase() {
        assert_eq!(normalize_code("J").as_deref(), Some("j"));
        assert_eq!(normalize_code(" KH ").as_deref(), Some("kh"));
        assert_eq!(normalize_code("KHLG").as_deref(), Some("khlg"));
        assert_eq!(normalize_code(""), None);
        assert_eq!(normalize_code("khlgw"), None);
        assert_eq!(normalize_code("kh2"), None);
        assert_eq!(normalize_code("zh"), None);
        assert_eq!(normalize_code("kh'"), None);
    }

    #[test]
    fn encode_code_produces_reserved_ids() {
        let ids = encode_code("khk").expect("valid");
        assert_eq!(ids.len(), 3);
        assert_eq!(
            ids.as_slice(),
            &[
                code_key_to_id(b'k').unwrap(),
                code_key_to_id(b'h').unwrap(),
                code_key_to_id(b'k').unwrap()
            ]
        );
        assert_eq!(encode_code(""), Err(WubiCodeError::Empty));
        assert_eq!(encode_code("khlgx"), Err(WubiCodeError::TooLong));
        assert_eq!(encode_code("zk"), Err(WubiCodeError::InvalidKey('z')));
        assert_eq!(encode_code("KH").ok(), encode_code("kh").ok());
        // Keys are validated before length: a multibyte overflow is an invalid key, not `TooLong`.
        assert_eq!(encode_code("中国"), Err(WubiCodeError::InvalidKey('中')));
        assert_eq!(encode_code("khlgz"), Err(WubiCodeError::InvalidKey('z')));
    }

    #[test]
    fn probe_lengths_prefers_full_query_then_four_key_words() {
        // Whole-query short codes.
        assert_eq!(probe_lengths(0, 1).as_slice(), &[1]);
        assert_eq!(probe_lengths(0, 2).as_slice(), &[1, 2]);
        assert_eq!(probe_lengths(0, 3).as_slice(), &[1, 2, 3]);
        assert_eq!(probe_lengths(0, 4).as_slice(), &[1, 2, 3, 4]);
        // Mid-sentence with more than one code remaining: only complete four-key words.
        assert_eq!(probe_lengths(0, 5).as_slice(), &[4]);
        assert_eq!(probe_lengths(0, 8).as_slice(), &[4]);
        // Trailing tail after a completed word is a fresh short code.
        assert_eq!(probe_lengths(4, 8).as_slice(), &[1, 2, 3, 4]);
        assert_eq!(probe_lengths(4, 6).as_slice(), &[1, 2]);
        assert!(probe_lengths(4, 4).is_empty());
    }

    #[test]
    fn common_hanzi_bitmap_matches_gb2312() {
        let set_bits: u32 = common_hanzi::COMMON_HANZI_BITS
            .iter()
            .map(|w| w.count_ones())
            .sum();
        assert_eq!(set_bits, common_hanzi::COMMON_HANZI_COUNT);
        assert_eq!(set_bits, 6763);
        // Level 1, level 2, and the first/last code points of the set.
        for ch in ['啊', '晚', '晃', '工', '齄', '亍', '座', '有', '情'] {
            assert!(is_common_hanzi(ch), "{ch} should be common");
        }
        // Rare / variant / traditional / out-of-block characters.
        for ch in ['䟧', '𦏼', '詎', '歫', '齰', '國', 'a', '1', '　'] {
            assert!(!is_common_hanzi(ch), "{ch} should not be common");
        }
        assert!(is_common_text("有情"));
        assert!(is_common_text("盅一"));
        assert!(!is_common_text("中國"));
        assert!(!is_common_text(""));
    }
}

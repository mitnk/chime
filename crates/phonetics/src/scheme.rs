//! Runtime-selectable input scheme (Pinyin variants + Wubi shape input).
//!
//! [`InputScheme`] is the *user-facing* scheme stored in `config.toml` and passed through the
//! decoder's `DecodeContext`. It is deliberately decoupled from [`ShuangpinScheme`]: shape-based
//! schemes reuse the Pinyin machinery only for their optional Pinyin fallback.
//!
//! Gate Pinyin-specific behaviour with the explicit predicates, never by comparing a derived
//! `ShuangpinScheme` against `Full` (pure Wubi has no Pinyin scheme at all):
//!
//! | predicate | `full` | shuangpin | `wubi86` | `wubi-pinyin` |
//! |---|---|---|---|---|
//! | [`InputScheme::pinyin`] | `Some(Full)` | `Some(sp)` | `None` | `Some(Full)` |
//! | [`InputScheme::uses_full_pinyin`] | ✓ | | | ✓ |
//! | [`InputScheme::shuangpin`] | | `Some(sp)` | | |
//! | [`InputScheme::is_wubi`] | | | ✓ | ✓ |

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::shuangpin::ShuangpinScheme;

/// Supported keyboard input schemes (Pinyin variants + Wubi shape input).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum InputScheme {
    /// Standard Full Pinyin (`shuang` = 6 keys).
    #[default]
    #[serde(rename = "full")]
    Full,
    /// Xiaohe Shuangpin (小鹤双拼).
    #[serde(rename = "xiaohe")]
    Xiaohe,
    /// Ziranma Shuangpin (自然码).
    #[serde(rename = "ziranma")]
    Ziranma,
    /// Microsoft Shuangpin (微软双拼).
    #[serde(rename = "microsoft")]
    Microsoft,
    /// Pure Wubi 86 shape input (`j` -> `是`, `khk` -> `中`). No Pinyin track.
    #[serde(rename = "wubi86", alias = "wb86", alias = "wubi")]
    Wubi86,
    /// Wubi 86 primary with a Full-Pinyin fallback track (`ji` -> `晃` + `及`).
    #[serde(rename = "wubi-pinyin", alias = "wubi_pinyin", alias = "hybrid")]
    WubiPinyin,
}

impl InputScheme {
    /// Canonical config / CLI name (matches the serde representation).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Xiaohe => "xiaohe",
            Self::Ziranma => "ziranma",
            Self::Microsoft => "microsoft",
            Self::Wubi86 => "wubi86",
            Self::WubiPinyin => "wubi-pinyin",
        }
    }

    /// The Pinyin scheme backing this input mode, or `None` for pure shape input.
    ///
    /// `WubiPinyin` runs the Full-Pinyin edge generator as its fallback track, which is why it
    /// returns [`ShuangpinScheme::Full`].
    #[must_use]
    pub const fn pinyin(self) -> Option<ShuangpinScheme> {
        match self {
            Self::Full | Self::WubiPinyin => Some(ShuangpinScheme::Full),
            Self::Xiaohe => Some(ShuangpinScheme::Xiaohe),
            Self::Ziranma => Some(ShuangpinScheme::Ziranma),
            Self::Microsoft => Some(ShuangpinScheme::Microsoft),
            Self::Wubi86 => None,
        }
    }

    /// Whether this mode runs the Full-Pinyin track (`full`, and `wubi-pinyin`'s fallback).
    #[must_use]
    pub const fn uses_full_pinyin(self) -> bool {
        matches!(self.pinyin(), Some(ShuangpinScheme::Full))
    }

    /// The Shuangpin layout for double-pinyin modes; `None` for Full Pinyin and both Wubi modes.
    #[must_use]
    pub const fn shuangpin(self) -> Option<ShuangpinScheme> {
        match self.pinyin() {
            Some(ShuangpinScheme::Full) | None => None,
            sp => sp,
        }
    }

    /// [`Self::pinyin`], substituting [`ShuangpinScheme::Full`] for pure Wubi.
    ///
    /// Only for APIs that need a concrete `ShuangpinScheme` value *after* the caller has already
    /// excluded Wubi (e.g. Route-A requests). Never use it to decide whether Pinyin behaviour
    /// applies: that would silently treat pure Wubi as Full Pinyin.
    #[must_use]
    pub const fn pinyin_or_full(self) -> ShuangpinScheme {
        match self.pinyin() {
            Some(scheme) => scheme,
            None => ShuangpinScheme::Full,
        }
    }

    /// Whether this mode consumes Wubi codes.
    #[must_use]
    pub const fn is_wubi(self) -> bool {
        matches!(self, Self::Wubi86 | Self::WubiPinyin)
    }

    /// Whether Wubi mode also runs the Pinyin fallback edge generator.
    #[must_use]
    pub const fn wubi_pinyin_fallback(self) -> bool {
        matches!(self, Self::WubiPinyin)
    }

    /// Whether this mode supports incremental (append-only) decode caching.
    ///
    /// Shuangpin is excluded because a new key can change the admissible pair alignment at the
    /// very start of the buffer.
    #[must_use]
    pub const fn supports_incremental_cache(self) -> bool {
        self.shuangpin().is_none()
    }
}

/// Error returned by [`InputScheme::from_str`] for an unknown scheme name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownInputScheme(pub String);

impl fmt::Display for UnknownInputScheme {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown input scheme `{}`", self.0)
    }
}

impl std::error::Error for UnknownInputScheme {}

impl FromStr for InputScheme {
    type Err = UnknownInputScheme;

    /// Accepts the canonical names plus the same aliases as the serde representation.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "full" => Ok(Self::Full),
            "xiaohe" => Ok(Self::Xiaohe),
            "ziranma" => Ok(Self::Ziranma),
            "microsoft" => Ok(Self::Microsoft),
            "wubi86" | "wb86" | "wubi" => Ok(Self::Wubi86),
            "wubi-pinyin" | "wubi_pinyin" | "hybrid" => Ok(Self::WubiPinyin),
            other => Err(UnknownInputScheme(other.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_names_are_stable_and_backward_compatible() {
        let parse = |s: &str| serde_json::from_str::<InputScheme>(&format!("\"{s}\"")).ok();
        assert_eq!(parse("full"), Some(InputScheme::Full));
        assert_eq!(parse("xiaohe"), Some(InputScheme::Xiaohe));
        assert_eq!(parse("wubi86"), Some(InputScheme::Wubi86));
        assert_eq!(parse("wb86"), Some(InputScheme::Wubi86));
        assert_eq!(parse("wubi-pinyin"), Some(InputScheme::WubiPinyin));
        assert_eq!(parse("hybrid"), Some(InputScheme::WubiPinyin));
        assert_eq!(
            serde_json::to_string(&InputScheme::WubiPinyin)
                .ok()
                .as_deref(),
            Some("\"wubi-pinyin\"")
        );
    }

    #[test]
    fn pinyin_component_matches_scheme_intent() {
        assert_eq!(InputScheme::Full.pinyin(), Some(ShuangpinScheme::Full));
        assert_eq!(
            InputScheme::Microsoft.pinyin(),
            Some(ShuangpinScheme::Microsoft)
        );
        assert_eq!(InputScheme::Wubi86.pinyin(), None);
        assert_eq!(
            InputScheme::WubiPinyin.pinyin(),
            Some(ShuangpinScheme::Full)
        );
        assert_eq!(InputScheme::Wubi86.pinyin_or_full(), ShuangpinScheme::Full);
        assert!(InputScheme::Wubi86.is_wubi());
        assert!(InputScheme::WubiPinyin.is_wubi());
        assert!(InputScheme::WubiPinyin.wubi_pinyin_fallback());
        assert!(!InputScheme::Wubi86.wubi_pinyin_fallback());
        assert!(!InputScheme::Xiaohe.supports_incremental_cache());
        assert!(InputScheme::WubiPinyin.supports_incremental_cache());
        assert!(InputScheme::Wubi86.supports_incremental_cache());
    }

    #[test]
    fn pinyin_predicates_never_treat_pure_wubi_as_full_pinyin() {
        assert!(InputScheme::Full.uses_full_pinyin());
        assert!(InputScheme::WubiPinyin.uses_full_pinyin());
        assert!(!InputScheme::Wubi86.uses_full_pinyin());
        assert!(!InputScheme::Xiaohe.uses_full_pinyin());

        assert_eq!(InputScheme::Full.shuangpin(), None);
        assert_eq!(InputScheme::Wubi86.shuangpin(), None);
        assert_eq!(InputScheme::WubiPinyin.shuangpin(), None);
        assert_eq!(
            InputScheme::Ziranma.shuangpin(),
            Some(ShuangpinScheme::Ziranma)
        );
    }

    #[test]
    fn from_str_and_as_str_agree_with_serde() {
        const ALL: [InputScheme; 6] = [
            InputScheme::Full,
            InputScheme::Xiaohe,
            InputScheme::Ziranma,
            InputScheme::Microsoft,
            InputScheme::Wubi86,
            InputScheme::WubiPinyin,
        ];
        let aliases = ["wb86", "wubi", "wubi_pinyin", "hybrid"];
        let names = ALL.iter().map(|s| s.as_str());
        for name in names.chain(aliases) {
            let via_serde = serde_json::from_str::<InputScheme>(&format!("\"{name}\"")).ok();
            assert_eq!(name.parse::<InputScheme>().ok(), via_serde, "{name}");
        }
        for scheme in ALL {
            assert_eq!(scheme.as_str().parse::<InputScheme>(), Ok(scheme));
            assert_eq!(
                serde_json::to_string(&scheme).ok(),
                Some(format!("\"{}\"", scheme.as_str()))
            );
        }
        assert!("cangjie".parse::<InputScheme>().is_err());
    }
}

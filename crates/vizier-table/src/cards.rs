#![forbid(unsafe_code)]
#![forbid(clippy::wildcard_enum_match_arm)]

//! Normalized card-name index over Vizier's [`CardPack`].
//!
//! Supports exact Oracle-ID lookup, exact canonical name lookup, ASCII
//! diacritic-folded case-insensitive lookup (e.g. `Lorien Revealed` ->
//! `Lórien Revealed`, `Troll of Khazad-dum` -> `Troll of Khazad-dûm`), and
//! front-face fallback for multi-face cards (e.g. `The Modern Age` ->
//! `The Modern Age // Vector Glider`, `Sagu Wildling` ->
//! `Sagu Wildling // Roost Seek`).

use std::collections::BTreeMap;

use magic_table_proto::CardRef;
use vizier_core::CardDefId;
use vizier_magic::CardPack;

/// Folds common Latin diacritics, smart quotes/dashes, and whitespace to an
/// ASCII lowercase comparison key.
#[must_use]
pub fn normalize_card_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;
    for ch in raw.chars() {
        let folded: &str = match ch {
            'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'Ā' | 'ā'
            | 'Ă' | 'ă' | 'Ą' | 'ą' => "a",
            'Æ' | 'æ' => "ae",
            'Ç' | 'ç' | 'Ć' | 'ć' | 'Č' | 'č' => "c",
            'Ð' | 'ð' | 'Ď' | 'ď' | 'Đ' | 'đ' => "d",
            'È' | 'É' | 'Ê' | 'Ë' | 'è' | 'é' | 'ê' | 'ë' | 'Ē' | 'ē' | 'Ĕ' | 'ĕ' | 'Ė' | 'ė'
            | 'Ę' | 'ę' | 'Ě' | 'ě' => "e",
            'Ì' | 'Í' | 'Î' | 'Ï' | 'ì' | 'í' | 'î' | 'ï' | 'Ī' | 'ī' | 'Į' | 'į' => "i",
            'Ł' | 'ł' => "l",
            'Ñ' | 'ñ' | 'Ń' | 'ń' | 'Ň' | 'ň' => "n",
            'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'Ō' | 'ō'
            | 'Ő' | 'ő' => "o",
            'Œ' | 'œ' => "oe",
            'Ř' | 'ř' => "r",
            'Ś' | 'ś' | 'Š' | 'š' | 'Ş' | 'ş' => "s",
            'ß' => "ss",
            'Ť' | 'ť' | 'Ţ' | 'ţ' | 'Þ' | 'þ' => "t",
            'Ù' | 'Ú' | 'Û' | 'Ü' | 'ù' | 'ú' | 'û' | 'ü' | 'Ū' | 'ū' | 'Ů' | 'ů' | 'Ű' | 'ű' => {
                "u"
            }
            'Ý' | 'ý' | 'ÿ' | 'Ÿ' => "y",
            'Ź' | 'ź' | 'Ż' | 'ż' | 'Ž' | 'ž' => "z",
            '\u{2018}' | '\u{2019}' | '\u{2032}' | '`' => "'",
            '\u{201C}' | '\u{201D}' => "\"",
            '\u{2013}' | '\u{2014}' | '\u{2212}' => "-",
            c if c.is_whitespace() => {
                if !prev_space {
                    out.push(' ');
                    prev_space = true;
                }
                continue;
            }
            c => {
                for lower in c.to_lowercase() {
                    out.push(lower);
                }
                prev_space = false;
                continue;
            }
        };
        out.push_str(folded);
        prev_space = false;
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

fn front_face(raw: &str) -> Option<&str> {
    raw.split_once(" // ")
        .or_else(|| raw.split_once(" / "))
        .map(|(front, _)| front.trim())
        .filter(|s| !s.is_empty())
}

/// Secondary normalized-name index over a loaded [`CardPack`].
#[derive(Clone, Debug, Default)]
pub struct VizierCardIndex {
    by_norm_full: BTreeMap<String, CardDefId>,
    by_norm_front: BTreeMap<String, CardDefId>,
}

impl VizierCardIndex {
    /// Builds a normalized lookup index for all physical cards in `pack`.
    #[must_use]
    pub fn from_pack(pack: &CardPack) -> Self {
        let mut by_norm_full = BTreeMap::new();
        let mut by_norm_front = BTreeMap::new();
        for card in pack.catalog().cards.iter() {
            let Some(canonical) = pack.name_for_definition(card.id) else {
                continue;
            };
            // Only index physical cards accepted by `CardPack::id_for_name`.
            if pack.id_for_name(canonical) != Some(card.id) {
                continue;
            }
            let norm_full = normalize_card_name(canonical);
            if !norm_full.is_empty() {
                by_norm_full.entry(norm_full).or_insert(card.id);
            }
            if let Some(front) = front_face(canonical) {
                let norm_front = normalize_card_name(front);
                if !norm_front.is_empty() {
                    by_norm_front.entry(norm_front).or_insert(card.id);
                }
            }
        }
        Self {
            by_norm_full,
            by_norm_front,
        }
    }

    /// Resolves a `magic-table` [`CardRef`] against `pack`, falling back to
    /// diacritic-folded full-name and front-face lookup.
    #[must_use]
    pub fn resolve(&self, pack: &CardPack, card: &CardRef) -> Option<CardDefId> {
        if let Some(oid) = &card.oracle_id
            && let Some(def) = pack.id_for_oracle(oid)
        {
            return Some(def);
        }
        if let Some(def) = pack.id_for_name(&card.full_name) {
            return Some(def);
        }
        if let Some(def) = pack.id_for_name(&card.face_name) {
            return Some(def);
        }
        for raw in [&card.full_name, &card.face_name] {
            let key = normalize_card_name(raw);
            if let Some(&def) = self.by_norm_full.get(&key) {
                return Some(def);
            }
            if let Some(&def) = self.by_norm_front.get(&key) {
                return Some(def);
            }
            if let Some(front) = front_face(raw) {
                let front_key = normalize_card_name(front);
                if let Some(&def) = self.by_norm_full.get(&front_key) {
                    return Some(def);
                }
                if let Some(&def) = self.by_norm_front.get(&front_key) {
                    return Some(def);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_card_name;

    #[test]
    fn folds_diacritics_and_punctuation() {
        assert_eq!(normalize_card_name("Lórien Revealed"), "lorien revealed");
        assert_eq!(
            normalize_card_name("Troll of Khazad-dûm"),
            "troll of khazad-dum"
        );
        assert_eq!(
            normalize_card_name("Hunter\u{2019}s Blowgun"),
            "hunter's blowgun"
        );
    }
}

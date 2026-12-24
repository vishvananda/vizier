//! The keyword families that a gain of another object's keywords lists:
//! "the same is true for first strike, ... protection" (rule 702.1). A family
//! of one keyword takes the bit of its runtime tag.

use crate::GrantedKeyword;

/// Landwalk of any land type (rule 702.14).
pub const LANDWALK: i64 = 1 << 61;
/// Protection from any quality (rule 702.16).
pub const PROTECTION: i64 = 1 << 62;
/// Protection from a color, and from no other quality.
pub const PROTECTION_FROM_COLOR: i64 = 1 << 60;

/// The family of one keyword.
#[must_use]
pub const fn of(keyword: GrantedKeyword) -> i64 {
    1 << keyword.runtime_tag()
}

/// The keywords of the families of `mask`. Hexproof from a quality is a
/// keyword of its own (rule 702.11d), in the family of hexproof.
pub fn members(mask: i64) -> impl Iterator<Item = GrantedKeyword> {
    let hexproof = mask & of(GrantedKeyword::Hexproof) != 0;
    let landwalk = mask & LANDWALK != 0;
    (1..=GrantedKeyword::LAST_TAG)
        .filter_map(GrantedKeyword::from_runtime_tag)
        .filter(move |keyword| {
            mask & of(*keyword) != 0
                || hexproof && matches!(keyword, GrantedKeyword::HexproofFrom(_))
                || landwalk
                    && matches!(
                        keyword,
                        GrantedKeyword::Forestwalk
                            | GrantedKeyword::Islandwalk
                            | GrantedKeyword::Plainswalk
                            | GrantedKeyword::Mountainwalk
                            | GrantedKeyword::Swampwalk
                    )
        })
}

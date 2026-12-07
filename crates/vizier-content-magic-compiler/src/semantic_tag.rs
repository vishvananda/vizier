//! Domain ownership for compiler effect discriminators.

#[cfg(test)]
use crate::native::NativeDomain;

#[cfg(test)]
pub(super) const LAST_LEGACY_TAG: u16 = 110;

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SemanticTagDescriptor {
    pub tag: u16,
    pub external_id: &'static str,
    pub domain: NativeDomain,
    pub legacy: bool,
}

#[cfg(test)]
#[derive(Debug, Clone, Copy)]
struct SemanticTagRegistry {
    domain: NativeDomain,
    descriptors: &'static [SemanticTagDescriptor],
}

macro_rules! semantic_tags {
    (
        $domain:expr;
        legacy { $($legacy_name:ident = $legacy_tag:literal;)* }
        extensions { $($extension_name:ident = $extension_tag:literal;)* }
        $(extended { $($extended_name:ident = $extended_tag:literal;)* })?
        $(wide_extensions { $($wide_extension_name:ident = $wide_extension_tag:literal;)* })?
    ) => {
        $(#[allow(dead_code, reason = "retired stable tags remain reserved tombstones")]
        pub(crate) const $legacy_name: u8 = $legacy_tag;)*
        $(pub(crate) const $extension_name: u8 = $extension_tag;)*
        $($(pub(crate) const $extended_name: u16 = $extended_tag;)*)?
        $($(pub(crate) const $wide_extension_name: u16 = $wide_extension_tag;)*)?

        #[cfg(test)]
        pub(super) const DESCRIPTORS: &[super::SemanticTagDescriptor] = &[
            $(super::SemanticTagDescriptor {
                tag: $legacy_name as u16,
                external_id: stringify!($legacy_name),
                domain: $domain,
                legacy: true,
            },)*
            $(super::SemanticTagDescriptor {
                tag: $extension_name as u16,
                external_id: stringify!($extension_name),
                domain: $domain,
                legacy: false,
            },)*
            $($(super::SemanticTagDescriptor {
                tag: $extended_name,
                external_id: stringify!($extended_name),
                domain: $domain,
                legacy: false,
            },)*)?
            $($(super::SemanticTagDescriptor {
                tag: $wide_extension_name,
                external_id: stringify!($wide_extension_name),
                domain: $domain,
                legacy: false,
            },)*)?
        ];
    };
}

/// Encodes post-byte-range semantic tags without changing established hashes.
///
/// Tag zero is reserved as the extension escape and is not a valid semantic
/// effect discriminator. The fixed-width suffix keeps future extension tags
/// distinct from every one-byte tag.
pub(super) fn hash_extended_tag(hash: &mut vizier_core::CanonicalHasher, tag: u16) {
    debug_assert!(tag > u16::from(u8::MAX));
    hash.tag(0);
    hash.u32(u32::from(tag));
}

pub(super) mod combat;
pub(super) mod continuous;
pub(super) mod damage;
pub(super) mod mana;
pub(super) mod objects;
pub(super) mod players;
pub(super) mod procedures;
pub(super) mod text;
pub(super) mod turns;

#[cfg(test)]
const REGISTRIES: &[SemanticTagRegistry] = &[
    SemanticTagRegistry {
        domain: NativeDomain::Combat,
        descriptors: combat::DESCRIPTORS,
    },
    SemanticTagRegistry {
        domain: NativeDomain::Continuous,
        descriptors: continuous::DESCRIPTORS,
    },
    SemanticTagRegistry {
        domain: NativeDomain::Damage,
        descriptors: damage::DESCRIPTORS,
    },
    SemanticTagRegistry {
        domain: NativeDomain::Mana,
        descriptors: mana::DESCRIPTORS,
    },
    SemanticTagRegistry {
        domain: NativeDomain::Objects,
        descriptors: objects::DESCRIPTORS,
    },
    SemanticTagRegistry {
        domain: NativeDomain::Players,
        descriptors: players::DESCRIPTORS,
    },
    SemanticTagRegistry {
        domain: NativeDomain::Procedures,
        descriptors: procedures::DESCRIPTORS,
    },
    SemanticTagRegistry {
        domain: NativeDomain::Text,
        descriptors: text::DESCRIPTORS,
    },
    SemanticTagRegistry {
        domain: NativeDomain::Turns,
        descriptors: turns::DESCRIPTORS,
    },
];

#[cfg(test)]
fn descriptors() -> impl Iterator<Item = &'static SemanticTagDescriptor> {
    REGISTRIES
        .iter()
        .flat_map(|registry| registry.descriptors.iter())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn domain_semantic_tags_are_unique_and_extensions_follow_the_legacy_range() {
        assert_eq!(
            continuous::EFFECT_STATIC_CANT_BLOCK_ATTACKER_COLOR_POWER_AT_LEAST,
            172
        );
        let descriptors: Vec<_> = descriptors().collect();
        let tags: BTreeSet<_> = descriptors.iter().map(|value| value.tag).collect();
        let names: BTreeSet<_> = descriptors.iter().map(|value| value.external_id).collect();

        assert_eq!(tags.len(), descriptors.len());
        assert_eq!(names.len(), descriptors.len());
        assert!(REGISTRIES.iter().all(|registry| {
            registry
                .descriptors
                .iter()
                .all(|descriptor| descriptor.domain == registry.domain)
        }));
        assert!(
            descriptors
                .iter()
                .filter(|descriptor| !descriptor.legacy)
                .all(|descriptor| descriptor.tag > LAST_LEGACY_TAG)
        );
    }
}

use std::collections::BTreeSet;

use super::tests::effect_hash;
use crate::{
    EffectPlayer, EffectRecipient, EffectSpec, ResolutionObjectOwnerSpec, StoredIntegerTiming,
};

#[test]
fn shared_choice_and_region_hashes_distinguish_operands() {
    use EffectRecipient::{Source, Target};
    use StoredIntegerTiming::{Entry, Resolution};

    let choices = [
        (Resolution, Source, 0, 0, 7, false),
        (Entry, Source, 0, 0, 7, false),
        (Resolution, Target, 0, 0, 7, false),
        (Resolution, Source, 17, 0, 7, false),
        (Resolution, Source, 0, -5, 7, false),
        (Resolution, Source, 0, 0, 12, false),
        (Resolution, Source, 0, 0, 7, true),
    ];
    let mut effects = choices
        .into_iter()
        .map(|(timing, recipient, slot, minimum, maximum, optional)| {
            EffectSpec::Primitive(crate::EffectPrimitive::ChooseStoredInteger {
                timing,
                recipient,
                slot,
                minimum,
                maximum,
                optional,
            })
        })
        .collect::<Vec<_>>();
    for player in [
        EffectPlayer::SourceOwner,
        EffectPlayer::AbilityController,
        EffectPlayer::Target,
        EffectPlayer::OpponentOfAbilityController,
    ] {
        effects.push(EffectSpec::Primitive(
            crate::EffectPrimitive::ShuffleRegion {
                region: crate::MagicLibraryRegion { player },
            },
        ));
    }
    for object_index in [0, 17] {
        for owner in [
            ResolutionObjectOwnerSpec::AbilityController,
            ResolutionObjectOwnerSpec::ResolutionObjectOwner(2),
        ] {
            for required_region in [None, Some(vizier_rules::RegionKind::Exile)] {
                effects.push(EffectSpec::Primitive(
                    crate::EffectPrimitive::ChangeResolutionObjectOwner {
                        object: object_index,
                        owner,
                        required_region,
                    },
                ));
            }
        }
    }
    let hashes: BTreeSet<_> = effects.iter().map(effect_hash).collect();
    assert_eq!(hashes.len(), effects.len());
}

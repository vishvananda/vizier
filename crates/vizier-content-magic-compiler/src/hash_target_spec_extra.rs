use vizier_core::CanonicalHasher;

use crate::TargetSpecPredicate;

pub(super) fn hash(hash: &mut CanonicalHasher, predicate: &TargetSpecPredicate) -> bool {
    match predicate {
        TargetSpecPredicate::NonCommanderCreature => {
            hash.tag(85);
            true
        }
        TargetSpecPredicate::SourceControllerZoneCardTypes { zone, card_types } => {
            hash.tag(255);
            hash.u32(0x7a63_7479);
            super::hash_option_ability_zone(hash, Some(*zone));
            super::hash_strings(hash, card_types);
            true
        }
        TargetSpecPredicate::FaceDownCreature => {
            hash.tag(83);
            true
        }
        TargetSpecPredicate::Historic => {
            hash.tag(255);
            hash.u32(70195);
            true
        }
        TargetSpecPredicate::ObjectNumericComparison(comparison) => {
            super::hash_numeric_comparison(hash, comparison);
            true
        }
        TargetSpecPredicate::TeamworkConditionalManaValue { types, maximum } => {
            hash.tag(255);
            hash.u32(70194);
            super::hash_permanent_types(hash, types);
            hash.i64(*maximum);
            true
        }
        TargetSpecPredicate::PermanentTypesOrSubtypes {
            card_types,
            subtypes,
        } => {
            hash.tag(68);
            super::hash_permanent_types(hash, card_types);
            super::hash_len(hash, subtypes.len());
            for subtype in subtypes {
                hash.bytes(subtype.as_bytes());
            }
            true
        }
        TargetSpecPredicate::SpellTargetingSourceControllerPermanent {
            card_types,
            subtypes,
        } => {
            hash.tag(61);
            super::hash_strings(hash, card_types);
            super::hash_strings(hash, subtypes);
            true
        }
        TargetSpecPredicate::PermanentTypesMatchingTarget {
            target_group,
            matching_types,
        } => {
            hash.tag(62);
            hash.u32(u32::from(*target_group));
            super::hash_permanent_types(hash, matching_types);
            true
        }
        TargetSpecPredicate::CreatureWithoutSharedTypesWithTarget { target_group } => {
            hash.tag(69);
            hash.u32(u32::from(*target_group));
            true
        }
        TargetSpecPredicate::PermanentOtherThanTarget { target_group } => {
            hash.tag(91);
            hash.u32(u32::from(*target_group));
            true
        }
        TargetSpecPredicate::PermanentTypesOtherThanTarget {
            target_group,
            card_types,
        } => {
            hash.tag(92);
            hash.u32(u32::from(*target_group));
            super::hash_permanent_types(hash, card_types);
            true
        }
        TargetSpecPredicate::UntappedCreatureControlledBy(controller) => {
            hash.tag(63);
            hash.tag(super::controller_relation_tag(*controller));
            true
        }
        TargetSpecPredicate::PermanentNotEnchanted => {
            hash.tag(64);
            true
        }
        TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(types) => {
            hash.tag(73);
            super::hash_permanent_types(hash, types);
            true
        }
        TargetSpecPredicate::SnowLand => {
            hash.tag(65);
            true
        }
        TargetSpecPredicate::ActivatedOrTriggeredAbility => {
            hash.bytes(b"activated-or-triggered-ability-v1");
            true
        }
        TargetSpecPredicate::StackObject {
            kinds,
            spell_types,
            sole,
            controller,
            source_types,
            matching,
        } => {
            hash.bytes(b"stack-object-v1");
            hash.tag(kinds.bits());
            hash.u32(u32::try_from(spell_types.len()).unwrap_or(u32::MAX));
            for card_type in spell_types {
                hash.bytes(card_type.as_bytes());
            }
            hash.tag(sole.map_or(0, vizier_content_magic::SoleTarget::tag));
            hash.tag(controller.map_or(0, vizier_content_magic::StackController::tag));
            hash.u32(u32::try_from(source_types.len()).unwrap_or(u32::MAX));
            for card_type in source_types {
                hash.bytes(card_type.as_bytes());
            }
            if let Some(matching) = matching {
                hash.bytes(b"stack-object-matching-v1");
                vizier_rules::program_hash::hash_predicate(hash, &matching.predicate);
                super::hash_inputs(hash, &matching.inputs);
            }
            true
        }
        TargetSpecPredicate::SourceControllerLibraryCardWithSourceManaValue => {
            hash.tag(84);
            true
        }
        TargetSpecPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue => {
            hash.tag(108);
            true
        }
        TargetSpecPredicate::CapturedDamageRecipientCreature => {
            hash.tag(86);
            true
        }
        TargetSpecPredicate::SpellCardTypesControlledBySourceController(card_types) => {
            super::controlled_spell::hash(hash, card_types);
            true
        }
        _ => false,
    }
}

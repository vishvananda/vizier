use super::{CanonicalHasher, special};

pub(super) fn hash(
    hash: &mut CanonicalHasher,
    condition: Option<&crate::TriggerObservationCondition>,
) {
    let Some(condition) = condition else {
        return;
    };
    hash.tag(crate::semantic_tag::objects::TRIGGER_OBSERVATION_CONDITION);
    match condition {
        crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(name) => {
            hash.tag(196);
            hash.bytes(name.as_bytes());
        }
        crate::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(threshold) => {
            hash.tag(20);
            hash.i64(*threshold);
        }
        crate::TriggerObservationCondition::SpellCastOutsideHand => hash.tag(21),
        crate::TriggerObservationCondition::OnlyOnceEachTurn => hash.tag(22),
        crate::TriggerObservationCondition::OnceEachTurn(observation) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::TRIGGER_ONCE_EACH_TURN,
            );
            self::hash(hash, observation.as_deref());
        }
        crate::TriggerObservationCondition::HauntedCreatureDies => hash.tag(193),
        crate::TriggerObservationCondition::PermanentSet(condition) => {
            special::hash_effect_condition(hash, condition);
        }
        crate::TriggerObservationCondition::FromSourceControllersZone => hash.tag(192),
        crate::TriggerObservationCondition::ToSourceControllersZone => hash.tag(194),
        crate::TriggerObservationCondition::SpellManaValueParity { odd } => {
            hash.tag(16);
            hash.bool(*odd);
        }
        crate::TriggerObservationCondition::SpellManaValueAtMost(maximum) => {
            hash.tag(195);
            hash.u32(*maximum);
        }
        crate::TriggerObservationCondition::SpellCardProperty(property) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::TRIGGER_SPELL_CARD_PROPERTY,
            );
            hash.i64(property.runtime_tag());
        }
        crate::TriggerObservationCondition::SourceSaddled => hash.tag(3),
        crate::TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(threshold) => {
            hash.tag(15);
            hash.i64(*threshold);
        }
        crate::TriggerObservationCondition::SourceHasKeyword(keyword) => {
            hash.tag(4);
            hash.i64(keyword.runtime_tag());
        }
        crate::TriggerObservationCondition::FriendlyTargetOrdinal(ordinal) => {
            hash.tag(19);
            hash.u32(*ordinal);
        }
        crate::TriggerObservationCondition::DrawOrdinal(ordinal) => {
            hash.tag(17);
            hash.u32(*ordinal);
        }
        crate::TriggerObservationCondition::SpellTargetsPermanentTypes(types) => {
            hash.tag(18);
            crate::hash::program::hash_permanent_types(hash, types);
        }
        crate::TriggerObservationCondition::QualifiedSpellCastOrdinal { qualifier, ordinal } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::TRIGGER_QUALIFIED_SPELL_ORDINAL,
            );
            hash.tag(qualifier.tag());
            hash.u32(*ordinal);
        }
        crate::TriggerObservationCondition::SpellCastOrdinal(ordinal) => {
            hash.tag(2);
            hash.u32(*ordinal);
        }
    }
}

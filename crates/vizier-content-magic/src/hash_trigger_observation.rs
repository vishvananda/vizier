use vizier_core::CanonicalHasher;

pub(super) fn hash(
    hash: &mut CanonicalHasher,
    condition: Option<&crate::TriggerObservationCondition>,
) {
    match condition {
        Some(crate::TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(threshold)) => {
            hash.tag(20);
            hash.i64(*threshold);
        }
        Some(crate::TriggerObservationCondition::PermanentSet(condition)) => {
            super::permanent_condition::hash(hash, Some(condition));
        }
        Some(crate::TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(
            threshold,
        )) => {
            hash.tag(15);
            hash.i64(*threshold);
        }
        Some(crate::TriggerObservationCondition::FriendlyTargetOrdinal(ordinal)) => {
            hash.tag(19);
            hash.u32(*ordinal);
        }
        Some(crate::TriggerObservationCondition::DrawOrdinal(ordinal)) => {
            hash.tag(17);
            hash.u32(*ordinal);
        }
        Some(crate::TriggerObservationCondition::SpellTargetsPermanentTypes(types)) => {
            hash.tag(18);
            super::hash_dense_ids(hash, types);
        }
        Some(crate::TriggerObservationCondition::QualifiedSpellCastOrdinal {
            qualifier,
            ordinal,
        }) => {
            hash.tag(197);
            hash.tag(qualifier.tag());
            hash.u32(*ordinal);
        }
        Some(crate::TriggerObservationCondition::SpellCastOrdinal(ordinal)) => {
            hash.tag(2);
            hash.u32(*ordinal);
        }
        Some(crate::TriggerObservationCondition::HauntedCreatureDies) => hash.tag(193),
        Some(crate::TriggerObservationCondition::FromSourceControllersZone) => hash.tag(192),
        Some(crate::TriggerObservationCondition::ToSourceControllersZone) => hash.tag(194),
        Some(crate::TriggerObservationCondition::SpellManaValueParity { odd }) => {
            hash.tag(16);
            hash.bool(*odd);
        }
        Some(crate::TriggerObservationCondition::SpellCardProperty(property)) => {
            hash.tag(196);
            hash.i64(property.runtime_tag());
        }
        Some(crate::TriggerObservationCondition::SpellManaValueAtMost(maximum)) => {
            hash.tag(195);
            hash.u32(*maximum);
        }
        Some(crate::TriggerObservationCondition::SourceSaddled) => hash.tag(3),
        Some(crate::TriggerObservationCondition::SourceHasKeyword(keyword)) => {
            hash.tag(4);
            hash.u32(keyword.index());
        }
        Some(crate::TriggerObservationCondition::SpellCastOutsideHand) => hash.tag(21),
        Some(crate::TriggerObservationCondition::OnlyOnceEachTurn) => hash.tag(22),
        None => super::permanent_condition::hash(hash, None),
    }
}

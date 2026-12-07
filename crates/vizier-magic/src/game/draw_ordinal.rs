//! Draw trigger conditions observe committed per-player turn usage, never resolution state.
use vizier_content_magic::TriggerObservationCondition;

pub(super) fn matches(
    condition: Option<&TriggerObservationCondition>,
    observed: Option<i64>,
) -> bool {
    match condition {
        None => true,
        Some(TriggerObservationCondition::DrawOrdinal(ordinal)) => {
            *ordinal > 0 && observed == Some(i64::from(*ordinal))
        }
        Some(
            TriggerObservationCondition::HauntedCreatureDies
            | TriggerObservationCondition::FriendlyTargetOrdinal(_)
            | TriggerObservationCondition::FromSourceControllersZone
            | TriggerObservationCondition::ToSourceControllersZone
            | TriggerObservationCondition::SpellCastOutsideHand
            | TriggerObservationCondition::SpellManaValueParity { .. }
            | TriggerObservationCondition::SpellManaValueAtMost(_)
            | TriggerObservationCondition::SpellCardProperty(_)
            | TriggerObservationCondition::SpellCastOrdinal(_)
            | TriggerObservationCondition::QualifiedSpellCastOrdinal { .. }
            | TriggerObservationCondition::SpellTargetsPermanentTypes(_)
            | TriggerObservationCondition::PermanentSet(_)
            | TriggerObservationCondition::SourceSaddled
            | TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(_)
            | TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(_)
            | TriggerObservationCondition::SourceHasKeyword(_)
            | TriggerObservationCondition::OnlyOnceEachTurn,
        ) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(crate) fn second_draw_observes_only_its_ordinal_and_rejects_other_event_conditions() {
        let second = TriggerObservationCondition::DrawOrdinal(2);
        for observed in [None, Some(0), Some(1), Some(3), Some(i64::MAX)] {
            assert!(!matches(Some(&second), observed));
        }
        assert!(matches(Some(&second), Some(2)));
        assert!(!matches(
            Some(&TriggerObservationCondition::DrawOrdinal(0)),
            Some(0)
        ));
        assert!(!matches(
            Some(&TriggerObservationCondition::SpellCastOrdinal(2)),
            Some(2)
        ));
        assert!(matches(None, None));
    }
}

#[cfg(test)]
#[path = "draw_ordinal_tests.rs"]
mod runtime_tests;

#[cfg(test)]
pub(crate) fn assert_foundation() {
    tests::second_draw_observes_only_its_ordinal_and_rejects_other_event_conditions();
    runtime_tests::batch_draws_capture_second_before_resolution_and_reset_on_opponent_turn();
    runtime_tests::replaced_occurrences_do_not_advance_the_actual_draw_ordinal();
}

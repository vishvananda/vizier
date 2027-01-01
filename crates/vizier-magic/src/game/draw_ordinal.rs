//! Draw trigger conditions observe committed per-player turn usage, never resolution state.
use vizier_content_magic::TriggerObservationCondition;

pub(super) fn matches(
    condition: Option<&TriggerObservationCondition>,
    observed: Option<i64>,
    first_in_draw_step: bool,
) -> bool {
    match condition {
        None => true,
        Some(TriggerObservationCondition::ExceptFirstDrawOfDrawStep) => !first_in_draw_step,
        Some(TriggerObservationCondition::DrawOrdinal(ordinal)) => {
            *ordinal > 0 && observed == Some(i64::from(*ordinal))
        }
        Some(
            TriggerObservationCondition::HauntedCreatureDies
            | TriggerObservationCondition::SpellNameInCasterGraveyard
            | TriggerObservationCondition::FriendlyTargetOrdinal(_)
            | TriggerObservationCondition::FromSourceControllersZone
            | TriggerObservationCondition::ToSourceControllersZone
            | TriggerObservationCondition::SpellCastOutsideHand
            | TriggerObservationCondition::SpellCastFromHand
            | TriggerObservationCondition::SpellManaValueParity { .. }
            | TriggerObservationCondition::SpellManaValueAtMost(_)
            | TriggerObservationCondition::SpellManaValueAtLeast(_)
            | TriggerObservationCondition::SpellCardProperty(_)
            | TriggerObservationCondition::SpellCastOrdinal(_)
            | TriggerObservationCondition::TurnSpellOrdinal { .. }
            | TriggerObservationCondition::QualifiedSpellCastOrdinal { .. }
            | TriggerObservationCondition::SpellTargetsPermanentTypes(_)
            | TriggerObservationCondition::PermanentSet(_)
            | TriggerObservationCondition::SourceSaddled
            | TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(_)
            | TriggerObservationCondition::DeclaredAttackers { .. }
            | TriggerObservationCondition::DeclaredAttackersBeside { .. }
            | TriggerObservationCondition::AttackGroup { .. }
            | TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(_)
            | TriggerObservationCondition::SourceHasKeyword(_)
            | TriggerObservationCondition::OnlyOnceEachTurn
            | TriggerObservationCondition::ManaSpentReaches(_)
            | TriggerObservationCondition::CounterTotalReaches(_)
            | TriggerObservationCondition::LifeLostExactly(_)
            | TriggerObservationCondition::LeavesWithoutDying
            | TriggerObservationCondition::OriginNotBattlefield
            | TriggerObservationCondition::CausedByOpponent
            | TriggerObservationCondition::CausedByOpponentToOwnZone
            | TriggerObservationCondition::FirstAttackThisTurn
            | TriggerObservationCondition::FirstForObjectThisTurn
            | TriggerObservationCondition::CountersBy(_)
            | TriggerObservationCondition::Exploited
            | TriggerObservationCondition::NotDeclaredAsAttacker
            | TriggerObservationCondition::CardPlayed
            | TriggerObservationCondition::CardPlayedFromExile
            | TriggerObservationCondition::CardPlayedOutsideHand
            | TriggerObservationCondition::ActsOn(_)
            | TriggerObservationCondition::DamagedPermanent(_)
            | TriggerObservationCondition::RecipientDamageEquals(_)
            | TriggerObservationCondition::DamageEqualsToughness(_)
            | TriggerObservationCondition::StackCause { .. },
        ) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(crate) fn second_draw_observes_only_its_ordinal_and_rejects_other_event_conditions() {
        let second = TriggerObservationCondition::DrawOrdinal(2);
        for observed in [None, Some(0), Some(1), Some(3), Some(i64::MAX)] {
            assert!(!matches(Some(&second), observed, false));
        }
        assert!(matches(Some(&second), Some(2), false));
        assert!(!matches(
            Some(&TriggerObservationCondition::DrawOrdinal(0)),
            Some(0),
            false
        ));
        assert!(!matches(
            Some(&TriggerObservationCondition::SpellCastOrdinal(2)),
            Some(2),
            false
        ));
        assert!(matches(None, None, false));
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

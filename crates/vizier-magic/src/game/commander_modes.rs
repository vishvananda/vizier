//! Conditional modal permission is evaluated during casting, before costs.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::MagicEngine;
use super::in_flight::InFlightSubject;
use crate::state::{ObjectReference, ObjectRole, ZoneKind};
use vizier_content_magic::{ModeChoiceDefinition, ModeCountTest};
use vizier_core::PlayerId;

/// The count is captured by the creator, independent of its current zone.
/// A declined payment creates no trigger.
pub(super) fn paid_times(values: &[crate::state::TypedValue], limit: u16) -> Option<u16> {
    use crate::state::TypedValue;
    let [value] = values else {
        return None;
    };
    let paid = match value {
        TypedValue::Integer(value) => value.get(),
        TypedValue::Object(_)
        | TypedValue::Player(_)
        | TypedValue::Bool(_)
        | TypedValue::Component(_)
        | TypedValue::AbilityDefinition(_)
        | TypedValue::BasicLandType(_)
        | TypedValue::CardDefinition(_)
        | TypedValue::CardName(_)
        | TypedValue::CreatureType(_)
        | TypedValue::CardType(_)
        | TypedValue::Color(_)
        | TypedValue::KeywordAbility(_)
        | TypedValue::Rule(_) => return None,
    };
    u16::try_from(paid)
        .ok()
        .filter(|times| (1..=limit).contains(times))
}

/// Check the historical bound after a modal announcement. A pending mode
/// choice itself is checked against its live offer.
pub(super) fn valid_paid_modes(
    choice: Option<&ModeChoiceDefinition>,
    captured: &[crate::state::TypedValue],
    modes: &[crate::state::ModeId],
) -> bool {
    let Some(count) = choice.and_then(|choice| choice.maximum_condition) else {
        return true;
    };
    match count.test {
        ModeCountTest::PaidTimes(limit) => paid_times(captured, limit).is_some_and(|paid| {
            modes.len() <= usize::from(paid) && modes.windows(2).all(|pair| pair[0].0 < pair[1].0)
        }),
        ModeCountTest::Chooser(_) | ModeCountTest::SourceKicked | ModeCountTest::Value { .. } => {
            true
        }
    }
}

impl MagicEngine {
    pub(super) fn controls_commander(&self, player: PlayerId) -> bool {
        self.state.active_objects().any(|(id, object)| {
            matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                && self
                    .state
                    .active_instance()
                    .regions
                    .get(object.location.region)
                    .is_some_and(|region| region.kind == ZoneKind::Battlefield)
                && self.controller(id) == Some(player)
                && !crate::state::commander::commanders(&self.state, id).is_empty()
        })
    }

    /// The least and the greatest number of modes, as the chooser announces
    /// them (rules 601.2b and 603.3c).
    pub(super) fn casting_mode_bounds(
        &self,
        choice: &ModeChoiceDefinition,
        subject: InFlightSubject,
        player: PlayerId,
    ) -> (u32, u32) {
        let minimum = u32::from(choice.minimum);
        let maximum = u32::from(choice.maximum);
        if choice.commander_both && !self.controls_commander(player) {
            return (minimum, 1);
        }
        let Some(count) = choice.maximum_condition else {
            return (minimum, maximum);
        };
        let query = self.rules_query();
        let source = self.mode_source(subject);
        let holds = match count.test {
            ModeCountTest::Chooser(condition) => matches!(
                super::condition_program::holds_for_player(query, condition, player),
                Ok(true)
            ),
            ModeCountTest::SourceKicked => source
                .and_then(|source| query.reference_object(&source))
                .is_some_and(|object| super::kicker_record::times_kicked(object) > 0),
            ModeCountTest::PaidTimes(limit) => {
                let paid = query
                    .resolution_ability(subject.object())
                    .and_then(|ability| paid_times(&ability.captured, limit))
                    .unwrap_or(0);
                return (minimum, maximum.min(u32::from(paid)));
            }
            ModeCountTest::Value { program, register } => {
                let value = source.map_or(Ok(0), |source| {
                    super::condition_program::count(query, program, register, &source, player)
                });
                let value = value
                    .ok()
                    .and_then(|value| u32::try_from(value.max(0)).ok());
                return (minimum, value.map_or(0, |value| value.min(maximum)));
            }
        };
        if holds {
            (u32::from(count.minimum), maximum)
        } else {
            (minimum, u32::from(count.otherwise))
        }
    }

    /// No distinct selection can be longer than its legal offer. Keep the
    /// actual number paid in the trigger even when fewer modes are legal.
    pub(super) fn offered_mode_bounds(
        &self,
        choice: &ModeChoiceDefinition,
        subject: InFlightSubject,
        player: PlayerId,
        offers: usize,
    ) -> (u32, u32) {
        let (minimum, maximum) = self.casting_mode_bounds(choice, subject, player);
        if choice
            .maximum_condition
            .is_some_and(|count| matches!(count.test, ModeCountTest::PaidTimes(_)))
        {
            return (
                minimum,
                maximum.min(u32::try_from(offers).unwrap_or(u32::MAX)),
            );
        }
        (minimum, maximum)
    }

    /// The object whose modes the subject announces, or the source of them.
    fn mode_source(&self, subject: InFlightSubject) -> Option<ObjectReference> {
        match subject {
            InFlightSubject::ResolutionAbility(object) => self
                .rules_query()
                .resolution_ability(object)
                .map(|ability| ability.source.clone()),
            InFlightSubject::Cast(object)
            | InFlightSubject::CastBack(object)
            | InFlightSubject::ResolutionSpell(object) => Some(ObjectReference::Live(object)),
            InFlightSubject::ActivatedAbility(activation) => {
                Some(ObjectReference::Live(activation.source))
            }
            InFlightSubject::SpecialAction(_)
            | InFlightSubject::PlayLand(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::TurnBoundary
            | InFlightSubject::OpeningHand
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::CombatDeclaration => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::paid_times;
    use crate::state::{GameInt, TypedValue};

    #[test]
    fn only_one_positive_whole_count_within_the_printed_limit_is_admitted() {
        let integer = |value| TypedValue::Integer(GameInt::new(value));
        for count in [i64::MIN, -1, 0, 4, i64::MAX] {
            assert_eq!(paid_times(&[integer(count)], 3), None);
        }
        for count in 1..=3_u16 {
            assert_eq!(paid_times(&[integer(i64::from(count))], 3), Some(count));
        }
        assert_eq!(paid_times(&[], 3), None);
        assert_eq!(paid_times(&[integer(1), integer(2)], 3), None);
        assert_eq!(paid_times(&[TypedValue::Bool(true)], 3), None);
    }
}

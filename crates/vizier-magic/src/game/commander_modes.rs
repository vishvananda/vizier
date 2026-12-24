//! Conditional modal permission is evaluated during casting, before costs.
use super::MagicEngine;
use super::in_flight::InFlightSubject;
use crate::state::{ObjectReference, ObjectRole, ZoneKind};
use vizier_content_magic::{ModeChoiceDefinition, ModeCountTest};
use vizier_core::PlayerId;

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

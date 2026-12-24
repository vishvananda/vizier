use vizier_content_magic::{EntryTapException, ProgramId};
use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, query::RulesQuery};

impl RulesQuery<'_> {
    pub(super) fn intrinsic_enters_tapped(
        &self,
        object: ObjectId,
        controller: PlayerId,
    ) -> Result<bool, EngineFault> {
        self.intrinsic_enters_tapped_selected_face(object, None, controller)
    }

    pub(super) fn intrinsic_enters_tapped_selected_face(
        &self,
        object: ObjectId,
        selected_face: Option<vizier_content_magic::FaceDefId>,
        controller: PlayerId,
    ) -> Result<bool, EngineFault> {
        let Some(definition) = self.card_definition(object) else {
            return Ok(false);
        };
        let current_face = selected_face.or_else(|| {
            self.object(object)
                .and_then(|state| state.representation.card_like())
                .map(|card| card.face.face)
        });
        let default_face = self.pack.default_face(definition).map(|face| face.id);
        if let Some(face) = current_face.filter(|face| Some(*face) != default_face) {
            Ok(self.pack.face_enters_tapped(face)
                || self.entry_tap_exception_unsatisfied(
                    self.pack.face_entry_tap_exceptions(face),
                    object,
                    controller,
                )?
                || self.entry_tap_condition_holds(
                    self.pack.face_entry_tap_conditions(face),
                    object,
                    controller,
                )?)
        } else {
            Ok(self.pack.enters_tapped(definition)
                || self.entry_tap_exception_unsatisfied(
                    self.pack.entry_tap_exceptions(definition),
                    object,
                    controller,
                )?
                || self.entry_tap_condition_holds(
                    self.pack.entry_tap_conditions(definition),
                    object,
                    controller,
                )?)
        }
    }

    pub(super) fn entry_abilities_enter_tapped(
        &self,
        object: ObjectId,
        abilities: &[vizier_content_magic::AbilityDefId],
        controller: PlayerId,
    ) -> Result<bool, EngineFault> {
        Ok(self.pack.abilities_enter_tapped(abilities)
            || self.entry_tap_exception_unsatisfied(
                self.pack.abilities_entry_tap_exceptions(abilities),
                object,
                controller,
            )?
            || self.entry_tap_condition_holds(
                self.pack.abilities_entry_tap_conditions(abilities),
                object,
                controller,
            )?)
    }

    /// Whether any condition to enter tapped holds. One program for each
    /// such ability of the entering object, before it moves.
    fn entry_tap_condition_holds(
        &self,
        conditions: impl IntoIterator<Item = ProgramId>,
        object: ObjectId,
        controller: PlayerId,
    ) -> Result<bool, EngineFault> {
        for program in conditions {
            if super::condition_program::holds_for_entry(*self, program, object, controller)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn entry_tap_exception_unsatisfied(
        &self,
        exceptions: impl IntoIterator<Item = EntryTapException>,
        object: ObjectId,
        controller: PlayerId,
    ) -> Result<bool, EngineFault> {
        for exception in exceptions {
            let satisfied = match exception {
                EntryTapException::OpponentsAtLeast(minimum) => {
                    self.has_opponents_at_least(controller, minimum)
                }
                EntryTapException::AnyPlayerLifeAtMost(threshold) => {
                    self.any_participant_life_at_most(threshold)?
                }
                EntryTapException::ControlledPermanentThreshold(threshold) => {
                    self.controlled_permanents_meet_entry_threshold(object, controller, threshold)?
                }
            };
            if !satisfied {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn any_participant_life_at_most(&self, threshold: i64) -> Result<bool, EngineFault> {
        for player in self.participating_players_iter() {
            let life = self
                .player(player)
                .ok_or(EngineFault::ProgramEvaluation)?
                .life
                .get();
            if life <= threshold {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::MagicCommand;
    use super::super::test_support::{Driver, engine_with_cardpack_and_opening, object_in};
    use crate::state::{ObjectRole, ZoneKind};
    use vizier_core::{MatchId, PlayerId};

    const LAND: &str = "00000000-0000-4000-8000-000000000914";
    const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000914","name":"Generic Threshold Land","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"This land enters tapped unless a player has 13 or less life."}"#;

    pub(crate) fn entry_threshold_checks_each_current_player_at_the_boundary() {
        for (life_a, life_b, expected_tapped) in [
            (20, 20, true),
            (13, 20, false),
            (20, 13, false),
            (14, 14, true),
        ] {
            let mut engine = engine_with_cardpack_and_opening(
                MatchId([14; 16]),
                crate::CardPack::from_json_lines(SOURCE).expect("pack"),
                &[LAND],
                &[LAND],
                1,
            );
            let game = engine.state.active_game_id();
            for (player, life) in [(PlayerId(1), life_a), (PlayerId(2), life_b)] {
                engine
                    .state
                    .instances
                    .get_mut(game)
                    .unwrap()
                    .players
                    .get_mut(&player)
                    .unwrap()
                    .life = life.into();
            }
            let land = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, LAND);
            Driver::new().commit(
                &mut engine,
                PlayerId(1),
                MagicCommand::PlayLand { object: land },
            );
            let entered = object_in(&engine, None, ZoneKind::Battlefield, LAND);
            let ObjectRole::Permanent(permanent) =
                &engine.state.objects().get(entered).unwrap().role
            else {
                panic!("land did not enter as a permanent");
            };
            assert_eq!(
                permanent.tapped, expected_tapped,
                "life totals: {life_a}, {life_b}"
            );
        }
    }
}

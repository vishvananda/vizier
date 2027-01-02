//! Generic spell permissions derived from typed static restrictions.

use super::evaluator::RuntimeQueries;
use vizier_content_magic::StaticRestriction;
use vizier_core::{ObjectId, PlayerId};

use super::{EngineFault, MagicEngine, query::RulesQuery};

/// Whether the spell states that it can't be copied (rule 101.2). It reads
/// the abilities of one object.
pub(super) fn spell_cant_be_copied(
    query: RulesQuery<'_>,
    spell: ObjectId,
) -> Result<bool, EngineFault> {
    let characteristics = query
        .current_characteristics_shared(spell)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(characteristics
        .abilities
        .iter()
        .filter_map(|id| query.pack.catalog().ability(*id))
        .flat_map(|ability| query.pack.ability_static_restrictions(ability))
        .any(|(_, restriction)| {
            matches!(
                restriction,
                StaticRestriction::Prohibition {
                    act: vizier_rules::ProhibitedAct::Change(vizier_rules::ObjectChange::BeCopied),
                    ..
                }
            )
        }))
}

pub(super) fn spell_cant_be_countered(
    query: RulesQuery<'_>,
    spell: ObjectId,
    countering_spell: Option<ObjectId>,
) -> Result<bool, EngineFault> {
    if super::spell_change::cant_be_countered(query, spell, countering_spell)? {
        return Ok(true);
    }
    let characteristics = query
        .current_characteristics_shared(spell)
        .map_err(|_| EngineFault::Characteristics)?;
    for (ability, program, restriction) in characteristics
        .abilities
        .iter()
        .filter_map(|id| query.pack.catalog().ability(*id))
        .flat_map(|ability| {
            query
                .pack
                .ability_static_restrictions(ability)
                .map(move |(program, restriction)| (ability, program, restriction))
        })
    {
        // "If X is 5 or more, this spell can't be countered."
        if *restriction != StaticRestriction::SpellCantBeCountered
            || !query.static_guard_holds(spell, ability.programs.condition)?
        {
            continue;
        }
        let program = query
            .pack
            .catalog()
            .program(program)
            .ok_or(EngineFault::ProgramEvaluation)?;
        if let Some(branch) =
            vizier_content_magic::source_count_condition::decode_source_count_branch(program)
        {
            let count = query
                .object_characteristic_count(
                    &crate::state::ObjectReference::Live(spell),
                    branch.count.runtime_tag(),
                )
                .ok_or(EngineFault::Characteristics)?;
            if count < i64::from(branch.minimum) {
                continue;
            }
        }
        return Ok(true);
    }
    let is_spell = query
        .object(spell)
        .is_some_and(|value| matches!(value.role, crate::state::ObjectRole::Spell(_)));
    if is_spell
        && let Some(controller) = query.controller(spell)
        && super::prohibition::counter_forbidden(query, spell, controller)?
    {
        return Ok(true);
    }
    // Battlefield restrictions apply to an actual creature spell of the
    // source's current controller, not to the spell's owner or to abilities.
    if !query
        .pack
        .creature_type()
        .is_some_and(|creature| characteristics.type_line.card_types.contains(&creature))
        || !is_spell
    {
        return Ok(false);
    }
    let Some(controller) = query.controller(spell) else {
        return Err(EngineFault::SpellController);
    };
    Ok(query.live_static_restrictions()?.iter().any(|live| {
        live.restriction == StaticRestriction::ControllerCreatureSpellsCantBeCountered
            && live.you(query) == Some(controller)
    }))
}

#[path = "spell_prohibition_value.rs"]
mod bounded_value;

impl MagicEngine {
    pub(super) fn controller_may_cast_creature_spell(&self, player: PlayerId) -> bool {
        self.objects_in(self.location(crate::state::ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .all(|object| {
                crate::state::controller_cannot_cast_spells_with_permanent_type(
                    &self.state,
                    self.pack.catalog(),
                    &self.characteristic_rules,
                    object,
                    player,
                    vizier_content_magic::PermanentType::Creature,
                )
                .is_ok_and(|prohibited| !prohibited)
            })
    }

    pub(super) fn split_second_on_stack(&self) -> Result<bool, EngineFault> {
        let query = self.rules_query();
        for object in self.objects_in(self.location(crate::state::ZoneKind::Stack, None)) {
            if !query
                .object(*object)
                .is_some_and(|value| matches!(value.role, crate::state::ObjectRole::Spell(_)))
            {
                continue;
            }
            let current = query
                .current_characteristics_shared(*object)
                .map_err(|_| EngineFault::Characteristics)?;
            if current
                .abilities
                .iter()
                .filter_map(|id| self.pack.catalog().ability(*id))
                .flat_map(|ability| self.pack.ability_static_restrictions(ability))
                .any(|(_, restriction)| *restriction == StaticRestriction::SplitSecond)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub(super) fn opponents_turn_cast_allowed(
        &self,
        caster: PlayerId,
    ) -> Result<bool, EngineFault> {
        let query = self.rules_query();
        let Some(active) = query.active_player() else {
            return Ok(true);
        };
        if !query.players_are_opponents(active, caster) {
            return Ok(true);
        }
        Ok(!self.live_static_restrictions()?.iter().any(|live| {
            live.restriction == StaticRestriction::OpponentsCantCastSpellsDuringControllersTurn
                && live.you(query) == Some(active)
        }))
    }
}

#[cfg(test)]
pub(in crate::game) mod tests {
    use super::*;
    use crate::CardPack;
    use crate::game::test_support::{
        BEARS, BOLT, CARDS, Driver, FOREST, engine_with_cardpack_and_opening, setup_battlefield,
    };
    use crate::state::{TargetRef, ZoneKind};
    use vizier_core::MatchId;

    const SOURCE: &str = "00000000-0000-4000-8000-000000000a81";
    const CARD: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000a81","name":"Generic Spell Prohibitor","layout":"normal","mana_cost":"{0}","type_line":"Creature — Dragon","oracle_text":"This spell can't be countered.\nYour opponents can't cast spells during your turn.","power":"5","toughness":"7"}"#;

    pub(in crate::game) fn assert_opponent_spell_prohibition_follows_source_controller_and_turn() {
        let cards = format!("{CARDS}\n{CARD}");
        let (engine, _, _, sources, _) =
            setup_battlefield(MatchId(*b"spell-prohibit01"), &cards, &[SOURCE], &[BEARS]);
        assert_eq!(engine.controller(sources[0]), Some(PlayerId(1)));
        assert!(engine.opponents_turn_cast_allowed(PlayerId(1)).unwrap());
        assert!(!engine.opponents_turn_cast_allowed(PlayerId(2)).unwrap());

        let pack = CardPack::from_json_lines(&cards).expect("pack");
        let mut engine = engine_with_cardpack_and_opening(
            MatchId(*b"spell-prohibit03"),
            pack,
            &[FOREST, SOURCE],
            &[FOREST, BOLT],
            1,
        );
        let hand_object = |engine: &MagicEngine, player: PlayerId, oracle| {
            *engine
                .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                .iter()
                .find(|object| {
                    engine.card_definition(**object) == engine.pack.id_for_oracle(oracle)
                })
                .expect("card in hand")
        };
        let source = hand_object(&engine, PlayerId(1), SOURCE);
        let mut driver = Driver::new();
        driver.commit(
            &mut engine,
            PlayerId(1),
            super::super::MagicCommand::CastSpell { object: source },
        );
        driver.resolve(&mut engine);
        assert!(!engine.opponents_turn_cast_allowed(PlayerId(2)).unwrap());
        driver.commit(
            &mut engine,
            PlayerId(1),
            super::super::MagicCommand::PassPriority,
        );
        let bolt = hand_object(&engine, PlayerId(2), BOLT);
        driver.rejected(
            &mut engine,
            PlayerId(2),
            super::super::MagicCommand::CastSpell { object: bolt },
            super::super::CommandRejection::CastTimingRestriction,
        );
    }

    pub(in crate::game) fn assert_counter_request_leaves_uncounterable_spell_on_stack() {
        let cards = format!("{CARDS}\n{CARD}");
        let pack = CardPack::from_json_lines(&cards).expect("pack");
        let mut engine = engine_with_cardpack_and_opening(
            MatchId(*b"spell-prohibit02"),
            pack,
            &[FOREST, SOURCE],
            &[FOREST, BEARS],
            1,
        );
        let spell = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .iter()
            .copied()
            .find(|object| engine.card_definition(*object) == engine.pack.id_for_oracle(SOURCE))
            .expect("prohibitor in hand");
        let mut driver = Driver::new();
        driver.commit(
            &mut engine,
            PlayerId(1),
            super::super::MagicCommand::CastSpell { object: spell },
        );
        let stack_spell = *engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .first()
            .expect("spell on stack");
        assert_eq!(
            super::super::zone_move::counter_request(
                engine.rules_query(),
                &TargetRef::Object(stack_spell)
            ),
            Ok(None)
        );
    }
}

#[cfg(test)]
#[path = "spell_mastery_tests.rs"]
pub(in crate::game) mod spell_mastery_tests;

//! Typed counter query operands share the ordinary state-query evaluator.
use super::{
    EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, int_value, player_value,
    target_value,
};
use vizier_rules::{QueryKind, Register};

pub(super) fn evaluate(
    queries: &dyn RuntimeQueries,
    out: Register,
    kind: QueryKind,
    inputs: &[Register],
    registers: &mut RegisterFile,
) -> Result<bool, EvaluationError> {
    let value = match (kind, inputs) {
        (QueryKind::ResolvingSourceCounterCount, [counter]) => {
            queries.resolving_source_counter_count(int_value(registers, counter.index)?)
        }
        (QueryKind::FilteredCreatureDeathsThisTurn, [player, selector]) => {
            let filter = u8::try_from(int_value(registers, selector.index)?)
                .ok()
                .and_then(vizier_rules::CreatureDeathFilter::from_tag)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            queries
                .filtered_creature_deaths_this_turn(player_value(registers, player.index)?, filter)
        }
        (QueryKind::PlayerFact, [player, selector]) => {
            let fact = u8::try_from(int_value(registers, selector.index)?)
                .ok()
                .and_then(vizier_rules::PlayerFact::from_tag)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            queries.player_fact(player_value(registers, player.index)?, fact)
        }
        (QueryKind::PlayerSpellsCastThisTurn, [player, selector]) => {
            let tag = int_value(registers, selector.index)?;
            let qualifier = match tag {
                0 => None,
                _ => Some(
                    u8::try_from(tag)
                        .ok()
                        .and_then(vizier_content_magic::SpellCastQualifier::from_tag)
                        .ok_or(EvaluationError::MissingStateQuery(kind))?,
                ),
            };
            queries.player_spells_cast_this_turn(player_value(registers, player.index)?, qualifier)
        }
        (QueryKind::PlayerGraveyardCardTypeCount, [player]) => {
            queries.player_graveyard_card_type_count(player_value(registers, player.index)?)
        }
        (QueryKind::PlayerPartySize, [player]) => {
            queries.player_party_size(player_value(registers, player.index)?)
        }
        (QueryKind::PlayerNonhandSpellsCastThisTurn, [player]) => {
            queries.player_nonhand_spells_cast_this_turn(player_value(registers, player.index)?)
        }
        (QueryKind::ControlledPermanentColorCount, [player]) => {
            queries.controlled_permanent_color_count(player_value(registers, player.index)?)
        }
        (QueryKind::ControlledCreatureDistinctPowerCount, [player]) => {
            queries.controlled_creature_distinct_power_count(player_value(registers, player.index)?)
        }
        (QueryKind::DistinctManaCosts, [objects]) => {
            let objects = super::object_set_value(registers, objects.index)?;
            if objects.len() > vizier_rules::MAXIMUM_BOUNDED_ITEMS as usize {
                return Err(EvaluationError::MissingStateQuery(kind));
            }
            queries.distinct_mana_costs(objects)
        }
        (QueryKind::ObjectSetManaSymbols, [objects, color]) => {
            let color = u8::try_from(int_value(registers, color.index)?)
                .ok()
                .and_then(vizier_content_magic::ManaColor::from_runtime_bit)
                .ok_or(EvaluationError::MissingStateQuery(kind))?;
            let selector =
                vizier_content_magic::CharacteristicCount::OwnManaSymbols(color).runtime_tag();
            Some(
                vizier_engine::query_aggregate::integer(
                    super::object_set_value(registers, objects.index)?,
                    None,
                    vizier_engine::query_aggregate::Reduction::Sum,
                    |object| {
                        queries
                            .object_characteristic_count(object, selector)
                            .map(Some)
                            .ok_or(())
                    },
                )
                .map_err(|_| EvaluationError::MissingStateQuery(kind))?,
            )
        }
        (QueryKind::ControllerDevotion, [player, color]) => queries.controller_devotion(
            player_value(registers, player.index)?,
            int_value(registers, color.index)?,
        ),
        (QueryKind::ControlledPermanentCount, [player, subtype]) => queries
            .controlled_creature_count(
                player_value(registers, player.index)?,
                int_value(registers, subtype.index)?,
            ),
        (QueryKind::ControlledCreaturesPowerAtLeastCount, [player, threshold]) => queries
            .controlled_creatures_power_at_least_count(
                player_value(registers, player.index)?,
                int_value(registers, threshold.index)?,
            ),
        (QueryKind::ControlledCreaturesWithCounterCount, [player, counter]) => queries
            .controlled_creatures_with_counter_count(
                player_value(registers, player.index)?,
                int_value(registers, counter.index)?,
            ),
        (QueryKind::ObjectReferenceCounterCount, [object, counter]) => queries
            .object_reference_counter_count(
                super::object_value(registers, object.index)?,
                int_value(registers, counter.index)?,
            ),
        (QueryKind::CreatorCounterCount, [token, counter]) => queries.creator_counter_count(
            super::object_value(registers, token.index)?,
            int_value(registers, counter.index)?,
        ),
        (QueryKind::DamageUntilLethalFromResolving, [target]) => {
            queries.resolving_damage_until_lethal(target_value(registers, target.index)?)
        }
        (QueryKind::DamageUntilLethal, [target, source]) => queries.damage_until_lethal(
            target_value(registers, target.index)?,
            super::object_value(registers, source.index)?,
        ),
        (QueryKind::ObjectCounterCount, [target, counter]) => queries.object_counter_count(
            target_value(registers, target.index)?,
            int_value(registers, counter.index)?,
        ),
        _ => return Ok(false),
    }
    .ok_or(EvaluationError::MissingStateQuery(kind))?;
    registers.insert(out.index, RuntimeValue::Int(value));
    Ok(true)
}

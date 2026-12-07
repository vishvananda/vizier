//! Magic supplies graveyard membership/type queries to the shared aggregation owner.
use super::{EngineFault, evaluator::RuntimeQueries, query::RulesQuery};
use crate::state::GameInt;
use std::collections::BTreeMap;
use vizier_content_magic::{AbilityDefId, PermanentType, StaticOperation};
use vizier_core::PlayerId;

pub(super) fn entry_counts(
    query: RulesQuery<'_>,
    abilities: &[AbilityDefId],
    controller: PlayerId,
) -> Result<BTreeMap<PermanentType, GameInt>, EngineFault> {
    let mut counts = BTreeMap::new();
    for ability in abilities
        .iter()
        .filter_map(|id| query.pack.catalog().ability(*id))
    {
        let Some(StaticOperation::EntersWithGraveyardCardTypeCounters { card_type, .. }) = ability
            .programs
            .replacement
            .and_then(|id| query.pack.catalog().program(id))
            .and_then(|program| vizier_content_magic::decode_static_operation(program).ok())
        else {
            continue;
        };
        if counts.contains_key(&card_type) {
            continue;
        }
        let graveyard = query
            .region(vizier_rules::RegionKind::Graveyard, Some(controller))
            .ok_or(EngineFault::ProgramEvaluation)?;
        let objects = query
            .objects_in_region(graveyard)
            .ok_or(EngineFault::ProgramEvaluation)?
            .into_members()
            .ok_or(EngineFault::ProgramEvaluation)?;
        let count = vizier_engine::query_aggregate::integer(
            objects,
            None,
            vizier_engine::query_aggregate::Reduction::Sum,
            |object| {
                RuntimeQueries::object_has_permanent_type(&query, &object, card_type)
                    .map(|matches| matches.then_some(1))
                    .ok_or(EngineFault::ProgramEvaluation)
            },
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?;
        counts.insert(card_type, count.into());
    }
    Ok(counts)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::game::test_support::{CARDS, move_to_zone, setup_battlefield};
    use crate::state::{ObjectRole, ZoneKind};
    use vizier_core::MatchId;

    pub(crate) fn entry_count_uses_only_controller_graveyard_creature_cards() {
        let cards = [
            serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d611","name":"Generic Entry Counter","layout":"normal","type_line":"Creature","power":"2","toughness":"3","oracle_text":"Undergrowth — This creature enters with a +1/+1 counter on it for each creature card in your graveyard."}),
            serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d612","name":"Generic Creature Card","layout":"normal","type_line":"Artifact Creature","power":"1","toughness":"1","oracle_text":""}),
            serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d613","name":"Generic Artifact Card","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {C}."}),
        ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
        let (mut engine, _, _, own, opposing) = setup_battlefield(
            MatchId([61; 16]),
            &format!("{CARDS}\n{cards}"),
            &[
                "00000000-0000-4000-8000-00000000d611",
                "00000000-0000-4000-8000-00000000d612",
                "00000000-0000-4000-8000-00000000d613",
            ],
            &["00000000-0000-4000-8000-00000000d612"],
        );
        let definition = engine
            .pack
            .id_for_oracle("00000000-0000-4000-8000-00000000d611")
            .unwrap();
        let abilities = engine
            .pack
            .abilities(definition)
            .iter()
            .map(|a| a.id)
            .collect::<Vec<_>>();
        assert_eq!(
            entry_counts(engine.rules_query(), &abilities, PlayerId(1))
                .unwrap()
                .get(&PermanentType::Creature)
                .unwrap()
                .get(),
            0
        );
        move_to_zone(
            &mut engine,
            own[1],
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            1,
        );
        move_to_zone(
            &mut engine,
            own[2],
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            2,
        );
        move_to_zone(
            &mut engine,
            opposing[0],
            ZoneKind::Graveyard,
            Some(PlayerId(2)),
            ObjectRole::ZoneCard,
            3,
        );
        let counts = entry_counts(engine.rules_query(), &abilities, PlayerId(1)).unwrap();
        assert_eq!(counts.get(&PermanentType::Creature).unwrap().get(), 1);
        let restored = super::super::MagicEngine::from_serialization_record(
            engine.card_pack().clone(),
            engine.serialization_record(),
        )
        .unwrap();
        assert_eq!(
            entry_counts(restored.rules_query(), &abilities, PlayerId(1)).unwrap(),
            counts
        );
    }
}

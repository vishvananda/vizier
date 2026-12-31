//! Creature-token combat damage is grouped by player for each committed damage batch.
use super::{EngineFault, query::RulesQuery, triggers::ObservedTrigger};
use crate::state::{DamageEvent, DamageRecipient, GameInt, ObjectReference, TypedValue};
use vizier_core::{EventSeq, ObjectId, PlayerId};

pub(super) struct Input<'a, 'q> {
    pub query: RulesQuery<'q>,
    pub damage: &'a DamageEvent,
    /// The excess damage to each damaged permanent (rule 120.10).
    pub excess: &'a std::collections::BTreeMap<ObjectId, i64>,
    pub caused_by: EventSeq,
    pub source: ObjectId,
    pub controller: PlayerId,
    pub ability: &'a vizier_content_magic::AbilityDefinition,
    pub output: &'a mut Vec<ObservedTrigger>,
}

pub(super) fn collect(input: Input<'_, '_>) -> Result<(), EngineFault> {
    let Input {
        query,
        damage,
        excess: _,
        caused_by,
        source,
        controller,
        ability,
        output,
    } = input;
    let creature = query
        .pack
        .creature_type()
        .ok_or(EngineFault::Characteristics)?;
    let mut recipients = Vec::new();
    for assignment in &damage.assignments {
        if !assignment.combat {
            continue;
        }
        let Some(object) = query.reference_object(&assignment.source) else {
            continue;
        };
        if !object.is_token() {
            continue;
        }
        let characteristics = match &assignment.source {
            ObjectReference::Live(id) => query.current_characteristics(*id).ok(),
            ObjectReference::LastKnown(id) => query
                .last_known(*id)
                .map(|known| (*known.characteristics).clone()),
        };
        if !characteristics.is_some_and(|current| {
            current.controller == Some(controller)
                && current.type_line.card_types.contains(&creature)
        }) {
            continue;
        }
        recipients.extend(
            assignment
                .recipients
                .iter()
                .filter_map(|recipient| match recipient {
                    DamageRecipient::Player { player, amount, .. }
                        if *amount > GameInt::ZERO
                            && super::damage_triggers::recipient_in_game(query, recipient) =>
                    {
                        Some((*player, amount.get()))
                    }
                    DamageRecipient::Player { .. } | DamageRecipient::Object { .. } => None,
                }),
        );
    }
    for player in query.active_game().player_ring.iter().copied() {
        let total = vizier_engine::query_aggregate::integer(
            &recipients,
            None,
            vizier_engine::query_aggregate::Reduction::Sum,
            |(recipient, amount)| Ok::<_, EngineFault>((*recipient == player).then_some(*amount)),
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?;
        if total > 0 {
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: ObjectReference::Live(source),
                controller,
                caused_by,
                captured: vec![
                    TypedValue::Player(player),
                    TypedValue::Integer(GameInt::new(total)),
                ],
            });
        }
    }
    Ok(())
}

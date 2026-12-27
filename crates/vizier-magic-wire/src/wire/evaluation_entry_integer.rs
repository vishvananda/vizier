#![forbid(clippy::wildcard_enum_match_arm)]
//! Checkpoint the operands already evaluated before an as-enters integer choice.
use super::super::{
    WireError, decode_entity, decode_object_id, decode_player, decode_reference, decode_target,
    encode_entity, encode_object_id, encode_player, encode_reference, encode_target, required,
};
use super::{draw, entry_integer_conditional as conditional, entry_integer_zone as zone};
use crate::state::{
    AttackingEntry, EntryIntegerInstruction, LibraryEdit, LibraryEnd, LibraryReorder,
    LibraryShuffle, RandomDiscardInstruction, ReorderedDeck, ResolutionMutation as Mutation,
};
use vizier_protocol::vizier::mtg::private::v2 as private;

pub(super) fn encode(value: &EntryIntegerInstruction) -> private::EvaluationEntryInteger {
    private::EvaluationEntryInteger {
        complete: value.complete,
        match_id: Some(vizier_protocol::vizier::core::v1::MatchId {
            value: value.match_id.0.to_vec(),
        }),
        mutations: value.mutations.iter().map(encode_mutation).collect(),
        values: value
            .values
            .iter()
            .map(|(object, values)| private::EffectEntryValues {
                object: Some(encode_object_id(*object)),
                chosen: values
                    .iter()
                    .map(|value| private::EffectEntryValue {
                        selected: value.as_ref().map(super::super::encode_typed),
                    })
                    .collect(),
            })
            .collect(),
        defenders: value
            .defenders
            .iter()
            .map(|(object, defender)| private::EntryDefenderAnswer {
                object: Some(encode_object_id(*object)),
                defender: Some(encode_target(defender)),
            })
            .collect(),
        answered: value
            .answered
            .iter()
            .copied()
            .map(encode_object_id)
            .collect(),
        recorded: value
            .recorded
            .as_ref()
            .map(|cards| private::EvaluationRecordedEntry {
                entrants: cards.iter().copied().map(encode_object_id).collect(),
            }),
        copies_settled: value.copies_settled,
    }
}
pub(super) fn decode(
    value: private::EvaluationEntryInteger,
) -> Result<EntryIntegerInstruction, WireError> {
    if value.mutations.is_empty()
        || value.mutations.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || value.values.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || value.values.iter().any(|values| values.chosen.len() > 16)
        || value.defenders.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || value.answered.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || value.recorded.as_ref().is_some_and(|recorded| {
            recorded.entrants.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        })
    {
        return Err(super::invalid());
    }
    let match_id = vizier_core::MatchId(
        required(value.match_id, "entry.match_id")?
            .value
            .try_into()
            .map_err(|_| super::invalid())?,
    );
    Ok(EntryIntegerInstruction {
        complete: value.complete,
        match_id,
        mutations: value
            .mutations
            .into_iter()
            .map(|value| decode_mutation(value, match_id))
            .collect::<Result<_, _>>()?,
        values: value
            .values
            .into_iter()
            .map(|values| {
                Ok((
                    decode_object_id(required(values.object, "entry.values.object")?)?,
                    values
                        .chosen
                        .into_iter()
                        .map(|value| value.selected.map(super::super::decode_typed).transpose())
                        .collect::<Result<_, WireError>>()?,
                ))
            })
            .collect::<Result<_, WireError>>()?,
        defenders: value
            .defenders
            .into_iter()
            .map(|answer| {
                Ok((
                    decode_object_id(required(answer.object, "entry.defender.object")?)?,
                    decode_target(required(answer.defender, "entry.defender.target")?)?,
                ))
            })
            .collect::<Result<_, WireError>>()?,
        answered: value
            .answered
            .into_iter()
            .map(decode_object_id)
            .collect::<Result<_, _>>()?,
        recorded: value
            .recorded
            .map(|recorded| {
                recorded
                    .entrants
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<_, _>>()
            })
            .transpose()?,
        copies_settled: value.copies_settled,
    })
}
pub(super) fn encode_mutation(value: &Mutation) -> private::PendingResolutionMutation {
    let mut result = private::PendingResolutionMutation::default();
    match value {
        Mutation::ReturnTransformed { target, controller } => {
            result.kind = 13;
            result.target = Some(encode_object_id(*target));
            result.player = Some(encode_player(*controller));
        }
        Mutation::EnterAttacking { target, entry } => {
            result.kind = 1;
            result.target = Some(encode_object_id(*target));
            result.attacking = Some(encode_attacking(entry));
        }
        Mutation::RevealKnowledge(events) => {
            result.kind = 16;
            result.events = events
                .iter()
                .map(super::super::event::encode_event_kind)
                .collect();
        }
        Mutation::Events(events) => {
            result.kind = 2;
            result.events = events
                .iter()
                .map(super::super::event::encode_event_kind)
                .collect();
        }
        Mutation::Library(LibraryEdit::Shuffle(shuffle)) => {
            result.kind = 3;
            result.player = Some(encode_player(shuffle.player));
            result.shuffle_excluded = shuffle
                .excluded
                .iter()
                .copied()
                .map(encode_object_id)
                .collect();
        }
        Mutation::Library(LibraryEdit::Reorder(reorder)) => {
            result.kind = 15;
            result.player = Some(encode_player(reorder.player));
            result.library_reorder = Some(private::PendingLibraryReorder {
                objects: reorder
                    .objects
                    .iter()
                    .copied()
                    .map(encode_object_id)
                    .collect(),
                bottom: reorder.end == LibraryEnd::Bottom,
                random: reorder.random,
                planar_deck: reorder.deck == ReorderedDeck::Planar,
            });
        }
        Mutation::MiracleReveal(target) => {
            result.kind = 14;
            result.target = Some(encode_object_id(*target));
        }
        Mutation::Reveal(target) => {
            result.kind = 4;
            result.target = Some(encode_object_id(*target));
        }
        Mutation::Draw(value) => {
            result.kind = 5;
            result.draw = Some(draw::encode(*value));
        }
        Mutation::RandomDiscard(value) => {
            result.kind = 6;
            result.random_discard = Some(private::PendingRandomDiscard {
                player: Some(encode_player(value.player)),
                count: value.count,
                cause: zone::encode_cause(value.cause),
                library_top: value
                    .library_top
                    .iter()
                    .copied()
                    .map(encode_object_id)
                    .collect(),
                selection: value
                    .selection
                    .as_deref()
                    .map(super::super::checkpoint::in_flight::encode_random_discard_witness),
            });
        }
        Mutation::ZoneChanges(requests) => {
            result.kind = 7;
            result.moves = requests.iter().map(zone::encode).collect();
        }
        Mutation::ConditionalZoneMove(value) => {
            result.kind = 8;
            result.conditional = Some(conditional::encode(value));
        }
        Mutation::ReleaseLinkedExiles { source, actor } => {
            result.kind = 9;
            result.target = Some(encode_object_id(*source));
            result.player = Some(encode_player(*actor));
        }
        Mutation::ApplyMovedObjectEffects {
            target,
            continuous_effect,
            replacement_effect,
            ability,
            source,
            controller,
            program,
            counter_change,
            unearth,
            suspect,
            haste_effect,
            schedule_effect,
            keyword_until_next_turn,
        } => {
            result.kind = 10;
            result.target = Some(encode_object_id(*target));
            result.moved_effects = Some(private::PendingMovedObjectEffects {
                continuous_effect: continuous_effect.map(encode_entity),
                replacement_effect: replacement_effect.map(encode_entity),
                ability: ability.map(vizier_content_magic::AbilityDefId::index),
                source: Some(encode_reference(source)),
                controller: Some(encode_player(*controller)),
                program: program.index(),
                counter_before: counter_change.map(|pair| pair.0),
                counter_after: counter_change.map(|pair| pair.1),
                suspect: *suspect,
                unearth: unearth.map(vizier_content_magic::AbilityDefId::index),
                haste_effect: haste_effect.map(encode_entity),
                schedule_effect: schedule_effect.map(encode_entity),
                keyword_effect: keyword_until_next_turn.map(|v| encode_entity(v.0)),
                keyword: keyword_until_next_turn.map(|v| v.1.index()),
            });
        }
        Mutation::CaptureTurnStart(player) => {
            result.kind = 11;
            result.player = Some(encode_player(*player));
        }
        Mutation::CompleteOpeningRound => {
            result.kind = 12;
        }
    }
    result
}

pub(super) fn decode_mutation(
    value: private::PendingResolutionMutation,
    match_id: vizier_core::MatchId,
) -> Result<Mutation, WireError> {
    Ok(match value.kind {
        13 => Mutation::ReturnTransformed {
            target: decode_object_id(required(value.target, "entry.return_target")?)?,
            controller: decode_player(required(value.player, "entry.return_controller")?),
        },
        1 => Mutation::EnterAttacking {
            target: decode_object_id(required(value.target, "entry.target")?)?,
            entry: decode_attacking(required(value.attacking, "entry.attacking")?)?,
        },
        16 => {
            let events = value
                .events
                .into_iter()
                .map(|event| super::super::event::decode_event_kind(event, match_id))
                .collect::<Result<Vec<_>, _>>()?;
            if events.is_empty() || events.iter().any(|event| {
                !matches!(event, crate::state::MagicEventKind::ObjectKnowledgeGranted { grants, .. } if !grants.is_empty())
            }) { return Err(super::invalid()); }
            Mutation::RevealKnowledge(events)
        }
        2 => Mutation::Events(
            value
                .events
                .into_iter()
                .map(|event| super::super::event::decode_event_kind(event, match_id))
                .collect::<Result<_, _>>()?,
        ),
        3 => Mutation::Library(LibraryEdit::Shuffle(LibraryShuffle {
            player: decode_player(required(value.player, "entry.shuffle")?),
            excluded: value
                .shuffle_excluded
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
        })),
        15 => {
            let reorder = required(value.library_reorder, "entry.library_reorder")?;
            Mutation::Library(LibraryEdit::Reorder(LibraryReorder {
                player: decode_player(required(value.player, "entry.library_reorder.player")?),
                objects: reorder
                    .objects
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<_, _>>()?,
                end: if reorder.bottom {
                    LibraryEnd::Bottom
                } else {
                    LibraryEnd::Top
                },
                random: reorder.random,
                deck: if reorder.planar_deck {
                    ReorderedDeck::Planar
                } else {
                    ReorderedDeck::Library
                },
            }))
        }
        14 => Mutation::MiracleReveal(decode_object_id(required(
            value.target,
            "entry.miracle_reveal",
        )?)?),
        4 => Mutation::Reveal(decode_object_id(required(value.target, "entry.reveal")?)?),
        5 => Mutation::Draw(draw::decode(required(value.draw, "entry.draw")?)?),
        6 => {
            let request = required(value.random_discard, "entry.random_discard")?;
            Mutation::RandomDiscard(RandomDiscardInstruction {
                player: decode_player(required(request.player, "entry.random.player")?),
                count: request.count,
                cause: zone::decode_cause(request.cause)?,
                library_top: request
                    .library_top
                    .into_iter()
                    .map(decode_object_id)
                    .collect::<Result<_, _>>()?,
                selection: request
                    .selection
                    .map(|value| {
                        super::super::checkpoint::in_flight::decode_random_discard_witness(
                            value, match_id,
                        )
                    })
                    .transpose()?
                    .map(Box::new),
            })
        }
        7 => Mutation::ZoneChanges(
            value
                .moves
                .into_iter()
                .map(zone::decode)
                .collect::<Result<_, _>>()?,
        ),
        8 => Mutation::ConditionalZoneMove(conditional::decode(
            required(value.conditional, "entry.conditional")?,
            match_id,
        )?),
        9 => Mutation::ReleaseLinkedExiles {
            source: decode_object_id(required(value.target, "entry.release")?)?,
            actor: decode_player(required(value.player, "entry.release_actor")?),
        },
        10 => {
            let effects = required(value.moved_effects, "entry.effects")?;
            let counter_change = match (effects.counter_before, effects.counter_after) {
                (Some(before), Some(after)) => Some((before, after)),
                (None, None) => None,
                _ => return Err(super::invalid()),
            };
            Mutation::ApplyMovedObjectEffects {
                target: decode_object_id(required(value.target, "entry.effects.target")?)?,
                continuous_effect: effects.continuous_effect.map(decode_entity).transpose()?,
                replacement_effect: effects.replacement_effect.map(decode_entity).transpose()?,
                ability: effects
                    .ability
                    .map(vizier_content_magic::AbilityDefId::from_index),
                source: decode_reference(required(effects.source, "entry.effects.source")?)?,
                controller: decode_player(required(
                    effects.controller,
                    "entry.effects.controller",
                )?),
                program: vizier_content_magic::ProgramId::from_index(effects.program),
                counter_change,
                suspect: effects.suspect,
                unearth: effects
                    .unearth
                    .map(vizier_content_magic::AbilityDefId::from_index),
                haste_effect: effects.haste_effect.map(decode_entity).transpose()?,
                schedule_effect: effects.schedule_effect.map(decode_entity).transpose()?,
                keyword_until_next_turn: match (effects.keyword_effect, effects.keyword) {
                    (None, None) => None,
                    (Some(effect), Some(keyword)) => Some((
                        decode_entity(effect)?,
                        vizier_content_magic::KeywordAbilityId::from_index(keyword),
                    )),
                    _ => return Err(super::invalid()),
                },
            }
        }
        11 => {
            Mutation::CaptureTurnStart(decode_player(required(value.player, "entry.turn_start")?))
        }
        12 => Mutation::CompleteOpeningRound,
        _ => return Err(super::invalid()),
    })
}
pub(super) fn encode_attacking(value: &AttackingEntry) -> private::PendingAttackingEntry {
    private::PendingAttackingEntry {
        controller: Some(encode_player(value.controller)),
        defender: Some(encode_target(&value.defender)),
        defending_player: Some(encode_player(value.defending_player)),
    }
}
pub(super) fn decode_attacking(
    value: private::PendingAttackingEntry,
) -> Result<AttackingEntry, WireError> {
    Ok(AttackingEntry {
        controller: decode_player(required(value.controller, "entry.controller")?),
        defender: decode_target(required(value.defender, "entry.defender")?)?,
        defending_player: decode_player(required(
            value.defending_player,
            "entry.defending_player",
        )?),
    })
}

#[cfg(test)]
#[path = "evaluation_entry_integer_tests.rs"]
pub(super) mod tests;

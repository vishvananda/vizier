//! Authenticated odd-source multiplier offers over stable damage occurrences.
//! The ordered replacement cursor must persist the ledger before enabling this.
use crate::game::{DamageAffected, EngineFault, query::RulesQuery};
use crate::state::{
    DamageRecipient,
    damage_occurrence_ledger::{DamageOccurrenceId, DamageOccurrenceLedger, DamageReplacementKey},
};
use vizier_content_magic::StaticRestriction;
use vizier_core::PlayerId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::game) struct OddReplacementOffer {
    pub occurrence: DamageOccurrenceId,
    pub effect: DamageReplacementKey,
    pub affected: DamageAffected,
    pub chooser: PlayerId,
}

/// Recompute from current layered effects and source characteristics, never
/// trusting a serialized choice or a controller supplied by a requester.
pub(in crate::game) fn offers(
    query: RulesQuery<'_>,
    ledger: &DamageOccurrenceLedger,
) -> Result<Vec<OddReplacementOffer>, EngineFault> {
    if !ledger.is_valid() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut result = Vec::new();
    for rule in query.live_static_restrictions()?.iter() {
        if rule.restriction != StaticRestriction::DoubleDamageFromControlledOddManaSources {
            continue;
        }
        let controller = query
            .controller(rule.source)
            .ok_or(EngineFault::Characteristics)?;
        let effect = DamageReplacementKey {
            source: rule.source,
            program: rule.program,
        };
        for (id, occurrence) in &ledger.entries {
            if occurrence.consumed.contains(&effect)
                || !query
                    .odd_damage_source_controlled_by(&occurrence.assignment.source, controller)
                    .ok_or(EngineFault::Characteristics)?
            {
                continue;
            }
            let [recipient] = occurrence.assignment.recipients.as_slice() else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            let (affected, amount) = match recipient {
                DamageRecipient::Player { player, amount, .. } => {
                    (DamageAffected::Player(*player), *amount)
                }
                DamageRecipient::Object { object, amount } => {
                    (DamageAffected::Object(*object), *amount)
                }
            };
            if amount.get() <= 0 {
                continue;
            }
            result.push(OddReplacementOffer {
                occurrence: *id,
                effect,
                affected,
                chooser: query.damage_choice_player(affected)?,
            });
        }
    }
    Ok(result)
}

/// A stale offer or a foreign chooser is rejected without consuming an effect.
pub(in crate::game) fn apply(
    query: RulesQuery<'_>,
    ledger: &mut DamageOccurrenceLedger,
    actor: PlayerId,
    offered: OddReplacementOffer,
) -> Result<bool, EngineFault> {
    if actor != offered.chooser || !offers(query, ledger)?.contains(&offered) {
        return Ok(false);
    }
    ledger
        .double_once(offered.occurrence, offered.effect)
        .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{DamageEvent, DamageSourceAssignment, GameInt, ObjectReference, ZoneKind};
    use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
    use vizier_core::MatchId;

    #[test]
    fn native_damage_driver_orders_odd_replacement_with_full_redirection() {
        let source = include_str!("../../tests/printed_recipient_roots/obosh-sources.jsonl");
        let martyr = r#"{"oracle_id":"00000000-0000-4000-8000-000000000271","name":"Generic Artifact Martyr","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","oracle_text":"As long as this creature is untapped, all damage that would be dealt to you by artifacts is dealt to this creature instead.","power":"1","toughness":"6","keywords":[]}"#;
        let artifact = r#"{"oracle_id":"00000000-0000-4000-8000-000000000275","name":"Odd Artifact Source","layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Construct","power":"2","toughness":"2","keywords":[]}"#;
        let pack = CardPack::from_json_lines(&format!("{source}\n{martyr}\n{artifact}")).unwrap();
        let a = PlayerId(1);
        let b = PlayerId(2);
        let rows = [
            ("6985c8a9-9299-461b-8bef-bd2b2c739c11", a),
            ("00000000-0000-4000-8000-000000000275", a),
            ("00000000-0000-4000-8000-000000000271", b),
        ];
        let cards = rows
            .into_iter()
            .map(|(id, owner)| PuzzleCard {
                definition: pack.id_for_oracle(id).unwrap(),
                owner,
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        let game = MagicEngine::new_puzzle(
            MatchId([233; 16]),
            [233; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let objects = game.objects_in(game.location(ZoneKind::Battlefield, None));
        let by_name = |name| {
            *objects
                .iter()
                .find(|&&id| {
                    game.rules_query()
                        .object(id)
                        .and_then(|o| o.representation.card_like())
                        .and_then(crate::state::CardLikeRepresentation::card_definition)
                        .is_some_and(|definition| game.pack.id_for_oracle(name) == Some(definition))
                })
                .unwrap()
        };
        let artifact = by_name("00000000-0000-4000-8000-000000000275");
        let martyr = by_name("00000000-0000-4000-8000-000000000271");
        let proposal = DamageEvent {
            assignments: vec![DamageSourceAssignment {
                source: ObjectReference::Live(artifact),
                combat: false,
                deathtouch: false,
                infect: None,
                recipients: vec![DamageRecipient::Player {
                    game: game.state.active_game_id(),
                    player: b,
                    amount: GameInt::new(3),
                }],
                exceptions: crate::state::DamageExceptions::default(),
            }],
            prevention: vec![],
            results: vec![],
        };
        for choose_multiplier_first in [true, false] {
            let mut answers = Vec::new();
            let mut result = game
                .rules_query()
                .damage_after_prevention(proposal.clone(), &answers)
                .unwrap();
            let mut first = true;
            loop {
                match result {
                    crate::game::prevention::DamageResolution::Choice(choice) => {
                        assert_eq!(choice.player, b);
                        let option = if first {
                            choice.options.iter().find(|option| matches!(option.interception, crate::state::DamageInterception::StaticAbilityForOccurrence { .. }) == choose_multiplier_first).unwrap()
                        } else {
                            &choice.options[0]
                        };
                        answers.push(option.interception);
                        first = false;
                        result = game
                            .rules_query()
                            .damage_with_progress(
                                proposal.clone(),
                                &answers,
                                Some(*choice.progress),
                            )
                            .unwrap();
                    }
                    crate::game::prevention::DamageResolution::Complete { damage, .. } => {
                        assert!(!first, "both effects must have competed");
                        let damage = damage.unwrap();
                        assert!(
                            matches!(damage.assignments[0].recipients.as_slice(), [DamageRecipient::Object { object, amount }] if *object == martyr && amount.get() == 6)
                        );
                        break;
                    }
                }
            }
        }
    }

    #[test]
    fn printed_odd_sources_are_per_occurrence_and_affected_player_controls_order() {
        let pack = CardPack::from_json_lines(include_str!(
            "../../tests/printed_recipient_roots/obosh-sources.jsonl"
        ))
        .unwrap();
        let obosh = pack
            .id_for_oracle("6985c8a9-9299-461b-8bef-bd2b2c739c11")
            .unwrap();
        let a = PlayerId(1);
        let b = PlayerId(2);
        let cards = [a, b]
            .into_iter()
            .map(|owner| PuzzleCard {
                definition: obosh,
                owner,
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        let game = MagicEngine::new_puzzle(
            MatchId([232; 16]),
            [232; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let objects = game.objects_in(game.location(ZoneKind::Battlefield, None));
        let own = *objects
            .iter()
            .find(|&&id| game.rules_query().owner(id) == Some(a))
            .unwrap();
        let other = *objects
            .iter()
            .find(|&&id| game.rules_query().owner(id) == Some(b))
            .unwrap();
        let game_id = game.state.active_game_id();
        let hit = |source, player| DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![DamageRecipient::Player {
                game: game_id,
                player,
                amount: GameInt::new(3),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        };
        let event = DamageEvent {
            assignments: vec![hit(own, b), hit(own, b), hit(other, a)],
            prevention: vec![],
            results: vec![],
        };
        let mut ledger = DamageOccurrenceLedger::from_event(&event).unwrap();
        let initial = offers(game.rules_query(), &ledger).unwrap();
        assert_eq!(
            initial.len(),
            3,
            "two independent hits and one opposing hit"
        );
        let first = initial
            .iter()
            .copied()
            .find(|offer| offer.occurrence == DamageOccurrenceId(1))
            .unwrap();
        assert_eq!(first.effect.source, own);
        assert_eq!(
            (first.affected, first.chooser),
            (DamageAffected::Player(b), b)
        );
        let before = ledger.clone();
        assert!(!apply(game.rules_query(), &mut ledger, a, first).unwrap());
        assert_eq!(
            ledger, before,
            "source controller cannot choose for the damaged opponent"
        );
        assert!(apply(game.rules_query(), &mut ledger, b, first).unwrap());
        assert!(
            !apply(game.rules_query(), &mut ledger, b, first).unwrap(),
            "same effect cannot double the same hit twice"
        );
        let remaining = offers(game.rules_query(), &ledger).unwrap();
        assert_eq!(remaining.len(), 2);
        assert!(
            remaining
                .iter()
                .any(|offer| offer.occurrence == DamageOccurrenceId(2)
                    && offer.effect.source == own
                    && offer.chooser == b)
        );
        assert!(
            remaining
                .iter()
                .any(|offer| offer.occurrence == DamageOccurrenceId(3)
                    && offer.effect.source == other
                    && offer.chooser == a)
        );
        // Exercise the real native replacement driver with its retained
        // per-occurrence answer keys, not just the standalone ledger owner.
        let mut answers = Vec::new();
        let mut result = game
            .rules_query()
            .damage_after_prevention(event.clone(), &answers)
            .unwrap();
        let mut choices_seen = 0;
        loop {
            match result {
                crate::game::prevention::DamageResolution::Choice(choice) => {
                    choices_seen += 1;
                    assert!(choice.options.iter().all(|option| matches!(
                        option.interception,
                        crate::state::DamageInterception::StaticAbilityForOccurrence { .. }
                    )));
                    let crate::state::DamageInterception::StaticAbilityForOccurrence {
                        source,
                        program,
                        ..
                    } = choice.options[0].interception
                    else {
                        unreachable!()
                    };
                    let mut forged = answers.clone();
                    forged.push(
                        crate::state::DamageInterception::StaticAbilityForOccurrence {
                            source,
                            program,
                            occurrence: 99,
                        },
                    );
                    assert!(
                        game.rules_query()
                            .damage_with_progress(
                                event.clone(),
                                &forged,
                                Some((*choice.progress).clone())
                            )
                            .is_err()
                    );
                    answers.push(choice.options[0].interception);
                    result = game
                        .rules_query()
                        .damage_with_progress(event.clone(), &answers, Some(*choice.progress))
                        .unwrap();
                }
                crate::game::prevention::DamageResolution::Complete { damage, .. } => {
                    let damage = damage.unwrap();
                    assert_eq!(damage.assignments.len(), 3);
                    assert!(damage.assignments.iter().all(|hit| matches!(hit.recipients.as_slice(), [DamageRecipient::Player { amount, .. }] if amount.get() == 6)));
                    break;
                }
            }
        }
        assert!(
            choices_seen > 0,
            "duplicate hits expose distinct candidate keys"
        );
    }
}

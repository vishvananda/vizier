use super::*;
use crate::{SemanticDecisionKind, SemanticTargetGroup, SimulationActionKind, SimulationTarget};

const TWIDDLE: &str = "773ad2ef-5acc-49ea-8d85-056330e87039";
const TERRAIN: &str = "7dcbce46-2973-4a9f-93df-95ac41ce668a";
const HACK: &str = "cba229fa-9035-405b-b091-3798898a37ee";
const SLEIGHT: &str = "99dba614-40d3-41c1-a3b2-edc8777b010f";

pub(super) fn action(position: &SemanticPosition, kind: SimulationActionKind) -> SemanticPosition {
    let action = SimulationAction {
        player: position.actor(),
        kind,
    };
    let SemanticTransition::Complete { position, .. } = position
        .fork_after(&action, 4096)
        .unwrap_or_else(|error| panic!("{error:?} for {action:?}"))
    else {
        panic!("work limit")
    };
    *position
}

pub(super) fn answer(position: &SemanticPosition, kind: SemanticDecisionKind) -> SemanticPosition {
    let answer = SemanticDecisionAnswer {
        player: position.actor(),
        kind,
    };
    let SemanticTransition::Complete { position, .. } = position
        .fork_after_answer(&answer, 4096)
        .unwrap_or_else(|error| panic!("{error:?} for {:?}", answer.kind))
    else {
        panic!("work limit")
    };
    *position
}

fn pending(oracle: &str) -> SemanticPosition {
    // Printed rules are retained; free mana costs isolate these decision schemas.
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/scalar-decisions.jsonl"
    )))
    .unwrap();
    let mountain = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .unwrap();
    let spell = pack.id_for_oracle(oracle).unwrap();
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([76; 16]),
        [76; 32],
        pack,
        [
            (PlayerId(1), vec![mountain, spell, mountain]),
            (PlayerId(2), vec![mountain; 3]),
        ],
        2,
    )
    .unwrap();
    let position = HypotheticalPosition::new(engine, 76, BTreeMap::new())
        .into_semantic_position()
        .unwrap();
    let context = position.context(PlayerId(1)).unwrap();
    let land = hand(context)
        .into_iter()
        .find(|handle| {
            position
                .position
                .engine
                .card_definition(context.object(*handle).unwrap())
                == Some(mountain)
        })
        .unwrap();
    let position = action(&position, SimulationActionKind::PlayLand(land));
    let spell = hand(position.context(PlayerId(1)).unwrap())[0];
    let position = action(&position, SimulationActionKind::Cast(spell));
    let request = position
        .observe(PlayerId(1))
        .unwrap()
        .decision
        .as_ref()
        .unwrap();
    let target = position
        .context(PlayerId(1))
        .unwrap()
        .handle(position.observe(PlayerId(1)).unwrap().battlefield[0].handle)
        .unwrap();
    let position = answer(
        &position,
        SemanticDecisionKind::Targets(vec![SemanticTargetGroup {
            group_id: request.groups[0].id,
            targets: vec![SimulationTarget::Card(target)],
            divisions: vec![],
        }]),
    );
    let position = action(&position, SimulationActionKind::Pass);
    action(&position, SimulationActionKind::Pass)
}

#[test]
fn semantic_scalar_answers_execute_both_tap_outcomes_and_all_land_types() {
    for oracle in [TWIDDLE, TERRAIN] {
        let position = pending(oracle);
        let before = position.position.engine.serialization_record();
        let choices = position.pending_answers(1024).unwrap();
        assert!(choices.complete);
        let mut outcomes = 0;
        for choice in choices.choices {
            let next = answer(&position, choice.kind.clone());
            let view = next.observe(PlayerId(1)).unwrap();
            assert!(view.tap_state.is_none() && view.basic_land_type.is_none());
            match choice.kind {
                SemanticDecisionKind::TappedState { tapped, .. } => {
                    outcomes += 1;
                    assert_eq!(view.battlefield[0].tapped, tapped);
                }
                SemanticDecisionKind::BasicLandType(land_type) => {
                    outcomes += 1;
                    let land = view
                        .battlefield
                        .iter()
                        .find(|card| {
                            card.definition
                                == crate::VisiblePermanentDefinition::Card(
                                    next.position
                                        .engine
                                        .pack
                                        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
                                        .unwrap(),
                                )
                        })
                        .unwrap();
                    let object = next
                        .context(PlayerId(1))
                        .unwrap()
                        .object(
                            next.context(PlayerId(1))
                                .unwrap()
                                .handle(land.handle)
                                .unwrap(),
                        )
                        .unwrap();
                    let current = next
                        .position
                        .engine
                        .rules_query()
                        .current_characteristics(object)
                        .unwrap();
                    let expected = next
                        .position
                        .engine
                        .pack
                        .catalog()
                        .registries
                        .subtypes
                        .id_for(land_type.oracle_name())
                        .unwrap();
                    assert!(current.type_line.subtypes.contains(&expected));
                }
                SemanticDecisionKind::CancelTappedState
                | SemanticDecisionKind::CancelBasicLandType => {}
                _ => panic!("scalar choice"),
            }
        }
        assert_eq!(outcomes, if oracle == TWIDDLE { 2 } else { 5 });
        assert_eq!(position.position.engine.serialization_record(), before);
    }
}

/// What a substitution leaves its target as: its subtypes and its rules text
/// as the renderer writes it.
fn text_outcome(
    next: &SemanticPosition,
    target: crate::AnalysisHandle,
) -> (Vec<vizier_content_magic::SubtypeId>, String) {
    let engine = &next.position.engine;
    let object = next.context(PlayerId(1)).unwrap().object(target).unwrap();
    let current = engine
        .rules_query()
        .current_characteristics(object)
        .unwrap();
    let state = engine.state.objects().get(object).unwrap();
    let (text, complete) = engine.project_characteristic_rules_text(state, &current, None);
    assert!(complete);
    let text = text
        .iter()
        .map(|block| {
            block
                .tokens
                .iter()
                .map(|token| token.text.as_str())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" | ");
    (current.type_line.subtypes.to_vec(), text)
}

/// A search is offered one substitution for each different thing the
/// target can become, and every offered one executes. Magical Hack on a
/// Mountain can make it any of four other lands or leave it alone; Sleight
/// of Mind finds no color word on it and can only leave it alone. Every one
/// of the twenty substitutions is executed to find that out, rather than
/// trusting the pruning's own account of which change nothing.
#[test]
fn semantic_scalar_answers_offer_each_distinct_text_outcome_once() {
    for (oracle, outcomes) in [(HACK, 5), (SLEIGHT, 1)] {
        let position = pending(oracle);
        let before = position.position.engine.serialization_record();
        let request = position
            .observe(PlayerId(1))
            .unwrap()
            .text_word
            .clone()
            .unwrap();
        let target = position
            .context(PlayerId(1))
            .unwrap()
            .handle(request.target)
            .unwrap();
        let mut every = BTreeMap::new();
        for substitution in request.bounded_values(1024).unwrap().choices {
            let next = answer(
                &position,
                SemanticDecisionKind::TextWord {
                    target,
                    substitution,
                },
            );
            every
                .entry(text_outcome(&next, target))
                .or_insert_with(Vec::new)
                .push(substitution);
        }
        assert_eq!(every.len(), outcomes);
        let choices = position.pending_answers(1024).unwrap();
        assert!(choices.complete);
        let mut offered = BTreeMap::new();
        for choice in choices.choices {
            let next = answer(&position, choice.kind.clone());
            assert!(next.observe(PlayerId(1)).unwrap().text_word.is_none());
            let SemanticDecisionKind::TextWord { substitution, .. } = choice.kind else {
                panic!("text word choice");
            };
            let object = next.context(PlayerId(1)).unwrap().object(target).unwrap();
            let current = next
                .position
                .engine
                .rules_query()
                .current_characteristics(object)
                .unwrap();
            assert!(current.text_substitutions.contains(&substitution));
            assert!(
                offered
                    .insert(text_outcome(&next, target), substitution)
                    .is_none(),
                "two offered substitutions reach one outcome"
            );
        }
        assert_eq!(
            offered.keys().collect::<Vec<_>>(),
            every.keys().collect::<Vec<_>>()
        );
        assert_eq!(position.position.engine.serialization_record(), before);
    }
}

#[test]
fn semantic_scalar_prefixes_ignore_local_fences_and_reject_wrong_stage_or_target() {
    use crate::game::analysis::semantic_choices::{answers, command};
    for oracle in [TWIDDLE, TERRAIN, HACK, SLEIGHT] {
        let position = pending(oracle);
        let first =
            Context::from_engine(&position.position.engine, &BTreeMap::new(), PlayerId(1)).unwrap();
        let mut second =
            Context::from_engine(&position.position.engine, &BTreeMap::new(), PlayerId(1)).unwrap();
        if let Some(request) = &mut second.view.tap_state {
            request.id = vizier_core::DecisionId(999);
            request.revision = vizier_core::StateRevision(888);
        }
        if let Some(request) = &mut second.view.text_word {
            request.id = vizier_core::DecisionId(999);
            request.revision = vizier_core::StateRevision(888);
        }
        if let Some(request) = &mut second.view.basic_land_type {
            request.id = vizier_core::DecisionId(999);
            request.revision = vizier_core::StateRevision(888);
            request.options.reverse();
        }
        for limit in [0, 1, 2, 5, 20, 21, 1024] {
            let left = answers(&first, limit).unwrap();
            assert_eq!(left, answers(&second, limit).unwrap());
            assert!(left.choices.len() <= limit);
        }
        assert!(matches!(
            answers(&first, 1025),
            Err(SimulationError::WorkBudget)
        ));
        let all = answers(&first, 1024).unwrap();
        for choice in &all.choices {
            assert!(command(&second, choice).is_ok());
            let mut forged = choice.clone();
            forged.player = PlayerId(2);
            assert!(command(&second, &forged).is_err());
            if let SemanticDecisionKind::TappedState { target, .. }
            | SemanticDecisionKind::TextWord { target, .. } = &mut forged.kind
            {
                forged.player = PlayerId(1);
                *target = AnalysisHandle(u64::MAX);
                assert!(command(&second, &forged).is_err());
            }
        }
        let wrong_stage = SemanticDecisionAnswer {
            player: PlayerId(1),
            kind: SemanticDecisionKind::CancelVariables,
        };
        assert!(command(&second, &wrong_stage).is_err());
        if let Some(request) = &mut second.view.tap_state {
            request.cancelable = false;
        }
        if let Some(request) = &mut second.view.text_word {
            request.cancelable = false;
        }
        if let Some(request) = &mut second.view.basic_land_type {
            request.cancelable = false;
        }
        for choice in all.choices.iter().filter(|answer| {
            matches!(
                answer.kind,
                SemanticDecisionKind::CancelTappedState
                    | SemanticDecisionKind::CancelTextWord
                    | SemanticDecisionKind::CancelBasicLandType
            )
        }) {
            assert!(command(&second, choice).is_err());
        }
    }
}

#[test]
fn semantic_scalar_text_answers_reject_same_words_and_wrong_domains() {
    use crate::state::{Color, TextWordSubstitution};
    use vizier_content_magic::BasicLandType;
    let position = pending(SLEIGHT);
    let target = position
        .context(PlayerId(1))
        .unwrap()
        .handle(
            position
                .observe(PlayerId(1))
                .unwrap()
                .text_word
                .as_ref()
                .unwrap()
                .target,
        )
        .unwrap();
    for substitution in [
        TextWordSubstitution::Color {
            from: Color::Blue,
            to: Color::Blue,
        },
        TextWordSubstitution::BasicLandType {
            from: BasicLandType::Plains,
            to: BasicLandType::Island,
        },
    ] {
        assert!(
            position
                .fork_after_answer(
                    &SemanticDecisionAnswer {
                        player: PlayerId(1),
                        kind: SemanticDecisionKind::TextWord {
                            target,
                            substitution
                        },
                    },
                    4096
                )
                .is_err()
        );
    }
}

/// Replacing a land word the target does not have leaves it exactly as it
/// was. A Mountain told "Plains becomes Swamp" gained Swamp's mana ability
/// beside its own, and tapped for black.
#[test]
fn an_absent_land_word_grants_no_mana_ability() {
    use crate::state::TextWordSubstitution;
    use vizier_content_magic::BasicLandType;
    let position = pending(HACK);
    let request = position
        .observe(PlayerId(1))
        .unwrap()
        .text_word
        .clone()
        .unwrap();
    let target = position
        .context(PlayerId(1))
        .unwrap()
        .handle(request.target)
        .unwrap();
    let object = position
        .context(PlayerId(1))
        .unwrap()
        .object(target)
        .unwrap();
    let before = position
        .position
        .engine
        .rules_query()
        .current_characteristics(object)
        .unwrap();
    let next = answer(
        &position,
        SemanticDecisionKind::TextWord {
            target,
            substitution: TextWordSubstitution::BasicLandType {
                from: BasicLandType::Plains,
                to: BasicLandType::Swamp,
            },
        },
    );
    let after = next
        .position
        .engine
        .rules_query()
        .current_characteristics(object)
        .unwrap();
    assert_eq!(after.abilities, before.abilities);
    assert_eq!(after.type_line.subtypes, before.type_line.subtypes);
}

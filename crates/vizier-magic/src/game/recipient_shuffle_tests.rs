use super::*;
use crate::game::shuffle;
use crate::recipient::{CURSOR_SCHEMA, ObservationHeader, Position, StreamScope};
use crate::state::{GameInstanceId, MagicEventKind};
use crate::{CardPack, SemanticRegionHandle};
use vizier_core::{Hash256, MatchId};

fn engine(seed: u8, copies: usize) -> MagicEngine {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/vertical-slice.jsonl"
    )))
    .unwrap();
    let forest = pack
        .id_for_oracle("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6")
        .unwrap();
    MagicEngine::new_with_opening_hands(
        MatchId([7; 16]),
        [seed; 32],
        pack,
        [
            (PlayerId(1), vec![forest; copies]),
            (PlayerId(2), vec![forest; copies]),
        ],
        0,
    )
    .unwrap()
}

fn event(engine: &MagicEngine) -> RegionShuffleEvent {
    let MagicEventKind::RegionShuffled(event) =
        shuffle::library_event(&engine.state, PlayerId(1)).unwrap()
    else {
        panic!("expected production library shuffle");
    };
    *event
}

#[test]
fn production_shuffles_disclose_only_the_public_library_owner() {
    let first = engine(3, 8);
    let second = engine(91, 8);
    let a = event(&first);
    let b = event(&second);
    assert_ne!(a.rng_before, b.rng_before);
    assert_ne!(a.after, b.after);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let observed = first.recipient_library_shuffle(viewer, &a).unwrap();
        assert_eq!(observed.owner, PlayerId(1));
        assert_eq!(
            observed,
            second.recipient_library_shuffle(viewer, &b).unwrap()
        );
        let payload = observed
            .bind(|owner| {
                assert_eq!(owner, PlayerId(1));
                Some(SemanticLocation {
                    region: SemanticRegionHandle(5),
                    container: None,
                })
            })
            .unwrap();
        assert_eq!(payload.change, KnowledgeChange::RandomizeOrder);
        let scope = StreamScope {
            session: [1; 16],
            recipient: viewer,
            rules: Hash256([2; 32]),
            content: Hash256([3; 32]),
            schema: CURSOR_SCHEMA,
        };
        let previous = Position {
            sequence: 0,
            digest: Hash256::ZERO,
        };
        let twin = second
            .recipient_library_shuffle(viewer, &b)
            .unwrap()
            .bind(|_| Some(payload.location))
            .unwrap();
        assert_eq!(
            ObservationHeader::for_payload(scope, previous, &payload),
            ObservationHeader::for_payload(scope, previous, &twin)
        );
    }
}

#[test]
fn empty_and_single_card_shuffles_are_still_observable_operations() {
    for count in [0, 1] {
        let engine = engine(3, count);
        let event = event(&engine);
        assert!(event.draws.is_empty());
        assert_eq!(event.before, event.after);
        assert_eq!(
            engine.recipient_library_shuffle(PlayerId(2), &event),
            Ok(ObservedLibraryShuffle { owner: PlayerId(1) })
        );
    }
}

#[test]
fn library_shuffle_resolves_for_the_bound_player() {
    use crate::game::test_support::{FOREST, MOUNTAIN, setup_battlefield};
    use crate::{AbilityActivation, MagicCommand, MagicOutcome, ManaAbilityActivation, Target};

    let sources =
        include_str!("../../../../fixtures/cards/foundation/library-movement-exemplars.jsonl");
    let controller = PlayerId(1);
    for target in [None, Some(controller), Some(PlayerId(2))] {
        let oracle = if target.is_none() {
            "c0ea83ab-f62e-43ee-b7ad-ddbbc8916632"
        } else {
            "cef9e0d3-5e28-4c5f-88fc-0d78af5a4db1"
        };
        let (mut engine, _, mut driver, cards, _) =
            setup_battlefield(MatchId([27; 16]), sources, &[oracle, MOUNTAIN, FOREST], &[]);
        let [source, mountain, forest] = cards.as_slice() else {
            panic!("the source and mana producers must be on the battlefield");
        };
        if target.is_none() {
            driver.finish_turn(&mut engine);
            driver.finish_turn(&mut engine);
        }
        for mana_source in std::iter::once(mountain).chain(target.is_none().then_some(forest)) {
            driver.commit(
                &mut engine,
                controller,
                MagicCommand::ActivateManaAbility {
                    activation: ManaAbilityActivation {
                        source: *mana_source,
                        ability_ordinal: 0,
                        mana_kind: None,
                        counters_removed: None,
                        sacrifice: None,
                    },
                },
            );
        }
        let activation = MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: *source,
                ability_ordinal: 0,
            },
        };
        if let Some(target) = target {
            let MagicOutcome::Suspended(decision) =
                driver.submit(&mut engine, controller, activation, String::new())
            else {
                panic!("the target must be announced before payment");
            };
            let answer = decision.choose_single(Target::Player(target)).unwrap();
            driver.commit(&mut engine, controller, answer);
        } else {
            driver.commit(&mut engine, controller, activation);
        }
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        let shuffles = engine
            .batches()
            .last()
            .unwrap()
            .events
            .iter()
            .filter_map(|event| {
                if let MagicEventKind::RegionShuffled(shuffle) = &event.kind {
                    Some(
                        engine
                            .recipient_library_shuffle(controller, shuffle)
                            .unwrap(),
                    )
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(
            shuffles,
            [ObservedLibraryShuffle {
                owner: target.unwrap_or(controller)
            }]
        );
    }
}

#[test]
fn source_rejects_wrong_recipient_game_and_domain() {
    let engine = engine(3, 8);
    let mut event = event(&engine);
    let observed = engine
        .recipient_library_shuffle(PlayerId(1), &event)
        .unwrap();
    assert!(observed.bind(|_| None).is_none());
    assert!(
        observed
            .bind(|_| Some(SemanticLocation {
                region: SemanticRegionHandle(5),
                container: Some(crate::SemanticContainerHandle(1)),
            }))
            .is_none()
    );
    assert_eq!(
        engine.recipient_library_shuffle(PlayerId(99), &event),
        Err(RecipientShuffleError::InvalidRecipient)
    );
    let original_game = event.game;
    event.game = GameInstanceId::from_index(u32::MAX);
    assert_eq!(
        engine.recipient_library_shuffle(PlayerId(1), &event),
        Err(RecipientShuffleError::DifferentGame)
    );
    event.game = original_game;
    event.region = engine.location(ZoneKind::Hand, Some(PlayerId(1))).region;
    assert_eq!(
        engine.recipient_library_shuffle(PlayerId(1), &event),
        Err(RecipientShuffleError::UnsupportedDomain)
    );
}

#[test]
fn shuffle_exclusion_permutes_only_other_incarnations_and_authenticates_replay() {
    use crate::game::command::boundary_event;
    use crate::state::{
        CauseRef, EventApplyError, KnowledgeMask, LibraryEdit, LibraryShuffle, ResolutionMutation,
        RuleTag, RulesSource,
    };

    let engine = engine(3, 8);
    let owner = PlayerId(1);
    let initial = event(&engine).before;
    let excluded = initial[2];
    let other_library = engine.location(ZoneKind::Library, Some(PlayerId(2)));
    let elsewhere = engine.objects_in(other_library)[0];
    let source = RulesSource::Rule(RuleTag(1));
    let cause = CauseRef::Rule(RuleTag(1));
    let viewer = PlayerId(2);
    let reveal =
        crate::game::knowledge::objects_mutation(&engine, &source, viewer, &[initial[0], excluded])
            .unwrap()
            .unwrap();
    let (preview, events) = engine
        .preview_initial_mutations(
            &engine.state,
            source.clone(),
            cause,
            vec![
                ResolutionMutation::Events(vec![reveal]),
                ResolutionMutation::Library(LibraryEdit::Shuffle(LibraryShuffle {
                    player: owner,
                    excluded: vec![elsewhere, excluded, excluded],
                })),
            ],
        )
        .unwrap();
    let partial = events
        .iter()
        .find_map(|event| match &event.kind {
            MagicEventKind::RegionShuffled(shuffle) => Some(shuffle.clone()),
            _ => None,
        })
        .expect("production shuffle");
    let grants = &preview.active_instance().knowledge.viewers[&viewer].object_grants;
    assert!(grants.iter().all(|grant| grant.object != initial[0]));
    let known = grants
        .iter()
        .find(|grant| grant.object == excluded)
        .unwrap();
    assert!(known.facts.contains(KnowledgeMask::DEFINITION));
    assert!(!known.facts.contains(KnowledgeMask::POSITION));
    assert!(!known.facts.contains(KnowledgeMask::ORDER));

    let eligible = |objects: &[vizier_core::ObjectId]| {
        objects
            .iter()
            .copied()
            .filter(|card| *card != excluded)
            .collect::<Vec<_>>()
    };
    let mut rng = vizier_core::DeterministicRng::from_snapshot(partial.rng_before);
    let (after, draws) = shuffle::shuffled_objects(&eligible(&initial), &[], &mut rng).unwrap();
    assert_eq!(partial.excluded, [excluded]);
    assert_eq!(partial.after[2], excluded);
    assert_eq!(eligible(&partial.after), after);
    assert_eq!(partial.draws, draws);
    assert_eq!(partial.rng_after, rng.snapshot());
    assert_eq!(
        engine.recipient_library_shuffle(PlayerId(2), &partial),
        Ok(ObservedLibraryShuffle { owner })
    );

    let commit = |state: &mut crate::state::MagicState, value| {
        let event = boundary_event(
            state,
            RulesSource::Rule(RuleTag(1)),
            CauseRef::Rule(RuleTag(1)),
            None,
            MagicEventKind::RegionShuffled(value),
        );
        crate::state::apply_committed_event(state, &event)
    };
    let mut replay = engine.state.clone();
    commit(&mut replay, partial.clone()).unwrap();
    assert_eq!(
        replay
            .active_instance()
            .regions
            .get(partial.region)
            .unwrap()
            .loose_objects,
        partial.after
    );
    let mut bad_position = partial.clone();
    bad_position.after.swap(0, 2);
    let mut bad_exclusion = partial.clone();
    bad_exclusion.excluded = vec![elsewhere];
    let mut repeated_exclusion = partial.clone();
    repeated_exclusion.excluded.push(excluded);
    let mut bad_draw = partial;
    bad_draw.draws.pop();
    for tampered in [bad_position, bad_exclusion, repeated_exclusion, bad_draw] {
        let mut replay = engine.state.clone();
        assert_eq!(
            commit(&mut replay, tampered),
            Err(EventApplyError::InvalidShuffle)
        );
        assert_eq!(replay, engine.state);
    }
}

#[test]
fn ordered_library_edits_place_exact_cards_after_shuffling() {
    use crate::state::{
        CauseRef, LibraryEdit, LibraryEnd, LibraryReorder, LibraryShuffle, ResolutionMutation,
        RuleTag, RulesSource,
    };

    let engine = engine(3, 8);
    let player = PlayerId(1);
    let initial = event(&engine).before;
    let chosen = [initial[1], initial[4]];
    for end in [LibraryEnd::Top, LibraryEnd::Bottom] {
        let (_, events) = engine
            .preview_initial_mutations(
                &engine.state,
                RulesSource::Rule(RuleTag(1)),
                CauseRef::Rule(RuleTag(1)),
                vec![
                    ResolutionMutation::Library(LibraryEdit::Shuffle(LibraryShuffle {
                        player,
                        excluded: chosen.to_vec(),
                    })),
                    ResolutionMutation::Library(LibraryEdit::Reorder(LibraryReorder {
                        deck: crate::state::ReorderedDeck::Library,
                        player,
                        objects: chosen.to_vec(),
                        end,
                        random: false,
                    })),
                ],
            )
            .unwrap();
        let [shuffle, reorder] = events.as_slice() else {
            panic!("expected one shuffle and one reorder");
        };
        let (MagicEventKind::RegionShuffled(shuffle), MagicEventKind::RegionReordered(reorder)) =
            (&shuffle.kind, &reorder.kind)
        else {
            panic!("library edits must commit in instruction order");
        };
        assert_eq!(reorder.before, shuffle.after);
        let unaffected = |objects: &[vizier_core::ObjectId]| {
            objects
                .iter()
                .copied()
                .filter(|id| !chosen.contains(id))
                .collect::<Vec<_>>()
        };
        assert_eq!(unaffected(&reorder.after), unaffected(&shuffle.after));
        let edge = match end {
            LibraryEnd::Top => &reorder.after[reorder.after.len() - 2..],
            LibraryEnd::Bottom => &reorder.after[..2],
        };
        assert_eq!(edge, [chosen[1], chosen[0]]);
    }
}

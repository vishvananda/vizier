use super::spell::{mana, recipe, source};
use super::*;
use crate::state::{ManaKind, StackChoices};
use crate::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome, Target};
use vizier_core::{ActorId, ClientCommandId};

fn choices(engine: &MagicEngine, object: ObjectId) -> &StackChoices {
    match &engine.state.active_object(object).unwrap().role {
        ObjectRole::Spell(spell) => &spell.choices,
        ObjectRole::StackAbility(ability) => &ability.choices,
        _ => panic!("announcement"),
    }
}
fn replacement(engine: &MagicEngine, object: ObjectId, targets: Vec<Target>) -> PositionEdit {
    PositionEdit::RetargetStack {
        object,
        groups: vec![EditorTargetReplacement {
            occurrence: choices(engine, object).target_groups[0].occurrence,
            targets,
        }],
    }
}
fn pass(engine: &mut MagicEngine) {
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("priority")
    };
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 400),
        actor: ActorId(u64::from(holder.0)),
        player: holder,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    let outcome = engine.submit(meta, MagicCommand::PassPriority);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}
fn roots(engine: &MagicEngine) -> Vec<MagicEngine> {
    let mut roots = vec![
        engine.clone(),
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .unwrap(),
    ];
    for player in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(player).unwrap();
        let mut hypothesis = crate::SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(player).unwrap(),
            ..Default::default()
        };
        for seat in [PlayerId(1), PlayerId(2)] {
            hypothesis.libraries.insert(seat, vec![]);
            hypothesis.hands.insert(seat, vec![]);
            hypothesis.outside_game.insert(seat, vec![]);
        }
        for snapshot in &graph.snapshots {
            if !matches!(
                snapshot.incarnation,
                crate::SemanticIncarnation::Departed(_)
            ) || snapshot.representation.is_token()
            {
                continue;
            }
            let definition = snapshot.representation.card_definition().unwrap();
            if let Some(row) = graph
                .battlefield
                .iter()
                .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
                .find(|row| {
                    row.owner == snapshot.owner
                        && row.representation.card_definition() == Some(definition)
                })
            {
                hypothesis.successors.insert(snapshot.handle, row.handle);
            } else {
                hypothesis
                    .retired_successors
                    .insert(snapshot.handle, definition);
            }
        }
        let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([199; 16]),
            [200; 32],
            engine.pack.clone(),
            &graph,
            &hypothesis,
        )
        .unwrap();
        assert_eq!(root.semantic_reference_graph(player).unwrap(), graph);
        roots.push(root);
    }
    roots
}

#[test]
fn retargeted_spell_copy_preserves_payload_and_resolves_in_checkpoint_and_both_recipient_roots() {
    let source = source();
    let before = source.serialization_record();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::ConstructSpell(recipe(
                &source,
                "Editor Renewal",
            ))],
        )
        .unwrap();
    let original = draft.engine().stack_objects()[0];
    draft
        .apply(
            1,
            &[PositionEdit::CopyStackSpell {
                object: original,
                controller: PlayerId(2),
            }],
        )
        .unwrap();
    let copied = draft.engine().stack_objects()[1];
    let original_payload = draft
        .engine()
        .state
        .active_object(original)
        .unwrap()
        .clone();
    let mut expected = draft.engine().state.active_object(copied).unwrap().clone();
    let edit = replacement(draft.engine(), copied, vec![Target::Player(PlayerId(1))]);
    let options = draft.discover_stack_targets(2, copied, None).unwrap();
    assert!(options.validation_error.is_none());
    assert_eq!(options.groups[0].current, vec![Target::Player(PlayerId(2))]);
    assert!(
        options.groups[0]
            .candidates
            .contains(&Target::Player(PlayerId(1)))
    );
    draft.apply(2, &[edit]).unwrap();
    let ObjectRole::Spell(payload) = &mut expected.role else {
        panic!("spell")
    };
    payload.choices.target_groups[0].targets = vec![crate::state::TargetRef::Player(PlayerId(1))];
    assert_eq!(
        draft.engine().state.active_object(copied).unwrap(),
        &expected
    );
    assert_eq!(
        draft.engine().state.active_object(original).unwrap(),
        &original_payload
    );
    let fork = draft.fork(3, MatchId([197; 16])).unwrap();
    let mut games = roots(&fork);
    for game in &mut games {
        for _ in 0..4 {
            pass(game);
        }
        assert!(game.stack_objects().is_empty());
        for player in [PlayerId(1), PlayerId(2)] {
            assert_eq!(game.player(player).unwrap().life, 23_i64.into());
        }
    }
    assert_eq!(games[0].state, games[1].state);
    for (index, player) in [(2, PlayerId(1)), (3, PlayerId(2))] {
        assert_eq!(
            games[index].semantic_reference_graph(player).unwrap(),
            games[0].semantic_reference_graph(player).unwrap()
        );
    }
    assert_eq!(
        MagicEngine::production_replay(games[0].initial_state().clone(), games[0].batches())
            .unwrap(),
        games[0].state
    );
    assert_eq!(source.serialization_record(), before);
}

#[test]
fn target_slot_edits_preserve_divisions_and_allow_retaining_a_departed_target() {
    let source = source();
    let mut draft = source.begin_position_edit().unwrap();
    let bear = source.pack.id_for_name("Editor Bear").unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::Add {
                definition: bear,
                owner: PlayerId(1),
                destination: EditorZone::Battlefield,
                placement: RegionPlacement::Top,
            }],
        )
        .unwrap();
    let target = draft
        .engine()
        .objects_in(draft.engine().location(ZoneKind::Battlefield, None))[0];
    let mut spell = recipe(&source, "Editor Division");
    spell.paid_mana = vec![mana(ManaKind::Red, 1), mana(ManaKind::Blue, 4)];
    spell.targets[0].targets = vec![Target::Object(target), Target::Player(PlayerId(2))];
    spell.targets[0].divisions = vec![1, 3];
    draft
        .apply(1, &[PositionEdit::ConstructSpell(spell)])
        .unwrap();
    let spell = draft.engine().stack_objects()[0];
    let before = choices(draft.engine(), spell).clone();
    draft
        .apply(2, &[PositionEdit::Remove { object: target }])
        .unwrap();
    let edit = replacement(
        draft.engine(),
        spell,
        vec![Target::Object(target), Target::Player(PlayerId(1))],
    );
    draft.apply(3, &[edit]).unwrap();
    let after = choices(draft.engine(), spell);
    assert_eq!(after.divisions, before.divisions);
    assert_eq!(
        after.target_groups[0].occurrence,
        before.target_groups[0].occurrence
    );
    let state = draft.engine().serialization_record();
    // Moving a departed target to a different slot must not launder its legality.
    let invalid = replacement(
        draft.engine(),
        spell,
        vec![Target::Player(PlayerId(1)), Target::Object(target)],
    );
    assert_eq!(
        draft.apply(4, &[invalid]),
        Err(PositionEditError::InvalidStackTargets)
    );
    assert_eq!(draft.engine().serialization_record(), state);
    let fork = draft.fork(4, MatchId([196; 16])).unwrap();
    for mut game in roots(&fork) {
        pass(&mut game);
        pass(&mut game);
        assert_eq!(game.player(PlayerId(1)).unwrap().life, 17_i64.into());
        assert_eq!(game.player(PlayerId(2)).unwrap().life, 20_i64.into());
    }
}

#[test]
fn invalid_replacements_and_stale_queries_refuse_atomically() {
    let source = source();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::ConstructSpell(recipe(
                &source,
                "Editor Renewal",
            ))],
        )
        .unwrap();
    let object = draft.engine().stack_objects()[0];
    let state = draft.engine().serialization_record();
    for targets in [
        vec![],
        vec![Target::Player(PlayerId(1)), Target::Player(PlayerId(2))],
        vec![Target::Object(object)],
        vec![Target::Player(PlayerId(99))],
    ] {
        let edit = replacement(draft.engine(), object, targets);
        assert!(
            draft
                .apply(
                    1,
                    &[
                        PositionEdit::Life {
                            player: PlayerId(1),
                            value: 9.into()
                        },
                        edit
                    ]
                )
                .is_err()
        );
        assert_eq!(draft.engine().serialization_record(), state);
        assert_eq!(draft.revision(), 1);
    }
    let occurrence = choices(draft.engine(), object).target_groups[0].occurrence;
    let invalid = [EditorTargetReplacement {
        occurrence,
        targets: vec![Target::Player(PlayerId(99))],
    }];
    assert_eq!(
        draft
            .discover_stack_targets(1, object, Some(&invalid))
            .unwrap()
            .validation_error,
        Some(PositionEditError::InvalidStackTargets)
    );
    assert_eq!(
        draft.discover_stack_targets(0, object, None),
        Err(PositionEditError::StaleRevision)
    );
    assert_eq!(draft.engine().serialization_record(), state);
}

fn ability_fixture(triggered: bool) -> MagicEngine {
    let pack=CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006961","name":"Retarget Herald","layout":"normal","mana_cost":"{0}","type_line":"Creature — Goblin","oracle_text":"When this creature enters, it deals 1 damage to any target.","power":"1","toughness":"1"}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006962","name":"Retarget Fanatic","layout":"normal","mana_cost":"{R}","type_line":"Creature — Goblin","oracle_text":"Sacrifice this creature: This creature deals 1 damage to any target.","power":"1","toughness":"1"}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006963","name":"Retarget Veil","layout":"normal","mana_cost":"{0}","type_line":"Creature — Goblin","oracle_text":"Shroud","keywords":["Shroud"],"power":"1","toughness":"1"}"#, "\n",
    )).unwrap();
    let definition = pack
        .id_for_name(if triggered {
            "Retarget Herald"
        } else {
            "Retarget Fanatic"
        })
        .unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([191; 16]),
        [192; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: if triggered {
                    ZoneKind::Hand
                } else {
                    ZoneKind::Battlefield
                },
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let object = engine.state.active_objects().next().unwrap().0;
    let meta = |engine: &MagicEngine| {
        let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
            panic!("priority")
        };
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(engine.state.revision.0 + 600),
            actor: ActorId(u64::from(holder.0)),
            player: holder,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        }
    };
    let mut command = meta(&engine);
    let outcome = if triggered {
        assert!(matches!(
            engine.submit(command, MagicCommand::CastSpell { object }),
            MagicOutcome::Committed(_)
        ));
        pass(&mut engine);
        command = meta(&engine);
        engine.submit(command, MagicCommand::PassPriority)
    } else {
        engine.submit(
            command,
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: object,
                    ability_ordinal: 0,
                },
            },
        )
    };
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ),
        "{outcome:?}"
    );
    let choice = engine
        .pending_target_decision()
        .expect("announced target choice");
    command = engine.in_flight.as_ref().expect("target continuation").meta;
    command.player = choice.authority;
    command.actor = ActorId(u64::from(choice.authority.0));
    let selected = engine.submit(
        command,
        choice.choose_single(Target::Player(PlayerId(1))).unwrap(),
    );
    assert!(
        matches!(selected, MagicOutcome::Committed(_)),
        "{selected:?}; triggered={triggered}"
    );
    assert_eq!(engine.stack_objects().len(), 1);
    engine
}

#[test]
fn activated_and_triggered_copies_retarget_after_source_departure_without_new_triggers() {
    for triggered in [false, true] {
        let source = ability_fixture(triggered);
        let before = source.serialization_record();
        let original = source.stack_objects()[0];
        let mut draft = source.begin_position_edit().unwrap();
        let mut edits = vec![];
        if triggered {
            let permanent = source.objects_in(source.location(ZoneKind::Battlefield, None))[0];
            edits.push(PositionEdit::Remove { object: permanent });
        }
        edits.push(PositionEdit::CopyStackAbility {
            object: original,
            controller: PlayerId(2),
        });
        edits.push(PositionEdit::RemoveStack { object: original });
        draft.apply(0, &edits).unwrap();
        let object = draft.engine().stack_objects()[0];
        let role = draft
            .engine()
            .state
            .active_object(object)
            .unwrap()
            .role
            .clone();
        let edit = replacement(draft.engine(), object, vec![Target::Player(PlayerId(2))]);
        let rules = draft.engine().active_game().rules_history.clone();
        draft.apply(1, &[edit]).unwrap();
        let mut expected = role;
        let ObjectRole::StackAbility(ability) = &mut expected else {
            panic!("ability")
        };
        ability.choices.target_groups[0].targets =
            vec![crate::state::TargetRef::Player(PlayerId(2))];
        assert!(matches!(
            ability.source,
            crate::state::ObjectReference::LastKnown(_)
        ));
        assert_eq!(
            draft.engine().state.active_object(object).unwrap().role,
            expected
        );
        assert_eq!(draft.engine().active_game().rules_history, rules);
        let fork = draft.fork(2, MatchId([193; 16])).unwrap();
        let mut games = roots(&fork);
        for game in &mut games {
            pass(game);
            pass(game);
            assert_eq!(game.player(PlayerId(1)).unwrap().life, 20_i64.into());
            assert_eq!(game.player(PlayerId(2)).unwrap().life, 19_i64.into());
            assert!(game.stack_objects().is_empty());
        }
        assert_eq!(games[0].state, games[1].state);
        for (index, player) in [(2, PlayerId(1)), (3, PlayerId(2))] {
            assert_eq!(
                games[index].semantic_reference_graph(player).unwrap(),
                games[0].semantic_reference_graph(player).unwrap()
            );
        }
        assert_eq!(source.serialization_record(), before);
    }
}

#[test]
fn new_targets_obey_shroud_and_cannot_select_the_spell_itself() {
    let original = ability_fixture(false);
    let mut draft = original.begin_position_edit().unwrap();
    let object = original.stack_objects()[0];
    let veil = original.pack.id_for_name("Retarget Veil").unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::Add {
                definition: veil,
                owner: PlayerId(2),
                destination: EditorZone::Battlefield,
                placement: RegionPlacement::Top,
            }],
        )
        .unwrap();
    let protected = draft
        .engine()
        .objects_in(draft.engine().location(ZoneKind::Battlefield, None))[0];
    let options = draft.discover_stack_targets(1, object, None).unwrap();
    assert!(
        !options.groups[0]
            .candidates
            .contains(&Target::Object(protected))
    );
    let edit = replacement(draft.engine(), object, vec![Target::Object(protected)]);
    assert_eq!(
        draft.apply(1, &[edit]),
        Err(PositionEditError::InvalidStackTargets)
    );

    let source = source();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::ConstructSpell(recipe(
                &source,
                "Editor Renewal",
            ))],
        )
        .unwrap();
    let renewal = draft.engine().stack_objects()[0];
    let mut counter = recipe(&source, "Editor Counter");
    counter.paid_mana = vec![mana(ManaKind::Blue, 1)];
    counter.targets[0].targets = vec![Target::Object(renewal)];
    draft
        .apply(1, &[PositionEdit::ConstructSpell(counter)])
        .unwrap();
    let counter = draft.engine().stack_objects()[1];
    let options = draft.discover_stack_targets(2, counter, None).unwrap();
    assert!(
        options.groups[0]
            .candidates
            .contains(&Target::Object(renewal))
    );
    assert!(
        !options.groups[0]
            .candidates
            .contains(&Target::Object(counter))
    );
    let edit = replacement(draft.engine(), counter, vec![Target::Object(counter)]);
    assert_eq!(
        draft.apply(2, &[edit]),
        Err(PositionEditError::InvalidStackTargets)
    );
}

use super::*;
use crate::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome};
use vizier_core::{ActorId, ClientCommandId};

#[path = "editor_stack_ability_copy_tests.rs"]
mod ability_copy;
#[path = "editor_stack_copy_tests.rs"]
mod copy;

fn meta(engine: &MagicEngine) -> MagicCommandMeta {
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("priority")
    };
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 100),
        actor: ActorId(u64::from(holder.0)),
        player: holder,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    }
}

fn cast(engine: &mut MagicEngine, name: &str, target: crate::Target) {
    let object = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .find(|id| engine.card_definition(*id) == engine.pack.id_for_name(name))
        .unwrap();
    let command = meta(engine);
    let MagicOutcome::Suspended(choice) =
        engine.submit(command, MagicCommand::CastSpell { object })
    else {
        panic!("target choice")
    };
    let outcome = engine.submit(command, choice.choose_single(target).unwrap());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn stack_position() -> MagicEngine {
    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006921","name":"Stack Renewal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target player gains 3 life."}"#, "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000006922","name":"Stack Refusal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Counter target spell."}"#, "\n",
    )).unwrap();
    let cards = ["Stack Renewal", "Stack Refusal"]
        .into_iter()
        .map(|name| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: PlayerId(1),
            zone: ZoneKind::Hand,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([71; 16]),
        [72; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    cast(
        &mut engine,
        "Stack Renewal",
        crate::Target::Player(PlayerId(1)),
    );
    let spell = engine.stack_objects()[0];
    cast(&mut engine, "Stack Refusal", crate::Target::Object(spell));
    engine
}

fn pass(engine: &mut MagicEngine) {
    let result = engine.submit(meta(engine), MagicCommand::PassPriority);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

#[test]
fn reordered_targeted_spells_retain_payloads_and_restore_for_real_resolution() {
    let source = stack_position();
    let original = source.serialization_record();
    let mut order = source.stack_objects().to_vec();
    order.reverse();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[PositionEdit::ReorderStack {
                objects: order.clone(),
            }],
        )
        .unwrap();
    assert_eq!(draft.engine().stack_objects(), order);
    for id in &order {
        assert_eq!(
            draft.engine().state.active_object(*id),
            source.state.active_object(*id)
        );
    }
    let mut fork = draft.fork(1, MatchId([73; 16])).unwrap();
    let mut restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    for _ in 0..4 {
        pass(&mut fork);
        pass(&mut restored);
    }
    assert!(fork.stack_objects().is_empty());
    assert_eq!(fork.player(PlayerId(1)).unwrap().life, 23_i64.into());
    assert_eq!(fork.state, restored.state);
    assert_eq!(source.serialization_record(), original);
}

#[test]
fn retiring_a_targeted_spell_leaves_the_counterspell_to_fail_normally() {
    let source = stack_position();
    let before = source.serialization_record();
    let spell = source.stack_objects()[0];
    let counter = source.stack_objects()[1];
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(0, &[PositionEdit::RemoveStack { object: spell }])
        .unwrap();
    assert_eq!(draft.engine().stack_objects(), [counter]);
    assert!(
        draft
            .engine()
            .player(PlayerId(1))
            .unwrap()
            .outside_game
            .is_empty()
    );
    let mut fork = draft.fork(1, MatchId([74; 16])).unwrap();
    pass(&mut fork);
    pass(&mut fork);
    assert!(fork.stack_objects().is_empty());
    assert_eq!(fork.player(PlayerId(1)).unwrap().life, 20_i64.into());
    assert_eq!(source.serialization_record(), before);
}

#[test]
fn invalid_stack_edits_roll_back_the_whole_batch() {
    let source = stack_position();
    let entries = source.stack_objects();
    let missing = ObjectId::from_parts(u32::MAX, 1);
    for edit in [
        PositionEdit::ReorderStack {
            objects: vec![entries[0], entries[0]],
        },
        PositionEdit::ReorderStack {
            objects: vec![entries[0]],
        },
        PositionEdit::ReorderStack {
            objects: vec![entries[0], missing],
        },
        PositionEdit::RemoveStack { object: missing },
    ] {
        let mut draft = source.begin_position_edit().unwrap();
        let before = draft.engine().serialization_record();
        assert!(
            draft
                .apply(
                    0,
                    &[
                        PositionEdit::Life {
                            player: PlayerId(1),
                            value: 5_i64.into()
                        },
                        edit
                    ]
                )
                .is_err()
        );
        assert_eq!(draft.revision(), 0);
        assert_eq!(draft.engine().serialization_record(), before);
    }
}

#[test]
fn retiring_an_ability_with_a_departed_source_preserves_the_source_history() {
    let pack = CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000006923","name":"Stack Healer","layout":"normal","mana_cost":"{0}","type_line":"Creature — Cleric","oracle_text":"{T}: This creature deals 1 damage to any target.","power":"1","toughness":"1"}"#).unwrap();
    let card = pack.id_for_name("Stack Healer").unwrap();
    let mut source = MagicEngine::new_puzzle(
        MatchId([75; 16]),
        [76; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![PuzzleCard {
                definition: card,
                owner: PlayerId(1),
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let permanent = source.objects_in(source.location(ZoneKind::Battlefield, None))[0];
    let command = meta(&source);
    let MagicOutcome::Suspended(choice) = source.submit(
        command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: permanent,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("ability target")
    };
    assert!(matches!(
        source.submit(
            command,
            choice
                .choose_single(crate::Target::Player(PlayerId(1)))
                .unwrap()
        ),
        MagicOutcome::Committed(_)
    ));
    let ability = source.stack_objects()[0];
    let mut copy_attempt = source.begin_position_edit().unwrap();
    assert_eq!(
        copy_attempt.apply(
            0,
            &[PositionEdit::CopyStackSpell {
                object: ability,
                controller: PlayerId(1),
            }]
        ),
        Err(PositionEditError::InvalidStack)
    );
    // A pass before editing must not count as consent to the new stack.
    pass(&mut source);
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(0, &[PositionEdit::Remove { object: permanent }])
        .unwrap();
    let ObjectRole::StackAbility(payload) =
        &draft.engine().state.active_object(ability).unwrap().role
    else {
        panic!("ability")
    };
    assert!(matches!(
        payload.source,
        crate::state::ObjectReference::LastKnown(_)
    ));
    let crate::state::ObjectReference::LastKnown(source_id) = payload.source else {
        panic!("retained source")
    };
    let retained = draft
        .engine()
        .state
        .last_known
        .get(source_id)
        .unwrap()
        .clone();
    draft
        .apply(1, &[PositionEdit::RemoveStack { object: ability }])
        .unwrap();
    assert_eq!(
        draft.engine().state.last_known.get(source_id),
        Some(&retained)
    );
    assert!(
        matches!(&draft.engine().active_flow().priority, PriorityState::Window { holder, passed, started_with, .. }
        if *holder == PlayerId(2) && holder == started_with && passed.is_empty())
    );
    let fork = draft.fork(2, MatchId([77; 16])).unwrap();
    assert!(fork.stack_objects().is_empty());
    assert_eq!(fork.player(PlayerId(1)).unwrap().life, 20_i64.into());
    let restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    assert_eq!(restored.state, fork.state);
}

#[test]
fn stack_removal_refuses_a_card_in_another_zone() {
    let source = engine();
    let hand = source.objects_in(source.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut draft = source.begin_position_edit().unwrap();
    assert_eq!(
        draft.apply(0, &[PositionEdit::RemoveStack { object: hand }]),
        Err(PositionEditError::InvalidStack)
    );
    assert_eq!(draft.revision(), 0);
}

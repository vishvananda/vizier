use super::*;
use crate::state::{RegionPlacement, Representation, ZoneChangeRequest};

const CLONE: &str = "42226b87-0746-4ebf-9fd0-108d508462af";
const COPY_ARTIFACT: &str = "80bc56a9-40e0-48da-ae86-190e39c8a4a3";
const VESUVAN: &str = "aeaccab9-3e2c-4a40-a483-52c4972b2014";
const COPY_TARGET: &str = "00000000-0000-4000-8000-000000000201";
const ARTIFACT_TARGET: &str = "00000000-0000-4000-8000-000000000202";
const SECOND_COPY_TARGET: &str = "00000000-0000-4000-8000-000000000203";
const COPY_CARDS: &str = concat!(
    r#"{"oracle_id":"42226b87-0746-4ebf-9fd0-108d508462af","name":"Clone","layout":"normal","mana_cost":"{0}","type_line":"Creature — Shapeshifter","oracle_text":"You may have this creature enter as a copy of any creature on the battlefield.","power":"0","toughness":"0"}"#,
    "\n",
    r#"{"oracle_id":"80bc56a9-40e0-48da-ae86-190e39c8a4a3","name":"Copy Artifact","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"You may have this enchantment enter as a copy of any artifact on the battlefield, except it's an enchantment in addition to its other types."}"#,
    "\n",
    r#"{"oracle_id":"aeaccab9-3e2c-4a40-a483-52c4972b2014","name":"Vesuvan Doppelganger","layout":"normal","mana_cost":"{0}","type_line":"Creature — Shapeshifter","oracle_text":"You may have this creature enter as a copy of any creature on the battlefield, except it doesn't copy that creature's color and it has \"At the beginning of your upkeep, you may have this creature become a copy of target creature, except it doesn't copy that creature's color and it has this ability.\"","power":"0","toughness":"0","colors":["U"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000201","name":"Copy Target","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"3","colors":["R"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000202","name":"Artifact Target","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000203","name":"Second Copy Target","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"","power":"4","toughness":"5","colors":["G"]}"#,
);

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(COPY_CARDS).expect("copy card pack");
    let clone = pack.id_for_oracle(CLONE).expect("Clone");
    let target = pack.id_for_oracle(COPY_TARGET).expect("target");
    MagicEngine::new_with_opening_hands(
        MatchId(*b"copy-entry-test!"),
        [21; 32],
        pack,
        [
            (PlayerId(1), vec![clone, target]),
            (PlayerId(2), vec![target, target]),
        ],
        2,
    )
    .expect("engine")
}

fn copy_artifact_engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(COPY_CARDS).expect("copy card pack");
    let copy_artifact = pack.id_for_oracle(COPY_ARTIFACT).expect("Copy Artifact");
    let artifact_target = pack
        .id_for_oracle(ARTIFACT_TARGET)
        .expect("artifact target");
    MagicEngine::new_with_opening_hands(
        MatchId(*b"copy-artifact-t!"),
        [22; 32],
        pack,
        [
            (PlayerId(1), vec![copy_artifact, artifact_target]),
            (PlayerId(2), vec![artifact_target, artifact_target]),
        ],
        2,
    )
    .expect("engine")
}

fn vesuvan_engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(COPY_CARDS).expect("copy card pack");
    let vesuvan = pack.id_for_oracle(VESUVAN).expect("Vesuvan Doppelganger");
    let target = pack.id_for_oracle(COPY_TARGET).expect("target");
    let second_target = pack
        .id_for_oracle(SECOND_COPY_TARGET)
        .expect("second target");
    let library_card = pack.id_for_oracle(ARTIFACT_TARGET).expect("library card");
    MagicEngine::new_with_opening_hands(
        MatchId(*b"vesuvan-entry-t!"),
        [23; 32],
        pack,
        [
            (
                PlayerId(1),
                vec![library_card, vesuvan, target, second_target],
            ),
            (
                PlayerId(2),
                vec![library_card, target, target, second_target],
            ),
        ],
        3,
    )
    .expect("engine")
}

fn advance_to_vesuvan_upkeep_target(
    engine: &mut MagicEngine,
    command: &mut u64,
) -> super::super::PendingTargetDecision {
    for _ in 0..100 {
        if let Some(in_flight) = &engine.in_flight {
            let super::super::in_flight::InFlightStage::Targets { groups, .. } = &in_flight.stage
            else {
                panic!("unexpected pending decision: {:?}", in_flight.stage);
            };
            assert_eq!(engine.active_player(), Some(PlayerId(1)));
            assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
            return super::super::PendingTargetDecision {
                id: in_flight.decision,
                player: in_flight.decision_player,
                authority: in_flight.decision_player,
                spell: in_flight.subject.object(),
                expected_revision: in_flight.decision_revision,
                groups: groups.clone(),
            };
        }
        let active = engine.active_player().expect("active player");
        match engine.active_flow().priority {
            PriorityState::Window { holder, .. } => pass(engine, holder, command),
            PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger placement"),
            PriorityState::Unavailable => match engine.active_flow().turn.step {
                Some(StepKind::DeclareAttackers) => submit(
                    engine,
                    active,
                    command,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: engine.next_player(active),
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => submit(
                    engine,
                    engine.next_player(active),
                    command,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected unavailable priority at {step:?}"),
            },
        }
    }
    panic!("Vesuvan upkeep target decision was not reached")
}

fn resolve_permanent(engine: &mut MagicEngine, command: &mut u64, oracle_id: &str) -> ObjectId {
    let target = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle_id);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object: target },
    );
    pass(engine, PlayerId(1), command);
    pass(engine, PlayerId(2), command);
    object_in(engine, None, ZoneKind::Battlefield, oracle_id)
}

fn suspend_copy(
    engine: &mut MagicEngine,
    command: &mut u64,
    oracle_id: &str,
) -> super::super::PendingObjectChoiceDecision {
    let clone = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle_id);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object: clone },
    );
    pass(engine, PlayerId(1), command);
    let outcome = engine.submit(
        meta(engine, PlayerId(2), *command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("copy choice: {outcome:?}");
    };
    decision
}

#[test]
fn clone_enters_with_a_captured_copy_snapshot() {
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let target = resolve_permanent(&mut engine, &mut command, COPY_TARGET);
    let target_characteristics = engine
        .current_characteristics(target)
        .expect("target characteristics");
    let decision = suspend_copy(&mut engine, &mut command, CLONE);

    assert_eq!(decision.player, PlayerId(1));
    assert_eq!(decision.candidates, [target]);
    let visible = engine
        .project(PlayerId(1))
        .object_choice
        .expect("copy choice is visible to its controller");
    assert!(visible.cancelable);
    assert_eq!(visible.prompt, "Choose up to one permanent to copy");
    assert!(engine.project(PlayerId(2)).object_choice.is_none());

    let answer = decision.choose(target).expect("copy candidate");
    committed(&engine.submit(meta(&engine, PlayerId(1), command), answer));
    let clone = object_in(&engine, None, ZoneKind::Battlefield, CLONE);
    assert_eq!(
        engine
            .current_characteristics(clone)
            .expect("Clone characteristics"),
        target_characteristics
    );
    let clone_state = engine.state.objects().get(clone).expect("Clone state");
    let Representation::CardLike(card_like) = &clone_state.representation else {
        panic!("Clone is card-like");
    };
    let copy = card_like.copy.as_ref().expect("captured copy state");
    assert_eq!(copy.copied_from, ObjectReference::Live(target));
    assert_eq!(copy.established_at, clone_state.created_at);

    let owner = engine.owner(clone).expect("Clone owner");
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            clone,
            engine.state.root_game,
            engine.location(ZoneKind::Hand, Some(owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .expect("return Clone to hand");
    let Representation::CardLike(successor) =
        &batch.transitions[0].successors[0].object.representation
    else {
        panic!("successor is card-like");
    };
    assert!(successor.copy.is_none(), "copy state ends on a zone change");
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn clone_choice_is_optional_and_declining_leaves_the_zero_zero_base_card() {
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    resolve_permanent(&mut engine, &mut command, COPY_TARGET);
    let decision = suspend_copy(&mut engine, &mut command, CLONE);

    committed(&engine.submit(meta(&engine, PlayerId(1), command), decision.cancel()));
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .all(|object| engine.card_definition(*object) != engine.pack.id_for_oracle(CLONE))
    );
    object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, CLONE);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn copy_artifact_adds_enchantment_to_the_copied_type_line() {
    let mut engine = copy_artifact_engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let target = resolve_permanent(&mut engine, &mut command, ARTIFACT_TARGET);
    let decision = suspend_copy(&mut engine, &mut command, COPY_ARTIFACT);

    committed(&engine.submit(
        meta(&engine, PlayerId(1), command),
        decision.choose(target).expect("artifact copy candidate"),
    ));
    let copy = object_in(&engine, None, ZoneKind::Battlefield, COPY_ARTIFACT);
    let values = engine
        .current_characteristics(copy)
        .expect("Copy Artifact characteristics");
    let card_types = &engine.pack.catalog().registries.card_types;
    let artifact = card_types.id_for("Artifact").expect("artifact card type");
    let enchantment = card_types
        .id_for("Enchantment")
        .expect("enchantment card type");
    assert_eq!(
        values.name,
        engine
            .pack
            .catalog()
            .registries
            .card_names
            .id_for("Artifact Target")
            .expect("artifact target name")
    );
    assert_eq!(values.type_line.card_types.len(), 2);
    assert!(values.type_line.card_types.contains(&artifact));
    assert!(values.type_line.card_types.contains(&enchantment));
    let projection = engine.project(PlayerId(1));
    let copied = projection
        .permanent_details
        .iter()
        .flat_map(|detail| &detail.rules_text)
        .find(|block| block.provenance == crate::VisibleRulesTextProvenance::Copied)
        .expect("copied mana ability is identified");
    assert_eq!(
        copied
            .tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<String>(),
        "{T}: Add {C}."
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn vesuvan_entry_keeps_blue_and_its_upkeep_recopy_ability() {
    let mut engine = vesuvan_engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let target = resolve_permanent(&mut engine, &mut command, COPY_TARGET);
    let decision = suspend_copy(&mut engine, &mut command, VESUVAN);

    committed(&engine.submit(
        meta(&engine, PlayerId(1), command),
        decision.choose(target).expect("creature copy candidate"),
    ));
    let vesuvan = object_in(&engine, None, ZoneKind::Battlefield, VESUVAN);
    let values = engine
        .current_characteristics(vesuvan)
        .expect("Vesuvan characteristics");
    assert_eq!(
        values.colors,
        vizier_content_magic::ColorSet::from_bits(0b00010).expect("blue color set")
    );
    assert_eq!(values.power.map(vizier_core::CheckedI64::get), Some(2));
    assert_eq!(values.toughness.map(vizier_core::CheckedI64::get), Some(3));
    assert!(values.abilities.iter().any(|ability| {
        engine
            .pack
            .catalog()
            .ability(*ability)
            .and_then(|ability| ability.programs.resolution)
            .and_then(|program| engine.pack.catalog().program(program))
            .is_some_and(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::MayBecomeCopyOfTarget,
                            ..
                        }
                    )
                })
            })
    }));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn vesuvan_upkeep_targets_then_optionally_becomes_a_new_copy() {
    let mut engine = vesuvan_engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let first = resolve_permanent(&mut engine, &mut command, COPY_TARGET);
    let second = resolve_permanent(&mut engine, &mut command, SECOND_COPY_TARGET);
    let entry = suspend_copy(&mut engine, &mut command, VESUVAN);
    committed(&engine.submit(
        meta(&engine, PlayerId(1), command),
        entry.choose(first).expect("initial copy candidate"),
    ));
    command += 1;
    let vesuvan = object_in(&engine, None, ZoneKind::Battlefield, VESUVAN);

    advance_to_next_turn(&mut engine, &mut command);
    let target_decision = advance_to_vesuvan_upkeep_target(&mut engine, &mut command);
    assert_eq!(target_decision.player, PlayerId(1));
    assert!(
        target_decision.groups[0]
            .legal_targets
            .contains(&Target::Object(second))
    );
    let target_command = command - 1;
    committed(
        &engine.submit(
            meta(&engine, PlayerId(1), target_command),
            target_decision
                .choose_single(Target::Object(second))
                .expect("legal recopy target"),
        ),
    );
    let stack_object = target_decision.spell;
    let ObjectRole::StackAbility(ability) = &engine
        .state
        .objects()
        .get(stack_object)
        .expect("upkeep ability")
        .role
    else {
        panic!("upkeep object is an ability");
    };
    assert_eq!(
        ability.choices.targets().collect::<Vec<_>>(),
        [&TargetRef::Object(second)]
    );

    pass(&mut engine, PlayerId(1), &mut command);
    let resolution_command = command;
    let outcome = engine.submit(
        meta(&engine, PlayerId(2), resolution_command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedObjectChoice(copy_decision) = outcome else {
        panic!("optional recopy decision: {outcome:?}");
    };
    let view = engine.project(PlayerId(1));
    let visible = view.object_choice.expect("optional recopy choice");
    assert!(visible.cancelable);
    assert_eq!(visible.prompt, "Become a copy of the target creature?");
    assert_eq!(copy_decision.candidates, [stack_object]);
    committed(
        &engine.submit(
            meta(&engine, PlayerId(1), resolution_command),
            copy_decision
                .choose(stack_object)
                .expect("accept optional recopy"),
        ),
    );

    let values = engine
        .current_characteristics(vesuvan)
        .expect("recopied Vesuvan characteristics");
    assert_eq!(
        values.colors,
        vizier_content_magic::ColorSet::from_bits(0b00010).expect("blue color set")
    );
    assert_eq!(values.power.map(vizier_core::CheckedI64::get), Some(4));
    assert_eq!(values.toughness.map(vizier_core::CheckedI64::get), Some(5));
    let Representation::CardLike(card_like) = &engine
        .state
        .objects()
        .get(vesuvan)
        .expect("Vesuvan state")
        .representation
    else {
        panic!("Vesuvan is card-like");
    };
    let copy = card_like.copy.as_ref().expect("recopy state");
    assert_eq!(copy.copied_from, ObjectReference::Live(second));
    assert!(values.abilities.iter().any(|ability| {
        engine
            .pack
            .catalog()
            .ability(*ability)
            .and_then(|ability| ability.programs.resolution)
            .and_then(|program| engine.pack.catalog().program(program))
            .is_some_and(|program| {
                program.operations.iter().any(|operation| {
                    matches!(
                        operation,
                        vizier_rules::Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::MayBecomeCopyOfTarget,
                            ..
                        }
                    )
                })
            })
    }));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

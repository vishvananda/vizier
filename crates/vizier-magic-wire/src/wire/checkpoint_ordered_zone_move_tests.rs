use super::*;

const RESTORATION: &str = "00000000-0000-4000-8000-000000000081";
const LOTUS: &str = "5089ec1a-f881-4d55-af14-5d996171203b";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000081","name":"Checkpoint Restoration","layout":"normal","mana_cost":"{U}","type_line":"Sorcery","oracle_text":"Put any number of target artifact cards from target player's graveyard on top of their library in any order."}
{"oracle_id":"5089ec1a-f881-4d55-af14-5d996171203b","name":"Black Lotus","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}, Sacrifice this artifact: Add three mana of any one color.","produced_mana":["B","G","R","U","W"]}"#;

fn objects(
    engine: &MagicEngine,
    definition: vizier_content_magic::CardDefId,
    zone: ZoneKind,
) -> Vec<ObjectId> {
    engine
        .state()
        .objects()
        .iter()
        .filter_map(|(id, value)| {
            let object_definition = value
                .representation
                .card_like()
                .and_then(crate::state::CardLikeRepresentation::card_definition)?;
            let region = engine
                .state()
                .root_instance()
                .regions
                .get(value.location.region)?;
            (object_definition == definition && region.kind == zone).then_some(id)
        })
        .collect()
}

fn resolve_top_of_stack(engine: &mut MagicEngine, next_command: &mut u64) {
    commit_test_command(
        engine,
        next_command,
        PlayerId(1),
        MagicCommand::PassPriority,
    );
    commit_test_command(
        engine,
        next_command,
        PlayerId(2),
        MagicCommand::PassPriority,
    );
}

fn put_lotus_in_graveyard(
    engine: &mut MagicEngine,
    next_command: &mut u64,
    lotus: vizier_content_magic::CardDefId,
) {
    let lotus_in_hand = object(engine, lotus, ZoneKind::Hand);
    commit_test_command(
        engine,
        next_command,
        PlayerId(1),
        MagicCommand::CastSpell {
            object: lotus_in_hand,
        },
    );
    resolve_top_of_stack(engine, next_command);
    let lotus_on_battlefield = object(engine, lotus, ZoneKind::Battlefield);
    commit_test_command(
        engine,
        next_command,
        PlayerId(1),
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source: lotus_on_battlefield,
                ability_ordinal: 0,
                mana_kind: Some(crate::state::ManaKind::Blue.into()),
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
}

#[test]
fn checkpoint_restores_partially_ordered_target_group_move() {
    let pack = CardPack::from_json_lines(CARDS).expect("ordered-zone-move pack");
    let restoration = pack.id_for_oracle(RESTORATION).expect("restoration");
    let lotus = pack.id_for_oracle(LOTUS).expect("lotus");
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [17; 32],
        pack.clone(),
        [
            (p1, vec![restoration, lotus, lotus]),
            (p2, vec![restoration, restoration, restoration]),
        ],
        3,
    )
    .expect("engine");
    let mut next_command = 1;

    put_lotus_in_graveyard(&mut engine, &mut next_command, lotus);
    put_lotus_in_graveyard(&mut engine, &mut next_command, lotus);
    let graveyard_lotuses = objects(&engine, lotus, ZoneKind::Graveyard);
    assert_eq!(graveyard_lotuses.len(), 2);

    let spell = object(&engine, restoration, ZoneKind::Hand);
    let MagicOutcome::Suspended(targets) = engine.submit(
        player_meta(&engine, p1, next_command),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("restoration target choice")
    };
    assert_eq!(targets.groups.len(), 2);
    let target_command = MagicCommand::ChooseTargets {
        decision_id: targets.id,
        decision_revision: targets.expected_revision,
        groups: vec![
            crate::TargetSelection {
                group_id: targets.groups[0].id,
                targets: vec![crate::Target::Player(p1)],
                divisions: Vec::new(),
            },
            crate::TargetSelection {
                group_id: targets.groups[1].id,
                targets: graveyard_lotuses
                    .iter()
                    .copied()
                    .map(crate::Target::Object)
                    .collect(),
                divisions: Vec::new(),
            },
        ],
    };
    commit_test_command(&mut engine, &mut next_command, p1, target_command);

    commit_test_command(
        &mut engine,
        &mut next_command,
        p1,
        MagicCommand::PassPriority,
    );
    let outcome = engine.submit(
        player_meta(&engine, p2, next_command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedObjectChoice(first_choice) = outcome else {
        panic!("first order choice: {outcome:?}")
    };
    let first = first_choice.candidates[0];
    let outcome = engine.submit(
        player_meta(&engine, p1, next_command),
        first_choice.choose(first).expect("first candidate"),
    );
    let MagicOutcome::SuspendedObjectChoice(second_choice) = outcome else {
        panic!("second order choice: {outcome:?}")
    };
    assert_eq!(second_choice.candidates.len(), 1);

    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&bytes, pack).expect("ordered move checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    assert_eq!(
        restored.pending_object_choice_decision(),
        Some(second_choice.clone())
    );

    let second = second_choice.candidates[0];
    let answer = second_choice.choose(second).expect("second candidate");
    let expected_meta = player_meta(&engine, p1, next_command);
    let actual_meta = player_meta(&restored, p1, next_command);
    let expected = engine.submit(expected_meta, answer.clone());
    let actual = restored.submit(actual_meta, answer);
    assert!(matches!(actual, MagicOutcome::Committed(_)), "{actual:?}");
    assert_eq!(actual, expected);
    assert_eq!(restored.state(), engine.state());
    assert_eq!(restored.batches(), engine.batches());
}

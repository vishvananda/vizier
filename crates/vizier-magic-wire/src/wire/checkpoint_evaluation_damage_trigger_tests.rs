use super::*;
use vizier_rules::{ActionKind, ProgramKind};

fn pack() -> CardPack {
    let shared = include_str!("../../../../fixtures/cards/draw-observation-continuation.jsonl")
        .lines()
        .skip(1)
        .collect::<Vec<_>>()
        .join("\n");
    let original = CardPack::from_json_lines(&format!(
        "{}\n{shared}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000001101","name":"Damage Observation Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"At the beginning of each player's upkeep, this artifact deals 1 damage to that player."}"#,
        include_str!("../../../../fixtures/cards/damage-continuation.jsonl"),
    )).unwrap();
    composed_pack(&original, 3, |program| {
        let parameter = Register::new(0, ValueType::Player);
        let player = Register::new(7, ValueType::Player);
        let source = Register::new(1, ValueType::Object);
        let amount = Register::new(2, ValueType::Int);
        let target = Register::new(3, ValueType::Target);
        let result = Register::new(4, ValueType::DamageResult);
        let mask = Register::new(5, ValueType::Int);
        let tapped = Register::new(6, ValueType::Bool);
        let gain = Register::new(8, ValueType::Int);
        assert_eq!(program.kind, ProgramKind::TriggerResolution);
        program.parameters = vec![parameter, source];
        program.captures.clear();
        program.operations = vec![
            Operation::Query {
                out: player,
                kind: vizier_rules::QueryKind::ObjectOwner,
                inputs: vec![source],
            },
            Operation::ConstInt {
                out: amount,
                value: 4,
            },
            Operation::AsTarget {
                out: target,
                input: player,
            },
            Operation::ProposeEventWithResult {
                out: result,
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::ConstInt {
                out: mask,
                value: i64::from(vizier_content_magic::PermanentType::Land.runtime_bit()),
            },
            Operation::ApplyAction {
                kind: ActionKind::DrawRevealDiscardUnlessCardTypes,
                inputs: vec![player, mask],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTappedIfDamageDealtToTarget,
                inputs: vec![source, result, target, tapped],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstInt {
                out: gain,
                value: 3,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, gain],
            },
            Operation::Return,
        ];
        program.required_capabilities.extend([
            Capability::OwnerQuery,
            Capability::DamageProposal,
            Capability::DrawProposal,
            Capability::CoreAction(ActionKind::DrawRevealDiscardUnlessCardTypes),
            Capability::CoreAction(ActionKind::SetObjectTappedIfDamageDealtToTarget),
        ]);
    })
}

fn ready(shields: usize) -> (MagicEngine, u64) {
    let pack = pack();
    let cards = [DEVICE, LIBRARY, damage::SHIELD].map(|id| pack.id_for_oracle(id).unwrap());
    let (mut engine, mut next) = setup_permanents(&pack, 3, &cards);
    for _ in 0..128 {
        let view = engine.project(PlayerId(1));
        if !view.stack.is_empty() {
            break;
        }
        let (player, command) = if let Some(player) = view.priority.holder {
            (player, MagicCommand::PassPriority)
        } else if view.turn.step == Some(vizier_magic::state::StepKind::DeclareAttackers) {
            let player = view.turn.active_player.unwrap();
            (
                player,
                MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender: PlayerId(3 - player.0),
                    bands: Vec::new(),
                },
            )
        } else {
            assert_eq!(
                view.turn.step,
                Some(vizier_magic::state::StepKind::DeclareBlockers)
            );
            (
                PlayerId(3 - view.turn.active_player.unwrap().0),
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            )
        };
        commit_test_command(&mut engine, &mut next, player, command);
    }
    assert_eq!(engine.project(PlayerId(1)).stack.len(), 1);
    let source = object(&engine, cards[2], ZoneKind::Battlefield);
    damage::shields(&mut engine, &mut next, source, shields);
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(2),
        MagicCommand::PassPriority,
    );
    (engine, next)
}

fn assert_trigger_result(mode: vizier_magic::ExecutionMode, shields: usize) {
    let (mut engine, next) = ready(shields);
    let mut reference = engine.clone();
    engine.set_work_budget(4).unwrap();
    let mut evidence = work::Evidence::for_actor(vizier_core::ActorId(101));
    damage_result::answer(
        &mut engine,
        &mut reference,
        MagicCommand::PassPriority,
        PlayerId(1),
        next,
        mode,
        &mut evidence,
    );
    for remaining in (2..=shields).rev() {
        let decision = engine.project(PlayerId(1)).damage_order.unwrap();
        assert_eq!(decision.options.len(), remaining);
        let command = MagicCommand::ChooseDamageInterception {
            decision_id: decision.id,
            decision_revision: decision.revision,
            option: decision.options[0].id,
        };
        damage_result::answer(
            &mut engine,
            &mut reference,
            command,
            PlayerId(1),
            next,
            mode,
            &mut evidence,
        );
    }
    assert!(evidence.restored_slices() > 0);
    let source = object(
        &engine,
        engine.card_pack().id_for_oracle(DEVICE).unwrap(),
        ZoneKind::Battlefield,
    );
    let expected_damage = 4 - i64::try_from(shields).unwrap();
    let record = engine.serialization_record();
    let evaluation = record
        .in_flight
        .as_ref()
        .unwrap()
        .evaluation
        .as_ref()
        .unwrap();
    let Some(vizier_magic::state::EvaluationValue::ResolvedDamage(result)) =
        &evaluation.continuation.registers.values[4]
    else {
        panic!("retained trigger damage result")
    };
    assert_eq!(result.total, expected_damage);
    assert!(
        matches!(&engine.state().objects().get(source).unwrap().role,
        vizier_magic::state::ObjectRole::Permanent(permanent) if !permanent.tapped)
    );
    let decision = engine.pending_discard_placement_decision().unwrap();
    let command = decision.choose(decision.cards.clone()).unwrap();
    let previous_slices = evidence.restored_slices();
    damage_result::answer(
        &mut engine,
        &mut reference,
        command,
        PlayerId(1),
        next,
        mode,
        &mut evidence,
    );
    assert!(evidence.restored_slices() > previous_slices);
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        23 - expected_damage
    );
    assert!(
        matches!(&engine.state().objects().get(source).unwrap().role,
        vizier_magic::state::ObjectRole::Permanent(permanent) if permanent.tapped == (expected_damage > 0))
    );
    decode_checkpoint_bytes(
        &encode_checkpoint_bytes(&engine),
        engine.card_pack().clone(),
    )
    .unwrap();
}

#[test]
fn damage_trigger_result_taps_after_the_following_draw_choice() {
    assert_trigger_result(vizier_magic::ExecutionMode::Production, 3);
}

#[test]
fn checked_damage_trigger_result_does_not_tap_when_all_damage_is_prevented() {
    assert_trigger_result(vizier_magic::ExecutionMode::Checked, 4);
}

use super::*;
use vizier_rules::ActionKind;

fn ready() -> (MagicEngine, u64) {
    let pack = damage::damage_pack_with(|program| {
        let target = Register::new(8, ValueType::Target);
        let result = Register::new(9, ValueType::DamageResult);
        let index = program
            .operations
            .iter()
            .position(|operation| {
                matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        ..
                    }
                )
            })
            .unwrap();
        let Operation::ProposeEvent { inputs, .. } = &program.operations[index] else {
            unreachable!()
        };
        let amount = inputs[1];
        program.operations.splice(
            index..=index,
            [
                Operation::AsTarget {
                    out: target,
                    input: program.parameters[0],
                },
                Operation::ProposeEventWithResult {
                    out: result,
                    kind: ProposalKind::Damage,
                    inputs: vec![target, amount],
                },
            ],
        );
        let zero_life = Register::new(10, ValueType::Int);
        let index = program.operations.len() - 3;
        program.operations.splice(
            index..index,
            [
                Operation::ConstInt {
                    out: zero_life,
                    value: -24,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![program.parameters[0], zero_life],
                },
                Operation::ApplyAction {
                    kind: ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient,
                    inputs: vec![program.parameters[0], result, target],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ],
        );
        program.required_capabilities.insert(Capability::CoreAction(
            ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient,
        ));
    });
    damage::ready_with_pack(&pack)
}

pub(super) fn answer(
    engine: &mut MagicEngine,
    reference: &mut MagicEngine,
    command: MagicCommand,
    player: PlayerId,
    next: u64,
    mode: vizier_magic::ExecutionMode,
    evidence: &mut work::Evidence,
) {
    let pack = engine.card_pack().clone();
    let bytes = encode_checkpoint_bytes(engine);
    *engine = decode_checkpoint_bytes(&bytes, pack).expect("restore damage result boundary");
    engine.set_execution_mode(mode);
    assert_eq!(encode_checkpoint_bytes(engine), bytes);
    let meta = player_meta(engine, player, next);
    let expected = reference.submit(meta, command.clone());
    let actual = engine.submit_tracked(meta, command.clone()).outcome;
    let actual = work::restore_slices(engine, actual, meta, &command, evidence, mode);
    assert_eq!(actual, expected);
    assert!(
        !matches!(actual, MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)),
        "{command:?}: {actual:?}"
    );
    assert_eq!(engine.state(), reference.state());
    assert_eq!(engine.batches(), reference.batches());
    let bytes = encode_checkpoint_bytes(engine);
    let retry = engine.submit_tracked(meta, command);
    assert!(retry.replayed);
    assert_eq!(retry.outcome, expected);
    assert_eq!(encode_checkpoint_bytes(engine), bytes);
}

fn assert_linked_results(mode: vizier_magic::ExecutionMode) {
    let (mut engine, next) = ready();
    let mut reference = engine.clone();
    engine.set_work_budget(2).unwrap();
    let mut evidence = work::Evidence::default();
    answer(
        &mut engine,
        &mut reference,
        MagicCommand::PassPriority,
        PlayerId(2),
        next,
        mode,
        &mut evidence,
    );
    for remaining in [3, 2] {
        let decision = engine.project(PlayerId(1)).damage_order.unwrap();
        assert_eq!(decision.options.len(), remaining);
        let command = MagicCommand::ChooseDamageInterception {
            decision_id: decision.id,
            decision_revision: decision.revision,
            option: decision.options[0].id,
        };
        answer(
            &mut engine,
            &mut reference,
            command,
            PlayerId(1),
            next,
            mode,
            &mut evidence,
        );
    }
    let record = engine.serialization_record();
    let evaluation = record
        .in_flight
        .as_ref()
        .unwrap()
        .evaluation
        .as_ref()
        .unwrap();
    let Some(vizier_magic::state::EvaluationValue::ResolvedDamage(result)) =
        &evaluation.continuation.registers.values[9]
    else {
        panic!("actual damage facts must survive the following draw choice")
    };
    assert_eq!(result.total, 1);
    assert_eq!(
        result.recipients,
        vec![vizier_magic::state::DamageRecipientOutcome {
            target: vizier_magic::state::TargetRef::Player(PlayerId(1)),
            amount: 1,
            bound: 22,
            excess: 0,
        }]
    );
    let decision = engine.pending_discard_placement_decision().unwrap();
    let command = decision.choose(decision.cards.clone()).unwrap();
    answer(
        &mut engine,
        &mut reference,
        command,
        PlayerId(1),
        next,
        mode,
        &mut evidence,
    );
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        2
    );
    decode_checkpoint_bytes(
        &encode_checkpoint_bytes(&engine),
        engine.card_pack().clone(),
    )
    .unwrap();
}

#[test]
fn linked_damage_facts_survive_prevention_draws_and_work_slices() {
    assert_linked_results(vizier_magic::ExecutionMode::Production);
}

#[test]
fn checked_linked_damage_facts_survive_prevention_draws_and_work_slices() {
    assert_linked_results(vizier_magic::ExecutionMode::Checked);
}

use super::*;
use vizier_rules::ActionKind;

#[path = "damage_result_prevention.rs"]
mod prevention;

fn pack(subject: &str) -> CardPack {
    let source = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000905","name":"Result Shield","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Prevent the next 1 damage that would be dealt to any target this turn."}"#
    );
    let original = CardPack::from_json_lines(&source).unwrap();
    let mut catalog = original.catalog().clone();
    let program_id = original.abilities(original.id_for_name(subject).unwrap())[0]
        .primary_program()
        .unwrap();
    let program = &mut catalog.programs[usize::try_from(program_id.index()).unwrap()];
    let player = program.parameters[0];
    let target = Register::new(10, ValueType::Target);
    let kind = ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient;
    program.operations = vec![Operation::AsTarget {
        out: target,
        input: player,
    }];
    for (index, life_gain, damage) in [(11, 3, 4), (14, 5, 2)] {
        program.operations.extend(life(player, index, life_gain));
        let amount = Register::new(index + 1, ValueType::Int);
        let result = Register::new(index + 2, ValueType::DamageResult);
        program.operations.extend([
            Operation::ConstInt {
                out: amount,
                value: damage,
            },
            Operation::ProposeEventWithResult {
                out: result,
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::ApplyAction {
                kind,
                inputs: vec![player, result, target],
                continuation_slot: None,
                item_bound: 1,
            },
        ]);
    }
    program.operations.extend(life(player, 17, 7));
    program.operations.push(Operation::Return);
    program.required_capabilities = [
        Capability::DamageProposal,
        Capability::LifeChangeProposal,
        Capability::CoreAction(kind),
    ]
    .into();
    original
        .ruleset()
        .verify(program)
        .expect("typed damage-result composition");
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap()
}

fn life(player: Register, index: u16, value: i64) -> [Operation; 2] {
    let amount = Register::new(index, ValueType::Int);
    [
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![player, amount],
        },
    ]
}

fn run(subject: &str, budget: u32, mode: ExecutionMode) -> MagicEngine {
    let (mut engine, pack, id) = ready_with_pack(subject, pack(subject), 1);
    engine.set_execution_mode(mode);
    engine.set_work_budget(budget).unwrap();
    let resolution_meta = meta(&engine, B, id);
    let command = MagicCommand::PassPriority;
    let outcome = submit_restoring(&mut engine, resolution_meta, command.clone(), mode);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "{subject}: {outcome:?}"
    );
    assert_eq!(engine.state().root_instance().players[&A].life.get(), 35);
    assert_eq!(engine.state().root_instance().players[&B].life.get(), 20);
    let checkpoint = encode_checkpoint_bytes(&engine);
    let restored = decode_checkpoint_bytes(&checkpoint, pack).expect("completed damage sequence");
    assert_eq!(restored.state(), engine.state());
    assert_eq!(encode_checkpoint_bytes(&restored), checkpoint);
    let retry = engine.submit_tracked(resolution_meta, command);
    assert!(retry.replayed);
    assert_eq!(retry.outcome, outcome);
    assert_eq!(encode_checkpoint_bytes(&engine), checkpoint);
    engine
}

fn compare(subject: &str) {
    let reference = run(subject, 64, ExecutionMode::Production);
    for mode in [ExecutionMode::Production, ExecutionMode::Checked] {
        let sliced = run(subject, 1, mode);
        assert_eq!(sliced.state(), reference.state());
        assert_eq!(sliced.batches(), reference.batches());
    }
}

#[test]
fn spell_damage_results_compose_without_an_unrelated_choice_action() {
    compare("Library Spell");
}

#[test]
fn activated_damage_results_compose_without_an_unrelated_choice_action() {
    compare("Library Device");
}

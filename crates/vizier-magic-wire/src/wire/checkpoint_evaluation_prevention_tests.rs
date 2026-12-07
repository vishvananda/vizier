use super::*;
use vizier_rules::{ActionKind, IntegerComparison, IterationAuthority, QueryKind, SelectorKind};

const SPELL: &str = "00000000-0000-4000-8000-000000001104";

pub(super) fn prevention_pack(spell: bool, repeated: bool) -> CardPack {
    let sources = format!(
        "{}{}",
        include_str!("../../../../fixtures/cards/draw-observation-continuation.jsonl"),
        include_str!("../../../../fixtures/cards/prevention-spell-continuation.jsonl")
    );
    let original = CardPack::from_json_lines(&sources).unwrap();
    let pack = composed_pack(&original, 3, |program| {
        let player = program.parameters[0];
        let zero = Register::new(1, ValueType::Int);
        let two = Register::new(2, ValueType::Int);
        let filter = Register::new(3, ValueType::Int);
        let gain = Register::new(5, ValueType::Bool);
        let three = Register::new(6, ValueType::Int);
        let life = Register::new(7, ValueType::Int);
        let target = Register::new(8, ValueType::Target);
        program.required_capabilities = [
            Capability::CoreAction(ActionKind::CreateChosenSourceDamagePrevention),
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::LifeChangeProposal,
            Capability::StateQuery,
            Capability::DamageProposal,
        ]
        .into();
        program.operations = vec![
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::ConstInt { out: two, value: 2 },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, two],
            },
            Operation::CheckedAdd {
                out: filter,
                left: zero,
                right: zero,
            },
            Operation::CompareInt {
                out: gain,
                left: if spell { two } else { zero },
                right: if spell { zero } else { two },
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamagePrevention,
                inputs: vec![filter, zero, gain],
                continuation_slot: Some(0),
                item_bound: 4,
            },
            Operation::AsTarget {
                out: target,
                input: player,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, two],
            },
            Operation::ConstInt {
                out: three,
                value: 3,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, three],
            },
            Operation::Query {
                out: life,
                kind: QueryKind::PlayerLifeTotal,
                inputs: vec![player],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, life],
            },
            Operation::Return,
        ];
        if repeated {
            let players = Register::new(9, ValueType::PlayerSet);
            let item = Register::new(10, ValueType::Player);
            let total = Register::new(11, ValueType::Int);
            let threshold = Register::new(12, ValueType::Int);
            let branch = Register::new(13, ValueType::Bool);
            let choose = program.operations.remove(5);
            program.required_capabilities.insert(Capability::CoreAction(
                ActionKind::CreateChosenSourceDamageReflection,
            ));
            program.operations.splice(
                5..5,
                [
                    Operation::Select {
                        out: players,
                        selector: SelectorKind::PlayersInTurnOrder,
                        inputs: Vec::new(),
                        maximum: 2,
                    },
                    Operation::ForEach {
                        collection: players,
                        item,
                        maximum: 2,
                        authority: IterationAuthority::FiniteCollection,
                        operations: vec![
                            Operation::Query {
                                out: total,
                                kind: QueryKind::PlayerLifeTotal,
                                inputs: vec![item],
                            },
                            Operation::ConstInt {
                                out: threshold,
                                value: 20,
                            },
                            Operation::CompareInt {
                                out: branch,
                                left: total,
                                right: threshold,
                                comparison: IntegerComparison::GreaterThan,
                            },
                            Operation::If {
                                condition: branch,
                                then_operations: vec![choose],
                                else_operations: vec![Operation::ApplyAction {
                                    kind: ActionKind::CreateChosenSourceDamageReflection,
                                    inputs: Vec::new(),
                                    continuation_slot: Some(1),
                                    item_bound: 4,
                                }],
                            },
                        ],
                    },
                ],
            );
        }
    });
    if !spell {
        return pack;
    }
    let mut catalog = pack.catalog().clone();
    let original_program = pack.abilities(pack.id_for_oracle(DEVICE).unwrap())[0]
        .primary_program()
        .unwrap();
    let destination = pack
        .spell_ability_definition(pack.id_for_oracle(SPELL).unwrap())
        .unwrap()
        .primary_program()
        .unwrap();
    catalog.programs[usize::try_from(destination.index()).unwrap()] =
        catalog.programs[usize::try_from(original_program.index()).unwrap()].clone();
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, pack.ruleset().clone(), hash).unwrap()
}

fn ready(pack: &CardPack, spell: bool) -> (MagicEngine, u64) {
    if !spell {
        return ready_with_pack(pack, 1);
    }
    let fodder = pack.id_for_oracle(FODDER).unwrap();
    let card = pack.id_for_oracle(SPELL).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [31; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![fodder, card]),
            (PlayerId(2), vec![fodder; 2]),
        ],
        1,
    )
    .unwrap();
    let card = object(&engine, card, ZoneKind::Hand);
    let mut next = 1;
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::CastSpell { object: card },
    );
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::PassPriority,
    );
    (engine, next)
}

fn restore(engine: &mut MagicEngine, mode: vizier_magic::ExecutionMode) {
    let bytes = encode_checkpoint_bytes(engine);
    *engine =
        decode_checkpoint_bytes(&bytes, engine.card_pack().clone()).expect("source-choice cursor");
    engine.set_execution_mode(mode);
    assert_eq!(encode_checkpoint_bytes(engine), bytes);
}

pub(super) fn answer(
    engine: &mut MagicEngine,
    reference: &mut MagicEngine,
    next: u64,
    command: MagicCommand,
    mode: vizier_magic::ExecutionMode,
) {
    let player = if matches!(command, MagicCommand::PassPriority) {
        PlayerId(2)
    } else {
        PlayerId(1)
    };
    let meta = player_meta(engine, player, next);
    let expected = reference.submit(meta, command.clone());
    let actual = engine.submit_tracked(meta, command.clone()).outcome;
    let actual = work::restore_slices(
        engine,
        actual,
        meta,
        &command,
        &mut work::Evidence::default(),
        mode,
    );
    assert_eq!(actual, expected);
    assert!(
        matches!(
            actual,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedDamageOrder(_)
        ),
        "{actual:?}"
    );
    assert_eq!(engine.state(), reference.state());
    assert_eq!(engine.batches(), reference.batches());
    let bytes = encode_checkpoint_bytes(engine);
    let retry = engine.submit_tracked(meta, command);
    assert!(retry.replayed);
    assert_eq!(retry.outcome, expected);
    assert_eq!(encode_checkpoint_bytes(engine), bytes);
}

fn assert_prevention(spell: bool, repeated: bool, mode: vizier_magic::ExecutionMode, budget: u32) {
    let pack = prevention_pack(spell, repeated);
    let (mut engine, next) = ready(&pack, spell);
    let mut reference = engine.clone();
    engine.set_execution_mode(mode);
    engine.set_work_budget(budget).unwrap();
    answer(
        &mut engine,
        &mut reference,
        next,
        MagicCommand::PassPriority,
        mode,
    );
    for _ in 0..if repeated { 2 } else { 1 } {
        assert_eq!(
            engine.state().root_instance().players[&PlayerId(1)]
                .life
                .get(),
            22
        );
        let decision = engine
            .pending_object_choice_decision()
            .expect("evaluated source choice");
        assert!(engine.project(PlayerId(2)).object_choice.is_none());
        let chosen = if spell {
            decision.source
        } else {
            object(
                &engine,
                pack.id_for_oracle(DEVICE).unwrap(),
                ZoneKind::Battlefield,
            )
        };
        let command = decision.choose(chosen).unwrap();
        restore(&mut engine, mode);
        answer(&mut engine, &mut reference, next, command, mode);
    }
    if repeated {
        let decision = engine
            .project(PlayerId(1))
            .damage_order
            .expect("two shields need an order");
        let command = MagicCommand::ChooseDamageInterception {
            decision_id: decision.id,
            decision_revision: decision.revision,
            option: decision
                .options
                .iter()
                .find(|option| option.kind == vizier_magic::DamageInterceptionKind::Prevention)
                .unwrap()
                .id,
        };
        restore(&mut engine, mode);
        answer(&mut engine, &mut reference, next, command, mode);
    }
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        if spell { 54 } else { 50 }
    );
    assert!(engine.pending_object_choice_decision().is_none());
    assert!(engine.serialization_record().in_flight.is_none());
    if spell {
        assert_eq!(
            engine
                .project(PlayerId(1))
                .players
                .iter()
                .find(|player| player.id == PlayerId(1))
                .unwrap()
                .graveyard
                .len(),
            1
        );
    }
    decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack)
        .expect("completed prevention replay");
}

#[test]
fn chosen_source_uses_computed_operands_and_resumes_following_ir() {
    assert_prevention(false, false, vizier_magic::ExecutionMode::Production, 1_000);
}

#[test]
fn checked_chosen_source_preserves_computed_operands_across_work_slices() {
    assert_prevention(false, false, vizier_magic::ExecutionMode::Checked, 2);
}

#[test]
fn chosen_source_spell_resumes_damage_and_later_queries() {
    assert_prevention(true, false, vizier_magic::ExecutionMode::Production, 1_000);
}

#[test]
fn checked_source_choice_loops_resume_into_spell_damage_order() {
    assert_prevention(true, true, vizier_magic::ExecutionMode::Checked, 2);
}

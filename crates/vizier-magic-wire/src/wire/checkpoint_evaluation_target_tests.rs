use super::*;
use vizier_rules::{ActionKind, QueryKind, RegionKind};

pub(super) const TARGET_DEVICE: &str = "00000000-0000-4000-8000-000000001201";
pub(super) const TARGET_SPELL: &str = "00000000-0000-4000-8000-000000001202";
pub(super) const REMOVER: &str = "00000000-0000-4000-8000-000000001203";

pub(super) fn target_pack() -> CardPack {
    let sources = concat!(
        include_str!("../../../../fixtures/cards/draw-observation-continuation.jsonl"),
        include_str!("../../../../fixtures/cards/targeted-evaluation-continuation.jsonl")
    );
    let original = CardPack::from_json_lines(sources).unwrap();
    let mut catalog = original.catalog().clone();
    for oracle in [TARGET_DEVICE, TARGET_SPELL] {
        let definition = original.id_for_oracle(oracle).unwrap();
        let ability = &original.abilities(definition)[0];
        let id = ability.primary_program().unwrap();
        let program = &mut catalog.programs[usize::try_from(id.index()).unwrap()];
        let spec = program
            .operations
            .iter()
            .find_map(|operation| match operation {
                Operation::ValidateTarget { target_spec, .. } => Some(*target_spec),
                _ => None,
            })
            .expect("compiled target validation");
        target_program(program, spec);
        original
            .ruleset()
            .verify(program)
            .expect("verified target continuation");
    }
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap()
}

fn target_program(program: &mut vizier_rules::Program, target_spec: u32) {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let two = Register::new(2, ValueType::Int);
    let exile = Register::new(3, ValueType::Region);
    let hand = Register::new(4, ValueType::Region);
    let zero = Register::new(5, ValueType::Int);
    let gain = Register::new(6, ValueType::Bool);
    let three = Register::new(7, ValueType::Int);
    let life = Register::new(8, ValueType::Int);
    program.parameters = vec![target, player];
    program.captures.clear();
    program.required_capabilities = [
        Capability::TargetValidation,
        Capability::RegionQuery,
        Capability::ZoneMoveProposal,
        Capability::LifeChangeProposal,
        Capability::StateQuery,
        Capability::CoreAction(ActionKind::CreateChosenSourceDamagePrevention),
        Capability::CandidateSelection,
        Capability::PlayerDecision,
    ]
    .into();
    program.operations = vec![
        Operation::ValidateTarget {
            target,
            target_spec,
        },
        Operation::ConstInt { out: two, value: 2 },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![player, two],
        },
        Operation::ResolveRegion {
            out: exile,
            kind: RegionKind::Exile,
            owner: None,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![target, exile, player],
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::ConstBool {
            out: gain,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateChosenSourceDamagePrevention,
            inputs: vec![zero, zero, gain],
            continuation_slot: Some(0),
            item_bound: 4,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(player),
        },
        // The original target must not become the exiled successor on resume.
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![target, hand, player],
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
}

pub(super) fn cast_at(engine: &mut MagicEngine, next: &mut u64, oracle: &str, target: ObjectId) {
    let card = object(
        engine,
        engine.card_pack().id_for_oracle(oracle).unwrap(),
        ZoneKind::Hand,
    );
    let outcome = engine.submit(
        player_meta(engine, PlayerId(1), *next),
        MagicCommand::CastSpell { object: card },
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target: {outcome:?}")
    };
    commit_test_command(
        engine,
        next,
        PlayerId(1),
        decision
            .choose_single(vizier_magic::Target::Object(target))
            .unwrap(),
    );
}

fn ready(spell: bool, removed: bool) -> (MagicEngine, u64, ObjectId) {
    let pack = target_pack();
    let fodder = pack.id_for_oracle(FODDER).unwrap();
    let device = pack.id_for_oracle(TARGET_DEVICE).unwrap();
    let library = pack.id_for_oracle(LIBRARY).unwrap();
    let mut deck = vec![fodder; 2];
    deck.extend(
        [REMOVER, TARGET_SPELL, LIBRARY, TARGET_DEVICE].map(|id| pack.id_for_oracle(id).unwrap()),
    );
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [31; 32],
        pack,
        [(PlayerId(1), deck), (PlayerId(2), vec![fodder; 6])],
        4,
    )
    .unwrap();
    let mut next = 1;
    for definition in [device, library] {
        let card = object(&engine, definition, ZoneKind::Hand);
        commit_test_command(
            &mut engine,
            &mut next,
            PlayerId(1),
            MagicCommand::CastSpell { object: card },
        );
        for player in [PlayerId(1), PlayerId(2)] {
            commit_test_command(&mut engine, &mut next, player, MagicCommand::PassPriority);
        }
    }
    let target = object(&engine, device, ZoneKind::Battlefield);
    if spell {
        cast_at(&mut engine, &mut next, TARGET_SPELL, target);
    } else {
        let outcome = engine.submit(
            player_meta(&engine, PlayerId(1), next),
            MagicCommand::ActivateAbility {
                activation: vizier_magic::AbilityActivation {
                    source: target,
                    ability_ordinal: 0,
                },
            },
        );
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("target: {outcome:?}")
        };
        commit_test_command(
            &mut engine,
            &mut next,
            PlayerId(1),
            decision
                .choose_single(vizier_magic::Target::Object(target))
                .unwrap(),
        );
    }
    if removed {
        cast_at(&mut engine, &mut next, REMOVER, target);
        for player in [PlayerId(1), PlayerId(2)] {
            commit_test_command(&mut engine, &mut next, player, MagicCommand::PassPriority);
        }
        assert!(engine.state().objects().get(target).is_none());
    }
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::PassPriority,
    );
    (engine, next, target)
}

fn assert_targets(spell: bool, removed: bool) {
    for mode in [
        vizier_magic::ExecutionMode::Production,
        vizier_magic::ExecutionMode::Checked,
    ] {
        let (mut engine, next, target) = ready(spell, removed);
        let mut reference = engine.clone();
        engine.set_execution_mode(mode);
        engine.set_work_budget(2).unwrap();
        prevention::answer(
            &mut engine,
            &mut reference,
            next,
            MagicCommand::PassPriority,
            mode,
        );
        assert_eq!(
            engine.state().root_instance().players[&PlayerId(1)]
                .life
                .get(),
            if removed { 20 } else { 22 }
        );
        if !removed {
            let bytes = encode_checkpoint_bytes(&engine);
            engine = decode_checkpoint_bytes(&bytes, engine.card_pack().clone()).unwrap();
            engine.set_execution_mode(mode);
            assert_eq!(encode_checkpoint_bytes(&engine), bytes);
            let decision = engine.pending_object_choice_decision().unwrap();
            assert!(
                decision.candidates.contains(&target),
                "the resolving ability still refers to the departed incarnation"
            );
            assert!(engine.project(PlayerId(2)).object_choice.is_none());
            let successor = object(
                &engine,
                engine.card_pack().id_for_oracle(TARGET_DEVICE).unwrap(),
                ZoneKind::Exile,
            );
            assert_ne!(successor, target);
            let source = object(
                &engine,
                engine.card_pack().id_for_oracle(LIBRARY).unwrap(),
                ZoneKind::Battlefield,
            );
            prevention::answer(
                &mut engine,
                &mut reference,
                next,
                decision.choose(source).unwrap(),
                mode,
            );
            assert_eq!(
                engine.state().root_instance().players[&PlayerId(1)]
                    .life
                    .get(),
                50
            );
            assert_eq!(
                object(
                    &engine,
                    engine.card_pack().id_for_oracle(TARGET_DEVICE).unwrap(),
                    ZoneKind::Exile
                ),
                successor
            );
        }
        assert!(engine.serialization_record().in_flight.is_none());
        assert!(engine.project(PlayerId(1)).stack.is_empty());
        assert!(engine.project(PlayerId(1)).priority.holder.is_some());
        decode_checkpoint_bytes(
            &encode_checkpoint_bytes(&engine),
            engine.card_pack().clone(),
        )
        .expect("completed target replay");
    }
}

#[test]
fn evaluated_ability_fizzles_before_any_effect_or_choice_when_its_target_leaves() {
    assert_targets(false, true);
}

#[test]
fn evaluated_spell_fizzles_before_any_effect_or_choice_when_its_target_leaves() {
    assert_targets(true, true);
}

#[test]
fn evaluated_ability_keeps_target_identity_after_a_committed_choice_boundary() {
    assert_targets(false, false);
}

#[test]
fn evaluated_spell_keeps_target_identity_after_a_committed_choice_boundary() {
    assert_targets(true, false);
}

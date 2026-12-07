use super::*;
use vizier_rules::{Capability, Operation, ProposalKind, Register, ValueType};

const DEVICE: &str = "00000000-0000-4000-8000-000000001101";
const LIBRARY: &str = "00000000-0000-4000-8000-000000001102";
const FODDER: &str = "00000000-0000-4000-8000-000000001103";

fn pack(life_change: i64) -> CardPack {
    let original = CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/draw-observation-continuation.jsonl"
    ))
    .expect("draw-observation fixture");
    composed_pack(&original, life_change, |_| {})
}

fn composed_pack(
    original: &CardPack,
    life_change: i64,
    edit: impl FnOnce(&mut vizier_rules::Program),
) -> CardPack {
    let mut catalog = original.catalog().clone();
    let definition = original.id_for_oracle(DEVICE).unwrap();
    let program_id = original.abilities(definition)[0].primary_program().unwrap();
    let program = &mut catalog.programs[usize::try_from(program_id.index()).unwrap()];
    let amount = Register::new(4, ValueType::Int);
    assert_eq!(program.operations.pop(), Some(Operation::Return));
    program.operations.extend([
        Operation::ConstInt {
            out: amount,
            value: life_change,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![program.parameters[0], amount],
        },
        Operation::Return,
    ]);
    program
        .required_capabilities
        .insert(Capability::LifeChangeProposal);
    edit(program);
    original
        .ruleset()
        .verify(program)
        .expect("composed draw verifies");
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash)
        .expect("admit the synthetic IR before starting the game")
}

#[path = "checkpoint_evaluation_damage_tests.rs"]
mod damage;
#[path = "checkpoint_evaluation_damage_departure_tests.rs"]
mod damage_departure;
#[path = "checkpoint_evaluation_damage_result_tests.rs"]
mod damage_result;
#[path = "checkpoint_evaluation_damage_trigger_tests.rs"]
mod damage_trigger;
#[path = "checkpoint_evaluation_departure_tests.rs"]
mod departure;
#[path = "checkpoint_evaluation_discard_tests.rs"]
mod discard;
#[path = "checkpoint_evaluation_draw_chain_tests.rs"]
mod draw_chains;
#[path = "checkpoint_evaluated_draw_replacement_tests.rs"]
mod draw_replacements;
#[path = "checkpoint_evaluation_library_top_tests.rs"]
mod library_top;
#[path = "checkpoint_evaluation_lifetime_tests.rs"]
mod lifetime;
#[path = "checkpoint_evaluation_prevention_tests.rs"]
mod prevention;
#[path = "checkpoint_evaluation_request_departure_tests.rs"]
mod request_departure;
#[path = "checkpoint_evaluation_simultaneous_damage_tests.rs"]
mod simultaneous_damage;
#[path = "checkpoint_evaluation_target_group_tests.rs"]
mod target_groups;
#[path = "checkpoint_evaluation_target_tests.rs"]
mod targets;
#[path = "checkpoint_evaluation_work_tests.rs"]
mod work;

fn pending() -> (MagicEngine, CardPack, u64) {
    pending_with_life_change(3)
}

fn pending_with_life_change(life_change: i64) -> (MagicEngine, CardPack, u64) {
    let pack = pack(life_change);
    let (mut engine, next) = ready_with_pack(&pack, 1);
    let outcome = engine.submit(
        player_meta(&engine, PlayerId(2), next),
        MagicCommand::PassPriority,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.pending_discard_placement_decision().is_some());
    (engine, pack, next)
}

fn ready_with_pack(pack: &CardPack, library_size: usize) -> (MagicEngine, u64) {
    let device = pack.id_for_oracle(DEVICE).unwrap();
    let library = pack.id_for_oracle(LIBRARY).unwrap();
    let (mut engine, mut next) = setup_permanents(pack, library_size, &[device, library]);
    start_observation(&mut engine, &mut next);
    (engine, next)
}

fn setup_permanents(
    pack: &CardPack,
    library_size: usize,
    permanents: &[vizier_content_magic::CardDefId],
) -> (MagicEngine, u64) {
    let fodder = pack.id_for_oracle(FODDER).unwrap();
    let mut first_deck = vec![fodder; library_size];
    first_deck.extend(permanents.iter().rev().copied());
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [31; 32],
        pack.clone(),
        [
            (PlayerId(1), first_deck),
            (PlayerId(2), vec![fodder; library_size + permanents.len()]),
        ],
        permanents.len(),
    )
    .expect("draw engine");
    let mut next = 1;
    for definition in permanents.iter().copied() {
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
    (engine, next)
}

fn start_observation(engine: &mut MagicEngine, next: &mut u64) {
    let device = engine.card_pack().id_for_oracle(DEVICE).unwrap();
    let source = object(engine, device, ZoneKind::Battlefield);
    commit_test_command(
        engine,
        next,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: vizier_magic::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    commit_test_command(engine, next, PlayerId(1), MagicCommand::PassPriority);
}

#[test]
fn checkpoint_resumes_the_live_evaluated_program_after_a_draw_decision() {
    let (mut engine, pack, next) = pending();
    let bytes = encode_checkpoint_bytes(&engine);
    let checkpoint = private::PrivateCheckpoint::decode(bytes.as_slice()).unwrap();
    let evaluation = checkpoint
        .in_flight
        .as_ref()
        .unwrap()
        .evaluation
        .as_ref()
        .expect("checkpoint contains the live program cursor");
    assert!(!evaluation.continuation.as_ref().unwrap().failed);
    assert_pending_flow_scope(&checkpoint, &pack);
    let mut restored =
        decode_checkpoint_bytes(&bytes, pack.clone()).expect("evaluation checkpoint");
    assert_eq!(encode_checkpoint_bytes(&restored), bytes);
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let decision = engine.pending_discard_placement_decision().unwrap();
    let command = decision.choose(decision.cards.clone()).unwrap();
    let meta = player_meta(&engine, decision.player, next);
    let outcome = engine.submit(meta, command.clone());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(restored.submit(meta, command.clone()), outcome);
    assert_eq!(
        encode_checkpoint_bytes(&restored),
        encode_checkpoint_bytes(&engine)
    );
    assert_eq!(
        engine
            .state()
            .root_instance()
            .players
            .get(&PlayerId(1))
            .unwrap()
            .life
            .get(),
        23
    );
    let completed = encode_checkpoint_bytes(&restored);
    assert!(restored.submit_tracked(meta, command).replayed);
    assert_eq!(encode_checkpoint_bytes(&restored), completed);
    decode_checkpoint_bytes(&completed, pack).expect("completed checkpoint replays");
}

#[test]
fn checkpoint_rejects_missing_or_corrupt_live_evaluation_state() {
    let (engine, pack, _) = pending();
    let checkpoint =
        private::PrivateCheckpoint::decode(encode_checkpoint_bytes(&engine).as_slice()).unwrap();
    for field in 0..5 {
        let mut corrupt = checkpoint.clone();
        let cursor = corrupt.in_flight.as_mut().unwrap();
        match field {
            0 => cursor.evaluation = None,
            1 => cursor.evaluation.as_mut().unwrap().program = u32::MAX,
            2 => cursor.evaluation.as_mut().unwrap().continuation = None,
            3 => {
                cursor
                    .evaluation
                    .as_mut()
                    .unwrap()
                    .continuation
                    .as_mut()
                    .unwrap()
                    .failed = true;
            }
            4 => {
                cursor
                    .evaluation
                    .as_mut()
                    .unwrap()
                    .continuation
                    .as_mut()
                    .unwrap()
                    .root_next = u32::MAX;
            }
            _ => unreachable!(),
        }
        assert!(
            decode_checkpoint_bytes(&corrupt.encode_to_vec(), pack.clone()).is_err(),
            "corrupt evaluation field {field}"
        );
    }
}

#[test]
fn resumed_evaluation_keeps_its_command_owner_through_state_based_work_yields() {
    let (mut engine, pack, next) = pending_with_life_change(-30);
    let decision = engine.pending_discard_placement_decision().unwrap();
    let command = decision.choose(decision.cards.clone()).unwrap();
    let meta = player_meta(&engine, decision.player, next);
    let mut uninterrupted = engine.clone();
    let expected = uninterrupted.submit(meta, command.clone());
    assert!(
        matches!(expected, MagicOutcome::Committed(_)),
        "{expected:?}"
    );
    engine.set_work_budget(1).unwrap();
    let safe_state = engine.state().clone();
    let yielded = engine.submit_tracked(meta, command.clone());
    assert!(
        matches!(yielded.outcome, MagicOutcome::WorkYield(_)),
        "{yielded:?}"
    );
    assert_eq!(
        engine.state(),
        &safe_state,
        "the yielded transaction is still private"
    );
    let bytes = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&bytes, pack.clone()).expect("post-evaluation work");
    assert_eq!(encode_checkpoint_bytes(&restored), bytes);
    let retry = restored.submit_tracked(meta, command.clone());
    assert!(retry.replayed);
    assert_eq!(retry.outcome, yielded.outcome);
    assert_eq!(encode_checkpoint_bytes(&restored), bytes);
    let mut outcome = yielded.outcome;
    let mut slices = 0;
    let mut state_based_yield = false;
    while let MagicOutcome::WorkYield(work) = outcome {
        assert!(slices < 8, "bounded state-based fixture");
        state_based_yield |= work.stage == crate::state::BoundaryStage::StateBasedActions;
        restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(&restored), pack.clone())
            .expect("each evaluation and state-based slice restores");
        outcome = restored
            .resume_work_tracked()
            .expect("pending rules work")
            .outcome;
        slices += 1;
    }
    assert!(
        state_based_yield,
        "the fixture must still exercise the state-based continuation"
    );
    assert_eq!(outcome, expected);
    assert_eq!(restored.state(), uninterrupted.state());
    assert_eq!(restored.batches(), uninterrupted.batches());
    let complete = encode_checkpoint_bytes(&restored);
    let retry = restored.submit_tracked(meta, command);
    assert!(retry.replayed);
    assert_eq!(retry.outcome, expected);
    assert_eq!(encode_checkpoint_bytes(&restored), complete);
    decode_checkpoint_bytes(&complete, pack).expect("completed work checkpoint");
}

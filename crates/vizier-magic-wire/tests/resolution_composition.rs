use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::{
    AbilityActivation, CardPack, CommandOrigin, ExecutionMode, MagicCommand, MagicCommandMeta,
    MagicEngine, MagicOutcome, decode_checkpoint_bytes, encode_checkpoint_bytes,
    state::{CardLikeRepresentation, ZoneKind},
};
use vizier_rules::{Capability, Operation, ProposalKind, Register, ValueType};

#[path = "resolution_composition/damage_result.rs"]
mod damage_result;
#[path = "resolution_composition/random_hand.rs"]
mod random_hand;
#[path = "resolution_composition/resource_sequence.rs"]
mod resource_sequence;

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Library Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Draw three cards, then put two cards from your hand on top of your library in any order."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Library Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Draw two cards, then put a card from your hand on top of your library."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000903","name":"Library Filler","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#,
);

fn pack(subject: &str) -> CardPack {
    let original = CardPack::from_json_lines(CARDS).unwrap();
    let mut catalog = original.catalog().clone();
    let definition = original.id_for_name(subject).unwrap();
    let program_id = original.abilities(definition)[0].primary_program().unwrap();
    let program = &mut catalog.programs[usize::try_from(program_id.index()).unwrap()];
    assert_eq!(program.operations.pop(), Some(Operation::Return));
    let Some(Operation::ApplyAction { item_bound, .. }) = program.operations.last_mut() else {
        panic!("library choice action");
    };
    // This fixture never holds more than four candidates. Keep its verified
    // instruction work small enough to restore each one-unit slice.
    *item_bound = 8;
    let action = program.operations.last().unwrap().clone();
    let player = program.parameters[0];
    let life = |index, value| {
        let amount = Register::new(index, ValueType::Int);
        [
            Operation::ConstInt { out: amount, value },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
        ]
    };
    program.operations.splice(0..0, life(10, 3));
    program.operations.extend(life(11, 5));
    let mut second = action;
    let Operation::ApplyAction {
        continuation_slot, ..
    } = &mut second
    else {
        panic!("choice action")
    };
    *continuation_slot = Some(1);
    program.operations.push(second);
    program.operations.extend(life(12, 7));
    program.operations.push(Operation::Return);
    program
        .required_capabilities
        .insert(Capability::LifeChangeProposal);
    original
        .ruleset()
        .verify(program)
        .expect("typed composition verifies");
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap()
}

fn meta(engine: &MagicEngine, player: PlayerId, command: u64) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    }
}

fn object(engine: &MagicEngine, name: &str, zone: ZoneKind) -> ObjectId {
    let definition = engine.card_pack().id_for_name(name).unwrap();
    engine
        .state()
        .objects()
        .iter()
        .find_map(|(id, value)| {
            let card = value
                .representation
                .card_like()
                .and_then(CardLikeRepresentation::card_definition)?;
            let region = engine
                .state()
                .root_instance()
                .regions
                .get(value.location.region)?;
            (engine.object_owner(id) == Some(A) && card == definition && region.kind == zone)
                .then_some(id)
        })
        .unwrap()
}

fn ready(subject: &str) -> (MagicEngine, CardPack, u64) {
    let pack = pack(subject);
    ready_with_pack(subject, pack, 1)
}

fn ready_with_pack(subject: &str, pack: CardPack, opening: usize) -> (MagicEngine, CardPack, u64) {
    let mut deck = vec![pack.id_for_name("Library Filler").unwrap(); 20];
    deck.push(pack.id_for_name(subject).unwrap());
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"compose-library!"),
        [19; 32],
        pack.clone(),
        [(A, deck.clone()), (B, deck)],
        opening,
    )
    .unwrap();
    let card = object(&engine, subject, ZoneKind::Hand);
    assert!(matches!(
        engine.submit(
            meta(&engine, A, 1),
            MagicCommand::CastSpell { object: card }
        ),
        MagicOutcome::Committed(_)
    ));
    if subject == "Library Device" {
        for (id, player) in [(2, A), (3, B)] {
            assert!(matches!(
                engine.submit(meta(&engine, player, id), MagicCommand::PassPriority),
                MagicOutcome::Committed(_)
            ));
        }
        let source = object(&engine, subject, ZoneKind::Battlefield);
        assert!(matches!(
            engine.submit(
                meta(&engine, A, 4),
                MagicCommand::ActivateAbility {
                    activation: AbilityActivation {
                        source,
                        ability_ordinal: 0
                    },
                }
            ),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            engine.submit(meta(&engine, A, 5), MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
        (engine, pack, 6)
    } else {
        assert!(matches!(
            engine.submit(meta(&engine, A, 2), MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
        (engine, pack, 3)
    }
}

fn submit_restoring(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
    mode: ExecutionMode,
) -> MagicOutcome {
    let safe_state = engine.state().clone();
    let safe_batches = engine.batches().to_vec();
    let mut outcome = engine.submit_tracked(meta, command).outcome;
    let mut slices = 0;
    while matches!(outcome, MagicOutcome::WorkYield(_)) {
        slices += 1;
        assert!(slices < 200, "bounded composed resolution");
        assert_eq!(
            engine.state(),
            &safe_state,
            "work slices must not publish a prefix"
        );
        assert_eq!(engine.batches(), safe_batches);
        assert_eq!(engine.pending_work_meta().unwrap().actor, ActorId(102));
        let record = engine.serialization_record();
        let owner = engine.pending_work_meta().unwrap();
        assert_eq!(
            record.idempotency[&(owner.actor, owner.command_id)].meta,
            owner
        );
        let bytes = encode_checkpoint_bytes(engine);
        *engine = decode_checkpoint_bytes(&bytes, engine.card_pack().clone()).unwrap_or_else(|error| {
            let record = engine.serialization_record();
            let work = record.boundary_work.as_ref().unwrap();
            panic!("work checkpoint: {error:?}; native={:?}; meta={:?}; slices={}; iterations={}; evaluation={:?}",
                MagicEngine::from_serialization_record(engine.card_pack().clone(), record.clone()).map(|_| ()),
                work.meta, work.completed_slices, work.completed_iterations, work.evaluation);
        });
        engine.set_execution_mode(mode);
        assert_eq!(encode_checkpoint_bytes(engine), bytes);
        outcome = engine.resume_work_tracked().expect("retained work").outcome;
    }
    outcome
}

fn assert_sequence(
    subject: &str,
    required: usize,
    budget: u32,
    mode: ExecutionMode,
) -> MagicEngine {
    let (mut engine, pack, command_id) = ready(subject);
    engine.set_execution_mode(mode);
    engine.set_work_budget(budget).unwrap();
    let resolution_meta = meta(&engine, B, command_id);
    let mut outcome = submit_restoring(
        &mut engine,
        resolution_meta,
        MagicCommand::PassPriority,
        mode,
    );
    for life in [23, 28] {
        let MagicOutcome::SuspendedObjectGroup(decision) = outcome else {
            panic!("choice: {outcome:?}")
        };
        assert_eq!(engine.state().root_instance().players[&A].life.get(), life);
        assert!(decision.ordered);
        assert_eq!(decision.minimum as usize, required);
        assert_eq!(decision.maximum as usize, required);
        let checkpoint = encode_checkpoint_bytes(&engine);
        engine = decode_checkpoint_bytes(&checkpoint, pack.clone())
            .expect("resume the instruction cursor");
        engine.set_execution_mode(mode);
        assert_eq!(encode_checkpoint_bytes(&engine), checkpoint);
        assert_corrupt_request_rejected(&engine);
        let duplicate = MagicCommand::ChooseObjectGroup {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            objects: vec![decision.candidates[0]; required.max(2)],
        };
        let wrong_zone = MagicCommand::ChooseObjectGroup {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            objects: vec![object(&engine, "Library Filler", ZoneKind::Library); required],
        };
        let stale = MagicCommand::ChooseObjectGroup {
            decision_id: decision.id,
            decision_revision: vizier_core::StateRevision(decision.expected_revision.0 + 1),
            objects: decision.candidates[..required].to_vec(),
        };
        for invalid in [duplicate, wrong_zone, stale] {
            assert!(matches!(
                engine.submit(meta(&engine, A, command_id), invalid),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(encode_checkpoint_bytes(&engine), checkpoint);
        }
        let answer = decision
            .choose(decision.candidates[..required].to_vec())
            .unwrap();
        let answer_meta = meta(&engine, A, command_id);
        assert!(matches!(
            engine.submit(meta(&engine, B, command_id), answer.clone()),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(encode_checkpoint_bytes(&engine), checkpoint);
        outcome = submit_restoring(&mut engine, answer_meta, answer.clone(), mode);
        let completed = encode_checkpoint_bytes(&engine);
        let retry = engine.submit_tracked(answer_meta, answer);
        assert!(retry.replayed);
        assert_eq!(retry.outcome, outcome);
        assert_eq!(encode_checkpoint_bytes(&engine), completed);
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.state().root_instance().players[&A].life.get(), 35);
    decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack).expect("completed replay");
    engine
}

fn assert_corrupt_request_rejected(engine: &MagicEngine) {
    use vizier_magic_wire::state::EvaluationRequest;
    for mutation in 0..3 {
        let mut record = engine.serialization_record();
        let cursor = record.in_flight.as_mut().unwrap();
        let Some(EvaluationRequest::LibraryTopChoice(request)) =
            cursor.evaluation.as_mut().unwrap().requests.front_mut()
        else {
            panic!("typed library request");
        };
        match mutation {
            0 => request.count = 0,
            1 => request.count = -1,
            _ => request.player = B,
        }
        cursor.refresh_hash();
        assert!(
            MagicEngine::from_serialization_record(engine.card_pack().clone(), record).is_err()
        );
    }
}

fn compare_sequences(subject: &str, required: usize) {
    let expected = assert_sequence(subject, required, 64, ExecutionMode::Production);
    for mode in [ExecutionMode::Production, ExecutionMode::Checked] {
        let sliced = assert_sequence(subject, required, 1, mode);
        assert_eq!(sliced.state(), expected.state());
        assert_eq!(sliced.batches(), expected.batches());
    }
}

#[test]
fn spell_library_choices_compose_with_effects_before_between_and_after() {
    compare_sequences("Library Spell", 2);
}

#[test]
fn activated_library_choices_compose_with_effects_before_between_and_after() {
    compare_sequences("Library Device", 1);
}

#[test]
fn library_choice_concession_clears_the_retained_request() {
    for subject in ["Library Spell", "Library Device"] {
        let (mut engine, pack, command_id) = ready(subject);
        assert!(matches!(
            engine.submit(meta(&engine, B, command_id), MagicCommand::PassPriority),
            MagicOutcome::SuspendedObjectGroup(_)
        ));
        let before = encode_checkpoint_bytes(&engine);
        engine = decode_checkpoint_bytes(&before, pack.clone()).unwrap();
        let outcome = engine.submit(meta(&engine, A, 100), MagicCommand::Concede);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert!(engine.pending_object_group_decision().is_none());
        decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack)
            .expect("concession replay");
    }
}

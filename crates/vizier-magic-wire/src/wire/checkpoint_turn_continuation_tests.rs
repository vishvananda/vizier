use super::*;
use crate::state::{
    CharacteristicRules, CommittedEvent, DamageState, EventProvenance, MagicState, ObjectRole,
    PermanentState, RegionPlacement, RuleTag, RulesSource, VisibilityScope, ZoneChangeContext,
    ZoneChangeRequest,
};

const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const VAULT: &str = "99d4d99d-cf56-45aa-aa39-a250695612f2";
const ORB: &str = "1dcbd583-3388-4b34-a7cd-131648aa6abd";
const OPTIONAL: &str = "00000000-0000-4000-8000-000000000980";

// Arrange a tapped board at the end step; every subsequent choice and turn
// transition uses the production command path and the binary checkpoint codec.
fn setup() -> (MagicEngine, CardPack) {
    let pack = CardPack::from_json_lines(concat!(
        include_str!("../../../../fixtures/cards/vertical-slice.jsonl"),
        "\n",
        include_str!("../../../../fixtures/cards/untap-continuation.jsonl"),
    ))
    .unwrap();
    let id = |oracle| pack.id_for_oracle(oracle).unwrap();
    let decks = [(PlayerId(1), ORB), (PlayerId(2), VAULT)].map(|(player, relic)| {
        let mut deck = vec![id(FOREST); 5];
        deck.extend([id(FOREST), id(FOREST), id(relic), id(OPTIONAL)]);
        (player, deck)
    });
    let engine =
        MagicEngine::new_with_opening_hands(MatchId([6; 16]), [7; 32], pack.clone(), decks, 4)
            .unwrap();
    let mut state = engine.state().serialization_record();
    let address = state.scheduler.active;
    let turn = &mut state
        .instances
        .get_mut(address.game)
        .unwrap()
        .flows
        .get_mut(address.flow)
        .unwrap()
        .turn;
    turn.phase = PhaseKind::Ending;
    turn.step = Some(StepKind::End);
    let timestamp = state.next_timestamp;
    let mut state = MagicState::from_serialization_record(state);
    let context = state.flow_context(address).unwrap();
    let battlefield = context.location(ZoneKind::Battlefield, None).unwrap();
    let mut requests = Vec::new();
    for player in [PlayerId(1), PlayerId(2)] {
        let hand = context.location(ZoneKind::Hand, Some(player)).unwrap();
        for object in context.objects_in(hand).unwrap() {
            let definition = state
                .objects()
                .get(*object)
                .unwrap()
                .representation
                .card_like()
                .unwrap()
                .card_definition()
                .unwrap();
            requests.push(ZoneChangeRequest::move_to(
                *object,
                address.game,
                battlefield,
                RegionPlacement::Top,
                ObjectRole::Permanent(PermanentState {
                    base_controller: player,
                    controlled_since: timestamp,
                    tapped: definition != id(ORB),
                    tap_state_epoch: timestamp,
                    phased_out: false,
                    damage: DamageState {
                        marked: 0_i64.into(),
                        deathtouch_sources: Vec::new(),
                        last_marked_at: None,
                    },
                    battlefield_timestamp: timestamp,
                    last_declared_attacker_turn: None,
                }),
            ));
        }
    }
    let batch = crate::state::propose_zone_changes(
        &state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &CharacteristicRules::default(),
        },
        &requests,
    )
    .unwrap();
    let event = CommittedEvent {
        sequence: state.next_event(),
        provenance: EventProvenance {
            source: RulesSource::Rule(RuleTag(998)),
            cause: crate::state::CauseRef::Rule(RuleTag(998)),
            parent: None,
            transaction: state.serialization_record().next_transaction,
        },
        visibility: VisibilityScope::Private,
        kind: MagicEventKind::ZoneChanged(batch),
    };
    crate::state::apply_committed_event(&mut state, &event).unwrap();
    let mut record = engine.serialization_record();
    record.state = state.clone();
    record.initial_state = state;
    (
        MagicEngine::from_serialization_record(pack.clone(), record).unwrap(),
        pack,
    )
}

fn submit_restored(
    engine: &mut MagicEngine,
    pack: &CardPack,
    metadata: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let bytes = encode_checkpoint_bytes(engine);
    let mut restored =
        decode_checkpoint_bytes(&bytes, pack.clone()).expect("restore choice boundary");
    assert_eq!(encode_checkpoint_bytes(&restored), bytes);
    let outcome = engine.submit(metadata, command.clone());
    assert_eq!(restored.submit(metadata, command.clone()), outcome);
    assert_eq!(
        restored.submit(metadata, command),
        outcome,
        "idempotent restored answer"
    );
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    outcome
}

#[test]
fn binary_checkpoints_preserve_replacement_and_both_untap_decisions() {
    for skip in [false, true] {
        let (mut engine, pack) = setup();
        let mut next = 1;
        commit_test_command(
            &mut engine,
            &mut next,
            PlayerId(1),
            MagicCommand::PassPriority,
        );
        let metadata = player_meta(&engine, PlayerId(2), next);
        let outcome = submit_restored(&mut engine, &pack, metadata, MagicCommand::PassPriority);
        let MagicOutcome::SuspendedReplacement(choice) = outcome else {
            panic!("replacement: {outcome:?}");
        };
        let metadata = player_meta(&engine, choice.player, next);
        let outcome = submit_restored(
            &mut engine,
            &pack,
            metadata,
            choice.choose(u32::from(skip)).unwrap(),
        );
        let MagicOutcome::SuspendedObjectChoice(choice) = outcome else {
            panic!("constrained untap: {outcome:?}");
        };
        assert_eq!(choice.player, if skip { PlayerId(1) } else { PlayerId(2) });
        assert_eq!(choice.candidates.len(), 2);
        let metadata = player_meta(&engine, choice.player, next);
        let outcome = submit_restored(
            &mut engine,
            &pack,
            metadata,
            MagicCommand::ChooseObject {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                object: choice.candidates[0],
            },
        );
        let MagicOutcome::SuspendedTapState(choice) = outcome else {
            panic!("optional untap: {outcome:?}");
        };
        let metadata = player_meta(&engine, choice.player, next);
        let outcome = submit_restored(
            &mut engine,
            &pack,
            metadata,
            MagicCommand::ChooseTappedState {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                tapped: false,
            },
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        let bytes = encode_checkpoint_bytes(&engine);
        let restored =
            decode_checkpoint_bytes(&bytes, pack.clone()).expect("final turn checkpoint");
        assert_eq!(encode_checkpoint_bytes(&restored), bytes);
        assert_eq!(
            restored.project(PlayerId(1)).turn.active_player,
            Some(choice.player)
        );
        let record = restored.serialization_record();
        assert_eq!(
            MagicEngine::production_replay(record.initial_state, &record.batches).unwrap(),
            record.state
        );
    }
}

#[test]
fn binary_checkpoint_rejects_missing_retained_turn_history() {
    let (mut engine, pack) = setup();
    let mut next = 1;
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::PassPriority,
    );
    let metadata = player_meta(&engine, PlayerId(2), next);
    let MagicOutcome::SuspendedReplacement(choice) =
        engine.submit(metadata, MagicCommand::PassPriority)
    else {
        panic!("replacement");
    };
    let metadata = player_meta(&engine, choice.player, next);
    assert!(matches!(
        engine.submit(metadata, choice.choose(0).unwrap()),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    let bytes = encode_checkpoint_bytes(&engine);
    let mut checkpoint = private::PrivateCheckpoint::decode(bytes.as_slice()).unwrap();
    checkpoint
        .in_flight
        .as_mut()
        .unwrap()
        .rule_replacement_selections
        .clear();
    assert!(decode_checkpoint_bytes(&checkpoint.encode_to_vec(), pack).is_err());
}

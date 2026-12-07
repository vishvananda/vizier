use super::*;
use crate::state::{
    CardComponentId, ComponentOwner, ContinuationId, DamageState, FlowAddress, FlowStatus,
    GameInstanceId, GameInstanceState, MagicState, MagicStateRecord, ObjectRole, PermanentState,
    RegionPlacement, SuspendedParent, TopologyDescriptor, ZoneChangeContext, ZoneChangeRequest,
};
use vizier_core::ValidateDomain;

// Arrange only the game topology and starting objects. Ring, its draw replacement,
// private choice and subsequent entry run through ordinary commands and codecs.
fn setup() -> (MagicEngine, [CardComponentId; 3], CardComponentId) {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let id = |oracle| pack.id_for_oracle(oracle).unwrap();
    let deck = vec![
        id(RING),
        id(DRAW_DEVICE),
        id(OUTSIDE_ALPHA),
        id(OUTSIDE_BETA),
    ];
    let mut engine = MagicEngine::new_shuffled_playtest_match_with_outside_game(
        MatchId([6; 16]),
        [54; 32],
        pack.clone(),
        [(PlayerId(1), deck), (PlayerId(2), vec![id(MOUNTAIN); 8])],
        [
            (PlayerId(1), vec![id(OUTSIDE_ALPHA)]),
            (PlayerId(2), Vec::new()),
        ],
        1,
    )
    .unwrap();
    let mut state = engine.state().serialization_record();
    let root = state.scheduler.active;
    let outside = state.instances.get(root.game).unwrap().players[&PlayerId(1)].outside_game[0];
    let middle = child(&mut state);
    let leaf = child(&mut state);
    let mut requests = Vec::new();
    let mut selected = Vec::new();
    for (object, value) in state.objects().iter() {
        let card = value.representation.card_like().unwrap();
        let definition = card.card_definition().unwrap();
        let component = card.components()[0];
        let (game, zone, player, role) = if [id(RING), id(DRAW_DEVICE)].contains(&definition) {
            (leaf, ZoneKind::Battlefield, None, permanent(&state))
        } else if definition == id(OUTSIDE_ALPHA) {
            selected.push(component);
            (
                middle,
                ZoneKind::Hand,
                Some(PlayerId(1)),
                ObjectRole::ZoneCard,
            )
        } else if definition == id(OUTSIDE_BETA) {
            selected.push(component);
            continue;
        } else {
            (
                leaf,
                ZoneKind::Library,
                Some(PlayerId(2)),
                ObjectRole::ZoneCard,
            )
        };
        let location = MagicState::from_serialization_record(state.clone())
            .flow_context(game)
            .unwrap()
            .location(zone, player)
            .unwrap();
        requests.push(ZoneChangeRequest::move_to(
            object,
            game.game,
            location,
            RegionPlacement::Top,
            role,
        ));
    }
    let domain = transfer_fixture(state, &pack, &requests);
    let mut state = domain.serialization_record();
    // Current ownership, not the printed deck owner, governs Ring's choices.
    let opponent_card = state
        .objects()
        .iter()
        .find_map(|(_, object)| {
            let card = object.representation.card_like()?;
            (card.card_definition() == Some(id(MOUNTAIN))).then_some(card.components()[0])
        })
        .unwrap();
    let own_card = selected[1];
    state.components.get_mut(own_card).unwrap().owner = ComponentOwner::Player(PlayerId(2));
    // Move one former opponent card into the parent hand and transfer ownership.
    let card = state
        .components
        .get(opponent_card)
        .unwrap()
        .current_object
        .unwrap();
    let location = MagicState::from_serialization_record(state.clone())
        .flow_context(root)
        .unwrap()
        .location(ZoneKind::Hand, Some(PlayerId(1)))
        .unwrap();
    state.components.get_mut(opponent_card).unwrap().owner = ComponentOwner::Player(PlayerId(1));
    let state = transfer_fixture(
        state,
        &pack,
        &[ZoneChangeRequest::move_to(
            card,
            root.game,
            location,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )],
    );
    state.validate().unwrap();
    let mut record = engine.serialization_record();
    record.initial_state = state.clone();
    record.state = state;
    record.batches.clear();
    record.idempotency.clear();
    engine = MagicEngine::from_serialization_record(pack, record).unwrap();
    (engine, [selected[0], opponent_card, outside], own_card)
}

fn transfer_fixture(
    state: MagicStateRecord,
    pack: &CardPack,
    requests: &[ZoneChangeRequest],
) -> MagicState {
    let mut domain = MagicState::from_serialization_record(state);
    let batch = crate::state::propose_zone_changes(
        &domain,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: &crate::state::CharacteristicRules::default(),
        },
        requests,
    )
    .unwrap();
    let event = crate::state::CommittedEvent {
        sequence: domain.next_event(),
        provenance: crate::state::EventProvenance {
            source: crate::state::RulesSource::Rule(crate::state::RuleTag(729)),
            cause: crate::state::CauseRef::Rule(crate::state::RuleTag(729)),
            parent: None,
            transaction: domain.serialization_record().next_transaction,
        },
        visibility: crate::state::VisibilityScope::Private,
        kind: MagicEventKind::ZoneChanged(batch),
    };
    crate::state::apply_committed_event(&mut domain, &event).unwrap();
    domain
}

fn child(state: &mut MagicStateRecord) -> FlowAddress {
    let parent = state.scheduler.active;
    let game = GameInstanceId::from_index(u32::try_from(state.instances.len()).unwrap());
    let (mut child, flow) = GameInstanceState::new(
        game,
        &TopologyDescriptor::standard_two_player([PlayerId(1), PlayerId(2)], 20_i64.into()),
    )
    .unwrap();
    child.parent = Some(SuspendedParent {
        game: parent.game,
        flow: parent.flow,
        continuation: ContinuationId(u64::from(game.index()) + 1),
    });
    let ticket = state.scheduler.next_ticket;
    let selected = child.flows.get_mut(flow).unwrap();
    selected.turn.phase = PhaseKind::PrecombatMain;
    selected.turn.step = None;
    selected.priority = crate::state::PriorityState::Window {
        holder: PlayerId(1),
        started_with: PlayerId(1),
        passed: Vec::new(),
        revision: state.revision,
    };
    selected.status = FlowStatus::Runnable { ticket };
    for player in child.players.values_mut() {
        player.unlimited_mana = true;
        player.opening_hand.status = crate::state::OpeningHandStatus::Kept;
    }
    state
        .instances
        .get_mut(parent.game)
        .unwrap()
        .flows
        .get_mut(parent.flow)
        .unwrap()
        .status = FlowStatus::SuspendedBySubgame { child: game };
    assert_eq!(state.instances.insert(child).unwrap(), game);
    let active = FlowAddress { game, flow };
    state.scheduler.active = active;
    state.scheduler.runnable = [active].into();
    state.scheduler.current = None;
    state.scheduler.next_ticket = ticket + 1;
    active
}

fn permanent(state: &MagicStateRecord) -> ObjectRole {
    ObjectRole::Permanent(PermanentState {
        base_controller: PlayerId(1),
        controlled_since: state.next_timestamp,
        tapped: false,
        tap_state_epoch: state.next_timestamp,
        phased_out: false,
        damage: DamageState {
            marked: 0_i64.into(),
            deathtouch_sources: Vec::new(),
            last_marked_at: None,
        },
        battlefield_timestamp: state.next_timestamp,
        last_declared_attacker_turn: None,
    })
}

#[test]
fn nested_ring_choices_restore_current_ownership_and_ancestor_pools() {
    for selection in 0..3 {
        let (mut engine, expected, excluded) = setup();
        let pack = CardPack::from_json_lines(CARDS).unwrap();
        let mut next = 1;
        let mut pending = None;
        for oracle in [RING, DRAW_DEVICE] {
            give_priority(&mut engine, &mut next, PlayerId(1));
            let source = object(
                &engine,
                pack.id_for_oracle(oracle).unwrap(),
                ZoneKind::Battlefield,
            );
            commit(
                &mut engine,
                &mut next,
                PlayerId(1),
                MagicCommand::ActivateAbility {
                    activation: crate::AbilityActivation {
                        source,
                        ability_ordinal: 0,
                    },
                },
            );
            let result = pass_window(&mut engine, &mut next);
            if oracle == RING {
                assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
            } else {
                let MagicOutcome::SuspendedComponent(choice) = result else {
                    panic!("component choice: {result:?}");
                };
                pending = Some(choice);
            }
        }
        let choice = pending.unwrap();
        assert_eq!(choice.candidates.len(), expected.len());
        assert!(expected.iter().all(|card| choice.candidates.contains(card)));
        assert!(!choice.candidates.contains(&excluded));
        assert!(engine.project(PlayerId(2)).component.is_none());
        let mut restored =
            decode_checkpoint_bytes(&encode_checkpoint_bytes(&engine), pack.clone()).unwrap();
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        let command = choice.choose(expected[selection]).unwrap();
        let meta = player_meta(&engine, PlayerId(1), next - 1);
        let outcome = engine.submit(meta, command.clone());
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert_eq!(restored.submit(meta, command.clone()), outcome);
        restored = decode_checkpoint_bytes(&encode_checkpoint_bytes(&restored), pack).unwrap();
        assert!(restored.submit_tracked(meta, command).replayed);
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        let state = engine.state().serialization_record();
        let entered = state
            .components
            .get(expected[selection])
            .unwrap()
            .current_object
            .unwrap();
        assert_eq!(
            state.objects().get(entered).unwrap().game,
            state.scheduler.active.game
        );
        assert_eq!(engine.project(PlayerId(1)).players[0].hand.len(), 1);
        assert_eq!(
            MagicEngine::production_replay(
                engine.serialization_record().initial_state,
                engine.batches()
            )
            .unwrap(),
            *engine.state()
        );
    }
}

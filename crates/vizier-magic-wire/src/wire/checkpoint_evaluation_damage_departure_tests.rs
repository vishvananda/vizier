use super::*;
use vizier_magic::ExecutionMode;
use vizier_rules::ActionKind;

const ANCHOR: &str = "00000000-0000-4000-8000-000000001210";

fn pack() -> CardPack {
    let sources = concat!(
        include_str!("../../../../fixtures/cards/draw-observation-continuation.jsonl"),
        include_str!("../../../../fixtures/cards/damage-continuation.jsonl"),
        include_str!("../../../../fixtures/cards/targeted-evaluation-continuation.jsonl"),
        include_str!("../../../../fixtures/cards/damage-departure-continuation.jsonl"),
    );
    let original = damage::damage_pack_from(&CardPack::from_json_lines(sources).unwrap(), |_| {});
    let original = owner_transfer_pack(&original);
    let mut catalog = original.catalog().clone();
    let device = original.id_for_oracle(DEVICE).unwrap();
    let definition = original.abilities(device)[0].id;
    let ability = &mut catalog.abilities[usize::try_from(definition.index()).unwrap()];
    let donor = original.id_for_oracle(targets::REMOVER).unwrap();
    ability
        .targets
        .push(original.abilities(donor)[0].targets[1].clone());
    let program = ability.primary_program().unwrap();
    let program = &mut catalog.programs[usize::try_from(program.index()).unwrap()];
    let recipient = Register::new(8, ValueType::Player);
    program.parameters.insert(0, recipient);
    for operation in &mut program.operations {
        if let Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs,
        } = operation
        {
            inputs[0] = recipient;
        }
    }
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap()
}

pub(super) fn owner_transfer_pack(original: &CardPack) -> CardPack {
    let mut catalog = original.catalog().clone();
    let card = original.id_for_oracle(targets::REMOVER).unwrap();
    let definition = original.abilities(card)[0].id;
    let ability = &mut catalog.abilities[usize::try_from(definition.index()).unwrap()];
    ability.targets[0].predicate = vizier_content_magic::TargetPredicate::Permanent;
    let mut recipient = ability.targets[0].clone();
    recipient.predicate = vizier_content_magic::TargetPredicate::Player;
    ability.targets.push(recipient.clone());
    let program = ability.primary_program().unwrap();
    let program = &mut catalog.programs[usize::try_from(program.index()).unwrap()];
    let target = Register::new(0, ValueType::Target);
    let owner = Register::new(1, ValueType::Player);
    program.parameters = vec![target, owner];
    program.captures.clear();
    program.required_capabilities = [Capability::CoreAction(ActionKind::ChangeObjectOwner)].into();
    program.operations = vec![
        Operation::ApplyAction {
            kind: ActionKind::ChangeObjectOwner,
            inputs: vec![target, owner],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ];
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap()
}

fn ready(recipient: PlayerId) -> (MagicEngine, u64, ObjectId) {
    let pack = pack();
    let permanents =
        [DEVICE, LIBRARY, damage::SHIELD, ANCHOR].map(|id| pack.id_for_oracle(id).unwrap());
    let donor = pack.id_for_oracle(targets::REMOVER).unwrap();
    let fodder = pack.id_for_oracle(FODDER).unwrap();
    let mut deck = vec![fodder; 3];
    deck.extend(permanents);
    deck.push(donor);
    let mut topology = crate::state::TopologyDescriptor::standard_two_player(
        [PlayerId(1), PlayerId(2)],
        20_i64.into(),
    );
    topology.players.push(vizier_magic::state::PlayerTopology {
        seat: vizier_magic::state::SeatId(2),
        player: PlayerId(3),
        starting_life: 20_i64.into(),
    });
    let mut engine = MagicEngine::new_with_topology(
        MatchId([6; 16]),
        [31; 32],
        pack,
        &topology,
        vec![
            (PlayerId(1), deck),
            (PlayerId(2), vec![fodder; 8]),
            (PlayerId(3), vec![fodder; 8]),
        ],
        5,
    )
    .unwrap();
    let mut next = 1;
    for definition in permanents {
        let card = object(&engine, definition, ZoneKind::Hand);
        commit_test_command(
            &mut engine,
            &mut next,
            PlayerId(1),
            MagicCommand::CastSpell { object: card },
        );
        resolve(&mut engine, &mut next);
    }
    let anchor = object(&engine, permanents[3], ZoneKind::Battlefield);
    transfer(&mut engine, &mut next, donor, anchor);
    let source = object(&engine, permanents[2], ZoneKind::Battlefield);
    for _ in 0..3 {
        let outcome = engine.submit(
            player_meta(&engine, PlayerId(1), next),
            MagicCommand::ActivateAbility {
                activation: vizier_magic::AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        let MagicOutcome::Suspended(choice) = outcome else {
            panic!("shield target: {outcome:?}")
        };
        commit_test_command(
            &mut engine,
            &mut next,
            PlayerId(1),
            choice
                .choose_single(vizier_magic::Target::Player(recipient))
                .unwrap(),
        );
        resolve(&mut engine, &mut next);
    }
    let source = object(&engine, permanents[0], ZoneKind::Battlefield);
    let outcome = engine.submit(
        player_meta(&engine, PlayerId(1), next),
        MagicCommand::ActivateAbility {
            activation: vizier_magic::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("damage recipient: {outcome:?}")
    };
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        choice
            .choose_single(vizier_magic::Target::Player(recipient))
            .unwrap(),
    );
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::PassPriority,
    );
    commit_test_command(
        &mut engine,
        &mut next,
        PlayerId(2),
        MagicCommand::PassPriority,
    );
    (engine, next, anchor)
}

fn resolve(engine: &mut MagicEngine, next: &mut u64) {
    for player in [PlayerId(1), PlayerId(2), PlayerId(3)] {
        commit_test_command(engine, next, player, MagicCommand::PassPriority);
    }
}

pub(super) fn transfer(
    engine: &mut MagicEngine,
    next: &mut u64,
    donor: vizier_content_magic::CardDefId,
    anchor: ObjectId,
) {
    let card = object(engine, donor, ZoneKind::Hand);
    let outcome = engine.submit(
        player_meta(engine, PlayerId(1), *next),
        MagicCommand::CastSpell { object: card },
    );
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("ownership targets: {outcome:?}")
    };
    let groups = [
        vizier_magic::Target::Object(anchor),
        vizier_magic::Target::Player(PlayerId(3)),
    ]
    .into_iter()
    .zip(&choice.groups)
    .map(|(target, group)| vizier_magic::TargetSelection {
        group_id: group.id,
        targets: vec![target],
        divisions: vec![],
    })
    .collect();
    commit_test_command(
        engine,
        next,
        PlayerId(1),
        MagicCommand::ChooseTargets {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            groups,
        },
    );
    resolve(engine, next);
}

fn assert_departure(mode: ExecutionMode) {
    let (mut engine, next, anchor) = ready(PlayerId(1));
    let mut reference = engine.clone();
    engine.set_work_budget(4).unwrap();
    let mut evidence = work::Evidence::for_actor(ActorId(103));
    damage_result::answer(
        &mut engine,
        &mut reference,
        MagicCommand::PassPriority,
        PlayerId(3),
        next,
        mode,
        &mut evidence,
    );
    let first = decision(&engine);
    assert_eq!(first.options.len(), 4);
    let shield = first
        .options
        .iter()
        .find(|option| option.source != Some(anchor))
        .unwrap()
        .id;
    damage_result::answer(
        &mut engine,
        &mut reference,
        first.choose(shield).unwrap(),
        PlayerId(1),
        next,
        mode,
        &mut evidence,
    );
    let saved = engine.serialization_record().in_flight.unwrap();
    let Some(vizier_magic::state::EvaluationRequest::Damage(request)) =
        saved.evaluation.as_ref().unwrap().requests.front()
    else {
        panic!("damage request")
    };
    let progress = request.progress.as_ref().unwrap();
    assert_eq!(progress.choices_applied, 1);
    assert_eq!(
        progress.effects.len(),
        1,
        "the selected shield has not committed yet"
    );
    let stale = decision(&engine);
    assert!(
        stale
            .options
            .iter()
            .any(|option| option.source == Some(anchor))
    );
    let stale_command = stale.choose(stale.options[0].id).unwrap();
    damage_result::answer(
        &mut engine,
        &mut reference,
        MagicCommand::Concede,
        PlayerId(3),
        next + 1,
        mode,
        &mut evidence,
    );
    assert!(engine.state().objects().get(anchor).is_none());
    let refreshed = decision(&engine);
    assert_eq!(refreshed.player, PlayerId(1));
    assert_eq!(refreshed.options.len(), 2);
    assert!(
        refreshed
            .options
            .iter()
            .all(|option| option.source != Some(anchor))
    );
    let bytes = encode_checkpoint_bytes(&engine);
    let meta = player_meta(&engine, PlayerId(1), next);
    assert!(matches!(
        engine.submit(meta, stale_command),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(encode_checkpoint_bytes(&engine), bytes);
    assert!(engine.project(PlayerId(2)).damage_order.is_none());
    damage_result::answer(
        &mut engine,
        &mut reference,
        refreshed.choose(refreshed.options[0].id).unwrap(),
        PlayerId(1),
        next + 1,
        mode,
        &mut evidence,
    );
    let discard = engine.pending_discard_placement_decision().unwrap();
    damage_result::answer(
        &mut engine,
        &mut reference,
        discard.choose(discard.cards.clone()).unwrap(),
        PlayerId(1),
        next + 1,
        mode,
        &mut evidence,
    );
    assert!(evidence.restored_slices() > 0);
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        48
    );
    assert!(engine.serialization_record().in_flight.is_none());
    decode_checkpoint_bytes(
        &encode_checkpoint_bytes(&engine),
        engine.card_pack().clone(),
    )
    .unwrap();
}

fn decision(engine: &MagicEngine) -> vizier_magic::PendingDamageOrderDecision {
    let cursor = engine.serialization_record().in_flight.unwrap();
    let vizier_magic::InFlightStage::DamageOrder { options, .. } = cursor.stage else {
        panic!("pending damage order");
    };
    let visible = engine.project(cursor.decision_player).damage_order.unwrap();
    assert_eq!(visible.options.len(), options.len());
    vizier_magic::PendingDamageOrderDecision {
        id: cursor.decision,
        expected_revision: cursor.decision_revision,
        player: cursor.decision_player,
        authority: visible.authority,
        options: options
            .into_iter()
            .map(|option| vizier_magic::PendingDamageInterceptionOption {
                id: option.id,
                kind: option.kind,
                source: option.source,
                share: option.share(),
            })
            .collect(),
    }
}

#[test]
fn departure_removes_only_unselected_damage_candidates() {
    assert_departure(ExecutionMode::Production);
}

#[test]
fn checked_departure_removes_only_unselected_damage_candidates() {
    assert_departure(ExecutionMode::Checked);
}

fn chooser_departure(mode: ExecutionMode) {
    let (mut engine, next, _) = ready(PlayerId(3));
    let mut reference = engine.clone();
    engine.set_work_budget(4).unwrap();
    let mut evidence = work::Evidence::for_actor(ActorId(103));
    damage_result::answer(
        &mut engine,
        &mut reference,
        MagicCommand::PassPriority,
        PlayerId(3),
        next,
        mode,
        &mut evidence,
    );
    let choice = decision(&engine);
    assert_eq!(choice.player, PlayerId(3));
    assert_eq!(choice.options.len(), 3);
    damage_result::answer(
        &mut engine,
        &mut reference,
        choice.choose(choice.options[0].id).unwrap(),
        PlayerId(3),
        next,
        mode,
        &mut evidence,
    );
    assert_eq!(decision(&engine).options.len(), 2);
    damage_result::answer(
        &mut engine,
        &mut reference,
        MagicCommand::Concede,
        PlayerId(3),
        next + 1,
        mode,
        &mut evidence,
    );
    assert!(engine.project(PlayerId(1)).damage_order.is_none());
    let discard = engine.pending_discard_placement_decision().unwrap();
    assert_eq!(
        discard.player,
        PlayerId(1),
        "the next instruction retains its own recipient"
    );
    damage_result::answer(
        &mut engine,
        &mut reference,
        discard.choose(discard.cards.clone()).unwrap(),
        PlayerId(1),
        next + 1,
        mode,
        &mut evidence,
    );
    assert!(evidence.restored_slices() > 0);
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        50
    );
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(3)]
            .life
            .get(),
        20
    );
    assert!(engine.serialization_record().in_flight.is_none());
    decode_checkpoint_bytes(
        &encode_checkpoint_bytes(&engine),
        engine.card_pack().clone(),
    )
    .unwrap();
}

#[test]
fn a_departing_damage_chooser_does_not_take_damage_or_inherit_the_next_choice() {
    chooser_departure(ExecutionMode::Production);
}

#[test]
fn checked_departing_damage_chooser_does_not_take_damage_or_inherit_the_next_choice() {
    chooser_departure(ExecutionMode::Checked);
}

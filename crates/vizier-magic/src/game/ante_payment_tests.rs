use super::*;

use vizier_core::CheckedI64;

use crate::PendingObjectChoiceDecision;
use crate::state::{
    DamageState, PermanentState, RegionPlacement, ZoneChangeContext, ZoneChangeRequest,
    propose_zone_changes,
};

const JEWELED: &str = "00000000-0000-4000-8000-000000000172";
const AMULET: &str = "a06f8476-0a23-413a-bc28-8dc2427fdc2a";
const BRONZE: &str = "00000000-0000-4000-8000-000000000173";
const OWNED_ANTE: &str = "00000000-0000-4000-8000-000000000174";
const OPPONENT_ANTE: &str = "00000000-0000-4000-8000-000000000175";
const TARGET: &str = "00000000-0000-4000-8000-000000000176";
const DRAW_CARD: &str = "00000000-0000-4000-8000-000000000177";
const FILLER: &str = "00000000-0000-4000-8000-000000000178";

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000172","name":"Any Jeweled Relic","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"Remove this card from your deck before playing if you're not playing for ante.\n{T}: Ante this artifact. If you do, put all other cards you own from the ante into your graveyard, then draw a card.","colors":[]}
{"oracle_id":"a06f8476-0a23-413a-bc28-8dc2427fdc2a","name":"Amulet of Quoz","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"Remove this card from your deck before playing if you're not playing for ante.\n{T}, Sacrifice this artifact: Target opponent may ante the top card of their library. If they don't, you flip a coin. If you win the flip, that player loses the game. If you lose the flip, you lose the game.","colors":[]}
{"oracle_id":"00000000-0000-4000-8000-000000000173","name":"Any Bronze Relic","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"Remove this card from your deck before playing if you're not playing for ante.\nThis artifact enters tapped.\n{4}, {T}: Exile this artifact and target nontoken permanent an opponent owns. That player may pay 10 life. If they do, put this card into its owner's graveyard. Otherwise, that player owns this card and you own the other exiled card.","colors":[]}
{"oracle_id":"00000000-0000-4000-8000-000000000174","name":"Owned Ante Card","layout":"normal","mana_cost":"{1}","type_line":"Creature — Bear","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000175","name":"Opponent Ante Card","layout":"normal","mana_cost":"{1}","type_line":"Creature — Bear","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000176","name":"Opponent Permanent","layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000177","name":"Draw Card","layout":"normal","mana_cost":"{1}","type_line":"Creature — Bear","oracle_text":"","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000000178","name":"Filler Card","layout":"normal","mana_cost":"{1}","type_line":"Creature — Bear","oracle_text":"","power":"1","toughness":"1"}"#;

fn engine_with_setup(source_oracle: &str, starting_life: i64) -> (MagicEngine, ObjectId, ObjectId) {
    let pack = CardPack::from_json_lines(CARDS).expect("ante payment card pack");
    let definition = |oracle| pack.id_for_oracle(oracle).expect("definition");
    let draw_card = definition(DRAW_CARD);
    let owned_ante = definition(OWNED_ANTE);
    let jeweled = definition(JEWELED);
    let bronze = definition(BRONZE);
    let filler = definition(FILLER);
    let opponent_ante = definition(OPPONENT_ANTE);
    let amulet = definition(AMULET);
    let target = definition(TARGET);
    let mut topology = TopologyDescriptor::standard_two_player(
        [PlayerId(1), PlayerId(2)],
        CheckedI64::new(starting_life),
    );
    topology.enabled_shared_zones.insert(ZoneKind::Ante);
    let mut engine = MagicEngine::new_with_topology(
        MatchId(*b"ante-payment-001"),
        [73; 32],
        pack,
        &topology,
        vec![
            (
                PlayerId(1),
                if source_oracle == AMULET {
                    vec![draw_card, amulet, owned_ante, bronze]
                } else {
                    vec![draw_card, owned_ante, jeweled, bronze]
                },
            ),
            (PlayerId(2), vec![filler, opponent_ante, target, filler]),
        ],
        3,
    )
    .expect("ante match");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .unlimited_mana = true;

    let source = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, source_oracle);
    let target = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, TARGET);
    let owned_ante = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, OWNED_ANTE);
    let opponent_ante = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, OPPONENT_ANTE);
    let timestamp = engine.state.next_timestamp;
    let permanent = |controller| {
        ObjectRole::Permanent(PermanentState {
            base_controller: controller,
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        })
    };
    let requests = vec![
        ZoneChangeRequest::move_to(
            source,
            engine.state.root_game,
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            permanent(PlayerId(1)),
        ),
        ZoneChangeRequest::move_to(
            target,
            engine.state.root_game,
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            permanent(PlayerId(2)),
        ),
        ZoneChangeRequest::move_to(
            owned_ante,
            engine.state.root_game,
            engine.location(ZoneKind::Ante, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        ),
        ZoneChangeRequest::move_to(
            opponent_ante,
            engine.state.root_game,
            engine.location(ZoneKind::Ante, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        ),
    ];
    let batch = propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &requests,
    )
    .expect("ante payment setup");
    committed(&engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(0),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let source = object_in(&engine, None, ZoneKind::Battlefield, source_oracle);
    let target = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
    (engine, source, target)
}

fn activated_ordinal(engine: &MagicEngine, source: ObjectId) -> u32 {
    let abilities = engine
        .effective_activated_abilities(source)
        .expect("effective abilities");
    let [(ordinal, _)] = abilities.as_slice() else {
        panic!("one activated ability: {abilities:?}");
    };
    *ordinal
}

fn move_object(
    engine: &mut MagicEngine,
    command: u64,
    object: ObjectId,
    zone: ZoneKind,
    owner: Option<PlayerId>,
) {
    let request = ZoneChangeRequest::move_to(
        object,
        engine.state.root_game,
        engine.location(zone, owner),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &[request],
    )
    .expect("test zone move");
    committed(&engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(command),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
}

fn activate_without_target(engine: &mut MagicEngine, command: &mut u64, source: ObjectId) {
    let ordinal = activated_ordinal(engine, source);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        },
    );
}

fn activate_with_target(
    engine: &mut MagicEngine,
    command: &mut u64,
    source: ObjectId,
    target: ObjectId,
) {
    let ordinal = activated_ordinal(engine, source);
    let id = *command;
    let outcome = engine.submit(
        meta(engine, PlayerId(1), id),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        },
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target decision: {outcome:?}");
    };
    committed(
        &engine.submit(
            meta(engine, PlayerId(1), id),
            decision
                .choose_single(Target::Object(target))
                .expect("legal opponent-owned target"),
        ),
    );
    *command += 1;
}

fn resolve_to_life_choice(
    engine: &mut MagicEngine,
    command: &mut u64,
) -> PendingObjectChoiceDecision {
    pass(engine, PlayerId(1), command);
    let outcome = engine.submit(
        meta(engine, PlayerId(2), *command),
        MagicCommand::PassPriority,
    );
    committed(&outcome);
    engine
        .pending_object_choice_decision()
        .expect("post-exile life choice")
}

#[test]
fn source_ante_success_moves_owned_ante_cards_then_draws() {
    let (mut engine, source, _) = engine_with_setup(JEWELED, 20);
    let initial = engine.initial_state().clone();
    let mut command = 1;
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .len(),
        1
    );

    activate_without_target(&mut engine, &mut command, source);
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);

    assert!(zone_contains(&engine, None, ZoneKind::Ante, JEWELED));
    assert!(!zone_contains(&engine, None, ZoneKind::Ante, OWNED_ANTE));
    assert!(zone_contains(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Graveyard,
        OWNED_ANTE,
    ));
    assert!(zone_contains(&engine, None, ZoneKind::Ante, OPPONENT_ANTE,));
    assert!(zone_contains(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Hand,
        DRAW_CARD,
    ));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("Jeweled replay"),
        engine.state
    );

    {
        let (mut accepted, source, _) = engine_with_setup(AMULET, 20);
        let mut command = 1;
        let activation = MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: activated_ordinal(&accepted, source),
            },
        };
        let MagicOutcome::Suspended(targets) =
            accepted.submit(meta(&accepted, PlayerId(1), command), activation)
        else {
            panic!("target opponent selection");
        };
        committed(
            &accepted.submit(
                meta(&accepted, PlayerId(1), command),
                targets
                    .choose_single(Target::Player(PlayerId(2)))
                    .expect("opponent target"),
            ),
        );
        command += 1;
        pass(&mut accepted, PlayerId(1), &mut command);
        let MagicOutcome::SuspendedObjectChoice(choice) = accepted.submit(
            meta(&accepted, PlayerId(2), command),
            MagicCommand::PassPriority,
        ) else {
            panic!("target opponent ante choice");
        };
        assert_eq!(choice.player, PlayerId(2));
        assert_eq!(choice.candidates.len(), 1);
        submit(
            &mut accepted,
            PlayerId(2),
            &mut command,
            choice.choose(choice.candidates[0]).expect("accept ante"),
        );
        assert!(zone_contains(&accepted, None, ZoneKind::Ante, FILLER));
        assert!(!zone_contains(
            &accepted,
            Some(PlayerId(2)),
            ZoneKind::Library,
            FILLER,
        ));

        let (mut declined, source, _) = engine_with_setup(AMULET, 20);
        let mut command = 1;
        let activation = MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: activated_ordinal(&declined, source),
            },
        };
        let MagicOutcome::Suspended(targets) =
            declined.submit(meta(&declined, PlayerId(1), command), activation)
        else {
            panic!("target opponent selection");
        };
        committed(
            &declined.submit(
                meta(&declined, PlayerId(1), command),
                targets
                    .choose_single(Target::Player(PlayerId(2)))
                    .expect("opponent target"),
            ),
        );
        command += 1;
        pass(&mut declined, PlayerId(1), &mut command);
        let MagicOutcome::SuspendedObjectChoice(choice) = declined.submit(
            meta(&declined, PlayerId(2), command),
            MagicCommand::PassPriority,
        ) else {
            panic!("target opponent ante choice");
        };
        submit(&mut declined, PlayerId(2), &mut command, choice.cancel());
        // The player whose ability flips the coin calls it (rule 705.2).
        let call = declined.pending_value_decision().expect("coin call");
        assert_eq!(call.player, PlayerId(1));
        let mut resumed = declined.pending_command_id().expect("pending command").0;
        submit(
            &mut declined,
            PlayerId(1),
            &mut resumed,
            MagicCommand::ChooseValue {
                decision_id: call.id,
                decision_revision: call.expected_revision,
                value: crate::state::DecisionValue::Bool(true),
            },
        );
        let events = declined
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .map(|event| &event.kind)
            .collect::<Vec<_>>();
        // The declined ante flips once, and exactly the player its Oracle
        // clause names for that result leaves the game.
        let flips = events
            .iter()
            .filter_map(|event| match event {
                MagicEventKind::CalledCoinFlip(flip) => Some(flip.random.draw),
                _ => None,
            })
            .collect::<Vec<_>>();
        let [flip] = flips.as_slice() else {
            panic!("one declined-ante coin flip");
        };
        assert_eq!(flip.domain, 2);
        let losers = events
            .iter()
            .filter_map(|event| match event {
                MagicEventKind::ParticipationChanged {
                    player,
                    after: crate::state::PlayerParticipation::Lost { .. },
                    ..
                } => Some(*player),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            losers.as_slice(),
            [if flip.result == 1 {
                PlayerId(2)
            } else {
                PlayerId(1)
            }]
        );
        assert!(zone_contains(
            &declined,
            Some(PlayerId(2)),
            ZoneKind::Library,
            FILLER,
        ));
        assert!(!zone_contains(&declined, None, ZoneKind::Ante, FILLER));
    }
}

#[test]
fn source_ante_followups_are_suppressed_when_the_source_does_not_move() {
    let (mut engine, source, _) = engine_with_setup(JEWELED, 20);
    let mut command = 1;
    activate_without_target(&mut engine, &mut command, source);
    move_object(
        &mut engine,
        command,
        source,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
    );
    command += 1;
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);

    assert!(zone_contains(&engine, None, ZoneKind::Ante, OWNED_ANTE));
    assert!(zone_contains(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Library,
        DRAW_CARD,
    ));
    assert!(zone_contains(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Graveyard,
        JEWELED,
    ));
}

#[test]
fn child_resolution_life_payment_preserves_parent_resources_and_replays() {
    let (mut engine, source, target) = engine_with_setup(BRONZE, 30);
    let child = super::instance_isolation::select_child(&mut engine);
    let source = super::instance_isolation::move_card(&mut engine, source, ZoneKind::Battlefield);
    let target = super::instance_isolation::move_card(&mut engine, target, ZoneKind::Battlefield);
    let players = &mut engine.state.instances.get_mut(child.game).unwrap().players;
    players.get_mut(&PlayerId(1)).unwrap().unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.initial_state().clone();
    let parent = engine.state.root_instance().clone();
    let mut command = 1;
    activate_with_target(&mut engine, &mut command, source, target);
    let decision = resolve_to_life_choice(&mut engine, &mut command);
    assert_eq!(decision.player, PlayerId(2));
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("child life-payment checkpoint");
    let pay = decision
        .choose(decision.candidates[0])
        .expect("pay child life");
    let mut restored_command = command;
    submit(&mut engine, PlayerId(2), &mut command, pay.clone());
    submit(&mut restored, PlayerId(2), &mut restored_command, pay);
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 10);
    assert_eq!(engine.state.root_instance(), &parent);
    assert_eq!(
        engine.serialization_record(),
        restored.serialization_record()
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("child payment replay"),
        engine.state,
    );
    let life_games = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match event.kind {
            MagicEventKind::LifeChanged { game, .. } => Some(game),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(life_games, vec![child.game]);
}

#[test]
fn bronze_paid_and_declined_outcomes_use_captured_objects() {
    let (mut paid, source, target) = engine_with_setup(BRONZE, 20);
    let mut command = 1;
    activate_with_target(&mut paid, &mut command, source, target);
    let decision = resolve_to_life_choice(&mut paid, &mut command);
    assert_eq!(decision.player, PlayerId(2));
    assert_eq!(decision.candidates.len(), 1);
    submit(
        &mut paid,
        PlayerId(2),
        &mut command,
        decision
            .choose(decision.candidates[0])
            .expect("affordable life payment"),
    );
    assert_eq!(paid.player(PlayerId(2)).expect("player").life.get(), 10);
    assert!(zone_contains(
        &paid,
        Some(PlayerId(1)),
        ZoneKind::Graveyard,
        BRONZE,
    ));
    assert!(zone_contains(&paid, None, ZoneKind::Exile, TARGET));
    let exiled_target = object_in(&paid, None, ZoneKind::Exile, TARGET);
    assert_eq!(paid.owner(exiled_target), Some(PlayerId(2)));

    let (mut declined, source, target) = engine_with_setup(BRONZE, 20);
    let initial = declined.initial_state().clone();
    let mut command = 1;
    activate_with_target(&mut declined, &mut command, source, target);
    let decision = resolve_to_life_choice(&mut declined, &mut command);
    submit(&mut declined, PlayerId(2), &mut command, decision.cancel());
    let exiled_source = object_in(&declined, None, ZoneKind::Exile, BRONZE);
    let exiled_target = object_in(&declined, None, ZoneKind::Exile, TARGET);
    assert_eq!(declined.owner(exiled_source), Some(PlayerId(2)));
    assert_eq!(declined.owner(exiled_target), Some(PlayerId(1)));
    let projection = declined.project(PlayerId(1));
    let projected_exile = projection
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Exile)
        .expect("shared exile projection");
    assert_eq!(projected_exile.owner, None);
    let mut projected_owners = projected_exile
        .cards
        .iter()
        .map(|card| card.owner)
        .collect::<Vec<_>>();
    projected_owners.sort_unstable();
    assert_eq!(projected_owners, vec![PlayerId(1), PlayerId(2)]);
    let restored = MagicEngine::from_serialization_record(
        declined.pack.clone(),
        declined.serialization_record(),
    )
    .expect("ownership checkpoint");
    assert_eq!(restored.state, declined.state);
    assert_eq!(
        MagicEngine::production_replay(initial, declined.batches()).expect("ownership replay"),
        declined.state
    );
}

#[test]
fn bronze_fizzles_before_preparation_and_unaffordable_life_cannot_be_paid() {
    let (mut fizzled, source, target) = engine_with_setup(BRONZE, 20);
    let mut command = 1;
    activate_with_target(&mut fizzled, &mut command, source, target);
    let request = ZoneChangeRequest::move_to(
        target,
        fizzled.state.root_game,
        fizzled.location(ZoneKind::Graveyard, Some(PlayerId(2))),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let batch = propose_zone_changes(
        &fizzled.state,
        &ZoneChangeContext {
            catalog: fizzled.pack.catalog(),
            characteristic_rules: &fizzled.characteristic_rules,
        },
        &[request],
    )
    .expect("remove target");
    committed(&fizzled.commit(
        MagicCommandMeta {
            match_id: fizzled.match_id(),
            command_id: ClientCommandId(command),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: fizzled.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
    command += 1;
    pass(&mut fizzled, PlayerId(1), &mut command);
    pass(&mut fizzled, PlayerId(2), &mut command);
    assert!(zone_contains(&fizzled, None, ZoneKind::Battlefield, BRONZE,));
    assert!(!zone_contains(&fizzled, None, ZoneKind::Exile, BRONZE));

    let (mut unaffordable, source, target) = engine_with_setup(BRONZE, 9);
    let mut command = 1;
    activate_with_target(&mut unaffordable, &mut command, source, target);
    let decision = resolve_to_life_choice(&mut unaffordable, &mut command);
    assert_eq!(decision.player, PlayerId(2));
    assert!(decision.candidates.is_empty());
    submit(
        &mut unaffordable,
        PlayerId(2),
        &mut command,
        decision.cancel(),
    );
    assert_eq!(
        unaffordable.player(PlayerId(2)).expect("player").life.get(),
        9
    );
    let exiled_source = object_in(&unaffordable, None, ZoneKind::Exile, BRONZE);
    let exiled_target = object_in(&unaffordable, None, ZoneKind::Exile, TARGET);
    assert_eq!(unaffordable.owner(exiled_source), Some(PlayerId(2)));
    assert_eq!(unaffordable.owner(exiled_target), Some(PlayerId(1)));
}

#[test]
fn bronze_decline_still_transfers_the_target_when_the_source_is_gone() {
    let (mut engine, source, target) = engine_with_setup(BRONZE, 20);
    let mut command = 1;
    activate_with_target(&mut engine, &mut command, source, target);
    move_object(
        &mut engine,
        command,
        source,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
    );
    command += 1;
    let decision = resolve_to_life_choice(&mut engine, &mut command);
    submit(&mut engine, PlayerId(2), &mut command, decision.cancel());

    let exiled_target = object_in(&engine, None, ZoneKind::Exile, TARGET);
    let graveyard_source = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, BRONZE);
    assert_eq!(engine.owner(exiled_target), Some(PlayerId(1)));
    assert_eq!(engine.owner(graveyard_source), Some(PlayerId(1)));
}

#[test]
fn bronze_paid_cannot_move_a_source_returned_to_hand() {
    let (mut engine, source, target) = engine_with_setup(BRONZE, 20);
    let mut command = 1;
    activate_with_target(&mut engine, &mut command, source, target);
    move_object(
        &mut engine,
        command,
        source,
        ZoneKind::Hand,
        Some(PlayerId(1)),
    );
    command += 1;
    let decision = resolve_to_life_choice(&mut engine, &mut command);
    submit(
        &mut engine,
        PlayerId(2),
        &mut command,
        decision.choose(decision.candidates[0]).expect("pay life"),
    );

    let exiled_target = object_in(&engine, None, ZoneKind::Exile, TARGET);
    assert_eq!(engine.owner(exiled_target), Some(PlayerId(2)));
    assert_eq!(engine.player(PlayerId(2)).unwrap().life.get(), 10);
    assert!(zone_contains(
        &engine,
        Some(PlayerId(1)),
        ZoneKind::Hand,
        BRONZE
    ));
}

#[test]
fn bronze_decline_cannot_transfer_an_independently_exiled_source() {
    let (mut engine, source, target) = engine_with_setup(BRONZE, 20);
    let mut command = 1;
    activate_with_target(&mut engine, &mut command, source, target);
    move_object(&mut engine, command, source, ZoneKind::Exile, None);
    command += 1;
    let decision = resolve_to_life_choice(&mut engine, &mut command);
    submit(&mut engine, PlayerId(2), &mut command, decision.cancel());

    let exiled_target = object_in(&engine, None, ZoneKind::Exile, TARGET);
    assert_eq!(engine.owner(exiled_target), Some(PlayerId(1)));
    let exiled_source = object_in(&engine, None, ZoneKind::Exile, BRONZE);
    assert_eq!(engine.owner(exiled_source), Some(PlayerId(1)));
}

fn zone_contains(
    engine: &MagicEngine,
    player: Option<PlayerId>,
    zone: ZoneKind,
    oracle: &str,
) -> bool {
    let definition = engine.pack.id_for_oracle(oracle).expect("definition");
    engine
        .objects_in(engine.location(zone, player))
        .iter()
        .any(|object| engine.card_definition(*object) == Some(definition))
}

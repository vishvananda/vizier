use super::*;
use crate::game::prevention::DamageResolution;
use crate::game::test_support::{
    change_power_toughness, declare_attack, recipient_truth, setup_battlefield,
};
use crate::{
    BlockAssignment, CombatDamageChoice, CombatDamageTarget, DamageInterception, InFlightStage,
};

const HYDRA: &str = "00000000-0000-4000-8000-000000000203";
const SOURCE: &str = "00000000-0000-4000-8000-000000000204";
const SPARK: &str = "00000000-0000-4000-8000-000000000205";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000203","name":"Test Rock Hydra","layout":"normal","mana_cost":"{0}","type_line":"Creature — Hydra","oracle_text":"This creature enters with X +1/+1 counters on it.\nFor each 1 damage that would be dealt to this creature, if it has a +1/+1 counter on it, remove a +1/+1 counter from it and prevent that 1 damage.\n{R}: Prevent the next 1 damage that would be dealt to this creature this turn.\n{R}{R}{R}: Put a +1/+1 counter on this creature. Activate only during your upkeep.","power":"0","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000204","name":"Damage Source","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"3","toughness":"3"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000205","name":"Hydra Spark","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Hydra Spark deals 1 damage to any target."}"#,
    "\n",
    r#"{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","keywords":[],"produced_mana":["R"]}"#,
);

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("Rock Hydra card pack");
    let hydra = pack.id_for_oracle(HYDRA).expect("Hydra");
    let source = pack.id_for_oracle(SOURCE).expect("source");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let spark = pack.id_for_oracle(SPARK).expect("Spark");
    MagicEngine::new_with_opening_hands(
        MatchId(*b"rock-hydra-test!"),
        [37; 32],
        pack,
        [
            (PlayerId(1), vec![hydra, mountain]),
            (PlayerId(2), vec![source, spark]),
        ],
        2,
    )
    .expect("engine")
}

fn suspend_one_damage_with_two_preventions() -> (
    MagicEngine,
    crate::PendingDamageOrderDecision,
    ObjectId,
    usize,
    u64,
) {
    let mut engine = engine();
    let mut command = 1;
    let hydra = resolve_hydra(&mut engine, &mut command);
    engine
        .state
        .objects_mut()
        .get_mut(hydra)
        .expect("Hydra")
        .counters
        .insert(crate::PLUS_ONE_PLUS_ONE_COUNTER, 1_i64.into());
    play_and_tap(&mut engine, PlayerId(1), &mut command, MOUNTAIN);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: hydra,
                ability_ordinal: 2,
            },
        },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    pass(&mut engine, PlayerId(1), &mut command);
    let spark = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, SPARK);
    cast_target(
        &mut engine,
        PlayerId(2),
        &mut command,
        spark,
        Target::Object(hydra),
    );
    pass(&mut engine, PlayerId(2), &mut command);
    let replay_start = engine.batches().len();
    let outcome = engine.submit(
        meta(&engine, PlayerId(1), command),
        MagicCommand::PassPriority,
    );
    let MagicOutcome::SuspendedDamageOrder(decision) = outcome else {
        panic!("damage order decision: {outcome:?}");
    };
    assert_eq!(decision.player, PlayerId(1));
    assert_eq!(decision.options.len(), 2);
    assert!(engine.project(PlayerId(1)).damage_order.is_some());
    assert!(engine.project(PlayerId(2)).damage_order.is_none());
    (engine, decision, hydra, replay_start, command)
}

fn recipient_player_view(engine: &MagicEngine, viewer: PlayerId) -> crate::PlayerView {
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .expect("cursor");
    engine
        .player_view(
            &mut ViewerProjection::for_player_view(viewer, 7),
            cursor,
            |player, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
        )
        .expect("player view")
}

#[test]
fn first_spell_damage_order_rebinds_from_the_recipient_view() {
    let (mut engine, decision, _, _, command) = suspend_one_damage_with_two_preventions();
    let viewer = PlayerId(1);
    let graph = engine
        .semantic_reference_graph(viewer)
        .expect("damage graph");
    assert_eq!(
        recipient_player_view(&engine, viewer).recipient().graph(),
        &graph
    );
    let choice = graph
        .pending_damage_order
        .as_ref()
        .expect("damage continuation");
    assert_eq!(choice.decision_player, viewer);
    assert_eq!(choice.options.len(), 2);
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent graph");
    assert!(opponent.pending && opponent.pending_damage_order.is_none());
    let (mut root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([204; 16]),
        [204; 32],
        engine.pack.clone(),
        &graph,
        &recipient_truth(&engine, &graph),
    )
    .expect("independent damage root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let selected = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| match &cursor.stage {
            InFlightStage::DamageOrder { options, .. } => options.iter().find(|option| {
                matches!(
                    option.interception,
                    DamageInterception::CounterBacked { .. }
                )
            }),
            _ => None,
        })
        .expect("counter-backed option")
        .id;
    let actual = engine.submit(
        meta(&engine, viewer, command),
        decision.choose(selected).expect("counter-backed answer"),
    );
    assert!(matches!(actual, MagicOutcome::Committed(_)), "{actual:?}");
    let root_decision = root.project(viewer).damage_order.expect("root decision");
    let root_meta = MagicCommandMeta {
        match_id: root.match_id(),
        command_id: vizier_core::ClientCommandId(1),
        actor: vizier_core::ActorId(u64::from(viewer.0)),
        player: viewer,
        base_revision: root.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    let hypothetical = root.submit(
        root_meta,
        MagicCommand::ChooseDamageInterception {
            decision_id: root_decision.id,
            decision_revision: root_decision.revision,
            option: selected,
        },
    );
    assert!(
        matches!(hypothetical, MagicOutcome::Committed(_)),
        "{hypothetical:?}"
    );
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root result"),
        engine
            .semantic_reference_graph(viewer)
            .expect("live result")
    );
}

fn resolve_hydra(engine: &mut MagicEngine, command: &mut u64) -> ObjectId {
    let hydra = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, HYDRA);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object: hydra },
    );
    pass(engine, PlayerId(1), command);
    pass(engine, PlayerId(2), command);
    object_in(engine, None, ZoneKind::Battlefield, HYDRA)
}

fn damage_event(source: ObjectId, hydra: ObjectId, amount: i64) -> crate::state::DamageEvent {
    crate::state::DamageEvent {
        results: Vec::new(),
        assignments: vec![crate::state::DamageSourceAssignment {
            source: ObjectReference::Live(source),
            combat: false,
            deathtouch: false,
            infect: None,
            recipients: vec![crate::state::DamageRecipient::Object {
                object: hydra,
                amount: amount.into(),
            }],
            exceptions: crate::state::DamageExceptions::default(),
        }],
        prevention: Vec::new(),
    }
}

#[test]
fn source_counters_prevent_one_damage_each_and_emit_one_counter_change() {
    let mut engine = engine();
    let mut command = 1;
    let hydra = resolve_hydra(&mut engine, &mut command);
    let source = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, SOURCE);
    engine
        .state
        .objects_mut()
        .get_mut(hydra)
        .expect("Hydra")
        .counters
        .insert(crate::PLUS_ONE_PLUS_ONE_COUNTER, 2_i64.into());

    let DamageResolution::Complete { damage, mutations } = engine
        .damage_after_prevention(damage_event(source, hydra, 3))
        .expect("damage prevention")
    else {
        panic!("single prevention effect should not require a choice");
    };

    let damage = damage.expect("one damage remains");
    assert!(matches!(
        damage.assignments[0].recipients.as_slice(),
        [crate::state::DamageRecipient::Object { object, amount }]
            if *object == hydra && amount.get() == 1
    ));
    assert!(matches!(
        mutations.as_slice(),
        [MagicEventKind::ObjectCounterChanged { object, kind, before, after, .. }]
            if *object == hydra
                && *kind == crate::PLUS_ONE_PLUS_ONE_COUNTER
                && before.get() == 2
                && after.get() == 0
    ));
}

#[test]
fn fixed_self_shield_prevents_damage_to_its_source() {
    let mut engine = engine();
    let mut command = 1;
    let hydra = resolve_hydra(&mut engine, &mut command);
    let source = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, SOURCE);
    play_and_tap(&mut engine, PlayerId(1), &mut command, MOUNTAIN);
    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: hydra,
                ability_ordinal: 2,
            },
        },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);

    let DamageResolution::Complete { damage, mutations } = engine
        .damage_after_prevention(damage_event(source, hydra, 2))
        .expect("damage prevention")
    else {
        panic!("single prevention effect should not require a choice");
    };

    assert!(matches!(
        damage
            .as_ref()
            .and_then(|damage| damage.assignments.first())
            .and_then(|assignment| assignment.recipients.first()),
        Some(crate::state::DamageRecipient::Object { object, amount })
            if *object == hydra && amount.get() == 1
    ));
    assert!(
        mutations
            .iter()
            .any(|mutation| matches!(mutation, MagicEventKind::EffectRemoved { .. }))
    );
}

#[test]
fn affected_player_can_apply_hydra_counter_before_fixed_shield() {
    let (mut engine, decision, hydra, replay_start, command) =
        suspend_one_damage_with_two_preventions();
    let before = engine.state.clone();
    let selected = engine
        .in_flight
        .as_ref()
        .and_then(|in_flight| match &in_flight.stage {
            InFlightStage::DamageOrder { options, .. } => options.iter().find(|option| {
                matches!(
                    option.interception,
                    DamageInterception::CounterBacked { .. }
                )
            }),
            _ => None,
        })
        .expect("counter-backed option")
        .id;
    committed(&engine.submit(
        meta(&engine, PlayerId(1), command),
        decision.choose(selected).expect("offered counter option"),
    ));
    assert_eq!(
        engine
            .state
            .objects()
            .get(hydra)
            .expect("Hydra")
            .counters
            .get(&crate::PLUS_ONE_PLUS_ONE_COUNTER)
            .map_or(0, |count| count.get()),
        0
    );
    assert_eq!(engine.state.effects().len(), 1, "fixed shield remains");
    assert_eq!(
        MagicEngine::production_replay(before, &engine.batches()[replay_start..])
            .expect("damage-order replay"),
        engine.state
    );
}

#[test]
fn affected_player_can_apply_fixed_shield_before_hydra_counter() {
    let (mut engine, decision, hydra, _, command) = suspend_one_damage_with_two_preventions();
    let selected = engine
        .in_flight
        .as_ref()
        .and_then(|in_flight| match &in_flight.stage {
            InFlightStage::DamageOrder { options, .. } => options
                .iter()
                .find(|option| matches!(option.interception, DamageInterception::Effect(_))),
            _ => None,
        })
        .expect("fixed-shield option")
        .id;
    committed(&engine.submit(
        meta(&engine, PlayerId(1), command),
        decision.choose(selected).expect("offered shield option"),
    ));
    assert_eq!(
        engine
            .state
            .objects()
            .get(hydra)
            .expect("Hydra")
            .counters
            .get(&crate::PLUS_ONE_PLUS_ONE_COUNTER)
            .map(|count| count.get()),
        Some(1)
    );
    assert!(
        engine.state.effects().is_empty(),
        "fixed shield was consumed"
    );
}

/// The attacker assigns combat damage between two blockers, and the damage
/// to the Hydra meets two preventions whose order its controller chooses.
/// That answer resumes the attacker's assignment, which was run again as the
/// answering player's command, found no damage of that player's to assign,
/// and was refused -- leaving a decision nobody could answer.
#[test]
fn a_defenders_prevention_order_completes_the_attackers_assignment() {
    let hydra_definition = CARDS.lines().next().expect("Hydra definition");
    let source = format!("{}\n{hydra_definition}", crate::game::test_support::CARDS);
    let (mut engine, _, mut driver, attackers, _) = setup_battlefield(
        MatchId(*b"hydra-assignment"),
        &source,
        &[BEARS],
        &[HYDRA, BEARS, MOUNTAIN],
    );
    let attacker = attackers[0];
    let hydra = object_in(&engine, None, ZoneKind::Battlefield, HYDRA);
    let mountain = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
    let bears = engine.pack.id_for_oracle(BEARS);
    let bear = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            engine.card_definition(*object) == bears
                && engine.controller(*object) == Some(PlayerId(2))
        })
        .expect("blocking bear");
    engine
        .state
        .objects_mut()
        .get_mut(hydra)
        .expect("Hydra")
        .counters
        .insert(crate::PLUS_ONE_PLUS_ONE_COUNTER, 1_i64.into());
    change_power_toughness(&mut engine, attacker, 3, 5);
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![
                BlockAssignment {
                    blocker: hydra,
                    attacker,
                },
                BlockAssignment {
                    blocker: bear,
                    attacker,
                },
            ],
        },
    );
    // The attacker passes; the defender shields the Hydra.
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: mountain,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: hydra,
                ability_ordinal: 2,
            },
        },
    );
    driver.pass_window(&mut engine);
    driver.pass_window(&mut engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::AssignCombatDamage {
            assignments: vec![
                CombatDamageChoice {
                    source: attacker,
                    recipient: CombatDamageTarget::Object(bear),
                    amount: 2,
                },
                CombatDamageChoice {
                    source: attacker,
                    recipient: CombatDamageTarget::Object(hydra),
                    amount: 3,
                },
            ],
        },
        "assign combat damage".to_owned(),
    );
    let MagicOutcome::SuspendedDamageOrder(decision) = outcome else {
        panic!("damage order decision: {outcome:?}");
    };
    assert_eq!(decision.player, PlayerId(2));
    let view = recipient_player_view(&engine, PlayerId(2));
    let graph = view.recipient().graph();
    assert!(graph.pending);
    assert!(
        graph.pending_damage_order.is_some(),
        "the defender's combat prevention choice needs a recipient continuation"
    );
    let attacker_view = recipient_player_view(&engine, PlayerId(1));
    assert!(attacker_view.recipient().graph().pending);
    assert!(
        attacker_view
            .recipient()
            .graph()
            .pending_damage_order
            .is_none()
    );
    let mut forged = graph.clone();
    let Some(crate::SemanticDamageOrderSubject::CombatAssignment(assignments)) = forged
        .pending_damage_order
        .as_mut()
        .map(|choice| &mut choice.subject)
    else {
        panic!("combat assignment continuation");
    };
    assignments[0].amount += 1;
    assert!(matches!(
        MagicEngine::from_semantic_graph(
            MatchId([209; 16]),
            [209; 32],
            engine.pack.clone(),
            &forged,
            &recipient_truth(&engine, &forged),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
    let (mut root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([207; 16]),
        [207; 32],
        engine.pack.clone(),
        graph,
        &recipient_truth(&engine, graph),
    )
    .expect("independent combat damage root");
    assert_eq!(
        recipient_player_view(&root, PlayerId(2))
            .recipient()
            .graph(),
        graph
    );
    let retained = engine.in_flight.as_ref().expect("damage order").meta;
    let answer = MagicCommandMeta {
        player: PlayerId(2),
        actor: ActorId(102),
        ..retained
    };
    let command = decision
        .choose(decision.options[0].id)
        .expect("offered option");
    let outcome = engine.submit(answer, command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let root_decision = root
        .project(PlayerId(2))
        .damage_order
        .expect("root decision");
    let root_meta = MagicCommandMeta {
        match_id: root.match_id(),
        command_id: vizier_core::ClientCommandId(1),
        actor: vizier_core::ActorId(2),
        player: PlayerId(2),
        base_revision: root.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    let root_outcome = root.submit(
        root_meta,
        MagicCommand::ChooseDamageInterception {
            decision_id: root_decision.id,
            decision_revision: root_decision.revision,
            option: decision.options[0].id,
        },
    );
    assert!(
        matches!(root_outcome, MagicOutcome::Committed(_)),
        "{root_outcome:?}"
    );
    assert_eq!(
        recipient_player_view(&root, PlayerId(2))
            .recipient()
            .graph(),
        recipient_player_view(&engine, PlayerId(2))
            .recipient()
            .graph()
    );
    // Lethal damage to the bear: it has left the battlefield.
    assert!(
        !engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .contains(&bear)
    );
}

#[test]
fn automatic_combat_damage_order_rebinds_from_the_recipient_view() {
    let hydra_definition = CARDS.lines().next().expect("Hydra definition");
    let source = format!("{}\n{hydra_definition}", crate::game::test_support::CARDS);
    let (mut engine, _, mut driver, attackers, _) = setup_battlefield(
        MatchId(*b"hydra-auto-step!"),
        &source,
        &[BEARS],
        &[HYDRA, MOUNTAIN],
    );
    let attacker = attackers[0];
    let hydra = object_in(&engine, None, ZoneKind::Battlefield, HYDRA);
    let mountain = object_in(&engine, None, ZoneKind::Battlefield, MOUNTAIN);
    engine
        .state
        .objects_mut()
        .get_mut(hydra)
        .expect("Hydra")
        .counters
        .insert(crate::PLUS_ONE_PLUS_ONE_COUNTER, 1_i64.into());
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: hydra,
                attacker,
            }],
        },
    );
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: mountain,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: hydra,
                ability_ordinal: 2,
            },
        },
    );
    driver.pass_window(&mut engine);
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    let outcome = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedDamageOrder(decision) = outcome else {
        panic!("automatic combat damage order: {outcome:?}");
    };
    assert_eq!(decision.player, PlayerId(2));
    assert!(matches!(
        engine.in_flight.as_ref().map(|cursor| cursor.subject),
        Some(crate::game::in_flight::InFlightSubject::CombatDamage)
    ));
    let view = recipient_player_view(&engine, PlayerId(2));
    let graph = view.recipient().graph();
    assert!(matches!(
        graph
            .pending_damage_order
            .as_ref()
            .map(|choice| &choice.subject),
        Some(crate::SemanticDamageOrderSubject::CombatStep)
    ));
    let (mut root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([208; 16]),
        [208; 32],
        engine.pack.clone(),
        graph,
        &recipient_truth(&engine, graph),
    )
    .expect("independent automatic damage root");
    assert_eq!(
        recipient_player_view(&root, PlayerId(2))
            .recipient()
            .graph(),
        graph
    );
    let selected = decision.options[0].id;
    let retained = engine.in_flight.as_ref().expect("damage order").meta;
    let actual = engine.submit(
        MagicCommandMeta {
            player: PlayerId(2),
            actor: ActorId(102),
            ..retained
        },
        decision.choose(selected).expect("offered option"),
    );
    assert!(matches!(actual, MagicOutcome::Committed(_)), "{actual:?}");
    let root_decision = root
        .project(PlayerId(2))
        .damage_order
        .expect("root decision");
    let hypothetical = root.submit(
        MagicCommandMeta {
            match_id: root.match_id(),
            command_id: vizier_core::ClientCommandId(1),
            actor: vizier_core::ActorId(2),
            player: PlayerId(2),
            base_revision: root.state.revision,
            origin: crate::CommandOrigin::Player,
        },
        MagicCommand::ChooseDamageInterception {
            decision_id: root_decision.id,
            decision_revision: root_decision.revision,
            option: selected,
        },
    );
    assert!(
        matches!(hypothetical, MagicOutcome::Committed(_)),
        "{hypothetical:?}"
    );
    assert_eq!(
        recipient_player_view(&root, PlayerId(2))
            .recipient()
            .graph(),
        recipient_player_view(&engine, PlayerId(2))
            .recipient()
            .graph()
    );
}

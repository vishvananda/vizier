use super::*;

const JACKAL: &str = "00000000-0000-4000-8000-000000000321";
const TROLL: &str = "00000000-0000-4000-8000-000000000322";
const DESTROY: &str = "00000000-0000-4000-8000-000000000323";
const SEARER: &str = "00000000-0000-4000-8000-000000000324";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000321","name":"Any Jackal","layout":"normal","mana_cost":"{W}","type_line":"Creature — Jackal","oracle_text":"{W}: Target creature can't be regenerated this turn.","power":"1","toughness":"1","colors":["W"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000322","name":"Any Troll","layout":"normal","mana_cost":"{G}","type_line":"Creature — Troll","oracle_text":"{G}: Regenerate this creature.","power":"2","toughness":"2","colors":["G"],"keywords":["Regenerate"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000323","name":"Any Doom","layout":"normal","mana_cost":"{B}","type_line":"Sorcery","oracle_text":"Destroy target permanent."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000324","name":"Any Searer","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Any Searer deals 3 damage to any target. A creature dealt damage this way can't be regenerated this turn.","colors":["R"]}"#,
);

fn engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("regeneration restriction pack");
    let jackal = pack.id_for_oracle(JACKAL).expect("Jackal");
    let troll = pack.id_for_oracle(TROLL).expect("Troll");
    let destroy = pack.id_for_oracle(DESTROY).expect("destroy spell");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"regen-prohibit01"),
        [41; 32],
        pack,
        [
            (PlayerId(1), vec![jackal, troll, destroy]),
            (PlayerId(2), vec![troll, troll, troll]),
        ],
        3,
    )
    .expect("engine");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .unlimited_mana = true;
    engine
}

fn resolve_permanent(engine: &mut MagicEngine, command: &mut u64, oracle: &str) -> ObjectId {
    let object = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::CastSpell { object },
    );
    pass(engine, PlayerId(1), command);
    pass(engine, PlayerId(2), command);
    object_in(engine, None, ZoneKind::Battlefield, oracle)
}

fn activate_target(
    engine: &mut MagicEngine,
    command: &mut u64,
    source: ObjectId,
    target: ObjectId,
) {
    let id = *command;
    let outcome = engine.submit(
        meta(engine, PlayerId(1), id),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target decision: {outcome:?}");
    };
    let outcome = engine.submit(
        meta(engine, PlayerId(1), id),
        decision
            .choose_single(Target::Object(target))
            .expect("legal target"),
    );
    committed(&crate::game::test_support::paid(engine, outcome));
    *command += 1;
}

fn searer_engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("regeneration restriction pack");
    let searer = pack.id_for_oracle(SEARER).expect("Searer");
    let troll = pack.id_for_oracle(TROLL).expect("Troll");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"regen-prohibit02"),
        [43; 32],
        pack,
        [
            (PlayerId(1), vec![searer, searer]),
            (PlayerId(2), vec![troll, troll]),
        ],
        2,
    )
    .expect("engine");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player")
        .unlimited_mana = true;
    engine
}

/// The prohibition rider is scoped to an object, but the damage it rides on
/// takes any target. Aiming the spell at a player must damage that player and
/// simply contribute no prohibition, not fault the resolution.
fn assert_damage_with_a_regeneration_rider_resolves_against_a_player_target() {
    let mut engine = searer_engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let before = engine.state.effects().len();

    let searer = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SEARER);
    cast_target(
        &mut engine,
        PlayerId(1),
        &mut command,
        searer,
        Target::Player(PlayerId(2)),
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);

    assert_eq!(
        engine.player(PlayerId(2)).expect("player two").life.get(),
        17,
        "a player target takes the damage"
    );
    assert_eq!(
        engine.state.effects().len(),
        before,
        "a player target contributes no regeneration prohibition"
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn temporary_restriction_prevents_a_regeneration_shield_from_replacing_destruction() {
    assert_damage_with_a_regeneration_rider_resolves_against_a_player_target();
    let mut engine = engine();
    let initial = engine.state.clone();
    let mut command = 1;
    let jackal = resolve_permanent(&mut engine, &mut command, JACKAL);
    let troll = resolve_permanent(&mut engine, &mut command, TROLL);

    submit(
        &mut engine,
        PlayerId(1),
        &mut command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: troll,
                ability_ordinal: 0,
            },
        },
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    assert_eq!(engine.state.effects().len(), 1, "regeneration shield");

    activate_target(&mut engine, &mut command, jackal, troll);
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    assert_eq!(engine.state.effects().len(), 2, "shield and prohibition");

    let destroy = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, DESTROY);
    cast_target(
        &mut engine,
        PlayerId(1),
        &mut command,
        destroy,
        Target::Object(troll),
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);

    let troll_definition = engine.pack.id_for_oracle(TROLL).expect("Troll");
    assert!(
        !engine.creatures().into_iter().any(|object| {
            engine.card_definition(object) == Some(troll_definition)
                && engine.controller(object) == Some(PlayerId(1))
        }),
        "the restriction bypasses the existing regeneration shield"
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .iter()
            .any(|object| engine.card_definition(*object) == Some(troll_definition))
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

const DROWNED: &str = "3da87e58-6a4b-48c3-873c-bc654277d4df";
const CYLIX: &str = "0880b36a-6141-4955-b532-cf88daca0869";
const HURR: &str = "d17f5afa-a884-4b99-aa9e-89ddb3d43b22";
const LETHAL: &str = "00000000-0000-4000-8000-000000000331";
const SPARK: &str = "00000000-0000-4000-8000-000000000332";
const UNTAP: &str = "00000000-0000-4000-8000-000000000333";

fn regression_pack() -> CardPack {
    let pinned = [
        (
            include_str!("../../../../fixtures/cards/sets/DRK/candidates.jsonl"),
            DROWNED,
        ),
        (
            include_str!("../../../../fixtures/cards/sets/FEM/candidates.jsonl"),
            CYLIX,
        ),
        (
            include_str!("../../../../fixtures/cards/sets/ARN/candidates.jsonl"),
            HURR,
        ),
        (super::CARDS, BOLT),
    ];
    let mut sources = vec![CARDS];
    for (source, oracle) in pinned {
        sources.push(
            source
                .lines()
                .find(|line| line.contains(oracle))
                .expect("pinned source"),
        );
    }
    sources.extend([
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000331","name":"Generic Lethal Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Generic Lethal Spell deals 2 damage to any target."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000332","name":"Generic Spark","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Generic Spark deals 1 damage to any target."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000333","name":"Generic Untapper","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: Untap target creature."}"#,
    ]);
    CardPack::from_json_lines(&sources.join("\n")).expect("complete regeneration sources")
}

// Setup uses the zone-change and event reducers, retaining the entire history for replay.
fn regression_engine(pack: CardPack, permanents: &[&str], hand: &[&str]) -> MagicEngine {
    use crate::state::{RegionPlacement, ZoneChangeRequest};
    let opening = permanents.len() + hand.len();
    let filler = pack.id_for_oracle(TROLL).unwrap();
    let mut cards = vec![filler; 6];
    cards.extend(
        permanents
            .iter()
            .chain(hand)
            .map(|id| pack.id_for_oracle(id).unwrap())
            .collect::<Vec<_>>(),
    );
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"regen-lethal-001"),
        [41; 32],
        pack,
        [
            (PlayerId(1), cards),
            (PlayerId(2), vec![filler; opening + 6]),
        ],
        opening,
    )
    .expect("regression engine");
    engine.set_execution_mode(ExecutionMode::Production);
    let requests = permanents
        .iter()
        .map(|oracle| {
            ZoneChangeRequest::move_to(
                object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, oracle),
                engine.state.root_game,
                engine.location(ZoneKind::Battlefield, None),
                RegionPlacement::Top,
                super::super::actions::permanent(PlayerId(1), Timestamp(0), false),
            )
        })
        .collect::<Vec<_>>();
    let batch = engine.zone_batch(&requests).expect("setup battlefield");
    committed(&engine.commit(
        meta(&engine, PlayerId(1), 0),
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
    engine
}

fn fund(engine: &mut MagicEngine, command: &mut u64, source: ObjectId, mana: &[(ManaKind, i64)]) {
    let before = engine.player(PlayerId(1)).unwrap().mana.clone();
    let after = mana
        .iter()
        .map(|(kind, amount)| crate::state::ManaUnit {
            kind: *kind,
            amount: (*amount).into(),
            source: ObjectReference::Live(source),
            produced_by: EventSeq(0),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        })
        .collect();
    committed(&engine.commit(
        meta(engine, PlayerId(1), *command),
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::ManaChanged {
            game: engine.state.root_game,
            player: PlayerId(1),
            before,
            after,
        }],
    ));
    *command += 1;
}

fn restore_regression(engine: &MagicEngine, mode: ExecutionMode) -> MagicEngine {
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore full setup and command history");
    restored.set_execution_mode(mode);
    restored
}

fn resolve_top(engine: &mut MagicEngine, command: &mut u64) {
    assert_eq!(engine.stack_objects().len(), 1);
    for _ in 0..2 {
        pass(engine, engine.priority_holder().unwrap(), command);
    }
    assert!(engine.stack_objects().is_empty());
}

fn self_shield(engine: &mut MagicEngine, command: &mut u64, target: ObjectId) {
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: target,
                ability_ordinal: 0,
            },
        },
    );
    resolve_top(engine, command);
}

fn spell_at(engine: &mut MagicEngine, command: &mut u64, oracle: &str, target: ObjectId) {
    let spell = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
    cast_target(engine, PlayerId(1), command, spell, Target::Object(target));
    resolve_top(engine, command);
}

fn events_since(engine: &MagicEngine, batch: usize) -> Vec<&MagicEventKind> {
    engine.batches()[batch..]
        .iter()
        .flat_map(|batch| &batch.events)
        .map(|event| &event.kind)
        .collect()
}

fn assert_replay(engine: &MagicEngine) {
    let replay = MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
        .expect("production replay");
    assert_eq!(replay, engine.state);
    assert_eq!(replay.canonical_hash(), engine.state.canonical_hash());
}

fn lethal_with_restore(
    engine: &mut MagicEngine,
    command: &mut u64,
    oracle: &str,
    target: ObjectId,
) -> usize {
    let batch = engine.batches().len();
    let spell = object_in(engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
    cast_target(engine, PlayerId(1), command, spell, Target::Object(target));
    pass(engine, PlayerId(1), command);
    assert_eq!(engine.stack_objects().len(), 1);
    // The next priority pass resolves lethal damage and the state-based destruction.
    let mut restored = restore_regression(engine, ExecutionMode::Production);
    let mut checked = restore_regression(engine, ExecutionMode::Checked);
    for alternate in [&mut restored, &mut checked] {
        let mut next = *command;
        pass(alternate, PlayerId(2), &mut next);
    }
    pass(engine, PlayerId(2), command);
    for alternate in [&restored, &checked] {
        assert_eq!(
            alternate.batches(),
            engine.batches(),
            "all committed events, including setup"
        );
        assert_eq!(alternate.state, engine.state);
    }
    // Both restored executions have the identical replay input and final state.
    assert_replay(engine);
    batch
}

fn shield_id(engine: &MagicEngine, target: ObjectId) -> crate::state::EffectId {
    use crate::state::{EffectKind, REGENERATION_REPLACEMENT_CLASS, TypedValue};
    engine.state.effects().iter().find_map(|(id, effect)| {
        (matches!(&effect.kind, EffectKind::Replacement(value) if value.priority == REGENERATION_REPLACEMENT_CLASS)
            && effect.captured == [TypedValue::Object(ObjectReference::Live(target))]).then_some(id)
    }).expect("resolved shield captures the target incarnation")
}

fn assert_prohibited_death(
    engine: &MagicEngine,
    batch: usize,
    target: ObjectId,
    shield: crate::state::EffectId,
) {
    let events = events_since(engine, batch);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, MagicEventKind::DamageDealt(_)))
    );
    for event in &events {
        assert!(
            !matches!(event, MagicEventKind::EffectRemoved { effect, .. } if *effect == shield),
            "no shield consumption"
        );
        assert!(
            !matches!(event, MagicEventKind::DamageChanged { object, before, after } if *object == target && after.marked < before.marked),
            "no healing"
        );
        assert!(
            !matches!(event, MagicEventKind::PermanentChanged { object, .. } if *object == target),
            "no regeneration tapping"
        );
        assert!(
            !matches!(event, MagicEventKind::CombatChanged { .. }),
            "no combat-removal replacement"
        );
    }
    let death = events
        .iter()
        .find_map(|event| match event {
            MagicEventKind::ZoneChanged(batch) => batch
                .transitions
                .iter()
                .find(|transition| transition.old_object == target),
            _ => None,
        })
        .expect("state-based death zone transition");
    assert_eq!(death.successors.len(), 1);
    let successor = &death.successors[0].object;
    assert_eq!(
        successor.location,
        engine.location(ZoneKind::Graveyard, Some(PlayerId(1)))
    );
    assert_ne!(successor.id, target, "death creates a new incarnation");
    assert!(engine.state.objects().get(target).is_none());
    assert!(
        engine.state.effects().get(shield).is_some(),
        "unused shield stays unconsumed"
    );
    assert!(engine.stack_objects().is_empty());
}

fn assert_regenerated(
    engine: &MagicEngine,
    batch: usize,
    target: ObjectId,
    shield: crate::state::EffectId,
) {
    let events = events_since(engine, batch);
    assert!(events.iter().any(
        |event| matches!(event, MagicEventKind::EffectRemoved { effect, .. } if *effect == shield)
    ));
    assert!(events.iter().any(|event| matches!(event, MagicEventKind::DamageChanged { object, before, after } if *object == target && before.marked.get() >= 2 && after.marked.get() == 0)));
    assert!(events.iter().any(|event| matches!(event, MagicEventKind::PermanentChanged { object, before, after, .. } if *object == target && !before.tapped && after.tapped)));
    assert!(
        events
            .iter()
            .any(|event| matches!(event, MagicEventKind::CombatChanged { .. }))
    );
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(target).unwrap().role else {
        panic!("surviving permanent")
    };
    assert!(permanent.tapped);
    assert_eq!(permanent.damage.marked.get(), 0);
    assert!(
        engine
            .active_flow()
            .combat
            .as_ref()
            .unwrap()
            .attackers
            .is_empty()
    );
    assert!(engine.stack_objects().is_empty());
}

fn attack_and_untap(engine: &mut MagicEngine, command: &mut u64, target: ObjectId) {
    while engine.active_flow().turn.step != Some(StepKind::DeclareAttackers) {
        pass(
            engine,
            engine.priority_holder().expect("precombat priority"),
            command,
        );
    }
    submit(
        engine,
        PlayerId(1),
        command,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![target],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    let untapper = object_in(engine, None, ZoneKind::Battlefield, UNTAP);
    activate_target(engine, command, untapper, target);
    resolve_top(engine, command);
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(target).unwrap().role else {
        panic!("attacker")
    };
    assert!(!permanent.tapped);
    assert_eq!(
        engine.active_flow().combat.as_ref().unwrap().attackers[0].attacker,
        target
    );
}

#[test]
fn prohibition_blocks_lethal_damage_and_preserves_replay_restore() {
    let pack = regression_pack();
    // Same typed shield and lethal spell: no prohibition, this target, another target, or expired.
    for (restriction, expired) in [
        (None, false),
        (Some(TROLL), false),
        (Some(JACKAL), false),
        (Some(TROLL), true),
    ] {
        let mut engine = regression_engine(pack.clone(), &[JACKAL, TROLL, UNTAP], &[LETHAL]);
        let mut command = 1;
        let target = object_in(&engine, None, ZoneKind::Battlefield, TROLL);
        let jackal = object_in(&engine, None, ZoneKind::Battlefield, JACKAL);
        fund(
            &mut engine,
            &mut command,
            target,
            &[(ManaKind::Green, 1), (ManaKind::White, 1)],
        );
        self_shield(&mut engine, &mut command, target);
        if let Some(restriction) = restriction {
            let prohibited = if restriction == JACKAL {
                jackal
            } else {
                target
            };
            activate_target(&mut engine, &mut command, jackal, prohibited);
            resolve_top(&mut engine, &mut command);
        }
        if expired {
            let old_shield = shield_id(&engine, target);
            advance_to_next_turn(&mut engine, &mut command);
            advance_to_next_turn(&mut engine, &mut command);
            assert!(engine.state.effects().get(old_shield).is_none());
            assert!(!super::super::regeneration_prohibition::cant_be_regenerated(&engine, target));
            fund(&mut engine, &mut command, target, &[(ManaKind::Green, 1)]);
            self_shield(&mut engine, &mut command, target);
        }
        let shield = shield_id(&engine, target);
        attack_and_untap(&mut engine, &mut command, target);
        let batch = lethal_with_restore(&mut engine, &mut command, LETHAL, target);
        if restriction == Some(TROLL) && !expired {
            assert_prohibited_death(&engine, batch, target, shield);
        } else {
            assert_regenerated(&engine, batch, target, shield);
        }
    }
}

fn assert_mana_spent(engine: &MagicEngine, batch: usize, expected: &[(ManaKind, i64)]) {
    let spent = events_since(engine, batch)
        .into_iter()
        .filter_map(|event| match event {
            MagicEventKind::ManaChanged {
                player: PlayerId(1),
                before,
                after,
                ..
            } => Some((before, after)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(spent.len(), 1, "one payment event");
    for (kind, amount) in expected {
        let total = |pool: &[crate::state::ManaUnit]| {
            pool.iter()
                .filter(|unit| unit.kind == *kind)
                .map(|unit| unit.amount.get())
                .sum::<i64>()
        };
        assert_eq!(total(spent[0].0) - total(spent[0].1), *amount);
    }
}

#[test]
fn canonical_drowned_dies_to_prohibited_lethal_damage() {
    let mut engine = regression_engine(regression_pack(), &[DROWNED, HURR], &[BOLT]);
    let mut command = 1;
    let target = object_in(&engine, None, ZoneKind::Battlefield, DROWNED);
    let jackal = object_in(&engine, None, ZoneKind::Battlefield, HURR);
    fund(
        &mut engine,
        &mut command,
        target,
        &[(ManaKind::Black, 1), (ManaKind::Red, 1)],
    );
    let payment = engine.batches().len();
    self_shield(&mut engine, &mut command, target);
    assert_mana_spent(
        &engine,
        payment,
        &[(ManaKind::Black, 1), (ManaKind::Red, 0)],
    );
    let shield = shield_id(&engine, target);
    activate_target(&mut engine, &mut command, jackal, target);
    resolve_top(&mut engine, &mut command);
    let batch = lethal_with_restore(&mut engine, &mut command, BOLT, target);
    assert_mana_spent(&engine, batch, &[(ManaKind::Red, 1)]);
    assert_prohibited_death(&engine, batch, target, shield);
}

#[test]
fn canonical_cylix_shield_cannot_replace_prohibited_lethal_damage() {
    let mut engine = regression_engine(
        regression_pack(),
        &[CYLIX, HURR, TROLL],
        &[SPARK, BOLT, BOLT],
    );
    let mut command = 1;
    let target = object_in(&engine, None, ZoneKind::Battlefield, TROLL);
    let jackal = object_in(&engine, None, ZoneKind::Battlefield, HURR);
    let cylix = object_in(&engine, None, ZoneKind::Battlefield, CYLIX);
    spell_at(&mut engine, &mut command, SPARK, target);
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(target).unwrap().role else {
        panic!("2/2 target")
    };
    assert_eq!(permanent.damage.marked.get(), 1);
    let characteristics = engine.current_characteristics(target).unwrap();
    assert_eq!(characteristics.power.unwrap().get(), 2);
    assert_eq!(characteristics.toughness.unwrap().get(), 2);
    fund(
        &mut engine,
        &mut command,
        cylix,
        &[(ManaKind::Colorless, 2), (ManaKind::Red, 1)],
    );
    let payment = engine.batches().len();
    let mut restored = restore_regression(&engine, ExecutionMode::Production);
    let mut restored_command = command;
    activate_target(&mut restored, &mut restored_command, cylix, target);
    activate_target(&mut engine, &mut command, cylix, target);
    assert_eq!(
        restored.batches(),
        engine.batches(),
        "deterministic cost/RNG events after restore"
    );
    assert_eq!(restored.state, engine.state);
    assert_mana_spent(
        &engine,
        payment,
        &[(ManaKind::Colorless, 2), (ManaKind::Red, 0)],
    );
    assert_random_cost(&engine, payment, cylix);
    resolve_top(&mut engine, &mut command);
    let shield = shield_id(&engine, target);
    activate_target(&mut engine, &mut command, jackal, target);
    resolve_top(&mut engine, &mut command);
    let batch = lethal_with_restore(&mut engine, &mut command, BOLT, target);
    assert_prohibited_death(&engine, batch, target, shield);
}

fn assert_random_cost(engine: &MagicEngine, batch: usize, cylix: ObjectId) {
    use crate::state::{DiscardCause, ZoneMoveReason};
    use vizier_core::DeterministicRng;
    let events = events_since(engine, batch);
    let selections = events
        .iter()
        .filter_map(|event| match event {
            MagicEventKind::RegionRandomSelection(selection) => Some(selection),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(selections.len(), 1);
    let selection = selections[0];
    assert_eq!(selection.candidates.len(), 2);
    assert_eq!(selection.selected.len(), 1);
    let mut rng = DeterministicRng::from_snapshot(selection.rng_before);
    let draw = rng.uniform_index(2).unwrap();
    assert_eq!(selection.draws, [draw]);
    assert_eq!(
        selection.selected,
        [selection.candidates[usize::try_from(draw.result).unwrap()]]
    );
    assert_eq!(selection.rng_after, rng.snapshot());
    let discards = events
        .iter()
        .filter_map(|event| match event {
            MagicEventKind::ZoneChanged(batch) => Some(&batch.transitions),
            _ => None,
        })
        .flatten()
        .filter(|transition| transition.reason == ZoneMoveReason::Discard(DiscardCause::Cost))
        .collect::<Vec<_>>();
    assert_eq!(discards.len(), 1);
    assert_eq!(discards[0].old_object, selection.selected[0]);
    assert_eq!(
        discards[0].successors[0].object.location,
        engine.location(ZoneKind::Graveyard, Some(PlayerId(1)))
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len(),
        1
    );
    assert!(events.iter().any(|event| matches!(event, MagicEventKind::PermanentChanged { object, before, after, .. } if *object == cylix && !before.tapped && after.tapped)));
    assert_replay(engine);
}

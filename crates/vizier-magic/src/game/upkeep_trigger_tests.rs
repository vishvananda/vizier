use super::super::test_support::setup_battlefield_with_aura;
use super::*;
use crate::state::TargetRef;

#[path = "upkeep_split_target_tests.rs"]
mod opponent_control;
#[path = "upkeep_payment_cancel_tests.rs"]
mod payment_cancel;
#[path = "upkeep_replacement_assertions.rs"]
mod replacement_assertions;

const UPKEEP_AURA: &str = "00000000-0000-4000-8000-000000000044";
const UPKEEP_TABLET: &str = "00000000-0000-4000-8000-000000000045";
const PARALYZE: &str = "00000000-0000-4000-8000-000000000050";
const POWER_LEAK: &str = "00000000-0000-4000-8000-000000000051";
const VANILLA_ENCHANTMENT: &str = "00000000-0000-4000-8000-000000000052";
const HUNGRY_DEMON: &str = "00000000-0000-4000-8000-000000000053";
const PHANTASMAL_UPKEEP: &str = "00000000-0000-4000-8000-000000000054";
const DAMAGING_UPKEEP: &str = "00000000-0000-4000-8000-000000000055";
const MANA_VAULT: &str = "00000000-0000-4000-8000-000000000056";
const FARMSTEAD: &str = "00000000-0000-4000-8000-000000000057";
const POWER_SURGE: &str = "00000000-0000-4000-8000-000000000059";
const MAGNETIC_MOUNTAIN: &str = "00000000-0000-4000-8000-000000000060";
const BLUE_CREATURE: &str = "00000000-0000-4000-8000-000000000061";
const MISHRA_WAR_MACHINE: &str = "00000000-0000-4000-8000-000000000062";
const ENERGY_FLUX: &str = "00000000-0000-4000-8000-000000000063";
const TEST_ARTIFACT: &str = "00000000-0000-4000-8000-000000000064";
const CYCLONE: &str = "00000000-0000-4000-8000-000000000065";
const CUMULATIVE_MANA_AND_LIFE: &str = "00000000-0000-4000-8000-000000000068";
const COLORLESS_LAND_MANA: &str = "00000000-0000-4000-8000-000000000069";
const DEMONIC_HORDES: &str = "2847c8a0-f6aa-4e4a-a7b8-fc116436a264";
const NETHER_SHADOW: &str = "c358b9e2-524c-434b-b3fa-74d2aa6d1df7";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

pub(super) fn upkeep_cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000044","name":"Rules Upkeep Aura","layout":"normal","mana_cost":"{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, this Aura deals 1 damage to that player.","keywords":["Enchant"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000045","name":"Rules Upkeep Tablet","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"At the beginning of each player's upkeep, this artifact deals 1 damage to that player.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000050","name":"Paralyze","layout":"normal","mana_cost":"{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step.\nAt the beginning of the upkeep of enchanted creature's controller, that player may pay {4}. If the player does, untap the creature.","keywords":["Enchant"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000051","name":"Any Power Leak","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant enchantment\nAt the beginning of the upkeep of enchanted enchantment's controller, that player may pay any amount of mana. This Aura deals 2 damage to that player. Prevent X of that damage, where X is the amount of mana that player paid this way.","keywords":["Enchant"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000052","name":"Any Target Enchantment","layout":"normal","mana_cost":"{1}","type_line":"Enchantment","oracle_text":"{B}{B}: Counter target green spell.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000053","name":"Any Hungry Demon","layout":"normal","mana_cost":"{4}{B}{B}{B}","type_line":"Creature — Demon","oracle_text":"Flying, trample\nAt the beginning of your upkeep, sacrifice a creature other than this creature. If you can't, this creature deals 7 damage to you.","power":"7","toughness":"7","keywords":["Flying","Trample"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000054","name":"Any Phantasmal Upkeep","layout":"normal","mana_cost":"{3}{U}","type_line":"Creature — Illusion","oracle_text":"Flying\nAt the beginning of your upkeep, sacrifice this creature unless you pay {U}.","power":"4","toughness":"1","keywords":["Flying"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000055","name":"Any Damaging Upkeep","layout":"normal","mana_cost":"{2}{G}{G}{G}{G}","type_line":"Creature — Elemental","oracle_text":"Trample\nAt the beginning of your upkeep, this creature deals 8 damage to you unless you pay {G}{G}{G}{G}.","power":"8","toughness":"8","keywords":["Trample"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000056","name":"Any Mana Vault","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"This artifact doesn't untap during your untap step.\nAt the beginning of your upkeep, you may pay {4}. If you do, untap this artifact.\nAt the beginning of your draw step, if this artifact is tapped, it deals 1 damage to you.\n{T}: Add {C}{C}{C}.","keywords":[],"produced_mana":["C"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000057","name":"Any Farmstead","layout":"normal","mana_cost":"{W}{W}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nEnchanted land has \"At the beginning of your upkeep, you may pay {W}{W}. If you do, you gain 1 life.\"","keywords":["Enchant"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000059","name":"Any Power Surge","layout":"normal","mana_cost":"{R}{R}","type_line":"Enchantment","oracle_text":"At the beginning of each player's upkeep, this enchantment deals X damage to that player, where X is the number of untapped lands they controlled at the beginning of this turn.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"2847c8a0-f6aa-4e4a-a7b8-fc116436a264","name":"Demonic Hordes","layout":"normal","mana_cost":"{3}{B}{B}{B}","type_line":"Creature — Demon","oracle_text":"{T}: Destroy target land.\nAt the beginning of your upkeep, unless you pay {B}{B}{B}, tap this creature and sacrifice a land of an opponent's choice.","power":"5","toughness":"5","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"c358b9e2-524c-434b-b3fa-74d2aa6d1df7","name":"Nether Shadow","layout":"normal","mana_cost":"{B}{B}","type_line":"Creature — Spirit","oracle_text":"Haste\nAt the beginning of your upkeep, if this card is in your graveyard with three or more creature cards above it, you may put this card onto the battlefield.","power":"1","toughness":"1","keywords":["Haste"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000060","name":"Magnetic Mountain","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Enchantment","oracle_text":"Blue creatures don't untap during their controllers' untap steps.\nAt the beginning of each player's upkeep, that player may choose any number of tapped blue creatures they control and pay {4} for each creature chosen this way. If the player does, untap those creatures.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000061","name":"Any Blue Creature","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","colors":["U"],"keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000062","name":"Mishra's War Machine","layout":"normal","mana_cost":"{7}","type_line":"Artifact Creature — Juggernaut","oracle_text":"Banding\nAt the beginning of your upkeep, this creature deals 3 damage to you unless you discard a card. If it deals damage to you this way, tap it.","power":"5","toughness":"5","keywords":["Banding"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000063","name":"Any Energy Flux","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment","oracle_text":"All artifacts have \"At the beginning of your upkeep, sacrifice this artifact unless you pay {2}.\"","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000064","name":"Any Test Artifact","layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000065","name":"Any Cyclone","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, put a wind counter on this enchantment, then sacrifice this enchantment unless you pay {G} for each wind counter on it. If you pay, this enchantment deals damage equal to the number of wind counters on it to each creature and each player.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000066","name":"Mudslide","layout":"normal","mana_cost":"{2}{R}","type_line":"Enchantment","oracle_text":"Creatures without flying don't untap during their controllers' untap steps.\nAt the beginning of each player's upkeep, that player may choose any number of tapped creatures without flying they control and pay {2} for each creature chosen this way. If the player does, untap those creatures.","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000067","name":"Flying Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bird","oracle_text":"Flying","power":"2","toughness":"2","keywords":["Flying"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000068","name":"Cumulative Mana and Life","layout":"normal","mana_cost":"{2}{B}{B}","type_line":"Enchantment","oracle_text":"Cumulative upkeep—Pay {B} and 1 life.\nIf a land is tapped for mana, it produces {B} instead of any other type.","keywords":["Cumulative upkeep"],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000069","name":"Colorless Land Mana Replacement","layout":"normal","mana_cost":"{4}{G}{G}","type_line":"Enchantment","oracle_text":"If a land is tapped for mana, it produces colorless mana instead of any other type.","keywords":[],"produced_mana":null}"#,
    )
}

fn move_to_graveyard_in_order(engine: &mut MagicEngine, objects: &[ObjectId]) {
    let graveyard = engine.location(ZoneKind::Graveyard, Some(PlayerId(1)));
    let requests = objects
        .iter()
        .copied()
        .map(|object| {
            ZoneChangeRequest::move_to(
                object,
                engine.state.root_game,
                graveyard,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
        })
        .collect::<Vec<_>>();
    let batch = propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &requests,
    )
    .expect("ordered graveyard setup");
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(900),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
}

fn move_to_hand(engine: &mut MagicEngine, object: ObjectId, player: PlayerId) {
    let request = ZoneChangeRequest::move_to(
        object,
        engine.state.root_game,
        engine.location(ZoneKind::Hand, Some(player)),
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
    .expect("hand setup");
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(901),
            actor: ActorId(1),
            player,
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(999)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
}

fn prevent_next_player_damage(
    engine: &mut MagicEngine,
    source: ObjectId,
    player: PlayerId,
    amount: i64,
) {
    let effect = engine
        .state
        .effects()
        .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .expect("prevention effect id")[0];
    let event = crate::game::prevention::shield_event(
        engine.rules_query(),
        effect,
        source,
        player,
        crate::game::query::CORE_SPELL_PROGRAM,
        &TargetRef::Player(player),
        amount,
    )
    .expect("player prevention shield");
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(902),
            actor: ActorId(1),
            player,
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(1_000)),
        vec![event],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
}

#[test]
fn nether_shadow_counts_only_creature_cards_above_it_and_returns_on_upkeep() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, first, _) = setup_battlefield(
        MatchId(*b"nether-shadow--1"),
        &cards,
        &[NETHER_SHADOW, BEARS, BEARS, BEARS],
        &[],
    );
    move_to_graveyard_in_order(&mut engine, &first);

    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);

    let [trigger] = engine.stack_objects() else {
        panic!("Nether Shadow upkeep trigger")
    };
    let trigger = *trigger;
    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        MagicCommand::PassPriority,
        "resolve Nether Shadow trigger".to_owned(),
    );
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("optional Nether Shadow return: {outcome:?}")
    };
    assert_eq!(decision.player, PlayerId(1));
    assert_eq!(decision.candidates, [trigger]);
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(1)),
        decision
            .choose(trigger)
            .expect("accept Nether Shadow return"),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");

    let definition = engine
        .pack
        .id_for_oracle(NETHER_SHADOW)
        .expect("Nether Shadow definition");
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .any(|object| engine.card_definition(*object) == Some(definition))
    );
}

#[test]
fn nether_shadow_does_not_count_creatures_below_it() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, first, _) = setup_battlefield(
        MatchId(*b"nether-shadow--2"),
        &cards,
        &[BEARS, NETHER_SHADOW, BEARS, BEARS],
        &[],
    );
    move_to_graveyard_in_order(&mut engine, &first);

    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);

    assert!(engine.stack_objects().is_empty());
}

fn pending_source_upkeep_payment(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    label: &str,
) -> crate::PendingManaPaymentDecision {
    let outcome = pending_source_upkeep_resolution(engine, driver, label);
    let payment = match outcome {
        MagicOutcome::SuspendedPayment(payment) => payment,
        MagicOutcome::Committed(_) => engine
            .pending_payment()
            .expect("post-boundary upkeep payment"),
        _ => panic!("upkeep payment: {outcome:?}"),
    };
    assert_eq!(payment.player, PlayerId(2));
    assert!(matches!(
        payment.subject,
        crate::PaymentSubject::ResolutionAbility(_)
    ));
    payment
}

fn pending_source_upkeep_resolution(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    label: &str,
) -> MagicOutcome {
    driver.finish_turn(engine);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("upkeep priority")
    };
    driver.commit(engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second upkeep priority")
    };
    driver.submit(engine, holder, MagicCommand::PassPriority, label.to_owned())
}

#[test]
fn source_controller_payment_preserves_phantasmal_source() {
    crate::game::query::context::echo::tests::echo_is_due_only_after_the_previous_upkeep_boundary();
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, _, second) = setup_battlefield(
        MatchId(*b"upkeep-pay-phant"),
        &cards,
        &[],
        &[PHANTASMAL_UPKEEP, ISLAND],
    );
    let source = second[0];
    let island = second[1];
    let payment =
        pending_source_upkeep_payment(&mut engine, &mut driver, "resolve paid phantasmal upkeep");
    assert!(payment.sources.iter().any(|offer| offer.source == island));
    let answer = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: crate::ManaPaymentChoice::auto_pay(),
    };
    let meta = driver.meta(&engine, PlayerId(2));
    let outcome = engine.submit(meta, answer.clone());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.submit(meta, answer), outcome);
    assert!(engine.state.objects().get(source).is_some());
    let ObjectRole::Permanent(permanent) =
        &engine.state.objects().get(island).expect("Island").role
    else {
        panic!("Island permanent")
    };
    assert!(permanent.tapped);
}

#[test]
fn declined_phantasmal_payment_sacrifices_source() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, _, second) = setup_battlefield(
        MatchId(*b"upkeep-fixed-pay"),
        &cards,
        &[],
        &[PHANTASMAL_UPKEEP],
    );
    let source = second[0];
    let payment = pending_source_upkeep_payment(
        &mut engine,
        &mut driver,
        "resolve declined phantasmal upkeep",
    );
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Cancel,
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.state.objects().get(source).is_none());
    let definition = engine
        .pack
        .id_for_oracle(PHANTASMAL_UPKEEP)
        .expect("phantasmal definition");
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))
            .iter()
            .any(|object| engine.card_definition(*object) == Some(definition))
    );
}

#[test]
fn source_controller_payment_prevents_upkeep_damage() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, _, second) = setup_battlefield(
        MatchId(*b"upkeep-pay-force"),
        &cards,
        &[],
        &[DAMAGING_UPKEEP, FOREST, FOREST],
    );
    let source = second[0];
    let payment =
        pending_source_upkeep_payment(&mut engine, &mut driver, "resolve paid damaging upkeep");
    assert!(payment.sources.len() >= 4);
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
    assert!(engine.state.objects().get(source).is_some());
}

#[test]
fn declined_source_controller_payment_deals_upkeep_damage() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, _, _) = setup_battlefield(
        MatchId(*b"upkeep-fixed-pay"),
        &cards,
        &[],
        &[DAMAGING_UPKEEP],
    );
    let payment =
        pending_source_upkeep_payment(&mut engine, &mut driver, "resolve declined damaging upkeep");
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Cancel,
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 12);

    let (mut engine, _, mut driver, _, second) = setup_battlefield(
        MatchId(*b"war-machine-pay!"),
        &cards,
        &[],
        &[MISHRA_WAR_MACHINE, BEARS],
    );
    let source = second[0];
    move_to_hand(&mut engine, second[1], PlayerId(2));
    let outcome = pending_source_upkeep_resolution(
        &mut engine,
        &mut driver,
        "resolve discarded War Machine upkeep",
    );
    let MagicOutcome::SuspendedObjectChoice(discard) = outcome else {
        panic!("War Machine discard choice: {outcome:?}")
    };
    assert_eq!(discard.player, PlayerId(2));
    assert_eq!(discard.candidates.len(), 1);
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        discard
            .choose(discard.candidates[0])
            .expect("discard offered card"),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
    assert!(matches!(
        &engine.state.objects().get(source).expect("War Machine").role,
        ObjectRole::Permanent(permanent) if !permanent.tapped
    ));
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
            .is_empty()
    );

    let (mut engine, _, mut driver, _, second) = setup_battlefield(
        MatchId(*b"war-machine-no!!"),
        &cards,
        &[],
        &[MISHRA_WAR_MACHINE, BEARS],
    );
    let source = second[0];
    move_to_hand(&mut engine, second[1], PlayerId(2));
    let outcome = pending_source_upkeep_resolution(
        &mut engine,
        &mut driver,
        "resolve declined War Machine discard",
    );
    let MagicOutcome::SuspendedObjectChoice(discard) = outcome else {
        panic!("War Machine discard choice: {outcome:?}")
    };
    let outcome = engine.submit(driver.meta(&engine, PlayerId(2)), discard.cancel());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 17);
    assert!(matches!(
        &engine.state.objects().get(source).expect("War Machine").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));

    let (mut engine, _, mut driver, _, second) = setup_battlefield(
        MatchId(*b"war-machine-stop"),
        &cards,
        &[],
        &[MISHRA_WAR_MACHINE, BEARS],
    );
    let source = second[0];
    move_to_hand(&mut engine, second[1], PlayerId(2));
    driver.finish_turn(&mut engine);
    prevent_next_player_damage(&mut engine, source, PlayerId(2), 3);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("upkeep priority")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second upkeep priority")
    };
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve prevented War Machine damage".to_owned(),
    );
    let MagicOutcome::SuspendedObjectChoice(discard) = outcome else {
        panic!("War Machine discard choice: {outcome:?}")
    };
    let outcome = engine.submit(driver.meta(&engine, PlayerId(2)), discard.cancel());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
    assert!(matches!(
        &engine.state.objects().get(source).expect("War Machine").role,
        ObjectRole::Permanent(permanent) if !permanent.tapped
    ));
}

#[test]
fn staged_counter_payment_locks_cost_after_adding_the_counter_and_deals_mass_damage() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, first, second) = setup_battlefield(
        MatchId(*b"cyclone-paid-001"),
        &cards,
        &[BEARS],
        &[CYCLONE, FOREST, BEARS],
    );
    let source = second[0];
    let forest = second[1];
    let creatures = [first[0], second[2]];
    let payment =
        pending_source_upkeep_payment(&mut engine, &mut driver, "resolve paid staged upkeep");
    assert_eq!(
        engine
            .state
            .objects()
            .get(source)
            .and_then(|source| source.counters.get(&crate::WIND_COUNTER))
            .copied(),
        Some(1_i64.into())
    );
    assert!(payment.sources.iter().any(|offer| offer.source == forest));

    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.player(PlayerId(1)).expect("player one").life.get(),
        19
    );
    assert_eq!(
        engine.player(PlayerId(2)).expect("player two").life.get(),
        19
    );
    for creature in creatures {
        let ObjectRole::Permanent(permanent) = &engine
            .state
            .objects()
            .get(creature)
            .expect("surviving creature")
            .role
        else {
            panic!("creature permanent")
        };
        assert_eq!(permanent.damage.marked.get(), 1);
    }
    assert!(engine.state.objects().get(source).is_some());
    replacement_assertions::assert_cumulative_upkeep_mana_and_life_scale();
    replacement_assertions::assert_competing_land_mana_replacements();
}

#[test]
fn declining_staged_counter_payment_runs_the_alternate_sacrifice_program() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, _, second) =
        setup_battlefield(MatchId(*b"cyclone-no-pay01"), &cards, &[], &[CYCLONE]);
    let source = second[0];
    let payment = pending_source_upkeep_payment(&mut engine, &mut driver, "decline staged upkeep");
    assert_eq!(
        engine
            .state
            .objects()
            .get(source)
            .and_then(|source| source.counters.get(&crate::WIND_COUNTER))
            .copied(),
        Some(1_i64.into())
    );
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Cancel,
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.state.objects().get(source).is_none());
    let transition = engine
        .batches()
        .last()
        .unwrap()
        .events
        .iter()
        .find_map(|event| {
            let MagicEventKind::ZoneChanged(batch) = &event.kind else {
                return None;
            };
            batch
                .transitions
                .iter()
                .find(|transition| transition.old_object == source)
        })
        .expect("source sacrifice");
    assert_eq!(transition.reason, crate::state::ZoneMoveReason::Sacrifice);
    let definition = engine
        .pack
        .id_for_oracle(CYCLONE)
        .expect("Cyclone definition");
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))
            .iter()
            .any(|object| engine.card_definition(*object) == Some(definition))
    );
}

fn mana_vault_engine() -> (MagicEngine, Driver, ObjectId, Vec<ObjectId>) {
    let cards = upkeep_cards();
    let (mut engine, _, driver, _, second) = setup_battlefield(
        MatchId(*b"mana-vault-test!"),
        &cards,
        &[],
        &[MANA_VAULT, FOREST, FOREST, FOREST, FOREST],
    );
    let source = second[0];
    let ObjectRole::Permanent(permanent) = &mut engine
        .state
        .objects_mut()
        .get_mut(source)
        .expect("Mana Vault")
        .role
    else {
        panic!("Mana Vault permanent")
    };
    permanent.tapped = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (engine, driver, source, second[1..].to_vec())
}

#[test]
fn mana_vault_stays_tapped_until_its_controller_pays_to_untap_it() {
    let (mut engine, mut driver, source, forests) = mana_vault_engine();
    let payment =
        pending_source_upkeep_payment(&mut engine, &mut driver, "resolve Mana Vault payment");
    let ObjectRole::Permanent(permanent) =
        &engine.state.objects().get(source).expect("source").role
    else {
        panic!("source permanent")
    };
    assert!(permanent.tapped, "untap-step restriction must hold");
    assert!(
        forests
            .iter()
            .all(|forest| payment.sources.iter().any(|offer| offer.source == *forest))
    );

    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let ObjectRole::Permanent(permanent) =
        &engine.state.objects().get(source).expect("source").role
    else {
        panic!("source permanent")
    };
    assert!(!permanent.tapped);
    assert!(forests.iter().all(|forest| {
        matches!(
            &engine.state.objects().get(*forest).expect("Forest").role,
            ObjectRole::Permanent(permanent) if permanent.tapped
        )
    }));

    driver.pass_window(&mut engine);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Draw));
    assert!(engine.stack_objects().is_empty());
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
}

#[test]
fn upkeep_selection_pays_per_chosen_matching_permanent() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, _, second) = setup_battlefield(
        MatchId(*b"magnetic-mount-1"),
        &cards,
        &[MAGNETIC_MOUNTAIN],
        &[
            BLUE_CREATURE,
            BLUE_CREATURE,
            BEARS,
            FOREST,
            FOREST,
            FOREST,
            FOREST,
        ],
    );
    let (blue, unpaid_blue, green) = (second[0], second[1], second[2]);
    for object in [blue, unpaid_blue, green] {
        let ObjectRole::Permanent(permanent) = &mut engine
            .state
            .objects_mut()
            .get_mut(object)
            .expect("creature")
            .role
        else {
            panic!("creature permanent")
        };
        permanent.tapped = true;
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());

    driver.finish_turn(&mut engine);
    assert!(matches!(
        &engine.state.objects().get(blue).expect("blue creature").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
    assert!(matches!(
        &engine
            .state
            .objects()
            .get(unpaid_blue)
            .expect("second blue creature")
            .role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
    assert!(matches!(
        &engine.state.objects().get(green).expect("green creature").role,
        ObjectRole::Permanent(permanent) if !permanent.tapped
    ));
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("upkeep priority")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second upkeep priority")
    };
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve permanent selection".to_owned(),
    );
    let MagicOutcome::SuspendedObjectChoice(selection) = outcome else {
        panic!("permanent selection: {outcome:?}")
    };
    assert_eq!(selection.candidates, [blue, unpaid_blue]);
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        selection.choose(blue).expect("choose blue creature"),
    );
    let MagicOutcome::SuspendedObjectChoice(selection) = outcome else {
        panic!("continued permanent selection: {outcome:?}")
    };
    assert_eq!(selection.candidates, [unpaid_blue]);
    let outcome = engine.submit(driver.meta(&engine, PlayerId(2)), selection.cancel());
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("per-selected payment: {outcome:?}")
    };
    assert!(second[3..].iter().all(|forest| {
        payment
            .sources
            .iter()
            .any(|activation| activation.source == *forest)
    }));
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(matches!(
        &engine.state.objects().get(blue).expect("blue creature").role,
        ObjectRole::Permanent(permanent) if !permanent.tapped
    ));
    assert!(matches!(
        &engine
            .state
            .objects()
            .get(unpaid_blue)
            .expect("second blue creature")
            .role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
    super::ice_capability::assert_mudslide_excludes_flying_creatures_from_untap_and_payment_selection();
}

#[test]
fn declined_mana_vault_payment_leaves_it_tapped_and_draw_step_deals_damage() {
    let (mut engine, mut driver, source, _) = mana_vault_engine();
    let payment =
        pending_source_upkeep_payment(&mut engine, &mut driver, "decline Mana Vault payment");
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Cancel,
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let ObjectRole::Permanent(permanent) =
        &engine.state.objects().get(source).expect("source").role
    else {
        panic!("source permanent")
    };
    assert!(permanent.tapped);

    driver.pass_window(&mut engine);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Draw));
    assert_eq!(engine.stack_objects().len(), 1);
    driver.pass_window(&mut engine);
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 19);
}

#[test]
fn source_controller_chooses_another_controlled_creature_to_sacrifice() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, first, second) = setup_battlefield(
        MatchId(*b"sacrifice-choice"),
        &cards,
        &[BEARS],
        &[HUNGRY_DEMON, BEARS],
    );
    let opponent = first[0];
    let source = second[0];
    let fodder = second[1];

    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("upkeep priority")
    };
    driver.commit(&mut engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second upkeep priority")
    };
    let outcome = driver.submit(
        &mut engine,
        holder,
        MagicCommand::PassPriority,
        "resolve mandatory sacrifice trigger".to_owned(),
    );
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("object choice: {outcome:?}")
    };
    assert_eq!(decision.player, PlayerId(2));
    assert_eq!(decision.authority, PlayerId(2));
    assert_eq!(decision.source, engine.stack_objects()[0]);
    assert_eq!(decision.candidates, [fodder]);

    let view = engine.project(PlayerId(2));
    let visible = view.object_choice.expect("controller decision");
    assert!(!visible.cancelable);
    assert_eq!(visible.prompt, "Choose a creature to sacrifice");
    assert_eq!(visible.candidates.len(), 1);
    assert!(engine.project(PlayerId(1)).object_choice.is_none());

    assert_eq!(
        engine.submit(
            driver.meta(&engine, PlayerId(2)),
            MagicCommand::DecisionCancellation {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
            },
        ),
        MagicOutcome::Rejected(CommandRejection::IllegalObjectDecision)
    );
    for object in [source, opponent] {
        assert_eq!(
            engine.submit(
                driver.meta(&engine, PlayerId(2)),
                MagicCommand::ChooseObject {
                    decision_id: decision.id,
                    decision_revision: decision.expected_revision,
                    object,
                },
            ),
            MagicOutcome::Rejected(CommandRejection::IllegalObjectDecision)
        );
    }
    assert_eq!(
        engine.submit(
            driver.meta(&engine, PlayerId(1)),
            decision.choose(fodder).expect("eligible creature"),
        ),
        MagicOutcome::Rejected(CommandRejection::IllegalObjectDecision)
    );

    let answer = decision.choose(fodder).expect("eligible creature");
    let answer_meta = driver.meta(&engine, PlayerId(2));
    let outcome = engine.submit(answer_meta, answer.clone());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.submit(answer_meta, answer), outcome);
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .contains(&source)
    );
    assert!(engine.state.objects().get(fodder).is_none());
    let bears = engine.pack.id_for_oracle(BEARS).expect("Bears");
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))
            .iter()
            .any(|object| engine.card_definition(*object) == Some(bears))
    );

    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(PlayerId(1)));
    assert!(engine.stack_objects().is_empty());
}

#[test]
fn opponent_chooses_which_controller_land_demonic_hordes_sacrifices() {
    let (mut engine, _, mut driver, _, second) = setup_battlefield_with_pack(
        MatchId(*b"demonic-hordes-1"),
        supported_playtest_pack(),
        &[],
        &[DEMONIC_HORDES, SWAMP, ISLAND],
    );
    let source = second[0];
    let swamp = second[1];
    let island = second[2];
    let payment =
        pending_source_upkeep_payment(&mut engine, &mut driver, "decline Demonic Hordes upkeep");
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Cancel,
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let decision = engine
        .pending_object_choice_decision()
        .expect("opponent land choice");
    assert_eq!(decision.player, PlayerId(1));
    assert_eq!(decision.candidates.len(), 4);
    assert!(decision.candidates.contains(&swamp));
    assert!(decision.candidates.contains(&island));
    assert!(!decision.candidates.contains(&source));
    assert!(
        decision
            .candidates
            .iter()
            .all(|object| engine.owner(*object) == Some(PlayerId(2)))
    );

    let answer = decision.choose(swamp).expect("controller's Swamp");
    let outcome = engine.submit(driver.meta(&engine, PlayerId(1)), answer);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let ObjectRole::Permanent(permanent) =
        &engine.state.objects().get(source).expect("source").role
    else {
        panic!("source permanent")
    };
    assert!(permanent.tapped);
    assert!(engine.state.objects().get(swamp).is_none());
    assert!(engine.state.objects().get(island).is_some());
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("replay"),
        engine.state
    );
}

#[test]
fn paid_demonic_hordes_upkeep_does_not_tap_or_sacrifice() {
    let (mut engine, _, mut driver, _, second) = setup_battlefield_with_pack(
        MatchId(*b"demonic-hordes-2"),
        supported_playtest_pack(),
        &[],
        &[DEMONIC_HORDES, SWAMP, SWAMP, SWAMP],
    );
    let source = second[0];
    let lands = &second[1..];
    let payment =
        pending_source_upkeep_payment(&mut engine, &mut driver, "pay Demonic Hordes upkeep");
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let ObjectRole::Permanent(permanent) =
        &engine.state.objects().get(source).expect("source").role
    else {
        panic!("source permanent")
    };
    assert!(!permanent.tapped);
    assert!(
        lands
            .iter()
            .all(|land| engine.state.objects().get(*land).is_some())
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
            .expect("replay"),
        engine.state
    );
}

fn power_leak_engine() -> (MagicEngine, Driver, Vec<ObjectId>) {
    let cards = upkeep_cards();
    let (engine, _, driver, _, _) = setup_battlefield_with_aura(
        MatchId(*b"variable-payment"),
        &cards,
        &[POWER_LEAK],
        &[VANILLA_ENCHANTMENT, FOREST, FOREST, FOREST],
        (PlayerId(2), VANILLA_ENCHANTMENT),
    );
    let forest = engine.pack.id_for_oracle(FOREST).expect("Forest");
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let sources = engine
        .objects_in(battlefield)
        .iter()
        .copied()
        .filter(|object| {
            engine.owner(*object) == Some(PlayerId(2))
                && engine.card_definition(*object) == Some(forest)
        })
        .collect();
    (engine, driver, sources)
}

/// The variable payment that Power Leak offers to the enchanted permanent's
/// controller.
fn pending_power_leak_payment(
    engine: &mut MagicEngine,
    driver: &mut Driver,
) -> crate::PendingVariableDecision {
    driver.finish_turn(engine);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("upkeep priority")
    };
    driver.commit(engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second upkeep priority")
    };
    let outcome = driver.submit(
        engine,
        holder,
        MagicCommand::PassPriority,
        "resolve variable-payment trigger".to_owned(),
    );
    let MagicOutcome::SuspendedVariables(variables) = outcome else {
        panic!("variable payment: {outcome:?}")
    };
    variables
}

#[test]
fn attached_controller_pays_variable_amount_from_mana_sources() {
    let (mut engine, mut driver, sources) = power_leak_engine();
    let variables = pending_power_leak_payment(&mut engine, &mut driver);
    assert_eq!(variables.player, PlayerId(2));
    assert_eq!(variables.variables[0].minimum, 0_i64.into());
    assert_eq!(
        variables.variables[0].maximum,
        i64::try_from(sources.len()).expect("source count").into()
    );
    let visible = engine.project(PlayerId(2)).variable.expect("variable view");
    assert!(visible.cancelable);
    assert_eq!(visible.prompt, "Choose amount to pay");
    assert!(engine.project(PlayerId(1)).variable.is_none());

    let variable_answer = variables.choose_x(1_i64.into()).expect("choose one");
    let answer_meta = driver.meta(&engine, PlayerId(2));
    let outcome = engine.submit(answer_meta, variable_answer.clone());
    let MagicOutcome::SuspendedPayment(payment) = outcome.clone() else {
        panic!("source payment: {outcome:?}")
    };
    assert_eq!(engine.submit(answer_meta, variable_answer), outcome);
    assert!(
        payment
            .sources
            .iter()
            .any(|offer| sources.contains(&offer.source))
    );

    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 19);
    let tapped_sources = sources
        .into_iter()
        .filter(|source| {
            matches!(
                &engine.state.objects().get(*source).expect("source").role,
                ObjectRole::Permanent(permanent) if permanent.tapped
            )
        })
        .count();
    assert_eq!(tapped_sources, 1);
}

/// Not paying an offered amount is not paying zero (rule 118.12). No mana
/// prevents the damage in either case.
#[test]
fn attached_controller_declines_the_variable_amount() {
    let (mut engine, mut driver, sources) = power_leak_engine();
    let variables = pending_power_leak_payment(&mut engine, &mut driver);
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::DecisionCancellation {
            decision_id: variables.id,
            decision_revision: variables.expected_revision,
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 18);
    assert!(sources.into_iter().all(|source| matches!(
        &engine.state.objects().get(source).expect("source").role,
        ObjectRole::Permanent(permanent) if !permanent.tapped
    )));
}

fn paralyze_engine() -> (MagicEngine, Driver, ObjectId) {
    let cards = upkeep_cards();
    let (mut engine, _, driver, _, second) = setup_battlefield_with_aura(
        MatchId(*b"paralyze-payment"),
        &cards,
        &[PARALYZE],
        &[BEARS, FOREST, FOREST, FOREST, FOREST],
        (PlayerId(2), BEARS),
    );
    let target = second[0];
    let ObjectRole::Permanent(permanent) = &mut engine
        .state
        .objects_mut()
        .get_mut(target)
        .expect("enchanted creature")
        .role
    else {
        panic!("enchanted permanent")
    };
    permanent.tapped = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (engine, driver, target)
}

fn pending_paralyze_payment(
    engine: &mut MagicEngine,
    driver: &mut Driver,
) -> crate::PendingManaPaymentDecision {
    driver.finish_turn(engine);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("upkeep priority")
    };
    driver.commit(engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second upkeep priority")
    };
    let outcome = driver.submit(
        engine,
        holder,
        MagicCommand::PassPriority,
        "resolve Paralyze trigger".to_owned(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("Paralyze payment: {outcome:?}")
    };
    assert_eq!(payment.player, PlayerId(2));
    assert!(matches!(
        payment.subject,
        crate::PaymentSubject::ResolutionAbility(_)
    ));
    payment
}

#[test]
fn attached_controller_can_pay_for_paralyze_with_mana_sources() {
    let (mut engine, mut driver, target) = paralyze_engine();
    let payment = pending_paralyze_payment(&mut engine, &mut driver);
    assert!(payment.sources.len() >= 4);
    let answer = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: crate::ManaPaymentChoice::auto_pay(),
    };
    let answer_meta = driver.meta(&engine, PlayerId(2));
    let outcome = engine.submit(answer_meta, answer.clone());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.submit(answer_meta, answer), outcome);
    let ObjectRole::Permanent(permanent) =
        &engine.state.objects().get(target).expect("target").role
    else {
        panic!("target permanent")
    };
    assert!(!permanent.tapped);
}

#[test]
fn attached_controller_can_decline_paralyze_payment() {
    let (mut engine, mut driver, target) = paralyze_engine();
    let payment = pending_paralyze_payment(&mut engine, &mut driver);
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Cancel,
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let ObjectRole::Permanent(permanent) =
        &engine.state.objects().get(target).expect("target").role
    else {
        panic!("target permanent")
    };
    assert!(permanent.tapped);
}

fn attached_engine(
    aura_definition: &'static str,
    target_definition: &'static str,
    target_player: PlayerId,
) -> (MagicEngine, Driver) {
    let cards = upkeep_cards();
    let (engine, _, driver, _, _) = setup_battlefield_with_aura(
        MatchId(*b"upkeep-trigger-1"),
        &cards,
        &[aura_definition, target_definition],
        &[target_definition],
        (target_player, target_definition),
    );
    (engine, driver)
}

#[test]
fn attached_controller_upkeep_trigger_precedes_priority_and_locks_player() {
    let (mut engine, mut driver) = attached_engine(UPKEEP_AURA, BEARS, PlayerId(2));

    driver.finish_turn(&mut engine);

    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    assert!(matches!(
        engine.active_flow().priority,
        PriorityState::Window {
            holder: PlayerId(2),
            ..
        }
    ));
    let [trigger] = engine.stack_objects() else {
        panic!("one upkeep trigger should be on the stack")
    };
    let ObjectRole::StackAbility(ability) = &engine
        .state
        .objects()
        .get(*trigger)
        .expect("trigger object")
        .role
    else {
        panic!("stack ability")
    };
    assert_eq!(ability.captured, [TypedValue::Player(PlayerId(2))]);
    assert_eq!(ability.controller, PlayerId(1));

    driver.pass_window(&mut engine);

    assert_eq!(
        engine.player(PlayerId(2)).expect("player").life,
        CheckedI64::new(19)
    );

    let (mut granted_engine, mut granted_driver) = attached_engine(FARMSTEAD, FOREST, PlayerId(2));
    granted_driver.finish_turn(&mut granted_engine);
    let [granted_trigger] = granted_engine.stack_objects() else {
        panic!("one granted upkeep trigger should be on the stack")
    };
    let ObjectRole::StackAbility(granted_ability) = &granted_engine
        .state
        .objects()
        .get(*granted_trigger)
        .expect("granted trigger object")
        .role
    else {
        panic!("granted stack ability")
    };
    assert_eq!(granted_ability.controller, PlayerId(2));
    assert_eq!(granted_ability.captured, [TypedValue::Player(PlayerId(2))]);
}

#[test]
fn step_trigger_collection_includes_abilities_granted_to_the_source() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, _, second) = setup_battlefield(
        MatchId(*b"granted-upkeep-1"),
        &cards,
        &[ENERGY_FLUX],
        &[TEST_ARTIFACT],
    );
    let artifact = second[0];

    driver.finish_turn(&mut engine);

    let [trigger] = engine.stack_objects() else {
        panic!("one granted upkeep trigger should be on the stack")
    };
    let ObjectRole::StackAbility(ability) = &engine
        .state
        .objects()
        .get(*trigger)
        .expect("granted trigger object")
        .role
    else {
        panic!("stack ability")
    };
    assert_eq!(ability.controller, PlayerId(2));
    assert_eq!(ability.source, ObjectReference::Live(artifact));
}

#[test]
fn attached_controller_upkeep_trigger_ignores_another_players_upkeep() {
    let (mut engine, mut driver) = attached_engine(UPKEEP_AURA, BEARS, PlayerId(1));

    driver.finish_turn(&mut engine);

    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert!(engine.stack_objects().is_empty());
    assert_eq!(
        engine.player(PlayerId(1)).expect("player").life,
        CheckedI64::new(20)
    );
}

#[test]
fn every_upkeep_trigger_captures_and_damages_each_active_player() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, _, _) =
        setup_battlefield(MatchId(*b"upkeep-each-plr1"), &cards, &[UPKEEP_TABLET], &[]);

    driver.finish_turn(&mut engine);

    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    let [trigger] = engine.stack_objects() else {
        panic!("player two upkeep trigger")
    };
    let ObjectRole::StackAbility(ability) = &engine
        .state
        .objects()
        .get(*trigger)
        .expect("trigger object")
        .role
    else {
        panic!("stack ability")
    };
    assert_eq!(ability.captured, [TypedValue::Player(PlayerId(2))]);
    driver.pass_window(&mut engine);
    assert_eq!(
        engine.player(PlayerId(2)).expect("player").life,
        CheckedI64::new(19)
    );

    driver.finish_turn(&mut engine);

    assert_eq!(engine.active_player(), Some(PlayerId(1)));
    let [trigger] = engine.stack_objects() else {
        panic!("player one upkeep trigger")
    };
    let ObjectRole::StackAbility(ability) = &engine
        .state
        .objects()
        .get(*trigger)
        .expect("trigger object")
        .role
    else {
        panic!("stack ability")
    };
    assert_eq!(ability.captured, [TypedValue::Player(PlayerId(1))]);
    driver.pass_window(&mut engine);
    assert_eq!(
        engine.player(PlayerId(1)).expect("player").life,
        CheckedI64::new(19)
    );
}

#[test]
fn turn_start_land_count_is_locked_before_untap() {
    let cards = upkeep_cards();
    let (mut engine, _, mut driver, _, second) = setup_battlefield(
        MatchId(*b"upkeep-turn-land"),
        &cards,
        &[POWER_SURGE],
        &[ISLAND, ISLAND, BEARS],
    );
    for land in &second[..2] {
        let ObjectRole::Permanent(permanent) = &mut engine
            .state
            .objects_mut()
            .get_mut(*land)
            .expect("Island")
            .role
        else {
            panic!("Island permanent")
        };
        permanent.tapped = true;
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.state.clone();

    driver.finish_turn(&mut engine);

    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    let [trigger] = engine.stack_objects() else {
        panic!("Power Surge trigger")
    };
    let ObjectRole::StackAbility(ability) = &engine
        .state
        .objects()
        .get(*trigger)
        .expect("trigger object")
        .role
    else {
        panic!("stack ability")
    };
    assert_eq!(
        ability.captured,
        [
            TypedValue::Player(PlayerId(2)),
            TypedValue::Integer(CheckedI64::new(2)),
        ]
    );
    for land in &second[..2] {
        let ObjectRole::Permanent(permanent) =
            &engine.state.objects().get(*land).expect("Island").role
        else {
            panic!("Island permanent")
        };
        assert!(
            !permanent.tapped,
            "the upkeep battlefield has untapped lands"
        );
    }

    driver.pass_window(&mut engine);
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 18);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

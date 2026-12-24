use super::*;

const DEPLETION_LAND: &str = "2ffb2647-60bb-4916-b919-cbcf18e5e424";
const BLACK_PROOF: &str = "00000000-0000-4000-8000-000000000061";
const VOODOO_DOLL: &str = "4d330c40-3d72-4528-a254-d036683958d3";
const CARDS: &str = concat!(
    r#"{"oracle_id":"2ffb2647-60bb-4916-b919-cbcf18e5e424","name":"Lava Tubes","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"This land doesn't untap during your untap step if it has a depletion counter on it.\nAt the beginning of your upkeep, remove a depletion counter from this land.\n{T}: Add {B} or {R}. Put a depletion counter on this land.","keywords":[],"produced_mana":["B","R"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000061","name":"Depletion Proof","layout":"normal","mana_cost":"{B}","type_line":"Creature — Human","oracle_text":"","keywords":[],"power":"1","toughness":"1","colors":["B"]}"#,
);

const VOODOO_CARDS: &str = r#"{"oracle_id":"4d330c40-3d72-4528-a254-d036683958d3","name":"Voodoo Doll","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"At the beginning of your upkeep, put a pin counter on this artifact.\nAt the beginning of your end step, if this artifact is untapped, destroy this artifact and it deals damage to you equal to the number of pin counters on it.\n{X}{X}, {T}: This artifact deals damage equal to the number of pin counters on it to any target. X is the number of pin counters on this artifact.","keywords":[]}"#;

/// Builds a two-player game whose opening hand is exactly `hand`, with enough
/// library cards left for several turns of draws.
fn depletion_engine(hand: &[&str]) -> MagicEngine {
    const LIBRARY: usize = 8;
    let pack = CardPack::from_json_lines(CARDS).expect("depletion land card pack");
    let land = pack.id_for_oracle(DEPLETION_LAND).expect("depletion land");
    // Deck vectors run bottom to top, so the opening hand is drawn from the end.
    let mut deck = vec![land; LIBRARY];
    deck.extend(
        hand.iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("test card")),
    );
    MagicEngine::new_with_opening_hands(
        MatchId(*b"depletion-land!!"),
        [8; 32],
        pack,
        [
            (PlayerId(1), deck),
            (PlayerId(2), vec![land; hand.len() + LIBRARY]),
        ],
        hand.len(),
    )
    .expect("engine")
}

fn voodoo_engine() -> MagicEngine {
    let pack = CardPack::from_json_lines(VOODOO_CARDS).expect("Voodoo Doll card pack");
    let doll = pack.id_for_oracle(VOODOO_DOLL).expect("Voodoo Doll");
    MagicEngine::new_with_opening_hands(
        MatchId(*b"voodoo-doll-test"),
        [9; 32],
        pack,
        [
            (PlayerId(1), vec![doll, doll, doll, doll]),
            (PlayerId(2), vec![doll, doll, doll, doll]),
        ],
        1,
    )
    .expect("engine")
}

fn depletion_counters(engine: &MagicEngine, object: ObjectId) -> i64 {
    engine
        .state
        .objects()
        .get(object)
        .expect("permanent")
        .counters
        .get(&crate::game::DEPLETION_COUNTER)
        .map_or(0, |count| count.get())
}

fn is_tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    let ObjectRole::Permanent(permanent) =
        &engine.state.objects().get(object).expect("object").role
    else {
        panic!("land permanent")
    };
    permanent.tapped
}

fn colored_mana(engine: &MagicEngine, player: PlayerId, kind: ManaKind) -> i64 {
    engine
        .player(player)
        .expect("player")
        .mana
        .iter()
        .filter(|unit| unit.kind == kind)
        .map(|unit| unit.amount.get())
        .sum()
}

fn advance_to_next_turn_with_triggers(engine: &mut MagicEngine, command_id: &mut u64) {
    let target = engine.active_flow().turn.ordinal + 1;
    let at_main = |engine: &MagicEngine| {
        let turn = &engine.active_flow().turn;
        turn.phase == crate::state::PhaseKind::PrecombatMain && turn.step.is_none()
    };
    while engine.active_flow().turn.ordinal < target || !at_main(engine) {
        let active = engine.active_player().expect("active player");
        match engine.active_flow().priority {
            PriorityState::Window { holder, .. } => {
                pass(engine, holder, command_id);
            }
            PriorityState::TriggerPlacement { .. } => {
                let pending = engine
                    .pending_trigger_order_decision()
                    .expect("trigger order decision");
                let command = pending
                    .choose(pending.candidates.clone())
                    .expect("trigger order");
                submit(engine, pending.player, command_id, command);
            }
            PriorityState::Unavailable => match engine.active_flow().turn.step {
                Some(StepKind::DeclareAttackers) => submit(
                    engine,
                    active,
                    command_id,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: engine.next_player(active),
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => submit(
                    engine,
                    engine.next_player(active),
                    command_id,
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected unavailable priority at {step:?}"),
            },
        }
    }
}

#[test]
fn depletion_land_mana_counter_blocks_untap_until_upkeep_removal() {
    let mut engine = depletion_engine(&[DEPLETION_LAND]);
    let player = PlayerId(1);
    let opponent = PlayerId(2);
    let mut command = 1;

    let source = object_in(&engine, Some(player), ZoneKind::Hand, DEPLETION_LAND);
    submit(
        &mut engine,
        player,
        &mut command,
        MagicCommand::PlayLand { object: source },
    );
    let source = object_in(&engine, None, ZoneKind::Battlefield, DEPLETION_LAND);
    let activation = engine
        .available_mana_abilities(player)
        .into_iter()
        .find(|activation| activation.source == source)
        .expect("depletion mana ability");
    assert_eq!(activation.mana_kind, Some(ManaKind::Black.into()));
    submit(
        &mut engine,
        player,
        &mut command,
        MagicCommand::ActivateManaAbility { activation },
    );

    assert!(is_tapped(&engine, source));
    assert_eq!(depletion_counters(&engine, source), 1);
    assert_eq!(colored_mana(&engine, player, ManaKind::Black), 1);

    advance_to_next_turn_with_triggers(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(opponent));
    advance_to_next_turn_with_triggers(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(player));

    assert!(
        is_tapped(&engine, source),
        "the depletion counter prevented untapping"
    );
    assert_eq!(
        depletion_counters(&engine, source),
        0,
        "the upkeep trigger removed the depletion counter"
    );

    // Without a counter the land untaps again on its controller's next turn and
    // takes a fresh counter from the ability's other mana mode.
    advance_to_next_turn_with_triggers(&mut engine, &mut command);
    advance_to_next_turn_with_triggers(&mut engine, &mut command);
    assert_eq!(engine.active_player(), Some(player));
    assert!(!is_tapped(&engine, source), "the untap restriction expired");

    let red = engine
        .available_mana_abilities(player)
        .into_iter()
        .find(|activation| {
            activation.source == source && activation.mana_kind == Some(ManaKind::Red.into())
        })
        .expect("red depletion mana ability");
    submit(
        &mut engine,
        player,
        &mut command,
        MagicCommand::ActivateManaAbility { activation: red },
    );
    assert!(is_tapped(&engine, source));
    assert_eq!(depletion_counters(&engine, source), 1);
    assert_eq!(colored_mana(&engine, player, ManaKind::Red), 1);

    assert_voodoo_doll_upkeep_adds_a_pin_counter();
    assert_voodoo_doll_spends_its_pin_counter_value_to_damage_any_target();
}

fn assert_voodoo_doll_upkeep_adds_a_pin_counter() {
    let mut engine = voodoo_engine();
    let player = PlayerId(1);
    let mut command = 1;
    let game = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(game)
        .expect("root game")
        .players
        .get_mut(&player)
        .expect("player")
        .unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());

    let source = object_in(&engine, Some(player), ZoneKind::Hand, VOODOO_DOLL);
    submit(
        &mut engine,
        player,
        &mut command,
        MagicCommand::CastSpell { object: source },
    );
    pass(&mut engine, player, &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let source = object_in(&engine, None, ZoneKind::Battlefield, VOODOO_DOLL);
    let crate::state::ObjectRole::Permanent(permanent) = &mut engine
        .state
        .objects_mut()
        .get_mut(source)
        .expect("Voodoo Doll")
        .role
    else {
        panic!("Voodoo Doll permanent")
    };
    permanent.tapped = true;

    advance_to_next_turn_with_triggers(&mut engine, &mut command);
    advance_to_next_turn_with_triggers(&mut engine, &mut command);

    assert_eq!(engine.active_player(), Some(player));
    assert_eq!(
        engine
            .state
            .objects()
            .get(source)
            .expect("Voodoo Doll")
            .counters
            .get(&crate::game::PIN_COUNTER)
            .map_or(0, |count| count.get()),
        1,
        "Voodoo Doll's controller upkeep adds a pin counter"
    );
}

fn assert_voodoo_doll_spends_its_pin_counter_value_to_damage_any_target() {
    let mut engine = voodoo_engine();
    let player = PlayerId(1);
    let opponent = PlayerId(2);
    let mut command = 1;
    let game = engine.state.root_game;
    engine
        .state
        .instances
        .get_mut(game)
        .expect("root game")
        .players
        .get_mut(&player)
        .expect("player")
        .unlimited_mana = true;
    engine.initial_state = crate::game::share_state(engine.state.clone());

    let source = object_in(&engine, Some(player), ZoneKind::Hand, VOODOO_DOLL);
    submit(
        &mut engine,
        player,
        &mut command,
        MagicCommand::CastSpell { object: source },
    );
    pass(&mut engine, player, &mut command);
    pass(&mut engine, opponent, &mut command);
    let source = object_in(&engine, None, ZoneKind::Battlefield, VOODOO_DOLL);
    engine
        .state
        .objects_mut()
        .get_mut(source)
        .expect("Voodoo Doll")
        .counters
        .insert(crate::game::PIN_COUNTER, 1_i64.into());

    let outcome = engine.submit(
        meta(&engine, player, command),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 2,
            },
        },
    );
    let MagicOutcome::SuspendedVariables(variable) = outcome else {
        panic!("Voodoo Doll pin-value choice: {outcome:?}")
    };
    let outcome = engine.submit(
        meta(&engine, player, command),
        variable
            .choose(crate::state::VariableId(0), 1_i64.into())
            .expect("pin-value choice"),
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("Voodoo Doll target choice: {outcome:?}")
    };
    let outcome = engine.submit(
        meta(&engine, player, command),
        targets
            .choose_single(Target::Player(opponent))
            .expect("any target"),
    );
    committed(&outcome);
    command += 1;

    pass(&mut engine, player, &mut command);
    pass(&mut engine, opponent, &mut command);
    assert_eq!(engine.player(opponent).expect("opponent").life.get(), 19);
}

#[test]
fn depletion_land_tapped_for_payment_takes_its_counter() {
    let mut engine = depletion_engine(&[DEPLETION_LAND, BLACK_PROOF]);
    let player = PlayerId(1);
    let mut command = 1;

    let source = object_in(&engine, Some(player), ZoneKind::Hand, DEPLETION_LAND);
    submit(
        &mut engine,
        player,
        &mut command,
        MagicCommand::PlayLand { object: source },
    );
    let source = object_in(&engine, None, ZoneKind::Battlefield, DEPLETION_LAND);
    let spell = object_in(&engine, Some(player), ZoneKind::Hand, BLACK_PROOF);
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, player, command),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("payment decision")
    };
    committed(&engine.submit(
        meta(&engine, player, command),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::auto_pay(),
        },
    ));

    assert!(is_tapped(&engine, source));
    assert_eq!(
        depletion_counters(&engine, source),
        1,
        "paying a cost with the land still resolves its counter rider"
    );
    assert_eq!(engine.stack_objects().len(), 1);
}

use super::snow_mana::{A, B, Witness};
use super::*;

fn activate(source: ObjectId, ordinal: u32) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: crate::AbilityActivation {
            source,
            ability_ordinal: ordinal,
        },
    }
}
fn stats(w: &Witness, object: ObjectId) -> (i64, i64) {
    let current = w.engine.current_characteristics(object).unwrap();
    (
        current.power.unwrap().get(),
        current.toughness.unwrap().get(),
    )
}
fn tapped(w: &Witness, object: ObjectId) -> bool {
    let ObjectRole::Permanent(value) = &w.engine.state.objects().get(object).unwrap().role else {
        panic!()
    };
    value.tapped
}
fn target(w: &mut Witness, command: MagicCommand, object: ObjectId) {
    let outcome = w.act(A, command);
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("target decision: {outcome:?}")
    };
    committed(&w.answer(A, choice.choose_single(Target::Object(object)).unwrap()));
}

#[test]
fn centaur_archer_checks_flying_and_tap_cost() {
    for revalidate in [false, true] {
        let mut w = Witness::new();
        let archer = w.permanent("Centaur Archer");
        let flyer = w.permanent("Flyer");
        let ground = w.permanent("Ground Creature");
        let MagicOutcome::Suspended(choice) = w.act(A, activate(archer, 0)) else {
            panic!("flying targets")
        };
        assert!(choice.choose_single(Target::Object(ground)).is_none());
        assert!(choice.choose_single(Target::Player(B)).is_none());
        committed(&w.answer(A, choice.choose_single(Target::Object(flyer)).unwrap()));
        assert!(tapped(&w, archer));
        assert!(matches!(
            w.act(A, activate(archer, 0)),
            MagicOutcome::Rejected(_)
        ));
        if revalidate {
            let bounce = w.object("Return Creature", ZoneKind::Hand);
            target(&mut w, MagicCommand::CastSpell { object: bounce }, flyer);
            w.resolve();
        }
        w.resolve();
        if revalidate {
            assert!(w.engine.state.objects().get(flyer).is_none());
            assert_ne!(w.object("Flyer", ZoneKind::Hand), flyer);
            assert!(w.engine.stack_objects().is_empty());
        } else {
            let ObjectRole::Permanent(value) = &w.engine.state.objects().get(flyer).unwrap().role
            else {
                panic!()
            };
            assert_eq!(value.damage.marked.get(), 1);
        }
        w.replay();
    }
    let mut w = Witness::new();
    let archer = w.permanent("Centaur Archer");
    w.permanent("Flyer");
    let ObjectRole::Permanent(before) = w.engine.state.objects().get(archer).unwrap().role.clone()
    else {
        panic!()
    };
    let mut after = before.clone();
    after.controlled_since = w.engine.state.next_timestamp;
    committed(&w.engine.commit(
        meta(&w.engine, A, w.command),
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::PermanentChanged {
            object: archer,
            before,
            after,
            tapped_by: None,
        }],
    ));
    w.command += 1;
    assert!(matches!(
        w.act(A, activate(archer, 0)),
        MagicOutcome::Rejected(_)
    ));
    assert!(!tapped(&w, archer));
    w.replay();
}

/// Pays an activation's mana cost from the sources already on the battlefield.
fn activate_paid(w: &mut Witness, source: ObjectId, ordinal: u32) -> MagicOutcome {
    let outcome = w.act(A, activate(source, ordinal));
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        return outcome;
    };
    w.answer(
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    )
}

fn subtypes(w: &Witness, object: ObjectId) -> Vec<String> {
    let current = w.engine.current_characteristics(object).unwrap();
    current
        .type_line
        .subtypes
        .iter()
        .map(|id| {
            w.engine
                .pack
                .catalog()
                .registries
                .subtypes
                .get(*id)
                .unwrap()
                .external_id
                .clone()
        })
        .collect()
}

/// Proves the exact power and toughness target admits only a 1/1 creature, and
/// that the pump it applies expires with the turn.
#[test]
fn meek_aegis_pumps_only_exact_one_ones() {
    let mut w = Witness::new();
    let aegis = w.permanent("Meek Aegis");
    let maker = w.permanent("Token Maker");
    let ordinary = w.permanent("Ground Creature");
    let well = w.permanent("Ordinary Well");
    let before = w
        .engine
        .objects_in(w.engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    committed(&w.act(A, activate(maker, 0)));
    w.resolve();
    let token = *w
        .engine
        .objects_in(w.engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|object| !before.contains(object))
        .expect("created token");
    assert_eq!(stats(&w, token), (1, 1));
    w.mana(well);
    let MagicOutcome::Suspended(choice) = w.act(A, activate(aegis, 0)) else {
        panic!("exact power and toughness targets")
    };
    assert!(choice.choose_single(Target::Object(ordinary)).is_none());
    assert!(choice.choose_single(Target::Player(B)).is_none());
    committed(&w.answer_paid(A, choice.choose_single(Target::Object(token)).unwrap()));
    w.resolve();
    assert!(tapped(&w, aegis));
    assert_eq!(stats(&w, token), (2, 3));
    assert_eq!(stats(&w, ordinary), (2, 4));
    w.stock_libraries();
    w.finish_turn();
    assert_eq!(stats(&w, token), (1, 1));
    w.replay();
}

/// Proves an activation notes the kind of mana it spent, keeps that note while
/// its charge counter waits across turns, and refuses to note a second kind
/// until the counter leaves.
#[test]
fn noting_amulet_holds_its_noted_kind() {
    let mut w = Witness::new();
    let amulet = w.permanent("Noting Amulet");
    let well = w.permanent("Ordinary Well");
    let forest = w.permanent("Forest");
    w.mana(well);
    committed(&activate_paid(&mut w, amulet, 0));
    w.resolve();
    assert!(tapped(&w, amulet));
    assert_eq!(charge_counters(&w, amulet), 1);
    assert!(w.engine.player(A).unwrap().mana.is_empty());
    w.stock_libraries();
    w.finish_turn();
    w.finish_turn();
    assert!(!tapped(&w, amulet));
    // A charge counter still on the artifact forbids noting another kind.
    assert!(matches!(
        w.act(A, activate(amulet, 0)),
        MagicOutcome::Rejected(_)
    ));
    committed(&w.act(
        A,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: amulet,
                ability_ordinal: 1,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
    let pool = &w.engine.player(A).unwrap().mana;
    assert_eq!(pool.len(), 1);
    assert_eq!(pool[0].kind, ManaKind::Black);
    assert_eq!(charge_counters(&w, amulet), 0);
    // Spending the counter reopens the noting activation, and the kind it
    // notes replaces the one the artifact held.
    w.stock_libraries();
    w.finish_turn();
    w.finish_turn();
    assert!(w.engine.player(A).unwrap().mana.is_empty());
    w.mana(forest);
    committed(&activate_paid(&mut w, amulet, 0));
    w.resolve();
    assert_eq!(charge_counters(&w, amulet), 1);
    w.stock_libraries();
    w.finish_turn();
    w.finish_turn();
    committed(&w.act(
        A,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: amulet,
                ability_ordinal: 1,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
    let pool = &w.engine.player(A).unwrap().mana;
    assert_eq!(pool.len(), 1);
    assert_eq!(pool[0].kind, ManaKind::Green);
    assert_eq!(charge_counters(&w, amulet), 0);
    w.replay();
}

/// Auto-payment must stage every activation cost of the mana source, including
/// a counter removed from the exact source incarnation.
#[test]
fn noting_amulet_auto_payment_removes_its_charge_counter() {
    let mut w = Witness::new();
    let amulet = w.permanent("Noting Amulet");
    let recipient = w.permanent("Second Noting Amulet");
    let well = w.permanent("Ordinary Well");

    w.mana(well);
    committed(&activate_paid(&mut w, amulet, 0));
    w.resolve();
    assert_eq!(charge_counters(&w, amulet), 1);

    w.stock_libraries();
    w.finish_turn();
    w.finish_turn();
    committed(&activate_paid(&mut w, recipient, 0));

    assert!(tapped(&w, amulet));
    assert_eq!(charge_counters(&w, amulet), 0);
    assert!(w.engine.player(A).unwrap().mana.is_empty());
    w.resolve();
    assert_eq!(charge_counters(&w, recipient), 1);
    w.replay();
}

/// The counterpart of the auto-payment above: a source whose own activation
/// cost cannot be paid is not available mana. An amulet holding no charge
/// counter can neither be activated for mana nor reached for by a payment,
/// and neither attempt may tap it or leave mana behind.
#[test]
fn noting_amulet_without_a_charge_counter_produces_no_mana() {
    let mut w = Witness::new();
    let amulet = w.permanent("Noting Amulet");
    let recipient = w.permanent("Second Noting Amulet");

    assert!(matches!(
        w.act(
            A,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: amulet,
                    ability_ordinal: 1,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        ),
        MagicOutcome::Rejected(_)
    ));
    assert!(!tapped(&w, amulet));
    assert_eq!(charge_counters(&w, amulet), 0);
    assert!(w.engine.player(A).unwrap().mana.is_empty());

    // The {1} of the other amulet stays unpayable, so its activation never
    // commits and never taps the empty amulet on the way.
    assert!(!matches!(
        activate_paid(&mut w, recipient, 0),
        MagicOutcome::Committed(_)
    ));
    assert!(!tapped(&w, amulet));
    assert!(!tapped(&w, recipient));
    assert_eq!(charge_counters(&w, amulet), 0);
    assert_eq!(charge_counters(&w, recipient), 0);
    assert!(w.engine.player(A).unwrap().mana.is_empty());
    w.replay();
}

fn charge_counters(w: &Witness, object: ObjectId) -> i64 {
    w.engine
        .state
        .objects()
        .get(object)
        .unwrap()
        .counters
        .get(&crate::CHARGE_COUNTER)
        .map_or(0, |count| count.get())
}

fn noted_mana_tag(w: &Witness, object: ObjectId) -> Option<i64> {
    w.engine
        .state
        .objects()
        .get(object)?
        .designations
        .iter()
        .find_map(|designation| {
            (designation.kind == crate::state::CHOSEN_INTEGER_DESIGNATION && designation.slot == 0)
                .then_some(&designation.value)
        })
        .and_then(|value| match value {
            crate::state::TypedValue::Integer(value) => Some(value.get()),
            _ => None,
        })
}

fn leave_and_reenter(w: &mut Witness, object: ObjectId) -> ObjectId {
    let hand = w.move_object(object, ZoneKind::Hand, ObjectRole::ZoneCard);
    let timestamp = w.engine.state.next_timestamp;
    w.move_object(
        hand,
        ZoneKind::Battlefield,
        ObjectRole::Permanent(crate::state::PermanentState {
            base_controller: A,
            controlled_since: Timestamp(0),
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: crate::state::DamageState {
                marked: 0.into(),
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
    )
}

#[test]
fn noted_mana_is_independent_and_does_not_follow_reentry() {
    let mut w = Witness::new();
    let black_amulet = w.permanent("Noting Amulet");
    let green_amulet = w.permanent("Second Noting Amulet");
    let black = w.permanent("Ordinary Well");
    let green = w.permanent("Forest");

    w.mana(black);
    committed(&activate_paid(&mut w, black_amulet, 0));
    w.resolve();
    w.mana(green);
    committed(&activate_paid(&mut w, green_amulet, 0));
    w.resolve();
    assert_eq!(noted_mana_tag(&w, black_amulet), Some(2));
    assert_eq!(noted_mana_tag(&w, green_amulet), Some(4));

    w.stock_libraries();
    w.finish_turn();
    w.finish_turn();
    for amulet in [black_amulet, green_amulet] {
        committed(&w.act(
            A,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: amulet,
                    ability_ordinal: 1,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        ));
    }
    let kinds = w
        .engine
        .player(A)
        .unwrap()
        .mana
        .iter()
        .map(|unit| unit.kind)
        .collect::<Vec<_>>();
    assert_eq!(kinds, [ManaKind::Black, ManaKind::Green]);

    let returned = leave_and_reenter(&mut w, black_amulet);
    assert_ne!(returned, black_amulet);
    assert!(w.engine.state.objects().get(black_amulet).is_none());
    assert_eq!(noted_mana_tag(&w, returned), None);
    assert_eq!(charge_counters(&w, returned), 0);
    assert!(matches!(
        w.act(
            A,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: returned,
                    ability_ordinal: 1,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        ),
        MagicOutcome::Rejected(_)
    ));
    w.replay();
}

/// Proves a controller-untap land type ends at the untap step of the land's
/// controller rather than the activating player's.
#[test]
fn controller_untap_land_type_follows_the_land() {
    for opponent_land in [false, true] {
        let mut w = Witness::new();
        let farmer = w.permanent("Swamp Farmer");
        let land = w.permanent("Forest");
        if opponent_land {
            let ObjectRole::Permanent(before) =
                w.engine.state.objects().get(land).unwrap().role.clone()
            else {
                panic!()
            };
            let mut after = before.clone();
            after.base_controller = B;
            committed(&w.engine.commit(
                meta(&w.engine, A, w.command),
                RulesSource::Rule(RuleTag(997)),
                vec![MagicEventKind::PermanentChanged {
                    object: land,
                    before,
                    after,
                    tapped_by: None,
                }],
            ));
            w.command += 1;
        }
        target(&mut w, activate(farmer, 0), land);
        w.resolve();
        assert!(tapped(&w, farmer));
        assert_eq!(subtypes(&w, land), ["Swamp"]);
        w.stock_libraries();
        w.finish_turn();
        // B untaps first. The land keeps its type only while its own
        // controller has not reached an untap step.
        assert_eq!(
            subtypes(&w, land),
            if opponent_land { ["Forest"] } else { ["Swamp"] }
        );
        w.finish_turn();
        assert_eq!(subtypes(&w, land), ["Forest"]);
        w.replay();
    }
}

#[test]
fn controller_untap_effects_are_concurrent_and_exact_incarnation() {
    let mut w = Witness::new();
    let first_farmer = w.permanent("Swamp Farmer");
    let second_farmer = w.permanent("Second Swamp Farmer");
    let forest = w.permanent("Forest");
    let mountain = w.permanent("Mountain");

    target(&mut w, activate(first_farmer, 0), forest);
    w.resolve();
    target(&mut w, activate(second_farmer, 0), mountain);
    w.resolve();
    assert_eq!(subtypes(&w, forest), ["Swamp"]);
    assert_eq!(subtypes(&w, mountain), ["Swamp"]);

    let returned_forest = leave_and_reenter(&mut w, forest);
    assert_ne!(returned_forest, forest);
    assert_eq!(subtypes(&w, returned_forest), ["Forest"]);
    assert_eq!(subtypes(&w, mountain), ["Swamp"]);

    w.stock_libraries();
    w.finish_turn();
    assert_eq!(subtypes(&w, mountain), ["Swamp"]);
    w.finish_turn();
    assert_eq!(subtypes(&w, mountain), ["Mountain"]);
    assert_eq!(subtypes(&w, returned_forest), ["Forest"]);
    w.replay();
}

#[test]
fn folk_covers_cost_repetition_and_pump_expiry() {
    let mut w = Witness::new();
    let folk = w.permanent("Folk of the Pines");
    let other = w.permanent("Ground Creature");
    let forest = w.permanent("Forest");
    let snow_forest = w.permanent("Snow-Covered Forest");
    let swamp = w.permanent("Swamp");
    let snow_swamp = w.permanent("Snow-Covered Swamp");
    for expected in [3, 4] {
        let outcome = w.act(A, activate(folk, 0));
        let outcome = if let MagicOutcome::SuspendedPayment(payment) = outcome {
            w.answer(
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            )
        } else {
            outcome
        };
        committed(&outcome);
        w.resolve();
        assert_eq!(stats(&w, folk), (expected, 5));
        assert_eq!(stats(&w, other), (2, 4));
    }
    for land in [forest, snow_forest, swamp, snow_swamp] {
        assert!(tapped(&w, land));
    }
    assert!(w.engine.player(A).unwrap().mana.is_empty());
    assert!(!matches!(
        w.act(A, activate(folk, 0)),
        MagicOutcome::Committed(_)
    ));
    if let Some(payment) = w.engine.pending_payment() {
        assert!(matches!(
            w.answer(
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::Cancel
                }
            ),
            MagicOutcome::DecisionAborted
        ));
    }
    w.stock_libraries();
    w.finish_turn();
    assert_eq!(stats(&w, folk), (2, 5));
    w.replay();
}

#[test]
fn minion_covers_upkeep_payment_damage_and_pump_expiry() {
    for (available, pay) in [(true, true), (true, false), (false, false)] {
        let mut w = Witness::new();
        let minion = w.permanent("Minion of Tevesh Szat");
        let target_creature = w.permanent("Ground Creature");
        if available {
            w.permanent("Swamp");
            w.permanent("Snow-Covered Swamp");
        }
        target(&mut w, activate(minion, 1), target_creature);
        w.resolve();
        assert!(tapped(&w, minion));
        assert_eq!(stats(&w, target_creature), (5, 2));
        assert_eq!(stats(&w, minion), (4, 4));
        w.stock_libraries();
        w.finish_turn();
        assert_eq!(stats(&w, target_creature), (2, 4));
        assert!(
            w.engine.stack_objects().is_empty(),
            "opponent upkeep does not trigger"
        );
        assert_eq!(w.engine.player(A).unwrap().life.get(), 20);
        w.finish_turn();
        assert_eq!(w.engine.stack_objects().len(), 1);
        committed(&w.act(A, MagicCommand::PassPriority));
        let outcome = w.act(B, MagicCommand::PassPriority);
        if let MagicOutcome::SuspendedPayment(payment) = outcome {
            committed(&w.answer(
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: if pay {
                        ManaPaymentChoice::auto_pay()
                    } else {
                        ManaPaymentChoice::Cancel
                    },
                },
            ));
        } else {
            committed(&outcome);
            assert!(!available);
        }
        assert_eq!(
            w.engine.player(A).unwrap().life.get(),
            if pay { 20 } else { 18 }
        );
        assert_eq!(w.engine.player(B).unwrap().life.get(), 20);
        assert!(w.engine.stack_objects().is_empty());
        w.replay();
    }
}

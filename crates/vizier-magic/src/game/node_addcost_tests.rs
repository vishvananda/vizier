//! Mandatory additional costs are paid as the spell is cast (rule 601.2h).
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "00000000-0000-4000-8000-00000000ad01";
const CREATURE: &str = "00000000-0000-4000-8000-00000000ad02";
const ARTIFACT: &str = "00000000-0000-4000-8000-00000000ad03";

fn game(cost: &str) -> (MagicEngine, Driver) {
    let (name, draw) = if cost == "discard two cards" {
        ("Cathartic Reunion", "three")
    } else {
        ("Village Rites", "two")
    };
    let spell = serde_json::json!({"oracle_id":SPELL,"name":name,"layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":format!("As an additional cost to cast this spell, {cost}.\nDraw {draw} cards.")}).to_string();
    let creature = serde_json::json!({"oracle_id":CREATURE,"name":"Cost Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}).to_string();
    let artifact = serde_json::json!({"oracle_id":ARTIFACT,"name":"Cost Artifact","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: You gain 1 life."}).to_string();
    let pack = node_fixture_pack(&format!("{spell}\n{creature}\n{artifact}"));
    let cards = [
        (SPELL, A, ZoneKind::Hand),
        (CREATURE, A, ZoneKind::Hand),
        (ARTIFACT, A, ZoneKind::Hand),
        (CREATURE, A, ZoneKind::Battlefield),
        (CREATURE, B, ZoneKind::Battlefield),
        (ARTIFACT, A, ZoneKind::Battlefield),
        (CREATURE, A, ZoneKind::Library),
        (CREATURE, A, ZoneKind::Library),
        (CREATURE, A, ZoneKind::Library),
    ]
    .into_iter()
    .map(|(oracle, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    (engine, Driver::new())
}

#[test]
fn discard_two_distinct_cards_before_the_spell_resolves() {
    let (mut engine, mut driver) = game("discard two cards");
    let spell = object_in(&engine, Some(A), ZoneKind::Hand, SPELL);
    let first = object_in(&engine, Some(A), ZoneKind::Hand, CREATURE);
    let second = object_in(&engine, Some(A), ZoneKind::Hand, ARTIFACT);
    let outcome = driver.submit(
        &mut engine,
        A,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(payment.sacrifices.contains(&first));
    assert!(payment.sacrifices.contains(&second));
    assert!(!payment.sacrifices.contains(&spell));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    for sacrifices in [vec![first], vec![first, first], vec![first, spell]] {
        let bad = driver.submit(
            &mut engine,
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay { sacrifices },
            },
            String::new(),
        );
        assert!(matches!(bad, MagicOutcome::Rejected(_)), "{bad:?}");
    }
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![first, second],
            },
        },
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(A)))
            .len(),
        2
    );
    let stack = engine.stack_objects()[0];
    let crate::state::ObjectRole::Spell(spell_state) =
        &engine.state.objects().get(stack).unwrap().role
    else {
        panic!("spell")
    };
    let selected = spell_state.choices.ordered_objects.clone();
    let [
        crate::state::ObjectReference::LastKnown(first_snapshot),
        crate::state::ObjectReference::LastKnown(second_snapshot),
    ] = selected.as_slice()
    else {
        panic!("paid captures: {selected:?}")
    };
    for id in [*first_snapshot, *second_snapshot] {
        assert!(engine.public_discard_cost_snapshot(id));
    }
    for duplicate in [false, true] {
        let mut forged = engine.clone();
        let crate::state::ObjectRole::Spell(spell_state) =
            &mut forged.state.objects_mut().get_mut(stack).unwrap().role
        else {
            panic!("spell")
        };
        if duplicate {
            spell_state.choices.ordered_objects[1] = spell_state.choices.ordered_objects[0].clone();
        } else {
            spell_state.choices.ordered_objects.pop();
        }
        assert!(!forged.public_discard_cost_snapshot(*first_snapshot));
    }
    let mut foreign = engine.clone();
    std::sync::Arc::make_mut(&mut foreign.state.last_known)
        .edit(*second_snapshot, |snapshot| snapshot.effective_owner = B);
    assert!(!foreign.public_discard_cost_snapshot(*first_snapshot));
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(A)))
            .len(),
        3
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(A)))
            .len(),
        3
    );
    for id in [*first_snapshot, *second_snapshot] {
        assert!(engine.public_discard_cost_snapshot(id));
    }
    assert_recipient_roots(&engine);
}

#[test]
fn sacrifice_only_a_controlled_creature_before_the_spell_resolves() {
    let (mut engine, mut driver) = game("sacrifice a creature");
    let spell = object_in(&engine, Some(A), ZoneKind::Hand, SPELL);
    let creature = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            engine.controller(*object) == Some(A)
                && engine.card_definition(*object) == engine.card_pack().id_for_oracle(CREATURE)
        })
        .unwrap();
    let foreign = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.controller(*object) == Some(B))
        .unwrap();
    let artifact = object_in(&engine, None, ZoneKind::Battlefield, ARTIFACT);
    let outcome = driver.submit(
        &mut engine,
        A,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}")
    };
    assert!(payment.sacrifices.contains(&creature));
    assert!(!payment.sacrifices.contains(&foreign));
    assert!(!payment.sacrifices.contains(&artifact));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    for invalid in [foreign, artifact] {
        let bad = driver.submit(
            &mut engine,
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay {
                    sacrifices: vec![invalid],
                },
            },
            String::new(),
        );
        assert!(matches!(bad, MagicOutcome::Rejected(_)), "{bad:?}");
    }
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![creature],
            },
        },
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(A)))
            .len(),
        1
    );
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(A)))
            .len(),
        4
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(A)))
            .len(),
        2
    );
    assert_recipient_roots(&engine);
}

#[test]
fn typed_sacrifice_offers_only_matching_controlled_permanents() {
    const LAND: &str = "00000000-0000-4000-8000-00000000ad04";
    const GOBLIN: &str = "00000000-0000-4000-8000-00000000ad05";
    let land = serde_json::json!({"oracle_id":LAND,"name":"Cost Land","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {C}."}).to_string();
    let goblin = serde_json::json!({"oracle_id":GOBLIN,"name":"Cost Goblin","layout":"normal","mana_cost":"{0}","type_line":"Creature — Goblin","power":"1","toughness":"1","oracle_text":""}).to_string();
    let bear = serde_json::json!({"oracle_id":CREATURE,"name":"Cost Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}).to_string();
    let artifact = serde_json::json!({"oracle_id":ARTIFACT,"name":"Cost Artifact","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{0}: You gain 1 life."}).to_string();
    for (cost, valid, chosen) in [
        (
            "sacrifice a permanent",
            vec![LAND, ARTIFACT, GOBLIN, CREATURE],
            LAND,
        ),
        ("sacrifice a land", vec![LAND], LAND),
        ("sacrifice an artifact", vec![ARTIFACT], ARTIFACT),
        (
            "sacrifice an artifact or creature",
            vec![ARTIFACT, GOBLIN, CREATURE],
            ARTIFACT,
        ),
        (
            "sacrifice an artifact or creature",
            vec![ARTIFACT, GOBLIN, CREATURE],
            CREATURE,
        ),
        ("sacrifice a Goblin", vec![GOBLIN], GOBLIN),
    ] {
        let spell = serde_json::json!({"oracle_id":SPELL,"name":"Typed Cost Witness","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":format!("As an additional cost to cast this spell, {cost}.\nDraw two cards.")}).to_string();
        let pack = node_fixture_pack(&format!("{spell}\n{land}\n{goblin}\n{bear}\n{artifact}"));
        let cards = [
            (SPELL, A, ZoneKind::Hand),
            (LAND, A, ZoneKind::Battlefield),
            (GOBLIN, A, ZoneKind::Battlefield),
            (CREATURE, A, ZoneKind::Battlefield),
            (ARTIFACT, A, ZoneKind::Battlefield),
            (GOBLIN, B, ZoneKind::Battlefield),
            (CREATURE, A, ZoneKind::Library),
            (CREATURE, A, ZoneKind::Library),
        ]
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([92; 16]),
            [92; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let controlled = |engine: &MagicEngine, oracle: &str| {
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .find(|object| {
                    engine.controller(*object) == Some(A)
                        && engine.card_definition(*object)
                            == engine.card_pack().id_for_oracle(oracle)
                })
                .unwrap()
        };
        let foreign = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|object| engine.controller(*object) == Some(B))
            .unwrap();
        let expected: std::collections::BTreeSet<_> = valid
            .iter()
            .map(|oracle| controlled(&engine, oracle))
            .collect();
        let chosen = controlled(&engine, chosen);
        let spell = object_in(&engine, Some(A), ZoneKind::Hand, SPELL);
        let mut driver = Driver::new();
        let outcome = driver.submit(
            &mut engine,
            A,
            MagicCommand::CastSpell { object: spell },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("{cost}: {outcome:?}")
        };
        assert_eq!(
            payment
                .sacrifices
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>(),
            expected,
            "{cost}"
        );
        assert!(!payment.sacrifices.contains(&foreign));
        let illegal = driver.submit(
            &mut engine,
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay {
                    sacrifices: vec![foreign],
                },
            },
            String::new(),
        );
        assert!(
            matches!(illegal, MagicOutcome::Rejected(_)),
            "{cost}: {illegal:?}"
        );
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay {
                    sacrifices: vec![chosen],
                },
            },
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(A)))
                .len(),
            1
        );
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(A)))
                .len(),
            2
        );
        assert_recipient_roots(&engine);
    }
}

#[test]
fn soul_exchange_puts_the_counter_after_the_creature_enters() {
    use crate::Target;
    use crate::state::MagicEventKind;

    const EXCHANGE: &str = "366ea3b4-5e7e-4693-9f4b-1e549972609e";
    const THRULL: &str = "00000000-0000-4000-8000-00000000ad11";
    const RETURNED: &str = "00000000-0000-4000-8000-00000000ad12";
    const SWAMP: &str = "00000000-0000-4000-8000-00000000ad13";
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Soul Exchange","layout":"normal","mana_cost":"{{B}}{{B}}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, exile a creature you control.\nReturn target creature card from your graveyard to the battlefield. Put a +2/+2 counter on that creature if the exiled creature was a Thrull."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Cost Thrull","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Thrull","power":"1","toughness":"1","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Return Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Human","power":"1","toughness":"1","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Swamp","layout":"normal","type_line":"Basic Land — Swamp","oracle_text":""}}"#
        ),
        EXCHANGE, THRULL, RETURNED, SWAMP
    );
    let pack = node_fixture_pack(&source);
    let cards = [
        (EXCHANGE, A, ZoneKind::Hand),
        (THRULL, A, ZoneKind::Battlefield),
        (RETURNED, A, ZoneKind::Graveyard),
        (SWAMP, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Library),
        (SWAMP, B, ZoneKind::Library),
    ]
    .into_iter()
    .map(|(oracle, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([96; 16]),
        [96; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    for _ in 0..2 {
        let activation = engine.available_mana_abilities(A)[0];
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    let spell = object_in(&engine, Some(A), ZoneKind::Hand, EXCHANGE);
    let thrull = object_in(&engine, None, ZoneKind::Battlefield, THRULL);
    let card = object_in(&engine, Some(A), ZoneKind::Graveyard, RETURNED);
    let outcome = driver.submit(
        &mut engine,
        A,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("{outcome:?}")
    };
    let choose = decision.choose_single(Target::Object(card)).unwrap();
    let outcome = driver.submit(&mut engine, A, choose, String::new());
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}")
    };
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![thrull],
            },
        },
    );
    driver.resolve(&mut engine);
    let returned = object_in(&engine, None, ZoneKind::Battlefield, RETURNED);
    let events: Vec<_> = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .collect();
    let arrival = events
        .iter()
        .position(|event| {
            matches!(&event.kind,
                MagicEventKind::ZoneChanged(batch) if batch.transitions.iter().any(|transition|
                    transition.old_object == card && transition.successors.iter().any(|successor|
                        successor.object.id == returned && successor.object.counters.is_empty()))
            )
        })
        .expect("the creature entered without counters");
    let counter = events
        .iter()
        .position(|event| {
            matches!(&event.kind,
                MagicEventKind::ObjectCounterChanged { object, before, after, .. }
                    if *object == returned && before.get() == 0 && after.get() == 1
            )
        })
        .expect("counter placed on the successor");
    assert!(arrival < counter);
    assert_recipient_roots(&engine);
}

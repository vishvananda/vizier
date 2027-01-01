use super::*;
use crate::game::test_support::object_in;
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::MatchId;

const ZERO: &str = "00000000-0000-4000-8000-000000005950";
const TWO: &str = "00000000-0000-4000-8000-000000005952";
const THREE: &str = "00000000-0000-4000-8000-000000005953";
const WARD: &str = "00000000-0000-4000-8000-000000005954";
const PROBE: &str = "00000000-0000-4000-8000-000000005955";
const INVESTIGATOR: &str = "00000000-0000-4000-8000-000000005956";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000005950","name":"Generic Zero Evidence","layout":"normal","mana_cost":"{X}","type_line":"Artifact Creature","power":"1","toughness":"1","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000005952","name":"Generic Two Evidence","layout":"normal","mana_cost":"{2}","type_line":"Artifact Creature","power":"1","toughness":"1","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000005953","name":"Generic Three Evidence","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature","power":"1","toughness":"1","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000005954","name":"Generic Evidence Ward","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"3","toughness":"5","oracle_text":"Ward—Collect evidence 4.","keywords":["Ward","Collect evidence"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000005955","name":"Generic Evidence Probe","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Generic Evidence Probe deals 1 damage to target creature."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000005956","name":"Generic Evidence Investigator","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"2","oracle_text":"At the beginning of combat on your turn, you may collect evidence 4.\nWhenever you collect evidence, investigate.","keywords":["Collect evidence","Investigate"]}"#,
);

pub(crate) fn threshold_selection_checks_total_zone_duplicates_and_x_zero() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [
            (ZERO, 1, ZoneKind::Graveyard),
            (TWO, 1, ZoneKind::Graveyard),
            (THREE, 1, ZoneKind::Graveyard),
            (THREE, 2, ZoneKind::Graveyard),
            (TWO, 1, ZoneKind::Hand),
        ]
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(owner),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    let engine = MagicEngine::new_puzzle(MatchId([59; 16]), [59; 32], pack, &setup).unwrap();
    let player = PlayerId(1);
    let own = |oracle| object_in(&engine, Some(player), ZoneKind::Graveyard, oracle);
    let (zero, two, three) = (own(ZERO), own(TWO), own(THREE));
    let foreign = object_in(&engine, Some(PlayerId(2)), ZoneKind::Graveyard, THREE);
    let hand = object_in(&engine, Some(player), ZoneKind::Hand, TWO);
    let query = engine.rules_query();
    assert!(valid_selection(query, player, 5, &[two, three]));
    assert!(valid_selection(query, player, 4, &[zero, two, three]));
    assert!(valid_selection(query, player, 3, &[three]));
    for selected in [
        vec![],
        vec![zero],
        vec![two],
        vec![two, two],
        vec![two, foreign],
        vec![three, hand],
    ] {
        assert!(
            !valid_selection(query, player, 4, &selected),
            "{selected:?}"
        );
    }
    let (choices, requests) = prepare(&engine, player, 4, Some(&[two, three])).unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        choices.ordered_objects,
        [ObjectReference::Live(two), ObjectReference::Live(three)]
    );
    assert!(prepare(&engine, player, 4, Some(&[two])).is_err());
    assert_eq!(
        prepare(&engine, player, 4, None).unwrap(),
        (StackChoices::default(), Vec::new())
    );
}

pub(crate) fn collecting_two_cards_triggers_once_for_the_collecting_player_and_replays() {
    use crate::game::test_support::Driver;
    use crate::{MagicCommand, MagicOutcome};
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [
            (INVESTIGATOR, 1, ZoneKind::Battlefield),
            (INVESTIGATOR, 2, ZoneKind::Battlefield),
            (TWO, 1, ZoneKind::Graveyard),
            (THREE, 1, ZoneKind::Graveyard),
        ]
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(owner),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([61; 16]), [61; 32], pack, &setup).unwrap();
    let a = PlayerId(1);
    let two = object_in(&engine, Some(a), ZoneKind::Graveyard, TWO);
    let three = object_in(&engine, Some(a), ZoneKind::Graveyard, THREE);
    let sources = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let mut driver = Driver::new();
    let mut pending = None;
    for _ in 0..12 {
        if let MagicOutcome::SuspendedObjectGroup(choice) = driver.pass_holder(&mut engine) {
            pending = Some(choice);
            break;
        }
    }
    let pending = pending.expect("beginning of combat collect-evidence instruction");
    assert_eq!(pending.player, a);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ChooseObjectGroup {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            objects: vec![two, three],
        },
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let created = battlefield
        .iter()
        .filter(|id| !sources.contains(id))
        .copied()
        .collect::<Vec<_>>();
    assert_eq!(
        created.len(),
        1,
        "one collection, regardless of the number of exiled cards"
    );
    assert_eq!(
        engine
            .rules_query()
            .current_characteristics(created[0])
            .unwrap()
            .controller,
        Some(a)
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        2
    );
    driver.checkpoint(&engine);
}

pub(crate) fn ward_payment_resume_rejects_underpayment_and_replays_a_valid_subset() {
    use crate::game::test_support::Driver;
    use crate::{CommandRejection, MagicCommand, MagicOutcome, Target};
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [
            (WARD, 2, ZoneKind::Battlefield),
            (PROBE, 1, ZoneKind::Hand),
            (TWO, 1, ZoneKind::Graveyard),
            (THREE, 1, ZoneKind::Graveyard),
            (THREE, 2, ZoneKind::Graveyard),
        ]
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(owner),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([60; 16]), [60; 32], pack, &setup).unwrap();
    let a = PlayerId(1);
    let ward = object_in(&engine, None, ZoneKind::Battlefield, WARD);
    let probe = object_in(&engine, Some(a), ZoneKind::Hand, PROBE);
    let two = object_in(&engine, Some(a), ZoneKind::Graveyard, TWO);
    let three = object_in(&engine, Some(a), ZoneKind::Graveyard, THREE);
    let foreign = object_in(&engine, Some(PlayerId(2)), ZoneKind::Graveyard, THREE);
    let mut driver = Driver::new();
    driver.cast_target(&mut engine, a, probe, Target::Object(ward));
    let mut pending = None;
    for _ in 0..8 {
        if let MagicOutcome::SuspendedObjectGroup(choice) = driver.pass_holder(&mut engine) {
            pending = Some(choice);
            break;
        }
    }
    let pending = pending.expect("ward offers its opponent a graveyard subset");
    assert_eq!(pending.player, a);
    assert!(pending.candidates.contains(&two) && pending.candidates.contains(&three));
    assert!(!pending.candidates.contains(&foreign));
    driver.checkpoint(&engine);
    let record = engine.serialization_record();
    let rejected = driver.submit(
        &mut engine,
        a,
        MagicCommand::ChooseObjectGroup {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            objects: vec![two],
        },
        String::new(),
    );
    assert_eq!(
        rejected,
        MagicOutcome::Rejected(CommandRejection::IllegalObjectDecision)
    );
    assert_eq!(engine.serialization_record(), record);
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ChooseObjectGroup {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            objects: vec![two, three],
        },
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        2
    );
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2)))),
        [foreign]
    );
    let crate::state::ObjectRole::Permanent(permanent) =
        &engine.state.active_object(ward).unwrap().role
    else {
        panic!("ward permanent");
    };
    assert_eq!(permanent.damage.marked.get(), 1);
}

pub(crate) fn alternative_cost_survives_a_later_modal_announcement() {
    use crate::MagicCommand;
    use crate::game::test_support::Driver;
    let permission = serde_json::json!({"oracle_id": "00000000-0000-4000-8000-000000005970", "name":"Generic Evidence Permission", "layout":"normal", "type_line":"Creature", "power":"1", "toughness":"4", "oracle_text":"You may collect evidence 4 rather than pay the mana cost for spells you cast."}).to_string();
    let modal = serde_json::json!({"oracle_id": "00000000-0000-4000-8000-000000005971", "name":"Generic Modal Evidence Spell", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{9}", "oracle_text":"Choose one —\n• Draw a card.\n• You gain 2 life."}).to_string();
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{permission}\n{modal}\n")).unwrap();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [
            (
                "00000000-0000-4000-8000-000000005970",
                ZoneKind::Battlefield,
            ),
            ("00000000-0000-4000-8000-000000005971", ZoneKind::Hand),
            (TWO, ZoneKind::Graveyard),
            (THREE, ZoneKind::Graveyard),
        ]
        .map(|(oracle, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([63; 16]), [63; 32], pack, &setup).unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let a = PlayerId(1);
    let spell = object_in(
        &engine,
        Some(a),
        ZoneKind::Hand,
        "00000000-0000-4000-8000-000000005971",
    );
    let two = object_in(&engine, Some(a), ZoneKind::Graveyard, TWO);
    let three = object_in(&engine, Some(a), ZoneKind::Graveyard, THREE);
    let meta = driver.meta(&engine, a);
    assert!(matches!(
        engine.submit(meta, MagicCommand::CastSpell { object: spell }),
        crate::MagicOutcome::SuspendedModes(_)
    ));
    let decision = engine.pending_mode_decision().unwrap();
    assert!(matches!(
        engine.submit(
            meta,
            decision
                .choose_modes(vec![crate::state::ModeId(701_592)])
                .unwrap()
        ),
        crate::MagicOutcome::SuspendedObjectGroup(_)
    ));
    let group = engine.pending_object_group_decision().unwrap();
    assert!(matches!(
        engine.submit(meta, group.choose(vec![two, three]).unwrap()),
        crate::MagicOutcome::SuspendedModes(_)
    ));
    driver.checkpoint(&engine);
    let decision = engine.pending_mode_decision().unwrap();
    let mode = *decision.modes.last().unwrap();
    let outcome = engine.submit(meta, decision.choose_modes(vec![mode]).unwrap());
    assert!(
        matches!(outcome, crate::MagicOutcome::Committed(_)),
        "{outcome:?}"
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        2
    );
    let stack_object = *engine
        .stack_objects()
        .last()
        .expect("announced spell on the stack");
    let crate::state::ObjectRole::Spell(spell) =
        &engine.state.active_object(stack_object).unwrap().role
    else {
        panic!("cast spell");
    };
    assert!(spell.choices.collect_evidence().is_some());
    assert_eq!(spell.choices.modes, [mode]);
    let replay = MagicEngine::production_replay(
        engine.serialization_record().initial_state,
        engine.batches(),
    )
    .unwrap();
    assert_eq!(replay, engine.state);
}

#[test]
fn a_returned_graveyard_card_cannot_pay_through_its_departed_identity() {
    use crate::game::test_support::{Driver, move_to_zone};
    use crate::state::ObjectRole;
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![PuzzleCard {
            definition: pack.id_for_oracle(THREE).unwrap(),
            owner: PlayerId(1),
            zone: ZoneKind::Graveyard,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }],
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([64; 16]), [64; 32], pack, &setup).unwrap();
    let a = PlayerId(1);
    let old = object_in(&engine, Some(a), ZoneKind::Graveyard, THREE);
    assert!(valid_selection(engine.rules_query(), a, 3, &[old]));
    move_to_zone(
        &mut engine,
        old,
        ZoneKind::Hand,
        Some(a),
        ObjectRole::ZoneCard,
        1,
    );
    let hand = object_in(&engine, Some(a), ZoneKind::Hand, THREE);
    move_to_zone(
        &mut engine,
        hand,
        ZoneKind::Graveyard,
        Some(a),
        ObjectRole::ZoneCard,
        2,
    );
    let returned = object_in(&engine, Some(a), ZoneKind::Graveyard, THREE);
    assert_ne!(old, returned);
    assert!(!valid_selection(engine.rules_query(), a, 3, &[old]));
    assert!(prepare(&engine, a, 3, Some(&[old])).is_err());
    assert!(valid_selection(engine.rules_query(), a, 3, &[returned]));
    assert_eq!(
        prepare(&engine, a, 3, Some(&[returned])).unwrap().1.len(),
        1
    );
    Driver::new().checkpoint(&engine);
}

#[test]
fn evidence_alternative_retains_spree_costs_and_atomic_payment() {
    use crate::game::test_support::Driver;
    use crate::state::{ManaExpiry, ManaKind, ManaUnit, ModeId};
    use crate::{MagicCommand, MagicOutcome, ManaPaymentChoice};
    use vizier_core::EventSeq;
    let permission = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000005972", "name":"Generic Evidence Permission", "layout":"normal", "type_line":"Creature", "power":"1", "toughness":"4", "oracle_text":"You may collect evidence 4 rather than pay the mana cost for spells you cast."});
    let spell = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000005973", "name":"Generic Spree Evidence Spell", "layout":"normal", "type_line":"Sorcery", "mana_cost":"{9}", "oracle_text":"Spree\n+ {1} — You gain 2 life.\n+ {2} — You gain 3 life."});
    for mana in [0, 3] {
        let pack = CardPack::from_json_lines(&format!("{CARDS}\n{permission}\n{spell}")).unwrap();
        let setup = PuzzleSetup {
            life: [20, 20],
            cards: [
                ("Generic Evidence Permission", ZoneKind::Battlefield),
                ("Generic Spree Evidence Spell", ZoneKind::Hand),
                ("Generic Two Evidence", ZoneKind::Graveyard),
                ("Generic Three Evidence", ZoneKind::Graveyard),
            ]
            .map(|(name, zone)| PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner: PlayerId(1),
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .into(),
        };
        let mut engine =
            MagicEngine::new_puzzle(MatchId([65; 16]), [65; 32], pack, &setup).unwrap();
        let mut driver = Driver::new();
        let a = PlayerId(1);
        let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(a)))[0];
        if mana > 0 {
            engine
                .state
                .instances
                .get_mut(engine.state.root_game)
                .unwrap()
                .players
                .get_mut(&a)
                .unwrap()
                .mana = vec![ManaUnit {
                kind: ManaKind::Colorless,
                amount: mana.into(),
                source: ObjectReference::Live(spell),
                produced_by: EventSeq(0),
                restrictions: Vec::new(),
                riders: Vec::new(),
                snow: false,
                cast_only: None,
                expires: ManaExpiry::Step,
            }];
            engine.initial_state = crate::game::share_state(engine.state.clone());
        }
        driver.enter_main(&mut engine);
        let two = object_in(&engine, Some(a), ZoneKind::Graveyard, TWO);
        let three = object_in(&engine, Some(a), ZoneKind::Graveyard, THREE);
        let meta = driver.meta(&engine, a);
        let MagicOutcome::SuspendedModes(election) =
            engine.submit(meta, MagicCommand::CastSpell { object: spell })
        else {
            panic!("evidence election");
        };
        let MagicOutcome::SuspendedObjectGroup(group) =
            engine.submit(meta, election.choose_modes(vec![ModeId(701_592)]).unwrap())
        else {
            panic!("evidence subset");
        };
        let outcome = engine.submit(meta, group.choose(vec![two, three]).unwrap());
        let MagicOutcome::SuspendedModes(modes) = outcome else {
            panic!("Spree modes: {outcome:?}");
        };
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(a)))
                .len(),
            2
        );
        let outcome = engine.submit(
            meta,
            modes.choose_modes(vec![ModeId(2), ModeId(1)]).unwrap(),
        );
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("mandatory additional payment: {outcome:?}");
        };
        if mana == 0 {
            let before = engine.serialization_record();
            let outcome = engine.submit(
                meta,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::auto_pay(),
                },
            );
            assert_eq!(
                outcome,
                MagicOutcome::Rejected(crate::CommandRejection::CannotPay)
            );
            let after = engine.serialization_record();
            assert_eq!(after.state, before.state);
            assert_eq!(after.batches, before.batches);
            assert_eq!(after.in_flight, before.in_flight);
            assert!(
                engine
                    .objects_in(engine.location(ZoneKind::Exile, None))
                    .is_empty()
            );
            continue;
        }
        let outcome = engine.submit(
            meta,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert!(engine.player(a).unwrap().mana.is_empty());
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Exile, None))
                .len(),
            2
        );
        driver.checkpoint(&engine);
        driver.next_command += 1;
        driver.resolve(&mut engine);
        assert_eq!(engine.player(a).unwrap().life.get(), 25);
        driver.checkpoint(&engine);
    }
}

#[test]
fn compound_evidence_separates_inputs_and_redirected_arrivals() {
    use crate::game::test_support::{Driver, move_to_zone};
    use crate::state::{ObjectRole, RulesSource, TargetRef, TypedValue};
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let player = PlayerId(1);
    let cards = [ZERO, TWO, THREE].map(|oracle| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: player,
        zone: ZoneKind::Graveyard,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    });
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: cards.into(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([121; 16]), [121; 32], pack, &setup).unwrap();
    let [first, two, three] = [ZERO, TWO, THREE]
        .map(|oracle| object_in(&engine, Some(player), ZoneKind::Graveyard, oracle));
    let captured = [TypedValue::Object(ObjectReference::Live(first))];
    assert_eq!(
        graveyard_arrival(engine.rules_query(), &captured),
        Some(first)
    );
    let cost = Payment {
        player,
        minimum: 4,
        arrival: Arrival::Required(first),
    };
    assert_eq!(
        cost.plan(&engine, None).unwrap(),
        (StackChoices::default(), Vec::new())
    );
    assert!(cost.plan(&engine, Some(&[two, three, first])).is_err());
    let (mut choices, requests) = cost.plan(&engine, Some(&[two, three])).unwrap();
    assert_eq!(
        requests.iter().map(|r| r.object).collect::<Vec<_>>(),
        [first, two, three]
    );
    let evidence = (
        4,
        vec![ObjectReference::Live(two), ObjectReference::Live(three)],
    );
    assert_eq!(choices.collect_evidence(), Some(&evidence));
    // Model a redirect of part zero. The successful exiles of part one
    // cannot stand in for it, even though they share the same destination.
    let hand = engine.location(ZoneKind::Hand, Some(player));
    let redirected =
        super::super::zone_move::plan(&engine, &TargetRef::Object(first), hand, player)
            .unwrap()
            .unwrap();
    let (_, events) = engine
        .preview_boundary_prefix_events(
            Driver::new().meta(&engine, player),
            RulesSource::Object(ObjectReference::Live(first)),
            super::super::command::BoundaryPlan {
                middle_zone_change_batches: vec![vec![redirected], requests[1..].to_vec()],
                ..Default::default()
            },
        )
        .unwrap();
    receipt(&requests, &events, &mut choices).unwrap();
    assert!(choices.ordered_objects.is_empty());
    assert_eq!(choices.collect_evidence(), Some(&evidence));
    move_to_zone(
        &mut engine,
        first,
        ZoneKind::Hand,
        Some(player),
        ObjectRole::ZoneCard,
        1,
    );
    let returned = object_in(&engine, Some(player), ZoneKind::Hand, ZERO);
    move_to_zone(
        &mut engine,
        returned,
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        2,
    );
    assert_eq!(graveyard_arrival(engine.rules_query(), &captured), None);
    assert!(
        !Payment {
            player,
            minimum: 4,
            arrival: Arrival::Unavailable
        }
        .accepts(engine.rules_query(), &[two, three])
    );
}

//! Authenticate the public kind and progress of one suspended printed ability.
use super::{CardPack, Driver, MagicCommand, MagicEngine, MatchId, PlayerId, SUPPORTED, truth};

#[test]
fn counter_adjustment_roots_reject_forged_kind_and_progress() {
    use crate::game::MagicOutcome;
    use crate::state::{
        CounterKindId, DecisionValue, ManaExpiry, ManaKind, ManaUnit, ObjectReference, ZoneKind,
    };

    let candidates = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/sets/AKH/candidates.jsonl"
    ));
    let quarry = candidates
        .lines()
        .find(|line| line.contains("\"name\":\"Quarry Hauler\""))
        .expect("Quarry Hauler in the published Amonkhet candidates");
    let source = SUPPORTED
        .lines()
        .filter(|line| {
            line.contains("\"name\":\"Forest\"") || line.contains("\"name\":\"Grizzly Bears\"")
        })
        .chain([quarry])
        .collect::<Vec<_>>()
        .join("\n");
    let pack = CardPack::from_json_lines(&source).unwrap();
    let viewer = PlayerId(1);
    let mut engine = MagicEngine::new_puzzle(
        MatchId([73; 16]),
        [74; 32],
        pack.clone(),
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: [
                ("Quarry Hauler", viewer, ZoneKind::Hand, 0),
                ("Forest", viewer, ZoneKind::Battlefield, 0),
                ("Grizzly Bears", PlayerId(2), ZoneKind::Battlefield, 2),
            ]
            .map(|(name, owner, zone, plus_one_counters)| crate::PuzzleCard {
                definition: pack.id_for_name(name).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters,
                attached_to: None,
            })
            .to_vec(),
        },
    )
    .unwrap();
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let [forest, target] = engine.objects_in(battlefield) else {
        panic!("two permanents");
    };
    let (forest, target) = (*forest, *target);
    engine
        .state
        .objects_mut()
        .get_mut(target)
        .unwrap()
        .counters
        .insert(CounterKindId(14), 1.into());
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .unwrap()
        .players
        .get_mut(&viewer)
        .unwrap()
        .mana
        .push(ManaUnit {
            kind: ManaKind::Green,
            amount: 4.into(),
            source: ObjectReference::Live(forest),
            produced_by: vizier_core::EventSeq(0),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: ManaExpiry::Step,
        });
    let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(viewer)))[0];
    let mut driver = Driver::new();
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        &mut engine,
        viewer,
        MagicCommand::CastSpell { object: card },
        String::new(),
    ) else {
        panic!("casting payment");
    };
    driver.commit(
        &mut engine,
        viewer,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::AutoPay {
                sacrifices: Vec::new(),
            },
        },
    );
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    let announce = engine.pending_target_decision().unwrap();
    let mut meta = driver.meta(&engine, viewer);
    meta.command_id = engine.pending_command_id().unwrap();
    assert!(matches!(
        engine.submit(
            meta,
            announce
                .choose_single(crate::Target::Object(target))
                .unwrap()
        ),
        MagicOutcome::Committed(_)
    ));
    driver.next_command = driver.next_command.max(meta.command_id.0 + 1);
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);

    let first = engine.pending_value_decision().unwrap();
    let mut meta = driver.meta(&engine, viewer);
    meta.command_id = engine.pending_command_id().unwrap();
    let selected = MagicCommand::ChooseValue {
        decision_id: first.id,
        decision_revision: first.expected_revision,
        value: DecisionValue::Bool(true),
    };
    let accepted = engine.submit(meta, selected.clone());
    assert!(matches!(accepted, MagicOutcome::SuspendedValueChoice(_)));
    let second = engine.pending_value_decision().unwrap();
    assert_ne!(first.expected_revision, second.expected_revision);
    assert_eq!(
        engine.submit(meta, selected),
        accepted,
        "a retry must not consume the next kind"
    );
    assert_eq!(engine.pending_value_decision(), Some(second));
    assert_eq!(
        engine.state.objects().get(target).unwrap().counters[&CounterKindId(1)].get(),
        2
    );

    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let progress = graph
        .pending_value_choice
        .as_ref()
        .unwrap()
        .counter_adjustments
        .as_ref()
        .unwrap();
    assert_eq!(progress.current_kind, CounterKindId(14));
    assert_eq!(progress.add, [true]);
    let hypothesis = truth(&engine, &graph);
    for mode in 0..3 {
        let mut changed = graph.clone();
        let progress = changed
            .pending_value_choice
            .as_mut()
            .unwrap()
            .counter_adjustments
            .as_mut()
            .unwrap();
        match mode {
            0 => progress.current_kind = CounterKindId(1),
            1 => progress.add.push(false),
            2 => {}
            _ => unreachable!(),
        }
        let root = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([75; 16]),
            [76; 32],
            pack.clone(),
            &changed,
            &hypothesis,
        );
        if mode == 2 {
            assert!(root.is_ok(), "the original graph rebuilds");
        } else {
            assert!(matches!(
                root,
                Err(crate::SimulationError::InvalidObservation)
            ));
        }
    }
}

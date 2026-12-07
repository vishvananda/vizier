use super::super::test_support::{
    CARDS, Driver, FOREST, assert_recipient_roots, engine_with_card_source_and_opening, object_in,
};
use super::super::{MagicCommand, MagicEngine, MagicOutcome, Target};
use crate::state::{
    ObjectReference, ObjectRole, RegionPlacement, RuleTag, RulesSource, ZoneChangeRequest, ZoneKind,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const HOST: &str = "00000000-0000-4000-8000-00000000a801";
const EQUIPMENT: &str = "00000000-0000-4000-8000-00000000a803";
const AURA: &str = "00000000-0000-4000-8000-00000000a802";

fn setup() -> (MagicEngine, Driver, ObjectId) {
    setup_host(false)
}

fn setup_host(token: bool) -> (MagicEngine, Driver, ObjectId) {
    let host = serde_json::json!({"oracle_id":HOST,"name":"Generic Hasty Host","layout":"normal","type_line":"Creature","mana_cost":"{0}","power":"2","toughness":"2","oracle_text":"Haste","keywords":["Haste"]});
    let host = if token {
        serde_json::json!({"oracle_id":HOST,"name":"Generic Token Host Maker","layout":"normal","type_line":"Sorcery","mana_cost":"{0}","oracle_text":"Create a 2/2 green Bear creature token with haste.","keywords":[]})
    } else {
        host
    };
    let aura = serde_json::json!({"oracle_id":AURA,"name":"Generic Attachment Counter Grant","layout":"normal","type_line":"Enchantment — Aura","mana_cost":"{0}","oracle_text":"Enchant creature\nEnchanted creature has \"Whenever this creature attacks, create a 1/1 green Squirrel creature token. Put a +1/+1 counter on that token for each Aura and Equipment attached to this creature other than Generic Attachment Counter Grant.\"","keywords":["Enchant"]});
    let equipment = serde_json::json!({"oracle_id":EQUIPMENT,"name":"Generic Attachment Equipment","layout":"normal","type_line":"Artifact — Equipment","mana_cost":"{0}","oracle_text":"Equip {0}","keywords":["Equip"]});
    let cards = format!("{CARDS}\n{host}\n{aura}\n{equipment}");
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"attach-token-001"),
        &cards,
        &[HOST, AURA, AURA, EQUIPMENT, FOREST, FOREST, FOREST, FOREST],
        &[FOREST; 8],
        8,
    );
    let player = PlayerId(1);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, HOST);
    driver.commit(&mut engine, player, MagicCommand::CastSpell { object });
    driver.pass_window(&mut engine);
    let host = if token {
        engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0]
    } else {
        object_in(&engine, None, ZoneKind::Battlefield, HOST)
    };
    let equipment = object_in(&engine, Some(player), ZoneKind::Hand, EQUIPMENT);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: equipment },
    );
    driver.pass_window(&mut engine);
    let equipment = object_in(&engine, None, ZoneKind::Battlefield, EQUIPMENT);
    let outcome = driver.submit(
        &mut engine,
        player,
        MagicCommand::ActivateAbility {
            activation: super::super::AbilityActivation {
                source: equipment,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("equip target: {outcome:?}");
    };
    driver.commit(
        &mut engine,
        player,
        choice.choose_single(Target::Object(host)).unwrap(),
    );
    driver.resolve(&mut engine);
    for _ in 0..2 {
        let aura = object_in(&engine, Some(player), ZoneKind::Hand, AURA);
        driver.cast_target(&mut engine, player, aura, Target::Object(host));
        driver.pass_window(&mut engine);
    }
    let current = engine.current_characteristics(host).unwrap();
    assert!(
        current.abilities.iter().any(|id| engine
            .pack
            .catalog()
            .ability(*id)
            .is_some_and(|ability| ability.kind == vizier_content_magic::AbilityKind::Triggered)),
        "host abilities: {:?}; catalog: {:?}",
        current.abilities,
        engine.pack.catalog().abilities
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        player,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![host],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    if let Some(order) = engine.pending_trigger_order_decision() {
        driver.commit(
            &mut engine,
            order.player,
            order
                .choose(order.candidates.clone())
                .expect("trigger order"),
        );
    }
    (engine, driver, host)
}

fn tokens(engine: &MagicEngine) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|id| {
            engine.rules_query().object(*id).is_some_and(|object| {
                matches!(
                    object
                        .representation
                        .card_like()
                        .map(|card| &card.substrate),
                    Some(crate::state::CardSubstrate::Token { .. })
                )
            })
        })
        .filter(|id| {
            engine
                .rules_query()
                .object(*id)
                .unwrap()
                .representation
                .card_like()
                .is_some_and(|card| match card.substrate {
                    crate::state::CardSubstrate::Token { definition, .. } => engine
                        .pack
                        .catalog()
                        .token(definition)
                        .is_some_and(|token| {
                            token.power == Some(vizier_content_magic::NumberExpr::Constant(1))
                        }),
                    crate::state::CardSubstrate::Components { .. }
                    | crate::state::CardSubstrate::Opaque { .. }
                    | crate::state::CardSubstrate::Virtual { .. } => false,
                })
        })
        .collect()
}

fn assert_roots_resolve(engine: &MagicEngine, expected: [i64; 2]) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("recipient graph");
        let bindings = super::super::test_support::recipient_truth(engine, &graph);
        let mut root = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([u8::try_from(viewer.0).unwrap(); 16]),
            [42; 32],
            engine.card_pack().clone(),
            &graph,
            &bindings,
        )
        .expect("independent root")
        .0;
        let mut driver = Driver::new();
        driver.resolve(&mut root);
        driver.resolve(&mut root);
        let tokens = tokens(&root);
        assert_eq!(tokens.len(), 2);
        let mut powers = tokens
            .iter()
            .map(|token| {
                root.current_characteristics(*token)
                    .unwrap()
                    .power
                    .unwrap()
                    .get()
            })
            .collect::<Vec<_>>();
        powers.sort_unstable();
        assert_eq!(powers, expected);
    }
}

pub(in crate::game) fn each_grant_captures_its_own_excluded_aura_and_survives_checkpoint() {
    let (mut engine, mut driver, host) = setup();
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None));
    assert_eq!(
        stack.len(),
        2,
        "flow: {:?}; flight: {:?}; host: {:?}",
        engine.active_flow(),
        engine.in_flight,
        engine.current_characteristics(host)
    );
    let captured = stack
        .iter()
        .map(|id| {
            let ObjectRole::StackAbility(ability) = &engine.rules_query().object(*id).unwrap().role
            else {
                panic!("trigger");
            };
            assert_eq!(ability.source, ObjectReference::Live(host));
            assert_eq!(ability.controller, PlayerId(1));
            ability.captured.clone()
        })
        .collect::<Vec<_>>();
    assert_ne!(captured[0], captured[1]);
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    assert_roots_resolve(&engine, [3, 3]);
    driver.resolve(&mut engine);
    driver.resolve(&mut engine);
    let tokens = tokens(&engine);
    assert_eq!(tokens.len(), 2);
    for token in tokens {
        assert_eq!(
            engine.current_characteristics(token).unwrap().power,
            Some(3.into())
        );
        assert_eq!(
            engine
                .rules_query()
                .object(token)
                .unwrap()
                .counters
                .get(&super::super::PLUS_ONE_PLUS_ONE_COUNTER),
            Some(&2.into())
        );
    }
    assert_recipient_roots(&engine);
}

pub(in crate::game) fn departed_host_uses_frozen_attachments_and_keeps_each_grant_identity() {
    assert_departed_host(false);
}

pub(in crate::game) fn departed_token_host_preserves_attachments_in_both_recipient_roots() {
    assert_departed_host(true);
}

fn assert_departed_host(token: bool) {
    let (mut engine, mut driver, host) = setup_host(token);
    let request = ZoneChangeRequest::move_to(
        host,
        engine.state.root_game,
        engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let outcome = engine.commit_with_state_based_plan(
        driver.meta(&engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(997)),
        super::super::command::BoundaryPlan {
            zone_change_batches: vec![vec![request]],
            ..Default::default()
        },
        PlayerId(1),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
    assert_batch_chain(&engine);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    assert_roots_resolve(&engine, [3, 3]);
    driver.resolve(&mut engine);
    driver.resolve(&mut engine);
    let tokens = tokens(&engine);
    assert_eq!(tokens.len(), 2);
    for token in tokens {
        assert_eq!(
            engine.current_characteristics(token).unwrap().power,
            Some(3.into())
        );
    }
    assert_recipient_roots(&engine);
}

pub(in crate::game) fn phased_host_uses_each_attachments_last_available_information() {
    let (mut engine, mut driver, host) = setup();
    let mut group = engine.rules_query().attachments(host);
    group.push(host);
    let events = super::super::phasing::phase_out_mutations(&engine, &group).unwrap();
    let outcome = engine.commit_with_state_based(
        driver.meta(&engine, PlayerId(1)),
        RulesSource::Rule(super::super::phasing::PHASING_RULE),
        events,
        PlayerId(1),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    assert_roots_resolve(&engine, [3, 3]);
    driver.resolve(&mut engine);
    driver.resolve(&mut engine);
    for token in tokens(&engine) {
        assert_eq!(
            engine.current_characteristics(token).unwrap().power,
            Some(3.into())
        );
    }
}

pub(in crate::game) fn removing_one_grant_keeps_both_triggers_and_counts_current_attachments() {
    let (mut engine, mut driver, host) = setup();
    let aura = engine
        .rules_query()
        .attachments(host)
        .into_iter()
        .find(|object| engine.card_definition(*object) == engine.pack.id_for_oracle(AURA))
        .unwrap();
    let request = ZoneChangeRequest::move_to(
        aura,
        engine.state.root_game,
        engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let outcome = engine.commit_with_state_based_plan(
        driver.meta(&engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(997)),
        super::super::command::BoundaryPlan {
            zone_change_batches: vec![vec![request]],
            ..Default::default()
        },
        PlayerId(1),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
    driver.checkpoint(&engine);
    assert_roots_resolve(&engine, [2, 3]);
    driver.resolve(&mut engine);
    driver.resolve(&mut engine);
    let mut powers = tokens(&engine)
        .iter()
        .map(|token| {
            engine
                .current_characteristics(*token)
                .unwrap()
                .power
                .unwrap()
                .get()
        })
        .collect::<Vec<_>>();
    powers.sort_unstable();
    assert_eq!(powers, [2, 3]);
}

pub(in crate::game) fn independently_phased_equipment_does_not_count_as_attached() {
    let (mut engine, mut driver, host) = setup();
    let equipment = object_in(&engine, None, ZoneKind::Battlefield, EQUIPMENT);
    let events = super::super::phasing::phase_out_mutations(&engine, &[equipment]).unwrap();
    let outcome = engine.commit_with_state_based(
        driver.meta(&engine, PlayerId(1)),
        RulesSource::Rule(super::super::phasing::PHASING_RULE),
        events,
        PlayerId(1),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
    assert!(engine.rules_query().object(host).is_some());
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    assert_roots_resolve(&engine, [2, 2]);
    driver.resolve(&mut engine);
    driver.resolve(&mut engine);
    assert_eq!(tokens(&engine).len(), 2);
    for token in tokens(&engine) {
        assert_eq!(
            engine.current_characteristics(token).unwrap().power,
            Some(2.into())
        );
    }
}

/// Check the journal contract independently of replaying the native mutations.
fn assert_batch_chain(engine: &MagicEngine) {
    use crate::state::CauseRef;
    for batch in engine.serialization_record().batches {
        let first = batch.events.first().expect("nonempty committed batch");
        assert_eq!(first.sequence, batch.first_event);
        assert_eq!(first.provenance.parent, None);
        assert_eq!(first.provenance.cause, CauseRef::Command(batch.command));
        for pair in batch.events.windows(2) {
            assert_eq!(pair[1].sequence.0, pair[0].sequence.0 + 1);
            assert_eq!(pair[1].provenance.parent, Some(pair[0].sequence));
            assert_eq!(pair[1].provenance.cause, CauseRef::Event(pair[0].sequence));
            assert_eq!(pair[1].provenance.transaction, first.provenance.transaction);
        }
    }
}

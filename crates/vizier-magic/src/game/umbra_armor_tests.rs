use super::MagicEngine;
use super::evaluator::DestroySelection;
use super::umbra_armor::{PlanError, Protection, plan, plan_with_choices};
use crate::game::test_support::Driver;
use crate::state::{MagicEventKind, ObjectReference, ObjectRole, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

fn setup(aura_text: &str, copies: usize) -> (MagicEngine, ObjectId, Vec<ObjectId>, ObjectId) {
    setup_with_spell(
        aura_text,
        copies,
        "Generic Burn deals 4 damage to any target.",
    )
}

fn setup_with_spell(
    aura_text: &str,
    copies: usize,
    spell_text: &str,
) -> (MagicEngine, ObjectId, Vec<ObjectId>, ObjectId) {
    let source = [
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a891", "name":"Generic Host", "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"4", "oracle_text":"{0}: Regenerate this creature."}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a892", "name":"Generic Aura", "layout":"normal", "type_line":"Enchantment — Aura", "oracle_text":aura_text}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a893", "name":"Generic Burn", "layout":"normal", "type_line":"Instant", "mana_cost":"{0}", "oracle_text":spell_text}),
        serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a894", "name":"Generic Filler", "layout":"normal", "type_line":"Creature", "power":"1", "toughness":"1"}),
    ].into_iter().map(|card| card.to_string()).collect::<Vec<_>>().join("\n");
    let pack = CardPack::from_json_lines(&source).expect("pack");
    let card = |name, owner, zone, attached_to| PuzzleCard {
        definition: pack.id_for_name(name).expect("definition"),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to,
    };
    let mut cards = vec![card(
        "Generic Host",
        PlayerId(1),
        ZoneKind::Battlefield,
        None,
    )];
    cards.extend(
        (0..copies).map(|_| card("Generic Aura", PlayerId(2), ZoneKind::Battlefield, Some(0))),
    );
    cards.push(card("Generic Burn", PlayerId(1), ZoneKind::Hand, None));
    cards.push(card("Generic Filler", PlayerId(1), ZoneKind::Library, None));
    cards.push(card("Generic Filler", PlayerId(2), ZoneKind::Library, None));
    let engine = MagicEngine::new_puzzle(
        MatchId([89; 16]),
        [89; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let query = engine.rules_query();
    let host = query.objects_in(query.location(ZoneKind::Battlefield, None))[0];
    let auras = query.attachments(host);
    let burn = query.objects_in(query.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    (engine, host, auras, burn)
}

fn lethal_damage_is_replaced_and_the_aura_goes_to_its_owners_graveyard() {
    let (mut engine, host, _, burn) = setup("Enchant creature\nUmbra armor", 1);
    let mut driver = Driver::new();
    driver.cast_target(&mut engine, PlayerId(1), burn, Target::Object(host));
    driver.pass_window(&mut engine);
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(host).expect("host").role
    else {
        panic!("protected host must remain");
    };
    assert_eq!(permanent.damage.marked, CheckedI64::ZERO);
    assert!(permanent.damage.deathtouch_sources.is_empty());
    assert!(permanent.damage.last_marked_at.is_none());
    assert!(!permanent.tapped);
    let graveyard = engine.location(ZoneKind::Graveyard, Some(PlayerId(2)));
    assert_eq!(engine.objects_in(graveyard).len(), 1);
    assert!(engine.rules_query().attachments(host).is_empty());
    let restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .expect("checkpoint round trip");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
}

fn simultaneous_destruction_has_one_aura_departure_in_either_request_order() {
    let (engine, host, auras, _) = setup("Enchant creature\nUmbra armor", 1);
    for objects in [[host, auras[0]], [auras[0], host]] {
        let selection =
            DestroySelection::Objects(objects.into_iter().map(ObjectReference::Live).collect());
        let result = engine
            .destruction_plan(selection, false)
            .expect("destruction plan");
        assert_eq!(result.requests.len(), 1);
        assert_eq!(result.requests[0].object, auras[0]);
    }
}

fn an_indestructible_aura_replaces_destruction_without_departing() {
    let (engine, host, _, _) = setup("Enchant creature\nUmbra armor\nIndestructible", 1);
    let result = plan(
        engine.rules_query(),
        [host],
        false,
        &mut super::regeneration::CombatProgress::new(),
    )
    .expect("plan");
    assert!(result.requests.is_empty());
    assert!(result.mutations.is_empty());
}

fn multiple_auras_require_a_valid_choice_before_planning_any_departure() {
    let (engine, host, auras, _) = setup("Enchant creature\nUmbra armor", 2);
    let query = engine.rules_query();
    let error = plan_with_choices(
        query,
        [host],
        false,
        &mut super::regeneration::CombatProgress::new(),
        &[],
    )
    .err()
    .expect("choice required");
    let PlanError::Choice { target, options } = error else {
        panic!("choice");
    };
    assert_eq!(target, host);
    assert_eq!(options.len(), 2);
    for aura in auras {
        assert!(options.contains(&Protection::Aura(aura)));
        let result = plan_with_choices(
            query,
            [host],
            false,
            &mut super::regeneration::CombatProgress::new(),
            &[(host, Protection::Aura(aura))],
        )
        .expect("selected replacement");
        assert_eq!(result.requests.len(), 1);
        assert_eq!(result.requests[0].object, aura);
        assert!(!result.mutations.iter().any(|mutation| matches!(
            mutation,
            MagicEventKind::PermanentChanged { .. } | MagicEventKind::CombatChanged { .. }
        )));
    }
    assert!(matches!(
        plan_with_choices(
            query,
            [host],
            false,
            &mut super::regeneration::CombatProgress::new(),
            &[(host, Protection::Aura(host))]
        ),
        Err(PlanError::Fault(super::EngineFault::InvalidInFlightChoices))
    ));
}

fn a_regeneration_shield_competes_with_armor_only_when_regeneration_is_allowed() {
    let (mut engine, host, auras, _) = setup("Enchant creature\nUmbra armor", 1);
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        PlayerId(1),
        crate::MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: host,
                ability_ordinal: 0,
            },
        },
    );
    driver.pass_window(&mut engine);
    let query = engine.rules_query();
    let result = plan_with_choices(
        query,
        [host],
        true,
        &mut super::regeneration::CombatProgress::new(),
        &[],
    );
    let PlanError::Choice { target, options } = result.err().expect("choice") else {
        panic!("replacement choice required");
    };
    let (shield, _) = super::regeneration::regeneration_shield(query, host).unwrap();
    let protection = Protection::Regeneration(shield);
    assert_eq!(target, host);
    assert!(options.contains(&protection));
    assert!(options.contains(&Protection::Aura(auras[0])));
    let regenerated = plan_with_choices(
        query,
        [host],
        true,
        &mut super::regeneration::CombatProgress::new(),
        &[(host, protection)],
    )
    .expect("regeneration selected");
    assert!(regenerated.requests.is_empty());
    assert!(
        regenerated
            .mutations
            .iter()
            .any(|mutation| matches!(mutation, MagicEventKind::EffectRemoved { effect, .. } if *effect == shield))
    );
    let armored = plan(
        query,
        [host],
        false,
        &mut super::regeneration::CombatProgress::new(),
    )
    .expect("no regeneration choice");
    assert_eq!(armored.requests[0].object, auras[0]);
    assert!(
        !armored
            .mutations
            .iter()
            .any(|mutation| matches!(mutation, MagicEventKind::EffectRemoved { .. }))
    );
}

pub(super) fn assertions() {
    cyclic_armor_replacements_finish_destruction_after_each_source_once();
    super::umbra_armor_wire_tests::issued_choices_and_payment_round_trip();
    actual_state_based_choices_suspend_and_resume_each_replacement();
    actual_destruction_spells_suspend_before_replacing();
    a_regeneration_shield_competes_with_armor_only_when_regeneration_is_allowed();
    an_indestructible_aura_replaces_destruction_without_departing();
    lethal_damage_is_replaced_and_the_aura_goes_to_its_owners_graveyard();
    multiple_auras_require_a_valid_choice_before_planning_any_departure();
    simultaneous_destruction_has_one_aura_departure_in_either_request_order();
}

pub(in crate::game) fn pending_damage_choice(copies: usize, shield: bool) -> MagicEngine {
    let (mut engine, host, _, burn) = setup("Enchant creature\nUmbra armor", copies);
    let mut driver = Driver::new();
    if shield {
        driver.commit(
            &mut engine,
            PlayerId(1),
            crate::MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: host,
                    ability_ordinal: 0,
                },
            },
        );
        driver.pass_window(&mut engine);
    }
    driver.cast_target(&mut engine, PlayerId(1), burn, Target::Object(host));
    for _ in 0..4 {
        if engine.pending_object_choice_decision().is_some() {
            return engine;
        }
        let outcome = driver.pass_holder(&mut engine);
        assert!(
            matches!(
                outcome,
                crate::MagicOutcome::Committed(_) | crate::MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("damage replacement choice did not suspend");
}

fn actual_state_based_choices_suspend_and_resume_each_replacement() {
    for (copies, shield) in [(2, false), (1, true)] {
        let engine = pending_damage_choice(copies, shield);
        let pending = engine.pending_object_choice_decision().expect("choice");
        assert_eq!(pending.player, PlayerId(1));
        assert_eq!(pending.candidates.len(), 2);
        for candidate in &pending.candidates {
            let mut restored = MagicEngine::from_serialization_record(
                engine.card_pack().clone(),
                engine.serialization_record(),
            )
            .expect("paused checkpoint");
            let mut driver = Driver::new();
            driver.next_command = restored.pending_command_id().expect("command id").0;
            driver.commit(
                &mut restored,
                pending.player,
                pending.choose(*candidate).expect("candidate"),
            );
            assert!(restored.pending_object_choice_decision().is_none());
            let host = restored.state.objects().get(pending.source).expect("host");
            let ObjectRole::Permanent(permanent) = &host.role else {
                panic!("host departed");
            };
            assert_eq!(permanent.damage.marked, CheckedI64::ZERO);
            assert_eq!(permanent.tapped, shield && *candidate == pending.source);
            assert_eq!(
                restored.rules_query().attachments(pending.source).len(),
                if shield && *candidate == pending.source {
                    1
                } else {
                    copies - 1
                }
            );
        }
    }
}

pub(in crate::game) fn pending_effect_choice(copies: usize, shield: bool) -> MagicEngine {
    let (mut engine, host, _, spell) = setup_with_spell(
        "Enchant creature\nUmbra armor",
        copies,
        "Destroy target creature.",
    );
    let mut driver = Driver::new();
    if shield {
        driver.commit(
            &mut engine,
            PlayerId(1),
            crate::MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: host,
                    ability_ordinal: 0,
                },
            },
        );
        driver.pass_window(&mut engine);
    }
    driver.cast_target(&mut engine, PlayerId(1), spell, Target::Object(host));
    for _ in 0..4 {
        if engine.pending_object_choice_decision().is_some() {
            return engine;
        }
        let outcome = driver.pass_holder(&mut engine);
        assert!(
            matches!(
                outcome,
                crate::MagicOutcome::Committed(_) | crate::MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
    }
    panic!("destruction spell replacement choice did not suspend");
}

fn actual_destruction_spells_suspend_before_replacing() {
    for (copies, shield) in [(2, false), (1, true)] {
        let engine = pending_effect_choice(copies, shield);
        let pending = engine.pending_object_choice_decision().expect("choice");
        assert_eq!(pending.player, PlayerId(1));
        assert_eq!(pending.candidates.len(), 2);
        for candidate in &pending.candidates {
            let mut restored = MagicEngine::from_serialization_record(
                engine.card_pack().clone(),
                engine.serialization_record(),
            )
            .expect("paused checkpoint");
            let mut driver = Driver::new();
            driver.next_command = restored.pending_command_id().expect("command id").0;
            driver.commit(
                &mut restored,
                pending.player,
                pending.choose(*candidate).expect("candidate"),
            );
            assert!(restored.pending_object_choice_decision().is_none());
            let host = restored
                .objects_in(restored.location(ZoneKind::Battlefield, None))
                .iter()
                .find(|object| {
                    restored.card_definition(**object)
                        == restored.card_pack().id_for_name("Generic Host")
                })
                .copied()
                .expect("host");
            assert_eq!(
                restored.rules_query().attachments(host).len(),
                if shield && *candidate == host {
                    1
                } else {
                    copies - 1
                }
            );
        }
    }
}

fn cyclic_armor_replacements_finish_destruction_after_each_source_once() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a899","name":"Generic Cyclic Armor","layout":"normal","type_line":"Enchantment — Aura","oracle_text":"Enchant permanent\nUmbra armor"}"#;
    let pack = CardPack::from_json_lines(source).expect("cycle pack");
    let definition = pack
        .id_for_name("Generic Cyclic Armor")
        .expect("definition");
    let cards = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .enumerate()
        .map(|(index, owner)| PuzzleCard {
            definition,
            owner,
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: Some(1 - index),
        })
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([93; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("mutually attached Auras");
    let objects = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    assert_eq!(objects.len(), 2);
    let request = engine
        .destruction_plan(
            DestroySelection::Objects(vec![ObjectReference::Live(objects[0])]),
            false,
        )
        .expect("cycle terminates");
    assert_eq!(request.requests.len(), 1);
    assert_eq!(request.requests[0].object, objects[0]);
}

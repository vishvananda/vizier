use super::*;
use crate::game::test_support::{
    Driver, engine_with_card_source_and_opening, move_to_zone, object_in,
};
use vizier_core::MatchId;

pub(in crate::game::triggers) fn assert_heroic_runtime_contract() {
    cast_filter_matches_the_source_once_across_target_groups_and_controllers();
    heroic_scry_reuses_library_choice_and_resolves_before_its_spell();
}

const HERO: &str = "00000000-0000-4000-8000-00000000a711";
const SPELL: &str = "00000000-0000-4000-8000-00000000a712";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000a711","name":"Generic Heroic Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Heroic — Whenever you cast a spell that targets this creature, you gain 2 life.","power":"2","toughness":"5","keywords":["Heroic"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000a712","name":"Generic Heroic Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature gets +1/+1 until end of turn."}"#,
);

fn cast_filter_matches_the_source_once_across_target_groups_and_controllers() {
    for (caster, targets_source, expected) in [
        (PlayerId(1), true, true),
        (PlayerId(1), false, false),
        (PlayerId(2), true, false),
    ] {
        let mut engine = engine_with_card_source_and_opening(
            MatchId([71; 16]),
            CARDS,
            &[HERO, SPELL],
            &[HERO, SPELL],
            2,
        );
        for player in [PlayerId(1), PlayerId(2)] {
            let object = object_in(&engine, Some(player), ZoneKind::Hand, HERO);
            let role = crate::game::actions::permanent(player, engine.state.next_timestamp, false);
            move_to_zone(&mut engine, object, ZoneKind::Battlefield, None, role, 0);
        }
        let subject = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|id| {
                crate::game::trigger_reference::object_controller(
                    engine.state.objects().get(*id).unwrap(),
                ) == Some(PlayerId(1))
            })
            .unwrap();
        let other = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|id| *id != subject)
            .unwrap();
        let definition = engine.card_definition(subject).unwrap();
        let ability =
            engine
                .pack
                .trigger_definitions_for_face(definition, None, TriggerEventKind::SpellCast)[0]
                .clone();
        let mut driver = Driver::new();
        if caster == PlayerId(2) {
            driver.pass_holder(&mut engine);
        }
        let spell = object_in(&engine, Some(caster), ZoneKind::Hand, SPELL);
        driver.cast_target(
            &mut engine,
            caster,
            spell,
            crate::Target::Object(if targets_source { subject } else { other }),
        );
        let spell = engine
            .stack_objects()
            .iter()
            .copied()
            .find(|id| {
                matches!(
                    engine.state.objects().get(*id).unwrap().role,
                    ObjectRole::Spell(_)
                )
            })
            .unwrap();
        // Multiple occurrences targeting the source still represent one cast.
        let ObjectRole::Spell(state) = &mut engine.state.objects_mut().get_mut(spell).unwrap().role
        else {
            panic!("spell");
        };
        let duplicate = state.choices.target_groups[0].clone();
        state.choices.target_groups.push(duplicate);
        let query =
            RulesQuery::for_engine_flow(&engine, engine.state.active_flow_address()).unwrap();
        let observation = ObservedZoneChange {
            battlefield_actor: None,
            mana_spent: crate::game::mana_spent::CastingMana::default(),
            hand_caster: None,
            cast_method: None,
            cast_record: None,
            gift: crate::state::GiftPromise::Unannounced,
            offspring: crate::state::OffspringCost::Unpaid,
            kicker_payment: KickerPayment::Unpaid,
            repeated_cost_payments: std::collections::BTreeMap::new(),
            bargained: false.into(),
            old_object: spell,
            old_lki: None,
            successor: None,
            from: Some(AbilityZone::Hand),
            from_location: Some(query.location(crate::state::ZoneKind::Hand, Some(caster))),
            to: Some(AbilityZone::Stack),
            reason: ZoneMoveReason::Ordinary,
            reference: ObjectReference::Live(spell),
            card_types: Vec::new(),
            subtypes: Vec::new(),
            controller: Some(caster),
            colors: vizier_content_magic::ColorSet::default(),
            historic: crate::game::query_historic_target::HistoricStatus::NotHistoric,
            creature: false,
            permanent: false,
            spell: true,
            permanent_departure: PermanentDeparture::default(),
        };
        assert!(is_spell_cast(&observation));
        assert_eq!(
            spell_cast_matches(
                query,
                &ability,
                &observation,
                PlayerId(1),
                &ObjectReference::Live(subject)
            )
            .unwrap(),
            expected
        );
        let mut unrelated = observation.clone();
        unrelated.reference = ObjectReference::Live(other);
        assert!(
            !spell_cast_matches(
                query,
                &ability,
                &unrelated,
                PlayerId(1),
                &ObjectReference::Live(subject)
            )
            .unwrap()
        );
    }
}

fn heroic_scry_reuses_library_choice_and_resolves_before_its_spell() {
    const FILLER: &str = "00000000-0000-4000-8000-00000000a713";
    let cards = format!(
        "{}\n{}",
        CARDS.replace("you gain 2 life.", "scry 1."),
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a713","name":"Generic Heroic Library Card","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#
    );
    let mut engine = engine_with_card_source_and_opening(
        MatchId([72; 16]),
        &cards,
        &[FILLER, FILLER, HERO, SPELL],
        &[FILLER, FILLER, HERO, SPELL],
        2,
    );
    let hero = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, HERO);
    let role = crate::game::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
    move_to_zone(&mut engine, hero, ZoneKind::Battlefield, None, role, 0);
    let hero = object_in(&engine, None, ZoneKind::Battlefield, HERO);
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
    let library = engine.location(ZoneKind::Library, Some(PlayerId(1)));
    let before = engine.objects_in(library).to_vec();
    let mut driver = Driver::new();
    driver.cast_target(&mut engine, PlayerId(1), spell, crate::Target::Object(hero));
    assert_eq!(engine.stack_objects().len(), 2);
    driver.pass_holder(&mut engine);
    driver.pass_holder(&mut engine);
    let decision = engine
        .pending_object_group_decision()
        .expect("triggered scry choice");
    assert_eq!(decision.player, PlayerId(1));
    assert_eq!(decision.candidates, [before[1]]);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        decision.choose(vec![before[1]]).unwrap(),
    );
    assert_eq!(engine.objects_in(library), &[before[1], before[0]]);
    assert_eq!(
        engine.stack_objects().len(),
        1,
        "heroic finishes above the spell"
    );
    assert!(engine.pending_object_group_decision().is_none());
    driver.resolve(&mut engine);
    assert!(engine.stack_objects().is_empty());
}

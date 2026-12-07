use vizier_core::{MatchId, ObjectId, PlayerId};

use crate::game::{MagicEngine, MagicOutcome, test_support};
use crate::state::{
    DamageState, MagicEventKind, ObjectRole, PermanentState, RelationEndpoint, RelationKind,
    RuleTag, RulesSource, ZoneKind,
};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000ae11";
const AURA: &str = "00000000-0000-4000-8000-00000000ae12";

fn phased(engine: &MagicEngine, object: ObjectId) -> (bool, bool) {
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(object).unwrap().role else {
        panic!("permanent")
    };
    (permanent.phased_out, permanent.tapped)
}

pub(crate) fn keyword_phasing_carries_foreign_aura_and_precedes_untap_with_replay() {
    let source = format!(
        "{}\n{}\n{}",
        test_support::CARDS,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ae11","name":"Generic Device","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ae12","name":"Generic Phase Aura","mana_cost":"{0}","layout":"normal","type_line":"Enchantment — Aura","oracle_text":"Enchant artifact or creature\nEnchanted permanent has phasing.","keywords":["Enchant"]}"#
    );
    let mut first = vec![test_support::FOREST; 12];
    first.push(AURA);
    let mut second = vec![test_support::FOREST; 12];
    second.push(SUBJECT);
    let mut engine = test_support::engine_with_card_source_and_opening(
        MatchId(*b"phase-keyword001"),
        &source,
        &first,
        &second,
        3,
    );
    let mut driver = test_support::Driver::new();
    let subject = test_support::object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, SUBJECT);
    let timestamp = engine.state.next_timestamp;
    test_support::move_to_zone(
        &mut engine,
        subject,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: PlayerId(2),
            controlled_since: timestamp,
            tapped: true,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: 0.into(),
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        900,
    );
    let subject = test_support::object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    driver.enter_main(&mut engine);
    let aura = test_support::object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, AURA);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        aura,
        crate::game::Target::Object(subject),
    );
    driver.resolve(&mut engine);
    let aura = test_support::object_in(&engine, None, ZoneKind::Battlefield, AURA);
    let (id, relation) = engine
        .state
        .relations()
        .iter()
        .find(|(_, relation)| {
            relation.kind == RelationKind::Attachment
                && relation.from == RelationEndpoint::Object(aura)
        })
        .map(|(id, relation)| (id, relation.clone()))
        .unwrap();
    let ObjectRole::Permanent(before) = &engine.state.objects().get(subject).unwrap().role else {
        panic!("permanent")
    };
    let mut after = before.clone();
    after.set_tapped(true, engine.state.next_timestamp);
    let outcome = engine.commit(
        driver.meta(&engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::PermanentChanged {
            object: subject,
            before: before.clone(),
            after,
            tapped_by: None,
        }],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert_eq!(phased(&engine, subject), (true, true));
    assert!(phased(&engine, aura).0);
    driver.finish_turn(&mut engine);
    assert_eq!(
        phased(&engine, subject),
        (true, true),
        "foreign Aura controller's turn does not return it"
    );
    driver.finish_turn(&mut engine);
    assert_eq!(
        phased(&engine, subject),
        (false, false),
        "returns before untapping"
    );
    assert!(!phased(&engine, aura).0);
    assert_eq!(engine.state.relations().get(id), Some(&relation));
}

#[test]
fn controlled_group_phases_foreign_attachment_and_returns_in_host_untap() {
    let source = format!(
        "{}\n{}\n{}",
        test_support::CARDS,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ae11","name":"Generic Device","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ae12","name":"Generic Phase Aura","mana_cost":"{0}","layout":"normal","type_line":"Enchantment — Aura","oracle_text":"Enchant artifact or creature\nEnchanted permanent has phasing.","keywords":["Enchant"]}"#
    );
    let mut first = vec![test_support::FOREST; 12];
    first.push(AURA);
    let mut second = vec![test_support::FOREST; 12];
    second.push(SUBJECT);
    let mut engine = test_support::engine_with_card_source_and_opening(
        MatchId(*b"phase-group00001"),
        &source,
        &first,
        &second,
        3,
    );
    let mut driver = test_support::Driver::new();
    let subject = test_support::object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, SUBJECT);
    let timestamp = engine.state.next_timestamp;
    test_support::move_to_zone(
        &mut engine,
        subject,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: PlayerId(2),
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: 0.into(),
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        900,
    );
    let subject = test_support::object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    driver.enter_main(&mut engine);
    let aura = test_support::object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, AURA);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        aura,
        crate::game::Target::Object(subject),
    );
    driver.resolve(&mut engine);
    let aura = test_support::object_in(&engine, None, ZoneKind::Battlefield, AURA);
    let (relation_id, relation) = engine
        .state
        .relations()
        .iter()
        .find(|(_, relation)| {
            relation.kind == RelationKind::Attachment
                && relation.from == RelationEndpoint::Object(aura)
        })
        .map(|(id, relation)| (id, relation.clone()))
        .unwrap();
    // The foreign Aura phases indirectly, and must count toward bounded work.
    assert!(matches!(
        super::super::phasing::phase_out_controlled_permanents_for_state(
            &engine,
            &engine.state,
            PlayerId(2),
            1,
        ),
        Err(crate::game::EngineFault::InvalidResolutionEffect)
    ));
    let mutations = super::super::phasing::phase_out_controlled_permanents_for_state(
        &engine,
        &engine.state,
        PlayerId(2),
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    )
    .unwrap();
    assert!(matches!(
        engine.commit(
            driver.meta(&engine, PlayerId(1)),
            RulesSource::Rule(RuleTag(998)),
            mutations
        ),
        MagicOutcome::Committed(_)
    ));
    driver.next_command += 1;
    driver.checkpoint(&engine);
    assert!(phased(&engine, subject).0);
    assert!(
        phased(&engine, aura).0,
        "foreign attachment follows the host"
    );
    assert_eq!(engine.state.relations().get(relation_id), Some(&relation));
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert!(!phased(&engine, subject).0);
    assert!(!phased(&engine, aura).0);
    assert_eq!(engine.state.relations().get(relation_id), Some(&relation));
}

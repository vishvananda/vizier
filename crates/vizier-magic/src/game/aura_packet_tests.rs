//! Runtime counterexamples for attachment target requirements and dynamic control.
use super::test_support::{Driver, object_in};
use super::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
};
use crate::{
    CardPack,
    state::{RulesSource, ZoneKind},
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const RULE: &str = "00000000-0000-4000-8000-000000009380";
const FLAG: &str = "00000000-0000-4000-8000-000000009381";
const HOST: &str = "00000000-0000-4000-8000-000000009382";
const SPELL: &str = "00000000-0000-4000-8000-000000009383";
const AURA: &str = "00000000-0000-4000-8000-000000009384";
const BORROW: &str = "00000000-0000-4000-8000-000000009385";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn fixture(graveyard: bool) -> (MagicEngine, Driver, ObjectId, ObjectId, ObjectId) {
    let spell = if graveyard {
        "Return target creature card from your graveyard to your hand."
    } else {
        "Tap target creature."
    };
    let sources = [
        serde_json::json!({"oracle_id":RULE,"name":"Generic Target Requirement","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":"While an opponent is choosing targets as part of casting a spell they control or activating an ability they control, that player must choose at least one Flagbearer on the battlefield if able."}),
        serde_json::json!({"oracle_id":FLAG,"name":"Generic Natural Flagbearer","layout":"normal","mana_cost":"{0}","type_line":"Creature — Flagbearer","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":HOST,"name":"Generic Other Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"2","oracle_text":"{T}: Add {G}."}),
        serde_json::json!({"oracle_id":SPELL,"name":"Generic Targeting Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":spell}),
        serde_json::json!({"oracle_id":BORROW,"name":"Generic Temporary Control","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Gain control of target creature until end of turn. Untap that creature. It gains haste until end of turn."}),
        serde_json::json!({"oracle_id":AURA,"name":"Generic Monarch Control","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Flash\nEnchant creature\nThe monarch controls enchanted creature."}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let pack = CardPack::from_json_lines(&sources).unwrap();
    let target_zone = if graveyard {
        ZoneKind::Graveyard
    } else {
        ZoneKind::Battlefield
    };
    let mut cards = [
        (RULE, A, ZoneKind::Battlefield, None),
        (FLAG, B, target_zone, None),
        (HOST, B, target_zone, None),
        (SPELL, B, ZoneKind::Hand, None),
        (AURA, A, ZoneKind::Hand, None),
        (BORROW, B, ZoneKind::Hand, None),
    ]
    .into_iter()
    .map(|(oracle, owner, zone, attached_to)| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to,
    })
    .collect::<Vec<_>>();
    for player in [A, B] {
        cards.extend((0..4).map(|_| PuzzleCard {
            definition: pack.id_for_oracle(HOST).unwrap(),
            owner: player,
            zone: ZoneKind::Library,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([183; 16]),
        [183; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let flag = object_in(&engine, graveyard.then_some(B), target_zone, FLAG);
    let other = object_in(&engine, graveyard.then_some(B), target_zone, HOST);
    let spell = object_in(&engine, Some(B), ZoneKind::Hand, SPELL);
    driver.commit(&mut engine, A, MagicCommand::PassPriority);
    (engine, driver, flag, other, spell)
}

pub(crate) fn flagbearer_target_refusal_survives_checkpoint_and_accepts_a_flagbearer() {
    let (mut engine, mut driver, flag, other, spell) = fixture(false);
    let outcome = driver.submit(
        &mut engine,
        B,
        MagicCommand::CastSpell { object: spell },
        String::new(),
    );
    let MagicOutcome::Suspended(pending) = outcome else {
        panic!("{outcome:?}")
    };
    driver.checkpoint(&engine);
    let mut invalid = engine.clone();
    let rejected = invalid.submit(
        driver.meta(&engine, B),
        pending.choose_single(Target::Object(other)).unwrap(),
    );
    assert_eq!(
        rejected,
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    );
    driver.commit(
        &mut engine,
        B,
        pending.choose_single(Target::Object(flag)).unwrap(),
    );
    driver.resolve(&mut engine);
    assert!(
        matches!(&engine.state.objects().get(flag).unwrap().role, crate::state::ObjectRole::Permanent(permanent) if permanent.tapped)
    );
    assert!(
        matches!(&engine.state.objects().get(other).unwrap().role, crate::state::ObjectRole::Permanent(permanent) if !permanent.tapped)
    );
}

pub(crate) fn flagbearer_in_a_graveyard_does_not_constrain_a_graveyard_target() {
    let (mut engine, mut driver, _, other, spell) = fixture(true);
    driver.cast_target(&mut engine, B, spell, Target::Object(other));
    driver.resolve(&mut engine);
    assert!(engine.objects_in(engine.location(ZoneKind::Hand,Some(B))).iter().any(|object| engine.card_definition(*object) == engine.card_pack().id_for_oracle(HOST)));
}

pub(crate) fn monarch_transfer_back_to_base_controller_records_actual_control_time() {
    let (mut engine, mut driver, flag, host, _) = fixture(false);
    // Establish the Aura through the ordinary zone-move and attachment owners.
    let aura = object_in(&engine, Some(A), ZoneKind::Hand, AURA);
    driver.commit(&mut engine, B, MagicCommand::PassPriority);
    driver.cast_target(&mut engine, A, aura, Target::Object(host));
    driver.resolve(&mut engine);
    for player in [A, B, A] {
        let timestamp = engine.state.next_timestamp;
        let events = super::monarch::acquire(engine.rules_query(), player).unwrap();
        let starter = engine.priority_starter();
        let result = engine.commit_with_state_based(
            driver.meta(&engine, starter),
            RulesSource::Rule(super::monarch::RULE),
            events,
            starter,
        );
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
        driver.next_command += 1;
        let (controller, since) = crate::state::derive_controller_since(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            host,
        )
        .unwrap();
        assert_eq!(controller, Some(player));
        assert_eq!(since, Some(timestamp));
        let restored = MagicEngine::from_serialization_record(
            engine.card_pack().clone(),
            engine.serialization_record(),
        )
        .unwrap();
        assert_eq!(restored.controller(host), Some(player));
    }
    assert_reattached_monarch_control_time(&mut engine, &mut driver, host, flag);
    assert_newer_control_overrides_monarch(&mut engine, &mut driver, flag);
}

fn assert_reattached_monarch_control_time(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    host: ObjectId,
    flag: ObjectId,
) {
    use crate::state::{MagicEventKind, RelationEndpoint};
    let aura = object_in(engine, None, ZoneKind::Battlefield, AURA);
    let before = engine
        .state
        .relations()
        .iter()
        .find(|(_, relation)| relation.from == RelationEndpoint::Object(aura))
        .unwrap()
        .1
        .clone();
    let timestamp = engine.state.next_timestamp;
    let after = super::attached_object_move::rehome_attachment_to(
        engine,
        &before,
        aura,
        RelationEndpoint::Object(flag),
    )
    .unwrap();
    let events = vec![
        MagicEventKind::RelationRemoved {
            relation: before.id,
            before,
        },
        MagicEventKind::RelationCreated(after),
    ];
    let starter = engine.priority_starter();
    let result = engine.commit_with_state_based(
        driver.meta(engine, starter),
        RulesSource::Rule(super::monarch::RULE),
        events,
        starter,
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    driver.next_command += 1;
    for (object, expected_controller) in [(host, B), (flag, A)] {
        let (controller, since) = crate::state::derive_controller_since(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            object,
        )
        .unwrap();
        assert_eq!(controller, Some(expected_controller));
        assert!(
            since.unwrap() >= timestamp,
            "reattachment records a new control interval"
        );
    }
    driver.checkpoint(engine);
}

fn assert_newer_control_overrides_monarch(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    host: ObjectId,
) {
    use crate::state::{ContinuousLayer, EffectKind, MagicEventKind};
    while engine.priority_holder() != Some(B) {
        driver.pass_holder(engine);
    }
    let spell = object_in(engine, Some(B), ZoneKind::Hand, BORROW);
    driver.cast_target(engine, B, spell, Target::Object(host));
    driver.resolve(engine);
    assert_eq!(
        engine.controller(host),
        Some(B),
        "newer control effect follows the older Aura"
    );
    assert_eq!(
        engine.current_characteristics(host).unwrap().controller,
        Some(B)
    );
    driver.checkpoint(engine);
    let (effect, before) = engine.state.effects().iter().find(|(_, effect)| matches!(&effect.kind, EffectKind::Continuous(continuous) if continuous.parts.iter().any(|part| part.layer == ContinuousLayer::Control))).map(|(id, effect)| (id, effect.clone())).unwrap();
    let timestamp = engine.state.next_timestamp;
    let starter = engine.priority_starter();
    let result = engine.commit_with_state_based(
        driver.meta(engine, starter),
        RulesSource::Rule(super::monarch::RULE),
        vec![MagicEventKind::EffectRemoved {
            effect,
            before: Box::new(before),
        }],
        starter,
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    driver.next_command += 1;
    let (controller, since) = crate::state::derive_controller_since(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        host,
    )
    .unwrap();
    assert_eq!(
        controller,
        Some(A),
        "expired control exposes the active monarch Aura"
    );
    assert!(since.unwrap() >= timestamp);
    driver.checkpoint(engine);
}

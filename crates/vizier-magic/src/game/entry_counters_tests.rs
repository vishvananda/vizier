use crate::game::MagicEngine;
use crate::game::test_support::{CARDS, move_to_zone, setup_battlefield};
use crate::state::{GameInt, ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000005201";
const VICTIM: &str = "00000000-0000-4000-8000-000000005202";
const ARTIFACT: &str = "00000000-0000-4000-8000-000000005203";
const SOURCES: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000005201","name":"Generic Conditional Entry","layout":"normal","type_line":"Creature","mana_cost":"{0}","oracle_text":"Morbid — This creature enters with two +1/+1 counters on it if a creature died this turn.","power":"2","toughness":"4","keywords":["Morbid"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000005202","name":"Generic Creature Victim","layout":"normal","type_line":"Creature","mana_cost":"{0}","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000005203","name":"Generic Artifact Victim","layout":"normal","type_line":"Artifact","mana_cost":"{0}","oracle_text":"{T}: Add {C}."}"#,
);

fn counters(
    engine: &MagicEngine,
) -> std::collections::BTreeMap<crate::state::CounterKindId, GameInt> {
    let id = engine.pack.id_for_oracle(SUBJECT).unwrap();
    let abilities = engine
        .pack
        .abilities(id)
        .iter()
        .map(|a| a.id)
        .collect::<Vec<_>>();
    engine
        .rules_query()
        .entry_counters_for_abilities(&abilities, None, None, PlayerId(1), None)
        .unwrap()
}

pub(crate) fn morbid_entry_counts_creature_deaths_and_restores_the_history() {
    for (victim, destination, applies) in [
        (VICTIM, ZoneKind::Graveyard, true),
        (VICTIM, ZoneKind::Exile, false),
        (ARTIFACT, ZoneKind::Graveyard, false),
    ] {
        let (mut engine, _, _, _, opposing) = setup_battlefield(
            MatchId([52; 16]),
            &format!("{CARDS}\n{SOURCES}"),
            &[SUBJECT],
            &[victim],
        );
        assert!(counters(&engine).is_empty());
        move_to_zone(
            &mut engine,
            opposing[0],
            destination,
            (destination == ZoneKind::Graveyard).then_some(PlayerId(2)),
            ObjectRole::ZoneCard,
            1,
        );
        let result = counters(&engine);
        assert_eq!(
            result.values().map(|count| count.get()).sum::<i64>(),
            if applies { 2 } else { 0 }
        );
        let restored = MagicEngine::from_serialization_record(
            engine.card_pack().clone(),
            engine.serialization_record(),
        )
        .unwrap();
        assert_eq!(counters(&restored), result);
    }
}

#[test]
fn node_morbid_replacement_reads_only_creature_deaths() {
    use crate::game::test_support::{
        assert_recipient_roots, node_fixture_pack, setup_battlefield_with_pack,
    };
    let forest = r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}"#;
    let subject = r#"{"oracle_id":"00000000-0000-4000-8000-000000005201","name":"Node Morbid","layout":"normal","type_line":"Creature","mana_cost":"{0}","oracle_text":"Morbid — This creature enters with two +1/+1 counters on it if a creature died this turn.","power":"2","toughness":"4","keywords":["Morbid"]}"#;
    let victim = r#"{"oracle_id":"00000000-0000-4000-8000-000000005202","name":"Victim","layout":"normal","type_line":"Creature","mana_cost":"{0}","oracle_text":"","power":"1","toughness":"1"}"#;
    let artifact = r#"{"oracle_id":"00000000-0000-4000-8000-000000005203","name":"Artifact Victim","layout":"normal","type_line":"Artifact","mana_cost":"{0}","oracle_text":"Indestructible"}"#;
    let pack = node_fixture_pack(&format!("{forest}\n{subject}\n{victim}\n{artifact}"));
    for (victim, destination, expected) in [
        (VICTIM, ZoneKind::Graveyard, 2),
        (VICTIM, ZoneKind::Exile, 0),
        (ARTIFACT, ZoneKind::Graveyard, 0),
    ] {
        let (mut engine, _, _, _, opposing) =
            setup_battlefield_with_pack(MatchId([53; 16]), pack.clone(), &[SUBJECT], &[victim]);
        assert!(counters(&engine).is_empty());
        assert_recipient_roots(&engine);
        move_to_zone(
            &mut engine,
            opposing[0],
            destination,
            (destination == ZoneKind::Graveyard).then_some(PlayerId(2)),
            ObjectRole::ZoneCard,
            1,
        );
        assert_eq!(
            counters(&engine)
                .values()
                .map(|count| count.get())
                .sum::<i64>(),
            expected
        );
        assert_recipient_roots(&engine);
    }
}

#[test]
fn sunburst_and_kicked_entry_share_actual_mana_without_losing_either_replacement() {
    use crate::cardpack::entry_counter_context::EntryCounterContext;
    use crate::state::{CostComponentId, ManaKind, Payment, PaymentRecord, RuleTag, RulesSource};
    use vizier_content_magic::CounterKind;
    use vizier_core::EventSeq;
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000005204","name":"Generic Combined Entry","layout":"normal","type_line":"Artifact Creature","mana_cost":"{3}","oracle_text":"Sunburst\nKicker {1}\nIf this creature was kicked, it enters with two +1/+1 counters on it.","power":"1","toughness":"1","keywords":["Sunburst","Kicker"]}"#;
    let pack = crate::CardPack::from_json_lines(source).unwrap();
    let card = pack
        .id_for_oracle("00000000-0000-4000-8000-000000005204")
        .unwrap();
    let abilities = pack
        .abilities(card)
        .iter()
        .map(|a| a.id)
        .collect::<Vec<_>>();
    let payment = PaymentRecord {
        payments: [
            ManaKind::Blue,
            ManaKind::Blue,
            ManaKind::Green,
            ManaKind::Colorless,
        ]
        .into_iter()
        .map(|kind| Payment {
            requirement: CostComponentId(0),
            source: RulesSource::Rule(RuleTag(0)),
            produced_by: EventSeq(0),
            amount: GameInt::from(1),
            riders: Vec::new(),
            kind,
            snow: false,
            restrictions: Vec::new(),
        })
        .collect(),
    };
    for (kicked, expected) in [(false, 2), (true, 4)] {
        let context = EntryCounterContext {
            kicked,
            mana: super::super::mana_spent::CastingMana::from_payment(&payment),
            sunburst_counter: Some(CounterKind::PlusOnePlusOne),
            ..Default::default()
        };
        let result = pack
            .entry_counters_for_abilities(&abilities, &context, |_| Ok(false))
            .unwrap();
        assert_eq!(result.values().map(|n| n.get()).sum::<i64>(), expected);
    }
    let result = pack
        .entry_counters_for_abilities(&abilities, &EntryCounterContext::default(), |_| Ok(false))
        .unwrap();
    assert!(
        result.is_empty(),
        "uncast entry has neither replacement contribution"
    );
}

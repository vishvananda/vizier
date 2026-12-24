//! A cast that reaches the number a watcher names triggers it once, however
//! many other permanents there are (rules 603.2 and 700.14).
use super::{CardPack, MagicCommand, MagicOutcome, MatchId, PlayerId, ZoneKind, meta, object_in};
use crate::ManaAbilityActivation;
use crate::game::test_support::{crowded_engine, paid};

const WATCHER: &str = "00000000-0000-4000-8000-000000006311";
const ROCK: &str = "00000000-0000-4000-8000-000000006312";
const TRINKET: &str = "00000000-0000-4000-8000-000000006313";
const BYSTANDER: &str = "00000000-0000-4000-8000-000000006314";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006311","name":"Generic Expend Watcher","layout":"normal","type_line":"Artifact","oracle_text":"Whenever you expend 2, you gain 1 life.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006312","name":"Generic Mana Rock","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {C}{C}.","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006313","name":"Generic Trinket","layout":"normal","type_line":"Artifact Creature — Golem","mana_cost":"{2}","power":"1","toughness":"1","oracle_text":"","keywords":[]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000006314","name":"Generic Bystander","layout":"normal","type_line":"Creature","power":"3","toughness":"3","oracle_text":"","keywords":[]}"#,
);

#[test]
fn one_expend_watcher_among_a_thousand_others_triggers_once() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let group = |oracle, zone, count| (pack.id_for_oracle(oracle).unwrap(), zone, count);
    let groups = [
        group(WATCHER, ZoneKind::Battlefield, 1),
        group(ROCK, ZoneKind::Battlefield, 1),
        group(TRINKET, ZoneKind::Hand, 1),
        group(BYSTANDER, ZoneKind::Battlefield, 1_000),
    ];
    let mut engine = crowded_engine(MatchId([65; 16]), pack, &groups);
    let rock = object_in(&engine, None, ZoneKind::Battlefield, ROCK);
    let trinket = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, TRINKET);
    let mana = engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source: rock,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
    assert!(matches!(mana, MagicOutcome::Committed(_)), "{mana:?}");
    let outcome = engine.submit(
        meta(&engine, PlayerId(1), 2),
        MagicCommand::CastSpell { object: trinket },
    );
    // The payment spends the floating mana under the identity of the cast.
    let outcome = paid(&mut engine, outcome);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    // The spell and one trigger.
    assert_eq!(engine.project(PlayerId(1)).stack.len(), 2);
}

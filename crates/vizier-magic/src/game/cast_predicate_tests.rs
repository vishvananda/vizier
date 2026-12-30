use super::*;
use crate::game::MagicCommand;
use crate::game::test_support::{
    Driver, engine_with_cardpack_and_opening, node_fixture_pack, object_in,
};
use vizier_content_magic::{PermanentType, TargetPredicateInput};
use vizier_core::MatchId;
use vizier_rules::{KeywordFamilyFact, ObjectPredicate};

const DOCTOR: &str = "00000000-0000-4000-8000-00000000cf61";
const COMPANION: &str = "00000000-0000-4000-8000-00000000cf62";
const BOTH: &str = "00000000-0000-4000-8000-00000000cf63";
const OTHER: &str = "00000000-0000-4000-8000-00000000cf64";
const NONCREATURE: &str = "00000000-0000-4000-8000-00000000cf65";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000cf61","name":"Test Doctor","layout":"normal","mana_cost":"{0}","type_line":"Creature — Doctor","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000cf62","name":"Test Companion","layout":"normal","mana_cost":"{0}","type_line":"Legendary Creature — Human","oracle_text":"Doctor's companion (You can have two commanders if the other is the Doctor.)","keywords":["Doctor's companion"],"power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000cf63","name":"Test Doctor Companion","layout":"normal","mana_cost":"{0}","type_line":"Legendary Creature — Doctor","oracle_text":"Doctor's companion (You can have two commanders if the other is the Doctor.)","keywords":["Doctor's companion"],"power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000cf64","name":"Test Other Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","oracle_text":"","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000cf65","name":"Test Companion Artifact","layout":"normal","mana_cost":"{0}","type_line":"Legendary Artifact","oracle_text":"Doctor's companion (You can have two commanders if the other is the Doctor.)","keywords":["Doctor's companion"]}"#,
);

#[test]
fn cast_predicate_reads_only_current_stack_spell_qualities() {
    for (oracle, expected) in [
        (DOCTOR, true),
        (COMPANION, true),
        (BOTH, true),
        (OTHER, false),
        (NONCREATURE, false),
    ] {
        let pack = node_fixture_pack(CARDS);
        let doctor = pack.catalog().registries.subtypes.id_for("Doctor").unwrap();
        let predicate = ObjectPredicate::Any(vec![
            ObjectPredicate::Subtype(0),
            ObjectPredicate::All(vec![
                ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                ObjectPredicate::KeywordFamily(KeywordFamilyFact::DoctorsCompanion),
            ]),
        ]);
        let inputs = [TargetPredicateInput::Subtype(doctor)];
        let mut engine =
            engine_with_cardpack_and_opening(MatchId([61; 16]), pack, &[oracle], &[oracle], 1);
        let hand = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
        let opponent_hand = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, oracle);
        let source = ObjectReference::Live(hand);
        let query =
            RulesQuery::for_engine_flow(&engine, engine.state.active_flow_address()).unwrap();
        for card in [hand, opponent_hand] {
            assert!(!cast_spell_predicate_holds(
                query,
                PlayerId(1),
                &source,
                &ObjectReference::Live(card),
                (&predicate, &inputs),
                &[],
            ));
        }
        let mut driver = Driver::new();
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: hand },
        );
        let spell = engine.stack_objects()[0];
        let source = ObjectReference::Live(spell);
        let query =
            RulesQuery::for_engine_flow(&engine, engine.state.active_flow_address()).unwrap();
        assert_eq!(
            crate::game::evaluator::RuntimeQueries::object_has_keyword_family(
                &query,
                &source,
                KeywordFamilyFact::DoctorsCompanion
            ),
            Some(matches!(oracle, COMPANION | BOTH | NONCREATURE)),
            "keyword family for {oracle}"
        );
        assert_eq!(
            cast_spell_predicate_holds(
                query,
                PlayerId(1),
                &source,
                &source,
                (&predicate, &inputs),
                &[],
            ),
            expected,
            "{oracle}"
        );
        driver.resolve(&mut engine);
        let permanent = object_in(&engine, None, ZoneKind::Battlefield, oracle);
        let reference = ObjectReference::Live(permanent);
        let query =
            RulesQuery::for_engine_flow(&engine, engine.state.active_flow_address()).unwrap();
        assert!(!cast_spell_predicate_holds(
            query,
            PlayerId(1),
            &reference,
            &reference,
            (&predicate, &inputs),
            &[],
        ));
    }
}

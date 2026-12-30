//! Cast observer admission for a typed disjunction of spell qualities.
use super::super::lower_event;
use super::*;
use oracle_ir_grammar::model::mtg_types::SubType;
use vizier_content_magic::TargetObjectDomain;
use vizier_rules::{KeywordFamilyFact, ObjectPredicate};

fn filter() -> ir::ObjectFilter {
    use ir::ObjectFilter as F;
    F::AnyOf(vec![
        F::Subtype(SubType::Doctor),
        F::AllOf(vec![
            F::CardType(CardType::Creature),
            F::HasKeywordFamily(ir::KeywordFamily::DoctorsCompanion),
        ]),
    ])
}

fn cast(spells: ir::ObjectFilter, players: ir::PlayerSet) -> ir::EventSpec {
    ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players,
        spells,
    }
}

fn you() -> ir::PlayerSet {
    ir::PlayerSet::One(ir::PlayerRef::AbilityController)
}

fn expected() -> TargetSpecPredicate {
    TargetSpecPredicate::ObjectMatching {
        domain: TargetObjectDomain::Spell,
        predicate: ObjectPredicate::Any(vec![
            ObjectPredicate::Subtype(0),
            ObjectPredicate::All(vec![
                ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()),
                ObjectPredicate::KeywordFamily(KeywordFamilyFact::DoctorsCompanion),
            ]),
        ]),
        inputs: vec![crate::TargetSpecPredicateInput::Subtype("Doctor".into())],
    }
}

#[test]
fn controller_cast_keeps_the_full_spell_predicate() {
    let trigger = lower_event(&mut Lowering::default(), &cast(filter(), you())).unwrap();
    assert_eq!(trigger.spec.event, crate::TriggerEventKind::SpellCast);
    assert_eq!(trigger.spec.subject, crate::TriggerSubject::Any);
    assert_eq!(
        trigger.spec.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(trigger.spec.object_filter, Some(expected()));
    assert_eq!(trigger.spec.observation_condition, None);
    assert!(trigger.spec.additional_events.is_empty());
    assert!(trigger.alternatives.is_empty());
}

#[test]
fn companion_fact_composes_only_in_controller_cast_observers() {
    use ir::ObjectFilter as F;
    let companion = F::HasKeywordFamily(ir::KeywordFamily::DoctorsCompanion);
    let creature = F::CardType(CardType::Creature);
    let doctor = F::Subtype(SubType::Doctor);
    let supported = [
        companion.clone(),
        F::AllOf(vec![creature.clone(), companion.clone()]),
        F::AllOf(vec![companion.clone(), creature.clone()]),
        F::AnyOf(vec![companion.clone(), doctor.clone()]),
        F::AnyOf(vec![
            F::AllOf(vec![companion.clone(), creature.clone()]),
            doctor.clone(),
        ]),
        F::AnyOf(vec![
            doctor,
            F::AllOf(vec![creature, companion.clone()]),
            F::CardType(CardType::Artifact),
        ]),
    ];
    for candidate in supported {
        assert!(
            lower_event(&mut Lowering::default(), &cast(candidate.clone(), you())).is_ok(),
            "{candidate:?}"
        );
        assert!(spell_filter(&mut Lowering::default(), &candidate).is_err());
        assert!(
            lower_event(
                &mut Lowering::default(),
                &cast(candidate, ir::PlayerSet::All)
            )
            .is_err()
        );
    }
    assert!(!observed_quality(
        &ObjectPredicate::KeywordFamily(KeywordFamilyFact::Kicker),
        true
    ));
    assert!(!observed_quality(
        &ObjectPredicate::KeywordFamily(KeywordFamilyFact::DoctorsCompanion),
        false
    ));
}

#[test]
fn printed_card_lowers_to_the_same_controller_cast_observer() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "cf66067b-8f5e-46f6-9d61-cffb8875d858",
        "name": "Rose Noble", "layout": "normal", "mana_cost": "{3}{U}",
        "type_line": "Legendary Creature — Human", "power": "2", "toughness": "3",
        "keywords": ["Ward", "Doctor's companion"],
        "oracle_text": "Ward {2}\nWhenever you cast a Doctor spell or creature spell with doctor's companion, draw a card.\nDoctor's companion (You can have two commanders if the other is the Doctor.)"
    })).unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let trigger = card
        .abilities
        .iter()
        .filter_map(|a| a.spec.trigger.as_ref())
        .find(|t| t.event == crate::TriggerEventKind::SpellCast)
        .unwrap();
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(trigger.object_filter, Some(expected()));
    assert_eq!(trigger.observation_condition, None);
}

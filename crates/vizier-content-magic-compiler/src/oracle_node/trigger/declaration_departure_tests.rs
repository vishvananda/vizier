use super::*;
use oracle_ir_grammar::model::mtg_types::SubType;

fn declaration(by: ir::PlayerSet) -> ir::EventSpec {
    ir::EventSpec::Batch {
        event: Box::new(ir::EventSpec::Attack {
            attackers: ir::ObjectFilter::Subtype(SubType::God),
            by: Some(by),
            defenders: ir::AttackDefenders::Any,
        }),
        per: ir::BatchPer::Whole,
        count: None,
        including: None,
    }
}

fn death() -> ir::EventSpec {
    ir::EventSpec::ZoneChange {
        objects: ir::ObjectFilter::Subtype(SubType::God),
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
    }
}

#[test]
fn independent_declaration_and_departure_keep_both_filters_in_either_order() {
    let attack = declaration(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let expected_attack = lower_event(&mut Lowering::default(), &attack).unwrap();
    let expected_death = lower_event(&mut Lowering::default(), &death()).unwrap();
    assert_eq!(
        expected_attack.spec.subject,
        TriggerSubject::SimultaneousMatching
    );
    assert!(expected_attack.spec.object_filter.is_some());
    assert_eq!(
        expected_death.spec.controller_scope,
        TriggerControllerScope::Any
    );
    assert_eq!(
        expected_death.spec.object_filter,
        Some(TargetSpecPredicate::PermanentSubtype("God".to_owned()))
    );
    for (first, second, a, b) in [
        (attack.clone(), death(), &expected_attack, &expected_death),
        (death(), attack, &expected_death, &expected_attack),
    ] {
        let event = ir::EventSpec::AnyOf(vec![first, second]);
        let pair = lower_event(&mut Lowering::default(), &event).unwrap();
        assert_eq!(pair.spec, a.spec);
        assert_eq!(pair.alternatives.as_slice(), std::slice::from_ref(&b.spec));
        assert_eq!(pair.captures.as_deref(), Some(&[][..]));
    }
}

#[test]
fn declarations_cannot_overlap_or_lend_a_player_to_the_departure() {
    let own = declaration(ir::PlayerSet::One(ir::PlayerRef::AbilityController));
    let opponent = declaration(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController));
    for events in [
        vec![own.clone(), own.clone()],
        vec![own, death(), death()],
        vec![opponent.clone(), death()],
        vec![death(), opponent],
    ] {
        assert!(lower_event(&mut Lowering::default(), &ir::EventSpec::AnyOf(events)).is_err());
    }
}

#[test]
fn shared_controller_program_and_qualified_partner_survive_linking() {
    use crate::{CardDeckRestriction, OracleGrammarCompiler, PartnerAbility};
    use vizier_rules::{CounterKind, Operation, QueryKind};

    let text = "Whenever you attack with one or more Gods and whenever a God dies, you get an experience counter.\nAt the beginning of your end step, put a number of +1/+1 counters on target creature equal to the number of experience counters you have.\nPartner—Father & son (You can have two commanders if both have this ability.)";
    let mut source = super::super::tests::probe_source("Legendary Creature — God Warrior", text);
    source.keywords.push("Partner".to_owned());
    let rules = crate::default_ruleset().unwrap();
    let card = OracleGrammarCompiler::shared()
        .unwrap()
        .compile(&source, &rules)
        .unwrap();
    let [attack, death, end] = card.abilities.as_slice() else {
        panic!("expected two observers and one end step");
    };
    assert_eq!(attack.program, death.program);
    assert_eq!(attack.trigger_captures, Some(Vec::new()));
    assert_eq!(death.trigger_captures, Some(Vec::new()));
    let has_kind = |program: &vizier_rules::Program, kind: CounterKind| {
        program.operations.iter().any(
            |op| matches!(op, Operation::ConstInt { value, .. } if *value == kind.runtime_tag()),
        )
    };
    assert!(has_kind(&attack.program, CounterKind::Experience));
    assert!(has_kind(&end.program, CounterKind::PlusOnePlusOne));
    assert!(end.program.operations.iter().any(|op| matches!(
        op,
        Operation::Query {
            kind: QueryKind::ObjectCounterCount,
            ..
        }
    )));
    let rules = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &rules).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &rules).unwrap();
    let restrictions = &catalog.cards[0].deck_restrictions;
    assert!(restrictions.contains(&CardDeckRestriction::Partner(PartnerAbility::FatherAndSon)));
    assert!(!restrictions.contains(&CardDeckRestriction::Partner(PartnerAbility::Partner)));
}

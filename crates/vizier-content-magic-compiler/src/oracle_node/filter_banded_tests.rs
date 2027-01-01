use super::*;
use crate::oracle_node::{CompilePath, bindings::Bindings};
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_rules::{ContributionKind, ProgramKind};

fn battlefield(filter: ir::ObjectFilter) -> ir::ObjectSet {
    ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    }
}

#[test]
fn banded_operand_requires_a_source_binding_and_preserves_conjuncts() {
    let filter = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::BandedWith(ir::ObjectRef::Source),
        ir::ObjectFilter::Tapped,
    ]);
    let set = battlefield(filter);
    for bindings in [Bindings::with_source(), Bindings::with_departed_source()] {
        let mut scope = Scope {
            bindings,
            ..Scope::default()
        };
        assert!(
            banded_set(&mut Lowering::default(), &mut scope, &set)
                .unwrap()
                .is_ok()
        );
        let program = scope.emitter.finish(ProgramKind::TriggerResolution);
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::Select {
                selector: SelectorKind::RelatedObjectsOfObject,
                ..
            }
        )));
        assert!(
            program
                .operations
                .iter()
                .any(|op| matches!(op, Operation::SelectMatching {
            predicate: ObjectPredicate::All(parts), ..
        } if parts.iter().any(|p| matches!(p, ObjectPredicate::CardTypes(_)))
            && parts.contains(&ObjectPredicate::Tapped)))
        );
    }
    assert!(
        banded_set(&mut Lowering::default(), &mut Scope::default(), &set)
            .unwrap()
            .is_err()
    );
    let wrong = battlefield(ir::ObjectFilter::BandedWith(ir::ObjectRef::EventSubject));
    assert!(
        banded_set(&mut Lowering::default(), &mut Scope::default(), &wrong)
            .unwrap()
            .is_err()
    );
    let duplicate = battlefield(ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::BandedWith(ir::ObjectRef::Source),
        ir::ObjectFilter::BandedWith(ir::ObjectRef::Source),
    ]));
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(
        banded_set(&mut Lowering::default(), &mut scope, &duplicate)
            .unwrap()
            .is_err()
    );
    let disjunction = battlefield(ir::ObjectFilter::AnyOf(vec![
        ir::ObjectFilter::BandedWith(ir::ObjectRef::Source),
        ir::ObjectFilter::Tapped,
    ]));
    assert!(banded_set(&mut Lowering::default(), &mut scope, &disjunction).is_none());
    let ir::ObjectSet::Zone { filter, .. } = &disjunction else {
        unreachable!()
    };
    assert!(lower_filter(&mut Lowering::default(), &mut scope, filter).is_err());
}

#[test]
fn banded_attack_printed_card_emits_trigger_and_keyword_program() {
    let source = serde_json::from_str(r#"{"oracle_id":"8ddbe82b-7fc9-4b2c-85de-dc747adbb3ca","name":"Icatian Skirmishers","layout":"normal","mana_cost":"{3}{W}","type_line":"Creature — Human Soldier","oracle_text":"First strike; banding (Any creatures with banding, and up to one without, can attack in a band. Bands are blocked as a group. If any creatures with banding you control are blocking or being blocked by a creature, you divide that creature's combat damage, not its controller, among any of the creatures it's being blocked by or is blocking.)\nWhenever this creature attacks, all creatures banded with it gain first strike until end of turn.","keywords":["First strike","Banding"],"power":"1","toughness":"1"}"#).unwrap();
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|a| a.spec.trigger.is_some())
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackersDeclared);
    assert_eq!(trigger.subject, crate::TriggerSubject::Source);
    assert!(ability.spec.effects.is_empty());
    assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
    assert!(
        ability
            .program
            .operations
            .windows(2)
            .any(|ops| matches!(ops, [
        Operation::ConstInt { out, value },
        Operation::Select { selector: SelectorKind::RelatedObjectsOfObject, inputs, .. }
    ] if *value == ObjectRelationKind::CombatBandmate.runtime_tag() && inputs[1] == *out))
    );
    assert!(ability.program.operations.iter().any(|op| matches!(
        op,
        Operation::SelectMatching {
            predicate: ObjectPredicate::CardTypes(_),
            ..
        }
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::ConstInt { value, .. } if *value == crate::GrantedKeyword::FirstStrike.runtime_tag()
    )));
    assert!(ability.program.operations.iter().any(|op| matches!(op,
        Operation::ForEach { operations, .. } if operations.iter().any(|inner| matches!(inner,
            Operation::ConstDuration { value: vizier_rules::DurationKind::UntilEndOfTurn, .. }
        ))
    )));
    assert_eq!(ability.continuous_programs.len(), 1);
    assert!(
        ability.continuous_programs[0]
            .operations
            .iter()
            .any(|op| matches!(
                op,
                Operation::EmitContribution {
                    kind: ContributionKind::GrantKeyword,
                    ..
                }
            ))
    );
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

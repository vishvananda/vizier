//! The source's exact incarnation can be filtered without validating it as a target.
use super::{
    bindings::{Bindings, Scope},
    context::Lowering,
    objects::{self, Objects},
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{Operation, ProgramKind};

#[test]
fn source_in_exile_reads_the_source_and_filters_its_incarnation() {
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    let source = ir::ObjectSet::InZone {
        objects: Box::new(ir::ObjectSet::One(ir::ObjectRef::Source)),
        zone: ir::EventZone::Exile,
    };
    assert!(matches!(
        objects::lower_objects(&mut Lowering::default(), &mut scope, &source),
        Ok(Objects::Set(_, 1))
    ));
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(
        !program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ValidateTarget { .. }))
    );
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    let mut unbound = Scope::default();
    let mut lowering = Lowering::default();
    assert!(objects::lower_objects(&mut lowering, &mut unbound, &source).is_err());
    assert_eq!(lowering.into_refusals()[0].form, "ObjectRef::Source");
    let hand = ir::ObjectSet::InZone {
        objects: Box::new(ir::ObjectSet::One(ir::ObjectRef::Source)),
        zone: ir::EventZone::Hand,
    };
    let mut bound = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(objects::lower_objects(&mut Lowering::default(), &mut bound, &hand).is_err());
    let target = bound.emitter.target(vizier_rules::ValueType::Target);
    bound.bindings.bind_target(0, 0, target, true);
    let non_source = ir::ObjectSet::InZone {
        objects: Box::new(ir::ObjectSet::One(ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        })),
        zone: ir::EventZone::Exile,
    };
    // A set of one target is filtered by the zone that holds it.
    assert!(objects::lower_objects(&mut Lowering::default(), &mut bound, &non_source).is_ok());
}

#[test]
fn multi_zone_line_has_both_zone_bound_activations() {
    use crate::oracle_node::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"f016ad56-4f73-4091-a1c2-937782642ecb","name":"Mister Immortal","layout":"normal","mana_cost":"{1}{G}","type_line":"Legendary Creature — Mutant Hero","power":"2","toughness":"1","oracle_text":"{2}{G}: Return this card from your graveyard or from exile to the battlefield tapped."}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let activations = card
        .abilities
        .iter()
        .filter(|a| a.spec.kind == crate::AbilityKind::Activated)
        .collect::<Vec<_>>();
    assert_eq!(activations.len(), 2);
    for zone in [crate::AbilityZone::Graveyard, crate::AbilityZone::Exile] {
        assert!(activations.iter().any(|a| a.spec.active_zones == [zone]));
    }
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn exile_source_lowering_links_without_whole_program_validation() {
    use crate::oracle_node::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"00000000-0000-4000-8000-00000000ca70","name":"Exile Witness","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Mutant","power":"2","toughness":"1","oracle_text":"{0}: Put this card from exile onto the battlefield tapped. Activate only as a sorcery."}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

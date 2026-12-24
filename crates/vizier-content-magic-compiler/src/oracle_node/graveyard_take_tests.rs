//! Top-of-graveyard selection preserves the region's order.
use super::{
    bindings::{Bindings, Extent, Scope},
    context::Lowering,
    objects::{self, Objects},
};
use oracle_ir_grammar::model::ir;

fn take(from: ir::SequenceEnd, filter: ir::ObjectFilter, count: ir::Expr) -> ir::ObjectSet {
    ir::ObjectSet::Take {
        objects: Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                zone: ir::EventZone::Graveyard,
            },
            kind: ir::ObjectKind::Card,
            filter,
        }),
        count,
        from,
    }
}

#[test]
fn a_bounded_top_segment_is_read_before_any_effect() {
    use vizier_rules::{Operation, SelectorKind};
    let top = take(
        ir::SequenceEnd::Top,
        ir::ObjectFilter::Any,
        ir::Expr::Constant(1),
    );
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(matches!(
        objects::lower_objects(&mut Lowering::default(), &mut scope, &top),
        Ok(Objects::Set(_, 1))
    ));
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::TopObjectsInRegion,
            maximum: 1,
            ..
        }
    )));
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    // The other end of the zone has its own selector.
    let bottom = take(
        ir::SequenceEnd::Bottom,
        ir::ObjectFilter::Any,
        ir::Expr::Constant(1),
    );
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(matches!(
        objects::lower_objects(&mut Lowering::default(), &mut scope, &bottom),
        Ok(Objects::Set(_, 1))
    ));
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::BottomObjectsInRegion,
            maximum: 1,
            ..
        }
    )));
    vizier_rules::verify(&program, &vizier_rules::NativeRegistry::default()).unwrap();
    for invalid in [
        take(
            ir::SequenceEnd::Top,
            ir::ObjectFilter::Any,
            ir::Expr::Constant(i64::from(crate::MAXIMUM_BOUNDED_ITEMS) + 1),
        ),
        take(
            ir::SequenceEnd::Top,
            ir::ObjectFilter::Any,
            ir::Expr::AnnouncedX,
        ),
        take(
            ir::SequenceEnd::Top,
            ir::ObjectFilter::Token,
            ir::Expr::Constant(1),
        ),
    ] {
        assert!(
            objects::lower_objects(&mut Lowering::default(), &mut Scope::default(), &invalid)
                .is_err()
        );
    }
    // The graveyard keeps its order (rule 404.2), so two cards are a segment
    // too.
    let two = take(
        ir::SequenceEnd::Top,
        ir::ObjectFilter::Any,
        ir::Expr::Constant(2),
    );
    let mut scope = Scope {
        bindings: Bindings::with_source(),
        ..Scope::default()
    };
    assert!(matches!(
        objects::lower_objects(&mut Lowering::default(), &mut scope, &two),
        Ok(Objects::Set(_, 2))
    ));
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::TopObjectsInRegion,
            maximum: 2,
            ..
        }
    )));
    // After an effect of an earlier step, the order can have changed
    // (rule 608.2c).
    let mut step = Scope {
        extent: Extent::Step,
        ..Scope::default()
    };
    super::operation::apply(
        &mut step,
        vizier_rules::ActionKind::EndTheTurn,
        Vec::new(),
        1,
    );
    assert!(objects::lower_objects(&mut Lowering::default(), &mut step, &top).is_err());
}

#[test]
fn soldevi_digger_lowers_and_links_through_nodes() {
    use crate::oracle_node::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"b526962e-be8a-4803-b038-57869bb96751","name":"Soldevi Digger","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"{2}: Put the top card of your graveyard on the bottom of your library."}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn optional_target_library_moves_use_the_singleton_group() {
    use crate::oracle_node::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"26d6a089-b867-4b89-be8e-2ad11bff0d64","name":"Meldweb Curator","layout":"normal","mana_cost":"{3}{U}","type_line":"Creature — Phyrexian Wizard","power":"3","toughness":"4","oracle_text":"When this creature enters, put up to one target instant or sorcery card from your graveyard on top of your library."}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    let ability = &card.abilities[0];
    assert_eq!(
        (
            ability.spec.targets[0].minimum,
            ability.spec.targets[0].maximum
        ),
        (0, 1)
    );
    let program = &ability.program;
    assert!(
        program
            .operations
            .iter()
            .any(|op| matches!(op, vizier_rules::Operation::ForEach { maximum: 1, .. }))
    );
    let operations = program
        .operations
        .iter()
        .find_map(|op| {
            if let vizier_rules::Operation::ForEach { operations, .. } = op {
                Some(operations)
            } else {
                None
            }
        })
        .unwrap();
    let owner = operations
        .iter()
        .find_map(|op| {
            if let vizier_rules::Operation::Query {
                out,
                kind: vizier_rules::QueryKind::Owner,
                ..
            } = op
            {
                Some(*out)
            } else {
                None
            }
        })
        .unwrap();
    assert!(operations.iter().any(|op| matches!(op,
        vizier_rules::Operation::ResolveRegion { kind: vizier_rules::RegionKind::Library, owner: Some(player), .. } if *player == owner)));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[test]
fn flying_creature_with_optional_graveyard_target_compiles_through_nodes() {
    use crate::oracle_node::CompilePath;
    let source = serde_json::from_str(r#"{"oracle_id":"3dadb654-6191-4ad3-8315-46f5613fbc01","name":"Biblioplex Assistant","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Construct","power":"2","toughness":"1","keywords":["Flying"],"oracle_text":"Flying\nWhen this creature enters, put up to one target instant or sorcery card from your graveyard on top of your library."}"#).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let ruleset = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &ruleset);
    assert_eq!(path, CompilePath::Node, "{card:?}");
    let card = card.unwrap();
    assert!(card.abilities.iter().any(|ability| {
        ability
            .spec
            .targets
            .iter()
            .any(|target| target.minimum == 0 && target.maximum == 1)
    }));
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

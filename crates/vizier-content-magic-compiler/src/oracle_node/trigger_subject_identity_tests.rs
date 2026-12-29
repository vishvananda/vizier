use super::{Lowering, ir};

#[test]
fn joined_source_identity_is_bound_in_the_resolution_frame() {
    use vizier_rules::{ObjectPredicate, Operation, ValueType};
    let ability: ir::Ability = serde_json::from_str(r#"{"args":{"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"args":{"operation":{"args":{"affected":{"Objects":{"args":{"filter":{"args":[{"args":"Creature","kind":"CardType"},{"args":{"args":{"kind":"Source"},"kind":"SameObject"},"kind":"Not"}],"kind":"AllOf"},"kind":"Permanent","scope":{"Shared":"Battlefield"}},"kind":"Zone"}},"changes":[{"args":{"power":{"args":1,"kind":"Constant"},"toughness":{"args":1,"kind":"Constant"}},"kind":"SetBasePowerToughness"}],"duration":"EndOfTurn","evaluation":"Snapshot","source":{"kind":"Source"}},"kind":"CreateContinuousEffect"},"result":4294967295},"kind":"Effect"}]},"event":{"AnyOf":[{"ZoneChange":{"from":"Battlefield","objects":{"args":"HauntedBySource","kind":"State"},"to":"Graveyard"}},{"ZoneChange":{"from":null,"objects":{"args":{"kind":"Source"},"kind":"SameObject"},"to":"Battlefield"}}]},"intervening_if":null,"limits":{"per_turn":null,"total":null},"resolution_exception":null},"kind":"Triggered"}"#).unwrap();
    let node = super::super::frame::lower_ability(&mut Lowering::default(), &ability).unwrap();
    let super::super::NodeAbility::Triggered(triggered) = node else {
        panic!("trigger")
    };
    let program = &triggered.body.program;
    let marker = super::super::emit::EXPLICIT_SOURCE;
    assert!(program.captures.contains(&marker));
    let source = program
        .operations
        .iter()
        .find_map(|operation| {
            let Operation::Capture { capture_tag, value } = operation else {
                return None;
            };
            (*capture_tag == marker.tag).then_some(*value)
        })
        .expect("source identity capture");
    assert_eq!(source.value_type, ValueType::Object);
    assert!(program.parameters.contains(&source));
    assert!(program.operations.iter().any(|operation| {
        let Operation::SelectMatching {
            predicate: ObjectPredicate::All(parts),
            inputs,
            ..
        } = operation
        else {
            return false;
        };
        inputs.contains(&source)
            && parts.iter().any(|part| {
                matches!(part,
                ObjectPredicate::Not(inner) if **inner == ObjectPredicate::SameObject(0))
            })
    }));
    assert!(
        !program
            .operations
            .iter()
            .any(|op| matches!(op, Operation::ValidateTarget { target, .. } if *target == source))
    );
    vizier_rules::verify(program, &vizier_rules::NativeRegistry::default()).unwrap();
}

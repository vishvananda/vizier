//! Pinned v248 reading: the revealed Forest controls only combat removal.

use super::{
    CompilePath,
    context::Lowering,
    frame::{self, NodeAbility},
};
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CombatMembershipKind, IntegerComparison, ObjectPredicate, Operation, Program,
    ProposalKind, QueryKind, RegionKind, SelectorKind, ValueType,
};

const READING: &str = r#"{"abilities":[{"args":{"announcement":{"modes":null,"targets":[]},"body":{"instructions":[{"args":{"operation":{"args":{"objects":{"args":{"count":{"args":1,"kind":"Constant"},"from":"Top","objects":{"args":{"filter":{"kind":"Any"},"kind":"Card","scope":{"Players":{"players":{"args":{"kind":"AbilityController"},"kind":"One"},"zone":"Library"}}},"kind":"Zone"}},"kind":"Take"}},"kind":"Reveal"},"result":0},"kind":"Effect"},{"args":{"condition":{"args":{"left":{"args":{"args":{"filter":{"args":"Forest","kind":"Subtype"},"objects":{"args":0,"kind":"Observed"}},"kind":"Matching"},"kind":"CountObjects"},"test":{"args":{"comparison":"GreaterOrEqual","value":{"args":1,"kind":"Constant"}},"kind":"Compare"}},"kind":"Compare"},"otherwise":{"instructions":[]},"then":{"instructions":[{"args":{"operation":{"args":{"action":{"RemoveFromCombat":{"object":{"kind":"EventSubject"}}},"actor":{"args":{"kind":"AbilityController"},"kind":"One"}},"kind":"Keyword"},"result":4294967295},"kind":"Effect"}]}},"kind":"If"},{"args":{"operation":{"args":{"destination":{"Library":{"arrival":{"counters":[],"states":[]},"order":"DestinationDefault","position":"Bottom"}},"objects":{"args":0,"kind":"Observed"},"qualifiers":[]},"kind":"Move"},"result":4294967294},"kind":"Effect"}]},"event":{"Attack":{"attackers":{"args":"Creature","kind":"CardType"},"by":null,"defenders":{"PlayersAndPlaneswalkers":{"args":{"kind":"AbilityController"},"kind":"One"}}}},"intervening_if":null,"limits":{"per_turn":null,"total":null},"resolution_exception":null},"kind":"Triggered"}],"characteristics":{"card_types":["Enchantment"],"color_indicator":[],"defense":null,"loyalty":null,"mana_cost":[{"Generic":3},{"Color":"Green"},{"Color":"Green"}],"power_toughness":null,"subtypes":[],"supertypes":[]},"name":"Lost in the Woods","schema_version":248}"#;
const SOURCE: &str = r#"{"id":"5865603c-0a5e-45c3-84e3-2dc3b4cf0cf7","oracle_id":"a354b7f3-bfd0-47c6-bb16-1a5f8e26467d","name":"Lost in the Woods","original_set_codes":[],"layout":"normal","mana_cost":"{3}{G}{G}","type_line":"Enchantment","oracle_text":"Whenever a creature attacks you or a planeswalker you control, reveal the top card of your library. If it's a Forest card, remove that creature from combat. Then put the revealed card on the bottom of your library.","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["G"],"color_identity":["G"],"color_indicator":null,"games":["paper","mtgo"],"set":"dka","collector_number":"123","scryfall_uri":"https://scryfall.com/card/dka/123/lost-in-the-woods?utm_source=api","all_parts":[],"card_faces":[]}"#;

// The intermediate zone filter retains only the revealed cards still in
// the same library that supplied the original top-card selection.
fn in_same_library(
    ops: &[Operation],
    before: usize,
    set: vizier_rules::Register,
    revealed: vizier_rules::Register,
) -> bool {
    let owner = ops[..before].iter().find_map(|op| {
        let Operation::Select {
            out,
            selector: SelectorKind::TopObjectsInRegion,
            inputs,
            ..
        } = op
        else {
            return None;
        };
        if *out != revealed {
            return None;
        }
        let region = inputs.first()?;
        ops[..before].iter().find_map(|op| {
            let Operation::ResolveRegion {
                out,
                kind: RegionKind::Library,
                owner: Some(owner),
            } = op
            else {
                return None;
            };
            (out == region).then_some(*owner)
        })
    });
    ops[..before].iter().enumerate().any(|(index, op)| {
        let Operation::Select {
            out,
            selector: SelectorKind::ObjectsInSetInRegion,
            inputs,
            ..
        } = op
        else {
            return false;
        };
        let [source, region] = inputs.as_slice() else {
            return false;
        };
        *out == set
            && *source == revealed
            && ops[..index].iter().any(|op| {
                matches!(op,
            Operation::ResolveRegion { out, kind: RegionKind::Library, owner: Some(found) }
                if out == region && Some(*found) == owner && owner.is_some())
            })
    })
}

fn check_program(program: &Program) {
    let ops = &program.operations;
    let (selection_index, revealed) = ops
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            if let Operation::Select {
                out,
                selector: SelectorKind::TopObjectsInRegion,
                inputs,
                maximum: 1,
            } = op
            {
                let [region, count] = inputs.as_slice() else {
                    return None;
                };
                let library = ops[..index].iter().any(|op| {
                    matches!(op,
                        Operation::ResolveRegion { out, kind: RegionKind::Library, owner: Some(owner) }
                            if out == region && program.parameters.contains(owner)
                                && owner.value_type == ValueType::Player)
                });
                let one = ops[..index].iter().any(|op| {
                    matches!(op,
                Operation::ConstInt { out, value: 1 } if out == count)
                });
                (library && one).then_some((index, *out))
            } else {
                None
            }
        })
        .expect("one card from the top of a library");
    let reveal = ops.iter().position(|op| matches!(op,
        Operation::ProposeEvent { kind: ProposalKind::Reveal, inputs } if inputs.first() == Some(&revealed)
    )).expect("reveal the selected set");
    let (matching_index, matching) = ops
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            if let Operation::SelectMatching {
                out,
                objects,
                predicate: ObjectPredicate::Subtype(subtype),
                inputs,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            } = op
            {
                let subtype = inputs.get(usize::from(*subtype))?;
                let forest = ops[..index].iter().any(|op| {
                    matches!(op,
                Operation::ConstSubtype { out, value } if out == subtype && value == "Forest")
                });
                (in_same_library(ops, index, *objects, revealed) && forest).then_some((index, *out))
            } else {
                None
            }
        })
        .expect("filter that same revealed set for Forest");
    let size = ops
        .iter()
        .find_map(|op| {
            let Operation::Query {
                out,
                kind: QueryKind::ObjectSetSize,
                inputs,
            } = op
            else {
                return None;
            };
            (inputs.as_slice() == [matching]).then_some(*out)
        })
        .expect("count the Forests");
    let (compare_index, condition) = ops
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            let Operation::CompareInt {
                out,
                comparison: IntegerComparison::GreaterThanOrEqual,
                left,
                right,
            } = op
            else {
                return None;
            };
            (*left == size
                && ops[..index]
                    .iter()
                    .any(|op| matches!(op, Operation::ConstInt { out, value: 1 } if out == right)))
            .then_some((index, *out))
        })
        .expect("at least one Forest");
    let (branch_index, then_ops) = ops
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            let Operation::If {
                condition: test,
                then_operations,
                else_operations,
            } = op
            else {
                return None;
            };
            (*test == condition && else_operations.is_empty()).then_some((index, then_operations))
        })
        .expect("conditional removal with an empty else");
    let inputs = then_ops
        .iter()
        .find_map(|op| {
            let Operation::ApplyAction {
                kind: ActionKind::ChangeCombatMembership,
                inputs,
                ..
            } = op
            else {
                return None;
            };
            Some(inputs)
        })
        .expect("remove the attacker inside the Forest branch");
    let [change, objects] = inputs.as_slice() else {
        panic!("{inputs:?}")
    };
    assert!(then_ops.iter().any(|op| matches!(op,
        Operation::ConstCombatMembership { out, value: CombatMembershipKind::Remove } if out == change)));
    let attackers: Vec<_> = program
        .parameters
        .iter()
        .filter(|parameter| parameter.value_type == ValueType::Object)
        .collect();
    let [attacker] = attackers.as_slice() else {
        panic!("one attacker parameter: {program:?}")
    };
    // The trigger supplies its event subject directly as the attacker object.
    assert!(then_ops.iter().any(|op| matches!(op,
        Operation::AsObjectSet { out, input } if out == objects && input == *attacker)));

    let movement_index = ops.iter().enumerate().find_map(|(index, op)| {
        let Operation::ForEach { collection, item, maximum: 1, operations, .. } = op else { return None };
        if !in_same_library(ops, index, *collection, revealed) { return None }
        let target = operations.iter().find_map(|op| {
            let Operation::AsTarget { out, input } = op else { return None };
            (input == item).then_some(*out)
        })?;
        operations.iter().any(|op| matches!(op,
            Operation::ApplyAction { kind: ActionKind::PlaceTargetAtLibraryBottom, inputs, .. }
                if inputs.first() == Some(&target)
                    && inputs.get(1).is_some_and(|region| operations.iter().any(|op| matches!(op,
                        Operation::ResolveRegion { out, kind: RegionKind::Library, owner: Some(owner) } if out == region
                            && operations.iter().any(|op| matches!(op,
                                Operation::Query { out, kind: QueryKind::Owner, inputs } if out == owner && inputs.as_slice() == [target])))))
        )).then_some(index)
    }).expect("unconditional bottom move of the revealed set");
    assert!(
        selection_index < reveal
            && reveal < matching_index
            && matching_index < compare_index
            && compare_index < branch_index
            && branch_index < movement_index,
        "{program:?}"
    );
}

#[test]
fn lost_in_the_woods_v248_reveals_tests_and_bottoms_the_same_card() {
    let card: ir::Card = serde_json::from_str(READING).expect("complete v248 card");
    let [ability] = card.abilities.as_slice() else {
        panic!("one printed ability")
    };
    let NodeAbility::Triggered(node) = frame::lower_ability(&mut Lowering::default(), ability)
        .expect("the pinned typed ability lowers")
    else {
        panic!("triggered ability")
    };
    assert_eq!(
        node.trigger.spec.event,
        crate::TriggerEventKind::AttackersDeclared
    );
    assert_eq!(
        node.trigger.spec.subject,
        crate::TriggerSubject::AttackerAgainstController
    );
    check_program(&node.body.program);

    let source: crate::CardSource = serde_json::from_str(SOURCE).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{result:?}");
    let card = result.expect("printed card compiles");
    let [ability] = card.abilities.as_slice() else {
        panic!("one compiled ability")
    };
    assert_eq!(ability.spec.trigger.as_ref(), Some(&node.trigger.spec));
    check_program(&ability.program);
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    linked.verify(&ability.program).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

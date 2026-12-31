//! Printed spells that attach Equipment to the tokens they just made.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::GrantedKeyword;
use vizier_rules::{
    ActionKind, DurationKind, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, Register, ValueType,
};

use super::CompilePath;
use super::bindings::Scope;
use super::context::Lowering;

fn printed(name: &str, id: &str, mana: &str, text: &str, keywords: &[&str]) -> crate::CompiledCard {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": id,
        "name": name,
        "layout": "normal",
        "mana_cost": mana,
        "type_line": "Sorcery",
        "oracle_text": text,
        "keywords": keywords,
    }))
    .expect("printed card");
    let compiler = crate::OracleGrammarCompiler::shared().expect("grammar");
    let rules = crate::default_ruleset().expect("ruleset");
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap_or_else(|_| panic!("{:?}", compiler.audit_nodes(&source)));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).expect("link");
    let catalog = crate::build_catalog(vec![card.clone()], &linked).expect("catalog");
    vizier_content_magic::validate_catalog(&catalog, &linked).expect("verified catalog");
    card
}

fn creation_and_attachment(
    card: &crate::CompiledCard,
) -> (&crate::CompiledAbility, Register, usize) {
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.program.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::ProposeEventWithResult {
                        kind: ProposalKind::CreateToken,
                        ..
                    }
                )
            })
        })
        .expect("spell with a creation receipt");
    let (creation_index, created) = ability
        .program
        .operations
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            let Operation::ProposeEventWithResult {
                out,
                kind: ProposalKind::CreateToken,
                ..
            } = op
            else {
                return None;
            };
            Some((index, *out))
        })
        .expect("created tokens");
    assert_eq!(created.value_type, ValueType::ObjectSet);

    let (attachment_index, item, operations) = ability
        .program
        .operations
        .iter()
        .enumerate()
        .find_map(|(index, op)| {
            let Operation::ForEach {
                collection,
                item,
                operations,
                maximum,
                authority: vizier_rules::IterationAuthority::FiniteCollection,
            } = op
            else {
                return None;
            };
            (*collection == created
                && (1..=MAXIMUM_BOUNDED_ITEMS).contains(maximum)
                && operations.iter().any(|op| {
                    matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::AttachObjects,
                            ..
                        }
                    )
                }))
            .then_some((index, *item, operations))
        })
        .expect("visit each actual token");
    assert!(creation_index < attachment_index);
    let mut target = None;
    let mut chosen = None;
    let mut offered = false;
    for op in operations {
        if let Operation::AsTarget { out, input } = op
            && *input == item
        {
            target = Some(*out);
        } else if let Operation::ApplyAction {
            kind: ActionKind::ObjectSelection,
            inputs,
            continuation_slot: Some(_),
            ..
        } = op
        {
            let [actor, domain, maximum, required] = inputs.as_slice() else {
                panic!("optional object choice")
            };
            assert_eq!(actor.value_type, ValueType::Player);
            assert_eq!(domain.value_type, ValueType::ObjectSet);
            assert_ne!(*domain, created);
            assert!(
                operations
                    .iter()
                    .any(|op| matches!(op, Operation::ConstInt{out,value:1} if out==maximum))
            );
            assert!(
                operations
                    .iter()
                    .any(|op| matches!(op, Operation::ConstBool{out,value:false} if out==required))
            );
            offered = true;
        } else if offered
            && let Operation::LoadCapture {
                out,
                capture_tag: vizier_rules::SELECTED_OBJECTS_CAPTURE,
            } = op
        {
            chosen = Some(*out);
        } else if let Operation::ApplyAction {
            kind: ActionKind::AttachObjects,
            inputs,
            item_bound: 1,
            ..
        } = op
        {
            assert_eq!(
                inputs.as_slice(),
                &[
                    chosen.expect("selected Equipment"),
                    target.expect("current host")
                ]
            );
            return (ability, created, attachment_index);
        }
    }
    panic!("attach at most one chosen Equipment to this token")
}

#[test]
fn reckless_crew_attaches_to_its_created_dwarves() {
    let card = printed(
        "Reckless Crew",
        "ced584a8-7548-4b4e-8ccf-04b66d255539",
        "{3}{R}",
        "Create X 2/1 red Dwarf Berserker creature tokens, where X is the number of Vehicles you control plus the number of Equipment you control. For each of those tokens, you may attach an Equipment you control to it.",
        &[],
    );
    let (ability, _, _) = creation_and_attachment(&card);
    assert!(!ability.keywords.contains(&GrantedKeyword::Haste));
}

#[test]
fn goldwardens_gambit_grants_haste_before_its_attachment_choices() {
    let card = printed(
        "Goldwardens' Gambit",
        "cf113674-f809-4b97-9e8d-e22385446ddb",
        "{6}{R}{R}",
        "Affinity for Equipment (This spell costs {1} less to cast for each Equipment you control.)\nCreate five 2/2 red Rebel creature tokens. They gain haste until end of turn. For each of those tokens, you may attach an Equipment you control to it.",
        &["Affinity"],
    );
    let (ability, created, attachment_index) = creation_and_attachment(&card);
    assert!(ability.keywords.contains(&GrantedKeyword::Haste));
    let haste_index = ability
        .program
        .operations
        .iter()
        .position(|op| {
            let Operation::ForEach {
                collection,
                operations,
                ..
            } = op
            else {
                return false;
            };
            *collection == created
                && operations.iter().any(|op| {
                    matches!(
                        op,
                        Operation::ConstDuration {
                            value: DurationKind::UntilEndOfTurn,
                            ..
                        }
                    )
                })
                && operations.iter().any(|op| {
                    matches!(
                        op,
                        Operation::ApplyAction {
                            kind: ActionKind::CreateContinuousEffect,
                            ..
                        }
                    )
                })
        })
        .expect("end-of-turn effect on each created token");
    let creation_index = ability
        .program
        .operations
        .iter()
        .position(|op| {
            matches!(op, Operation::ProposeEventWithResult {
            out, kind: ProposalKind::CreateToken, ..
        } if *out == created)
        })
        .expect("creation before haste");
    assert!(creation_index < haste_index && haste_index < attachment_index);
}

#[test]
fn an_unbound_creation_receipt_is_refused() {
    let mut scope = Scope::default();
    let objects = ir::ObjectSet::Created(ir::ResultId(7));
    assert!(
        super::tokens::created::set(&mut Lowering::default(), &mut scope, &objects, 7).is_err()
    );
}

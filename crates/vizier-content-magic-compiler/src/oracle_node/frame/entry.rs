use super::{NodeBody, NodeTrigger, ir};
use crate::TriggerCapture;

/// An entry may need a fact about the spell that became the permanent.
/// Accept exactly one binding and preserve the trigger's other predicates.
pub(super) fn capture(
    lowering: &mut super::Lowering,
    entry: &mut NodeTrigger,
    ability: &ir::Ability,
) -> Option<NodeBody> {
    let ir::Ability::Triggered {
        intervening_if,
        limits,
        announcement,
        body,
        ..
    } = ability
    else {
        return None;
    };
    if entry.spec.from_zone.is_some()
        || entry.spec.subject != crate::TriggerSubject::Source
        || !entry.alternatives.is_empty()
        || entry.captures.is_some()
        || !announcement.targets.is_empty()
        || announcement.modes.is_some()
    {
        return None;
    }
    if let Some(count) = super::super::spent_mana::conditional_discard(body) {
        entry.captures = Some(vec![TriggerCapture::ZoneChangePredecessor]);
        entry.optional_resolution = true;
        return Some(NodeBody::from_program(
            vizier_content_magic::converge_entry_draw_program::program(i64::from(count)),
        ));
    }
    if intervening_if.is_some() || limits.total.is_some() || limits.per_turn.is_some() {
        return None;
    }
    if lowering.emerge.is_some()
        && lowering.origin == crate::oracle_node::context::AbilityOrigin::Printed
        && let Some(tokens) = emerge_tokens(lowering, body)
    {
        entry.captures = Some(vec![TriggerCapture::ZoneChangePredecessor]);
        return Some(tokens);
    }
    if !entry.optional_resolution
        && let Some(node) = super::super::energy_payment::lower(body)
    {
        entry.captures = Some(Vec::new());
        return Some(node);
    }
    let program = super::super::body::energy_cast_program(body)?;
    entry.captures = Some(vec![TriggerCapture::SourceCastFromHand]);
    Some(NodeBody::from_program(program))
}

/// Read both quantities independently. Only the paid side may consume
/// last-known toughness from the spell's casting cost (rule 608.2h).
fn emerge_tokens(lowering: &mut super::Lowering, body: &ir::Program) -> Option<NodeBody> {
    use crate::oracle_node::{bindings::CountedBranchFact, body::counted_branch_facts};
    let [
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::CostPaid(ir::CastCost::Emerge))
        }
    ) {
        return None;
    }
    let paid = counted_branch_facts(lowering, then)?;
    let normal = counted_branch_facts(lowering, otherwise)?;
    let [CountedBranchFact::Tokens(paid_token, amount)] = paid.as_slice() else {
        return None;
    };
    let [CountedBranchFact::Tokens(token, ir::Expr::Constant(fallback))] = normal.as_slice() else {
        return None;
    };
    if token != paid_token
        || !(0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(fallback)
        || !matches!(
            amount,
            ir::Expr::Earlier {
                what: ir::EarlierObjects::Sacrificed,
                measure: ir::ObjectMeasure::Of(ir::Property::Toughness),
                result: None,
                filter: None,
                by: None
            }
        )
    {
        return None;
    }
    let count = crate::ResolutionNumberExpression::EmergeSacrificeToughness {
        object_index: 0,
        otherwise: *fallback,
    };
    let mut result = NodeBody::from_program(crate::compiler_token::lower_creation(&count, token));
    result.tokens.push(token.as_ref().clone());
    Some(result)
}

#[test]
fn emerge_payment_supplies_entry_toughness() {
    use crate::oracle_node::CompilePath;
    let source: crate::CardSource =serde_json::from_value(serde_json::json!({
        "oracle_id":"1e21e57e-3bc9-41a8-9746-57b583a5ad63","name":"Adipose Offspring",
        "layout":"normal","mana_cost":"{3}{W}","type_line":"Creature — Alien",
        "oracle_text":"Emerge {5}{W} (You may cast this spell by sacrificing a creature and paying the emerge cost reduced by that creature's mana value.)\nWhen this creature enters, create a 2/2 white Alien creature token. If this creature's emerge cost was paid, instead create X of those tokens, where X is the sacrificed creature's toughness.",
        "keywords":["Emerge"],"power":"2","toughness":"2"
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let [declaration, entry] = card.abilities.as_slice() else {
        panic!("cost and entry")
    };
    assert_eq!(declaration.mechanic_id, "emerge");
    assert!(
        matches!(declaration.spec.additional_costs.as_slice(),[crate::AdditionalCostSpec::Sacrifice(crate::TargetSpecPredicate::PermanentTypes(types))] if types==&[crate::PermanentType::Creature])
    );
    assert!(entry.program.operations.iter().any(|op| matches!(
        op,
        vizier_rules::Operation::Query {
            kind: vizier_rules::QueryKind::EmergeSacrificeToughness,
            ..
        }
    )));
}

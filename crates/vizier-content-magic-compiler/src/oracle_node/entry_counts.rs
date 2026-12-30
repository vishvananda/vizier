//! Counts that are read as a permanent enters: the life that it lets its
//! controller pay, and the number of counters that it enters with.
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{StaticOperation, decode_static_operation};
use vizier_rules::{ActionKind, Capability, Operation, ProgramKind, QueryKind, ValueType};

use super::bindings::{Bindings, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::replacement::NodeReplacement;
use super::values;

/// The deployed entry-payment query counts these two disjoint selections.
pub(super) fn life_payment_limit(expr: &ir::Expr) -> Option<crate::CharacteristicCount> {
    fn permanents(expr: &ir::Expr) -> bool {
        let ir::Expr::CountObjects(objects) = expr else {
            return false;
        };
        let ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::AllOf(filters),
        } = objects.as_ref()
        else {
            return false;
        };
        filters.len() == 3
            && filters.iter().any(|f| matches!(f, ir::ObjectFilter::Color(ir::ManaColor::White)))
            && filters.iter().any(|f| matches!(f, ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))))
            && filters.iter().any(|f| matches!(f, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Token)))
    }
    fn cards(expr: &ir::Expr) -> bool {
        matches!(expr, ir::Expr::CountObjects(objects) if matches!(objects.as_ref(), ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players { zone: ir::EventZone::Graveyard, players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController) },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Color(ir::ManaColor::White),
        }))
    }
    let ir::Expr::Add(left, right) = expr else {
        return None;
    };
    ((permanents(left) && cards(right)) || (permanents(right) && cards(left)))
        .then_some(crate::CharacteristicCount::OpponentsWhiteNontokenPermanentsAndGraveyardCards)
}

/// "Enters with a number of counters": the replacement program counts them
/// as the permanent enters (rules 614.12 and 614.13). Any number fills it.
/// "Where X is" reads the X of the spell (rule 107.3m).
pub(super) fn lower(
    lowering: &mut Lowering,
    counter: crate::CounterKind,
    amount: &ir::Expr,
) -> Lowered<NodeReplacement> {
    let mut scope = Scope::default();
    scope.emitter.read_only();
    scope.bindings = Bindings::with_source();
    scope.source_entry = true;
    scope.entering_source = true;
    // The engine binds these five in this order, whether or not it reads them.
    let incoming = scope.emitter.parameter(ValueType::Target);
    scope.source_object();
    scope.controller();
    scope.source_cast_x = Some(scope.emitter.parameter(ValueType::Int));
    scope.times_kicked = Some(scope.emitter.parameter(ValueType::Int));
    let count = if let Some(objects) = distinct_nonland_graveyard_costs(amount) {
        let selected = lowering.field("objects", |lowering| {
            super::object_domain::read(
                lowering,
                &mut scope,
                objects,
                super::object_domain::Reader::Values,
            )
        })?;
        scope.emitter.require(Capability::StateQuery);
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::Query {
            kind: QueryKind::DistinctManaCosts,
            out,
            inputs: vec![selected],
        });
        out
    } else {
        values::lower_int(lowering, &mut scope, amount)?
    };
    let kind = scope.emitter.constant(counter.runtime_tag());
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::PutEntryCounters));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::PutEntryCounters,
        inputs: vec![incoming, kind, count],
        continuation_slot: None,
        item_bound: 1,
    });
    let program = scope.emitter.finish(ProgramKind::Replacement);
    if !matches!(
        decode_static_operation(&program),
        Ok(StaticOperation::EntersWithCountersByCount { .. })
    ) {
        return Err(lowering.refuse("Expr", amount, NodeCapability::Slot("entry counter amount")));
    }
    Ok(NodeReplacement {
        program,
        counter_keyword: crate::GrantedKeyword::from_counter(counter),
        entry_subtype: None,
        tokens: Vec::new(),
    })
}

// Only this entry-time read is admitted; other mana-cost reads retain their refusal.
fn distinct_nonland_graveyard_costs(expr: &ir::Expr) -> Option<&ir::ObjectSet> {
    let ir::Expr::CountDistinct {
        objects,
        property: ir::DistinctProperty::ManaCosts,
    } = expr
    else {
        return None;
    };
    if matches!(objects.as_ref(), ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Players { zone: ir::EventZone::Graveyard,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController) },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::Not(inner),
    } if matches!(inner.as_ref(), ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land)))
    {
        Some(objects.as_ref())
    } else {
        None
    }
}

#[cfg(test)]
mod life_payment_tests {
    use super::*;

    #[test]
    fn life_limit_keeps_both_regions_and_all_predicates() {
        let mut expr: ir::Expr = serde_json::from_value(serde_json::json!({"kind":"Add","args":[
            {"kind":"CountObjects","args":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[{"kind":"Color","args":"White"},{"kind":"ControlledBy","args":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}},{"kind":"Not","args":{"kind":"Token"}}]}}}},
            {"kind":"CountObjects","args":{"kind":"Zone","args":{"scope":{"Players":{"zone":"Graveyard","players":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}}},"kind":"Card","filter":{"kind":"Color","args":"White"}}}}
        ]})).unwrap();
        assert_eq!(
            life_payment_limit(&expr),
            Some(crate::CharacteristicCount::OpponentsWhiteNontokenPermanentsAndGraveyardCards)
        );
        if let ir::Expr::Add(left, _) = &mut expr
            && let ir::Expr::CountObjects(objects) = left.as_mut()
            && let ir::ObjectSet::Zone {
                filter: ir::ObjectFilter::AllOf(filters),
                ..
            } = objects.as_mut()
        {
            filters.push(ir::ObjectFilter::Tapped);
        }
        assert!(life_payment_limit(&expr).is_none());
    }
}

#[cfg(test)]
mod mana_cost_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn entry_mana_cost_read_requires_exact_selection() {
        let original = json!({"kind":"CountDistinct", "args":{
            "property":"ManaCosts", "objects":{"kind":"Zone", "args":{
                "scope":{"Players":{"zone":"Graveyard", "players":{"kind":"One", "args":{"kind":"AbilityController"}}}},
                "kind":"Card", "filter":{"kind":"Not", "args":{"kind":"CardType", "args":"Land"}}
            }}
        }});
        let accepted: ir::Expr = serde_json::from_value(original.clone()).unwrap();
        assert!(distinct_nonland_graveyard_costs(&accepted).is_some());
        for (path, value) in [
            ("/args/property", json!("ManaValues")),
            ("/args/objects/args/scope/Players/zone", json!("Hand")),
            (
                "/args/objects/args/scope/Players/players",
                json!({"kind":"OpponentsOf", "args":{"kind":"AbilityController"}}),
            ),
            ("/args/objects/args/kind", json!("Permanent")),
            ("/args/objects/args/filter", json!({"kind":"Any"})),
        ] {
            let mut changed = original.clone();
            *changed.pointer_mut(path).unwrap() = value;
            let expr: ir::Expr = serde_json::from_value(changed).unwrap();
            assert!(distinct_nonland_graveyard_costs(&expr).is_none(), "{path}");
        }
    }
}

//! Set difference by a bound object or set, using the identity predicates.
use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, ObjectPredicate, Operation, QueryKind, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::{self, Objects};

/// The first domain is the permanents of a zone set or the cards of one. The
/// exclusion is the source, the event subject or a set that lowers. Identity
/// is the incarnation itself, so an object that left and returned is not the
/// same object (rule 400.7).
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
) -> Lowered<Objects> {
    let ir::ObjectSet::Difference {
        objects: domain,
        excluding,
    } = set
    else {
        unreachable!("difference dispatcher")
    };
    let permanents = matches!(
        domain.as_ref(),
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield)
                | ir::ZoneScope::Players {
                    zone: ir::EventZone::Battlefield,
                    ..
                },
            ..
        }
    );
    let cards = super::card_choice::domain(domain);
    if !permanents && cards.is_none() {
        return Err(lowering.refuse(
            "ObjectSet",
            set,
            NodeCapability::Engine("difference from a set that is no zone"),
        ));
    }
    let excluded = if matches!(
        excluding.as_ref(),
        ir::ObjectSet::One(ir::ObjectRef::Source)
    ) {
        scope.source_object().ok_or_else(|| {
            lowering.refuse(
                "ObjectRef",
                &ir::ObjectRef::Source,
                NodeCapability::Engine("the source as an object in this frame"),
            )
        })?
    } else if matches!(
        excluding.as_ref(),
        ir::ObjectSet::One(ir::ObjectRef::EventSubject)
    ) && super::event_subject::names_permanent(scope, &ir::ObjectRef::EventSubject)
        && let Some(subject) = super::event_subject::observed_object(scope)
    {
        // The exclusion only compares. A departed permanent still is no
        // candidate, and the other objects are still affected.
        subject
    } else if matches!(
        excluding.as_ref(),
        ir::ObjectSet::One(ir::ObjectRef::EventSubject)
    ) {
        let target = objects::lower_object(lowering, scope, &ir::ObjectRef::EventSubject)?;
        let object = scope.emitter.register(ValueType::Object);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: object,
            kind: QueryKind::TargetObject,
            inputs: vec![target],
        });
        object
    } else {
        // Any other set that lowers: "all other creatures" beside the
        // chosen ones. Identity is the incarnation (rule 400.7).
        let excluded = lowering.field("excluding", |lowering| {
            objects::lower_objects(lowering, scope, excluding)
        })?;
        if let Objects::One(object) = excluded {
            object
        } else if let Objects::Set(excluded, _) = excluded {
            excluded
        } else {
            unreachable!("one object or a set")
        }
    };
    let (domain, maximum) = if let Some(cards) = cards.filter(|_| !permanents) {
        let cards = super::card_choice::candidates(lowering, scope, cards)?;
        (cards, vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    } else {
        let Objects::Set(domain, maximum) = objects::lower_objects(lowering, scope, domain)? else {
            unreachable!("battlefield zone is a set")
        };
        (domain, maximum)
    };
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::SelectMatching {
        out,
        objects: domain,
        predicate: ObjectPredicate::Not(Box::new(if excluded.value_type == ValueType::ObjectSet {
            ObjectPredicate::InSet { input: 0 }
        } else {
            ObjectPredicate::SameObject(0)
        })),
        inputs: vec![excluded],
        maximum,
    });
    Ok(Objects::Set(out, maximum))
}

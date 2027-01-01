use crate::oracle_node::{bindings::Scope, context::Lowering, flow, object_refs, trigger};
use crate::{TriggerObservationCondition, TriggerSubject};
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_rules::{ObjectRelationKind, Operation, ProgramKind, SelectorKind, ValueType};

#[test]
fn partner_operand_requires_one_permanent_target() {
    let target = ir::ObjectRef::Target {
        slot: ir::TargetSlot(0),
        index: 0,
    };
    let partner = ir::ObjectRef::PairedWith(Box::new(target.clone()));
    let bound = |permanent| {
        let mut scope = Scope::default();
        let operand = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(0, 0, operand, permanent);
        scope
    };
    let select =
        |scope: &mut Scope| object_refs::lower_object(&mut Lowering::default(), scope, &partner);
    assert!(select(&mut bound(false)).is_err());
    let mut multiple = bound(true);
    let second = multiple.emitter.target(ValueType::Target);
    multiple.bindings.bind_target(1, 0, second, true);
    assert!(select(&mut multiple).is_err());
    let mut scope = bound(true);
    flow::lower_condition(
        &mut Lowering::default(),
        &mut scope,
        &ir::Condition::ObjectMatches {
            object: target,
            filter: ir::ObjectFilter::State(ir::ObjectState::Paired),
        },
    )
    .unwrap();
    scope.extent = crate::oracle_node::bindings::Extent::Branch;
    assert_eq!(select(&mut scope).unwrap().value_type, ValueType::Target);
    let program = scope.emitter.finish(ProgramKind::Resolution);
    assert!(program.operations.iter().any(|op| matches!(op,
        Operation::ConstInt { value, .. } if *value == ObjectRelationKind::Paired.runtime_tag()
    )));
    assert!(program.operations.iter().any(|op| matches!(
        op,
        Operation::Select {
            selector: SelectorKind::RelatedObjectsOfObject,
            maximum: 1,
            ..
        }
    )));
}

#[test]
fn recipient_union_has_one_watch_and_does_not_accept_a_departed_dealer_relation() {
    let this = ir::ObjectFilter::SameObject(ir::ObjectRef::Source);
    let partner = ir::ObjectFilter::AllOf(vec![
        ir::ObjectFilter::CardType(CardType::Creature),
        ir::ObjectFilter::PairedWith(Box::new(this.clone())),
    ]);
    let hit = |objects| ir::DamageEvent {
        source_kind: ir::ObjectKind::Any,
        sources: ir::ObjectFilter::Any,
        recipients: ir::DamageRecipients::Objects(objects),
        kind: ir::DamageKind::Any,
        grouping: ir::DamageGrouping::Recipient,
        subject: ir::DamageSubject::Recipient,
    };
    for filters in [
        [partner.clone(), this.clone()],
        [this.clone(), partner.clone()],
    ] {
        let event = ir::EventSpec::AnyOf(
            filters
                .into_iter()
                .map(|filter| ir::EventSpec::Damage(hit(filter)))
                .collect(),
        );
        let watch = trigger::lower_event(&mut Lowering::default(), &event).unwrap();
        assert!(watch.alternatives.is_empty());
        assert!(matches!(watch.spec.subject,
            TriggerSubject::MatchingDamage(damage)
                if damage.grouping == vizier_content_magic::DamageWatchGrouping::EachRecipient
        ));
        assert!(matches!(
            watch.spec.observation_condition,
            Some(TriggerObservationCondition::DamagedPermanent(_))
        ));
    }
    let mut event = hit(this);
    event.sources = partner;
    assert!(trigger::lower_event(&mut Lowering::default(), &ir::EventSpec::Damage(event)).is_err());
}

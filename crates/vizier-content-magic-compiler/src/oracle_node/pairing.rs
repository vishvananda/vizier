//! Rule 702.95. A live pair contains the source and its partner only
//! while both are paired. An unguarded union also includes an unpaired
//! source and therefore cannot use this selector.

use crate::{
    AbilityZone, PermanentType, StaticControllerScope, StaticObjectRelation,
    StaticPermanentSelector, TriggerConditionSpec, TriggerControllerScope, TriggerEventKind,
    TriggerSpec, TriggerSubject,
};
use oracle_ir_grammar::model::ir;

pub(crate) fn trigger() -> TriggerSpec {
    let mut trigger = super::trigger::spec(TriggerEventKind::ZoneChange, TriggerSubject::Any);
    trigger.to_zone = Some(AbilityZone::Battlefield);
    trigger.controller_scope = TriggerControllerScope::SourceController;
    trigger.intervening_condition = Some(TriggerConditionSpec::SoulbondAvailable);
    trigger
}

pub(crate) fn source_paired(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::Paired),
        }
    )
}

pub(crate) fn members(affected: &ir::EffectSubjects) -> bool {
    use ir::{ObjectFilter as F, ObjectRef as R};
    let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: F::AnyOf(members),
    }) = affected
    else {
        return false;
    };
    matches!(members.as_slice(),
        [F::SameObject(R::Source), F::SameObject(R::PairedWith(holder))]
        | [F::SameObject(R::PairedWith(holder)), F::SameObject(R::Source)]
            if matches!(holder.as_ref(), R::Source))
}

pub(crate) fn selector() -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![PermanentType::Creature],
        type_match: crate::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::PairedWithSource,
        predicate: None,
    }
}

#[cfg(test)]
#[path = "pairing_tests.rs"]
mod tests;

//! Fixed token creation after a selected permanent's battlefield departure.
use oracle_ir_grammar::model::ir;

use crate::{
    AbilityAst, AbilityZone, PermanentType, TargetSpecControllerRelation, TargetSpecOwnerRelation,
    TargetSpecPredicate, TriggerControllerScope, TriggerObservationCondition, TriggerSubject,
};

use super::super::{Lowered, Source, target_move, zone_triggers::is_source_death};
use super::creation;
use ir::{EventSpec, ObjectFilter as Filter, ObjectRef, PlayerRef::AbilityController, PlayerSet};

pub(super) fn lower(
    event: &EventSpec,
    operation: &ir::Operation,
    source: Source<'_>,
) -> Option<Lowered> {
    if source.label.is_some() {
        return None;
    }
    let (source_union, death) = match event {
        EventSpec::AnyOf(events) => {
            let [first, second] = events.as_slice() else {
                return None;
            };
            let other = match (is_source_death(first), is_source_death(second)) {
                (true, false) => second,
                (false, true) => first,
                (true, true) | (false, false) => return None,
            };
            (true, other)
        }
        event => (false, event),
    };
    let EventSpec::ZoneChange {
        objects: Filter::AllOf(filters),
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
    } = death
    else {
        return None;
    };
    let DeathFilter {
        quality,
        scope,
        another,
    } = filter(filters)?;
    if source_union && (!another || scope == DeathScope::OwnersGraveyard) {
        return None;
    }
    let (effect, mechanic) = if matches!(
        super::super::actions::controller_action(operation),
        Some(ir::KeywordAction::Investigate { times: None })
    ) {
        (crate::compiler_investigate::effect(), "object.investigate")
    } else {
        let (effect, _, _) = creation(operation, source.clause)?;
        (effect, "object.create_token")
    };
    let mut ability = crate::compiler_triggers::source_zone_change_effect_ast(
        Some(AbilityZone::Battlefield),
        Some(AbilityZone::Graveyard),
        effect,
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ability else {
        return None;
    };
    trigger.subject = if source_union {
        TriggerSubject::SourceOrMatching
    } else {
        TriggerSubject::Any
    };
    trigger.exclude_source = another && !source_union;
    trigger.object_filter = Some(quality);
    match scope {
        DeathScope::Any => {}
        DeathScope::Controlled => {
            trigger.controller_scope = TriggerControllerScope::SourceController;
        }
        DeathScope::OwnersGraveyard => {
            trigger.observation_condition =
                Some(TriggerObservationCondition::ToSourceControllersZone);
        }
    }
    let syntax = if mechanic == "object.investigate" {
        "trigger.nontoken_death_investigate"
    } else if source_union {
        "trigger.source_or_nontoken_death_fixed_token"
    } else {
        "trigger.nontoken_death_fixed_token"
    };
    Some((ability, syntax, mechanic))
}

struct DeathFilter {
    quality: TargetSpecPredicate,
    scope: DeathScope,
    another: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeathScope {
    Any,
    Controlled,
    OwnersGraveyard,
}

fn filter(filters: &[Filter]) -> Option<DeathFilter> {
    let mut quality = None;
    let mut scope = DeathScope::Any;
    let mut another = false;
    let mut nontoken = false;
    let mut any_graveyard = false;
    for filter in filters {
        match filter {
            Filter::CardType(kind) if quality.is_none() => {
                quality = Some((Some(target_move::permanent_type(kind)?), None));
            }
            Filter::Subtype(kind) if quality.is_none() => {
                quality = Some((None, Some(target_move::permanent_subtype(kind)?)));
            }
            Filter::ControlledBy(PlayerSet::One(AbilityController)) if scope == DeathScope::Any => {
                scope = DeathScope::Controlled;
            }
            Filter::OwnedBy(PlayerSet::One(AbilityController)) if scope == DeathScope::Any => {
                scope = DeathScope::OwnersGraveyard;
            }
            Filter::OwnedBy(PlayerSet::All) if !any_graveyard => any_graveyard = true,
            Filter::Not(inner) if matches!(inner.as_ref(), Filter::Token) && !nontoken => {
                nontoken = true;
            }
            Filter::Not(inner)
                if matches!(inner.as_ref(), Filter::SameObject(ObjectRef::Source)) && !another =>
            {
                another = true;
            }
            _ => return None,
        }
    }
    let (card_type, subtype) = quality?;
    if !nontoken
        || (any_graveyard && card_type != Some(PermanentType::Artifact))
        || (any_graveyard && scope == DeathScope::OwnersGraveyard)
    {
        return None;
    }
    let quality = TargetSpecPredicate::PermanentCharacteristics {
        required_types: card_type.into_iter().collect(),
        required_supertypes: Vec::new(),
        required_subtypes: subtype.into_iter().collect(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: Vec::new(),
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: TargetSpecControllerRelation::Any,
        owner: TargetSpecOwnerRelation::Any,
        nontoken: true,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    };
    Some(DeathFilter {
        quality,
        scope,
        another,
    })
}

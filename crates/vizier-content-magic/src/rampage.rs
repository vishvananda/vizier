//! Exact Rampage behavior shared by rendering and compiled-card coverage.

use std::collections::BTreeSet;

use crate::ability_contract::unstaged_metadata;
use vizier_rules::{CaptureKind, CaptureSpec, ValueType};

use crate::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone,
    DefinitionCatalog, SourceTapCondition, StaticControllerScope, StaticObjectRelation,
    StaticOperation, StaticSelectorDefinition, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerDefinition, TriggerEventKind,
    TriggerSubject, ZoneChangeReasonFilter, decode_static_operation,
};

#[path = "rampage_program.rs"]
mod program;
#[path = "rampage_spell.rs"]
mod spell;
pub(crate) use spell::decode as decode_spell;

/// A source-only static grant of the complete Rampage trigger.
///
/// This proves one ability graph, not coverage of the card's other abilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RampageKeyword {
    pub amount: i64,
    pub granted_ability: AbilityDefId,
}

/// Decode the intrinsic keyword from typed definitions, without consulting
/// mechanic names or Oracle text. Unsupported extra behavior returns `None`.
#[must_use]
pub fn decode_rampage_keyword(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<RampageKeyword> {
    if !plain_metadata(ability) || ability.kind != AbilityKind::Static {
        return None;
    }
    let [contribution] = ability.static_contributions.as_slice() else {
        return None;
    };
    let selector = StaticSelectorDefinition {
        permanent_types: vec![catalog.registries.card_types.id_for("Creature")?],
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
        object_relation: StaticObjectRelation::Source,
        predicate: None,
    };
    if contribution.selector != selector
        || contribution.layer.is_some()
        || contribution.condition.is_some()
        || ability.trigger.is_some()
        || !ability.captures.is_empty()
        || ability.traits != BTreeSet::from([AbilityTrait::StaticAbility])
        || ability.programs
            != (AbilityPrograms {
                continuous: vec![contribution.program],
                ..AbilityPrograms::default()
            })
    {
        return None;
    }
    let program = catalog.program(contribution.program)?;
    if !program::current(program) || !program.parameters.is_empty() || !program.captures.is_empty()
    {
        return None;
    }
    let StaticOperation::GrantAbility {
        independent: false,
        ordinal,
        only_if_no_rampage: false,
    } = decode_static_operation(program).ok()?
    else {
        return None;
    };
    let granted_ability = catalog.ability_on_owner(ability.owner, ordinal)?;
    Some(RampageKeyword {
        amount: decode_rampage_trigger(catalog, catalog.ability(granted_ability)?)?,
        granted_ability,
    })
}

pub(crate) fn decode_rampage_trigger(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<i64> {
    if !plain_metadata(ability)
        || ability.kind != AbilityKind::Triggered
        || ability.trigger.as_deref() != Some(&rampage_trigger())
        || !ability.static_contributions.is_empty()
        || ability.traits != BTreeSet::from([AbilityTrait::TriggeredAbility, AbilityTrait::Rampage])
        || ability.captures != CAPTURES
    {
        return None;
    }
    let resolution = ability.programs.resolution?;
    let [continuous] = ability.programs.continuous.as_slice() else {
        return None;
    };
    if ability.programs
        != (AbilityPrograms {
            resolution: Some(resolution),
            continuous: vec![*continuous],
            ..AbilityPrograms::default()
        })
    {
        return None;
    }
    let pump = catalog.program(*continuous)?;
    if !program::current(pump)
        || !pump.parameters.is_empty()
        || pump.captures != CAPTURES
        || decode_static_operation(pump).ok()?
            != (StaticOperation::ModifyCapturedPowerToughness {
                target_capture: 0,
                power_capture: 1,
                toughness_capture: 2,
            })
    {
        return None;
    }
    program::amount(catalog.program(resolution)?)
}

const CAPTURES: [CaptureSpec; 3] = [
    CaptureSpec {
        tag: 0,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    },
    CaptureSpec {
        tag: 1,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    },
    CaptureSpec {
        tag: 2,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    },
];

fn rampage_trigger() -> TriggerDefinition {
    TriggerDefinition {
        event: TriggerEventKind::BecomesBlocked,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        captures: Vec::new(),
        observation_condition: None,
    }
}

// Exhaustively account for ability metadata. The decoders above own the graph,
// trigger, captures and traits; presentation identity does not prove behavior.
fn plain_metadata(ability: &AbilityDefinition) -> bool {
    unstaged_metadata(ability)
        && ability.active_zones.zones.as_slice() == [AbilityZone::Battlefield]
        && ability.targets.is_empty()
}

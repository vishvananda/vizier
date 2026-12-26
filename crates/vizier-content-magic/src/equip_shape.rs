//! Exact plain-bonus Equipment behavior shared by class coverage and rendering.
//!
//! `Equipped creature gets +P/+T.` over `Equip {cost}` is the commonest whole
//! text among the Equipment the equip family unlocked. The class compiler
//! proves an Equipment prints exactly that shape by decoding its two compiled
//! abilities here, never by reading Oracle text: a static contribution that
//! modifies the attached creature's power and toughness by constants, and the
//! Equip activation the compiler builds from the keyword. The class generator
//! (`card_class_equipment`) then compares these typed parameters with the ones
//! its text pattern bound.

use std::collections::BTreeSet;

use vizier_rules::{ActionKind, Operation, ProgramKind, Register, ValueType};

use crate::ability_contract::{unstaged_metadata, unstaged_metadata_except_activation};
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone,
    ActivationAuthority, ActivationDefinition, ActivationSourceDisposition, ActivationTiming,
    ActivationTracking, DefinitionCatalog, ManaSymbol, StaticControllerScope, StaticObjectRelation,
    StaticOperation, StaticSelectorDefinition, TargetChooser, TargetControllerRelation,
    TargetGroupDefinition, TargetOwnerRelation, TargetPredicate, decode_static_operation,
};

/// An Equipment whose static bonus gives the equipped creature +P/+T and whose
/// Equip costs mana, with nothing else on either ability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipPump {
    pub cost: Vec<ManaSymbol>,
    pub power: i64,
    pub toughness: i64,
}

/// Decode the shape from the face's two printed abilities, the static bonus
/// first and the Equip second. Any granted keyword, condition, restriction,
/// other cost or extra behavior returns `None`.
#[must_use]
pub fn decode_equip_pump(
    catalog: &DefinitionCatalog,
    bonus: &AbilityDefinition,
    equip: &AbilityDefinition,
) -> Option<EquipPump> {
    let (power, toughness) = attached_bonus(catalog, bonus)?;
    let cost = equip_cost(catalog, equip)?;
    Some(EquipPump {
        cost,
        power,
        toughness,
    })
}

/// The constant power and toughness change a static ability gives the creature
/// its source is attached to, and nothing else.
fn attached_bonus(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> Option<(i64, i64)> {
    if ability.kind != AbilityKind::Static
        || !unstaged_metadata(ability)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || ability.trigger.is_some()
        || !ability.targets.is_empty()
        || !ability.captures.is_empty()
        // Node lowering indexes the attached-object dependency as a trait.
        || (ability.traits != BTreeSet::from([AbilityTrait::StaticAbility])
            && ability.traits
                != BTreeSet::from([
                    AbilityTrait::StaticAbility,
                    AbilityTrait::UsesAttachedObject,
                ]))
    {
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
        object_relation: StaticObjectRelation::AttachedToSource,
        predicate: None,
    };
    if contribution.selector != selector
        || contribution.layer.is_some()
        || contribution.condition.is_some()
        || ability.programs
            != (AbilityPrograms {
                continuous: vec![contribution.program],
                ..AbilityPrograms::default()
            })
    {
        return None;
    }
    let program = catalog.program(contribution.program)?;
    if !program.parameters.is_empty() || !program.captures.is_empty() {
        return None;
    }
    match decode_static_operation(program).ok()? {
        StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword: None,
        } => Some((power, toughness)),
        _ => None,
    }
}

/// The mana cost of an Equip activation: a sorcery-speed paid activation with
/// one target, a creature its controller controls, whose resolution attaches
/// the source to that target and does nothing else.
fn equip_cost(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> Option<Vec<ManaSymbol>> {
    if ability.kind != AbilityKind::Activated
        || !unstaged_metadata_except_activation(ability)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || ability.trigger.is_some()
        || !ability.static_contributions.is_empty()
        || !ability.captures.is_empty()
        || ability.traits != BTreeSet::from([AbilityTrait::Equip])
    {
        return None;
    }
    let activation = ability.activation.as_ref()?;
    let plain = ActivationDefinition {
        loyalty_cost: None,
        mana_cost: activation.mana_cost,
        dynamic_mana_cost: None,
        variable_mana_cost_counter: None,
        variable_mana_cost_value: None,
        taps_source: false,
        untaps_source: false,
        source_disposition: ActivationSourceDisposition::None,
        source_counter_cost: None,
        is_mana_ability: false,
        notes_mana_kind_slot: None,
        mana_kind_choices: Vec::new(),
        mana_spend_restrictions: Vec::new(),
        timing: ActivationTiming::Sorcery,
        conditions: Vec::new(),
        tracking: ActivationTracking::None,
        authority: ActivationAuthority::Controller,
        cost_adjustment: None,
        mana_colors_among: None,
    };
    if *activation != Box::new(plain) {
        return None;
    }
    let creature = TargetGroupDefinition {
        maximum_source_counter: None,
        minimum: 1,
        maximum: 1,
        predicate: TargetPredicate::PermanentCharacteristics {
            required_types: vec![catalog.registries.card_types.id_for("Creature")?],
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
            required_keywords: Vec::new(),
            required_colors: Vec::new(),
            excluded_types: Vec::new(),
            excluded_colors: Vec::new(),
            excluded_supertypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            controller: TargetControllerRelation::SourceController,
            owner: TargetOwnerRelation::Any,
            nontoken: false,
            attacking: None,
            exclude_source: false,
            comparisons: Vec::new(),
        },
        distinct: true,
        chooser: TargetChooser::AbilityController,
    };
    if ability.targets.as_slice() != [creature] {
        return None;
    }
    let resolution = ability.programs.resolution?;
    if ability.programs
        != (AbilityPrograms {
            resolution: Some(resolution),
            ..AbilityPrograms::default()
        })
    {
        return None;
    }
    let program = catalog.program(resolution)?;
    let target = Register::new(0, ValueType::Target);
    let attaches = matches!(
        program.operations.as_slice(),
        [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::AttachSourceToTarget,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] if *validated == target && inputs.as_slice() == [target]
    );
    if !attaches
        || program.kind != ProgramKind::Resolution
        || program.parameters != [target]
        || !program.captures.is_empty()
    {
        return None;
    }
    let cost = catalog.cost(activation.mana_cost?)?.symbols.clone();
    // The catalog normalizes an explicit {0} to a present cost with no
    // symbols. An absent cost was already rejected by the lookup above.
    if cost.is_empty() {
        return Some(vec![ManaSymbol::Generic(0)]);
    }
    if cost
        .iter()
        .any(|symbol| !matches!(symbol, ManaSymbol::Generic(_) | ManaSymbol::Kind(_)))
    {
        return None;
    }
    Some(cost)
}

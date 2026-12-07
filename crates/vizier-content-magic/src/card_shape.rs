//! Exact spell and entry shapes shared by class coverage and rendering.
//!
//! `Target creature gets +P/+T until end of turn`, `~ deals N damage to any
//! target` and `This land enters tapped` are, with the activated shapes, the
//! commonest whole-card sentences on compiling cards that no keyword template
//! covers. The class compiler proves a card prints exactly such a shape by
//! decoding its one compiled ability here, never by reading Oracle text; the
//! class generator then compares these typed parameters with the ones its
//! text pattern bound.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, DurationKind, Operation, ProgramKind,
    ProposalKind, Register, ValueType,
};

use crate::ability_contract::unstaged_metadata;
use crate::rules_text::{DecodedPump, decode_pump, decode_targeted_damage};
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone, DefinitionCatalog,
    NumberExpr, SourceTapCondition, StaticOperation, StaticRestriction, TargetChooser,
    TargetGroupDefinition, TargetPredicate, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerControllerScope, TriggerDefinition, TriggerEventKind,
    TriggerSubject, ZoneChangeReasonFilter, decode_static_operation, decode_static_restriction,
};

/// A spell whose only effect gives its one target creature +P/+T until end of
/// turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellPumpTarget {
    pub power: i64,
    pub toughness: i64,
}

/// A spell whose only effect deals a fixed amount of damage to any one target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpellDamageAnyTarget {
    pub amount: i64,
}

/// A permanent whose entry gives its ability controller a fixed amount of life.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntersGainLife {
    pub amount: i64,
}

/// A permanent whose entry draws one card for its ability controller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntersDraw {
    pub count: i64,
}

/// Decode the complete source-entry trigger and its sole life-change effect.
/// The player parameter is the ability controller locked at trigger creation.
#[must_use]
pub fn decode_enters_gain_life(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<EntersGainLife> {
    let program = source_entry_resolution(catalog, ability)?;
    let player = Register::new(0, ValueType::Player);
    let amount_register = Register::new(1, ValueType::Int);
    let [
        Operation::ConstInt { out, value: amount },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.version == vizier_rules::IR_VERSION
        && program.continuation_version == vizier_rules::CONTINUATION_VERSION
        && program.kind == ProgramKind::TriggerResolution
        && program.parameters == [player]
        && program.captures.is_empty()
        && program.required_capabilities == BTreeSet::from([Capability::LifeChangeProposal])
        && *out == amount_register
        && inputs.as_slice() == [player, amount_register]
        && *amount > 0)
        .then_some(EntersGainLife { amount: *amount })
}

/// Decode the complete entry trigger and its sole one-card draw proposal.
#[must_use]
pub fn decode_enters_draw(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<EntersDraw> {
    let program = source_entry_resolution(catalog, ability)?;
    let player = Register::new(0, ValueType::Player);
    let count_register = Register::new(1, ValueType::Int);
    let [
        Operation::ConstInt { out, value: 1 },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.version == vizier_rules::IR_VERSION
        && program.continuation_version == vizier_rules::CONTINUATION_VERSION
        && program.kind == ProgramKind::Resolution
        && program.parameters == [player]
        && program.captures.is_empty()
        && program.required_capabilities == BTreeSet::from([Capability::DrawProposal])
        && *out == count_register
        && inputs.as_slice() == [player, count_register])
    .then_some(EntersDraw { count: 1 })
}

/// Decode the exact source-entry explore action, without targets or extra effects.
#[must_use]
pub fn decode_enters_explore(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let Some(program) = source_entry_resolution(catalog, ability) else {
        return false;
    };
    let source = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    program.version == vizier_rules::IR_VERSION
        && program.continuation_version == vizier_rules::CONTINUATION_VERSION
        && program.kind == ProgramKind::TriggerResolution
        && program.parameters == [source, controller]
        && program.captures.is_empty()
        && program.required_capabilities
            == BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::RevealProposal,
                Capability::ZoneMoveProposal,
                Capability::CounterChangeProposal,
                Capability::CoreAction(ActionKind::Explore),
            ])
        && program.operations
            == vec![
                Operation::ApplyAction {
                    kind: ActionKind::Explore,
                    inputs: vec![source, controller],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ]
}

/// Decode an exact controller-only entry scry, with no other actions or effects.
#[must_use]
pub fn decode_enters_scry(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> Option<u16> {
    use vizier_rules::{ActionKind, RegionKind};

    let program = source_entry_resolution(catalog, ability)?;
    let player = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let count = Register::new(2, ValueType::Int);
    let [
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Library,
            owner,
        },
        Operation::ConstInt { out, value },
        Operation::ApplyAction {
            kind: ActionKind::ReorderRegionTop,
            inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.version == vizier_rules::IR_VERSION
        && program.continuation_version == vizier_rules::CONTINUATION_VERSION
        && program.kind == ProgramKind::TriggerResolution
        && program.parameters == [player]
        && program.captures.is_empty()
        && program.required_capabilities
            == BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::RegionQuery,
                Capability::CoreAction(ActionKind::ReorderRegionTop),
            ])
        && *region == library
        && *owner == Some(player)
        && *out == count
        && inputs.as_slice() == [player, library, count, library]
        && *value == i64::from(*item_bound)
        && (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(item_bound))
    .then_some(*item_bound)
}

fn source_entry_resolution<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<&'a vizier_rules::Program> {
    if ability.kind != AbilityKind::Triggered
        || !unstaged_metadata(ability)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || !ability.static_contributions.is_empty()
        || !ability.captures.is_empty()
        || ability.traits != BTreeSet::from([AbilityTrait::TriggeredAbility])
        || !resolution_only(ability)
    {
        return None;
    }
    if !ability
        .trigger
        .as_deref()
        .is_some_and(is_source_entry_trigger)
    {
        return None;
    }
    catalog.program(ability.programs.resolution?)
}

/// Exact entry trigger envelope shared by typed effect decoders.
pub(crate) fn is_source_entry_trigger(trigger: &TriggerDefinition) -> bool {
    is_source_entry_trigger_with_condition(trigger, None)
}

pub(crate) fn is_source_entry_trigger_with_condition(
    trigger: &TriggerDefinition,
    intervening_condition: Option<crate::TriggerConditionDefinition>,
) -> bool {
    let expected = TriggerDefinition {
        event: TriggerEventKind::ZoneChange,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: SourceTapCondition::Any,
        activation_cost_filter: TriggerActivationCostFilter::Any,
        activation_kind_filter: TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition,
        from_zone: None,
        to_zone: Some(AbilityZone::Battlefield),
        zone_change_reason: ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        captures: Vec::new(),
        observation_condition: None,
    };
    trigger == &expected
}

/// A spell ability on the stack with one target chosen by its controller and
/// nothing paid, chosen or restricted beyond that. Its programs are the
/// caller's to decode.
fn plain_spell(ability: &AbilityDefinition, target: TargetGroupDefinition) -> bool {
    ability.kind == AbilityKind::Spell
        && unstaged_metadata(ability)
        && ability.active_zones.zones.as_slice() == [AbilityZone::Stack]
        && ability.traits == BTreeSet::from([AbilityTrait::SpellAbility])
        && ability.trigger.is_none()
        && ability.static_contributions.is_empty()
        && ability.targets.as_slice() == [target]
}

fn one_target(predicate: TargetPredicate) -> TargetGroupDefinition {
    TargetGroupDefinition {
        maximum_source_counter: None,
        minimum: 1,
        maximum: 1,
        predicate,
        distinct: true,
        chooser: TargetChooser::AbilityController,
    }
}

/// Decode an untargeted spell that boosts the creatures its controller
/// controls at resolution, for exactly the existing until-end-of-turn duration.
#[must_use]
pub fn decode_spell_pump_controlled(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<SpellPumpTarget> {
    if ability.kind != AbilityKind::Spell
        || !unstaged_metadata(ability)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Stack]
        || ability.traits != BTreeSet::from([AbilityTrait::SpellAbility])
        || ability.trigger.is_some()
        || !ability.static_contributions.is_empty()
        || !ability.targets.is_empty()
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                continuous: ability.programs.continuous.clone(),
                ..AbilityPrograms::default()
            })
    {
        return None;
    }
    let (power, toughness) = crate::rules_text::decode_controlled_pump(catalog, ability)?;
    Some(SpellPumpTarget { power, toughness })
}

/// Decode the target-pump spell shape from typed definitions: one target
/// creature and a resolution whose one continuous contribution changes its
/// power and toughness by constants until end of turn. Anything else returns
/// `None`.
#[must_use]
pub fn decode_spell_pump_target(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<SpellPumpTarget> {
    let creature = one_target(TargetPredicate::PermanentTypes(vec![
        catalog.registries.card_types.id_for("Creature")?,
    ]));
    if !plain_spell(ability, creature)
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                continuous: ability.programs.continuous.clone(),
                ..AbilityPrograms::default()
            })
    {
        return None;
    }
    let DecodedPump {
        power: NumberExpr::Constant(power),
        toughness: NumberExpr::Constant(toughness),
        duration: DurationKind::UntilEndOfTurn,
    } = decode_pump(catalog, ability).ok()?
    else {
        return None;
    };
    Some(SpellPumpTarget { power, toughness })
}

/// Decode a spell with one target creature, a constant boost and trample,
/// both until end of turn.
#[must_use]
pub fn decode_spell_pump_trample(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<SpellPumpTarget> {
    let creature = one_target(TargetPredicate::PermanentTypes(vec![
        catalog.registries.card_types.id_for("Creature")?,
    ]));
    if !plain_spell(ability, creature)
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                continuous: ability.programs.continuous.clone(),
                ..AbilityPrograms::default()
            })
    {
        return None;
    }
    let (
        NumberExpr::Constant(power),
        NumberExpr::Constant(toughness),
        crate::GrantedKeyword::Trample,
    ) = crate::rules_text::decode_combined_pump_keyword(catalog, ability).ok()?
    else {
        return None;
    };
    if !exact_trample_pump_resolution(catalog, ability, power, toughness) {
        return None;
    }
    Some(SpellPumpTarget { power, toughness })
}

fn exact_trample_pump_resolution(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    power: i64,
    toughness: i64,
) -> bool {
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let target = Register::new(0, ValueType::Target);
    let source = Register::new(1, ValueType::Ability);
    let p = Register::new(2, ValueType::Int);
    let t = Register::new(3, ValueType::Int);
    let keyword = Register::new(4, ValueType::Int);
    let duration = Register::new(5, ValueType::Duration);
    program.version == vizier_rules::IR_VERSION
        && program.continuation_version == vizier_rules::CONTINUATION_VERSION
        && program.kind == ProgramKind::Resolution
        && program.parameters == [target, source]
        && program.captures
            == [
                CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::LockedTarget,
                    value_type: ValueType::Target,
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
                CaptureSpec {
                    tag: 3,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Int,
                },
            ]
        && program.required_capabilities
            == BTreeSet::from([
                Capability::TargetValidation,
                Capability::CoreAction(ActionKind::CreateContinuousEffect),
            ])
        && program.operations
            == [
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::ConstInt {
                    out: p,
                    value: power,
                },
                Operation::ConstInt {
                    out: t,
                    value: toughness,
                },
                Operation::ConstInt {
                    out: keyword,
                    value: crate::GrantedKeyword::Trample.runtime_tag(),
                },
                Operation::Capture {
                    capture_tag: 0,
                    value: target,
                },
                Operation::Capture {
                    capture_tag: 1,
                    value: p,
                },
                Operation::Capture {
                    capture_tag: 2,
                    value: t,
                },
                Operation::Capture {
                    capture_tag: 3,
                    value: keyword,
                },
                Operation::ConstDuration {
                    out: duration,
                    value: DurationKind::UntilEndOfTurn,
                },
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    inputs: vec![source, duration],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ]
}

/// Decode the any-target damage spell shape from typed definitions: one
/// target of any kind and a resolution that deals a positive constant amount
/// of damage to it and does nothing else.
#[must_use]
pub fn decode_spell_damage_any_target(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<SpellDamageAnyTarget> {
    if !plain_spell(ability, one_target(TargetPredicate::Any)) || !resolution_only(ability) {
        return None;
    }
    match decode_targeted_damage(catalog, ability).ok()? {
        NumberExpr::Constant(amount) if amount >= 1 => Some(SpellDamageAnyTarget { amount }),
        _ => None,
    }
}

/// Whether the ability is exactly the intrinsic tapped-entry replacement: a
/// static ability on the battlefield whose one program is the enters-tapped
/// replacement and which contributes nothing else.
#[must_use]
pub fn decode_enters_tapped(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    if ability.kind != AbilityKind::Static
        || !unstaged_metadata(ability)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || ability.trigger.is_some()
        || !ability.targets.is_empty()
        || !ability.static_contributions.is_empty()
        || ability.traits != BTreeSet::from([AbilityTrait::StaticAbility])
    {
        return false;
    }
    let Some(replacement) = ability.programs.replacement else {
        return false;
    };
    ability.programs
        == (AbilityPrograms {
            replacement: Some(replacement),
            ..AbilityPrograms::default()
        })
        && catalog.program(replacement).is_some_and(|program| {
            decode_static_operation(program) == Ok(StaticOperation::EntersTapped)
        })
}

/// `This creature attacks each combat if able.`: the typed attack requirement
/// as the source's only program.
#[must_use]
pub fn decode_attacks_each_combat(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> bool {
    static_restriction(catalog, ability) == Some(StaticRestriction::AttacksEachCombatIfAble)
}

/// `This creature can't be blocked.`: the typed block prohibition as the
/// source's only program.
#[must_use]
pub fn decode_cant_be_blocked(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    static_restriction(catalog, ability) == Some(StaticRestriction::CantBeBlocked)
}

/// `This creature can't block.`: the intrinsic blocking restriction as the
/// source's only program.
#[must_use]
pub fn decode_cant_block(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    static_restriction(catalog, ability) == Some(StaticRestriction::CantBlock)
}

/// `This creature can block only creatures with flying.` as the source's only program.
#[must_use]
pub fn decode_block_only_flying(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    static_restriction(catalog, ability) == Some(StaticRestriction::CanBlockOnlyFlying)
}

/// The one typed static restriction a plain static ability contributes on the
/// battlefield, with nothing else about it.
fn static_restriction(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<StaticRestriction> {
    if ability.kind != AbilityKind::Static
        || !unstaged_metadata(ability)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || ability.trigger.is_some()
        || !ability.targets.is_empty()
        || !ability.static_contributions.is_empty()
        || ability.traits != BTreeSet::from([AbilityTrait::StaticAbility])
    {
        return None;
    }
    let [continuous] = ability.programs.continuous.as_slice() else {
        return None;
    };
    if ability.programs
        != (AbilityPrograms {
            continuous: vec![*continuous],
            ..AbilityPrograms::default()
        })
    {
        return None;
    }
    decode_static_restriction(catalog.program(*continuous)?).ok()
}

/// The ability's only program is its resolution.
fn resolution_only(ability: &AbilityDefinition) -> bool {
    ability.programs.resolution.is_some()
        && ability.programs
            == AbilityPrograms {
                resolution: ability.programs.resolution,
                ..AbilityPrograms::default()
            }
}

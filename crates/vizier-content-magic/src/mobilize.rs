//! Decode mobilize from its complete creation, token, and delayed sacrifice contract.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, DefinitionCatalog,
    TriggerDefinition, TriggerEventKind, TriggerSubject,
};

/// The number of a mobilize ability that prints it.
#[must_use]
pub fn mobilize_count(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> Option<i64> {
    let program = mobilize_batch(catalog, ability)?;
    let [vizier_rules::Operation::ConstInt { value: count, .. }, ..] =
        program.operations.as_slice()
    else {
        return None;
    };
    ((0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(count)
        && *program == crate::mobilize_program::program(*count))
    .then_some(*count)
}

/// Whether the ability is mobilize, with a printed number or one that its
/// program reads.
#[must_use]
pub fn is_mobilize(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    mobilize_batch(catalog, ability).is_some()
}

/// The program of an ability that has the complete mobilize contract: its
/// attack trigger, its Warrior token, its delayed sacrifice, and a program
/// that creates the batch of attacking tokens as its only action.
fn mobilize_batch<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<&'a vizier_rules::Program> {
    let expected = TriggerDefinition {
        event: TriggerEventKind::AttackersDeclared,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: crate::TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Source,
        captures: Vec::new(),
        observation_condition: None,
    };
    let mut metadata = ability.clone();
    metadata.link = None;
    metadata.token_definitions.clear();
    if !crate::ability_contract::unstaged_metadata(&metadata)
        || ability.kind != AbilityKind::Triggered
        || ability.trigger.as_deref() != Some(&expected)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || !ability.static_contributions.is_empty()
        || !ability.captures.is_empty()
        || ability.token_definitions.len() != 1
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                ..AbilityPrograms::default()
            })
    {
        return None;
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))?;
    if !creates_one_batch(program) {
        return None;
    }
    let token = catalog.token(ability.token_definitions[0])?;
    let creature = catalog.registries.card_types.id_for("Creature")?;
    let warrior = catalog.registries.subtypes.id_for("Warrior")?;
    let mut red = crate::ColorSet::default();
    red.insert(crate::ManaColor::Red);
    if catalog.registries.card_names.id_for("Warrior Token") != Some(token.name)
        || catalog
            .cost(token.mana_cost)
            .is_none_or(|cost| !cost.symbols.is_empty())
        || token.transform_into.is_some()
        || token.colors != red
        || token.type_line.card_types != [creature]
        || token.type_line.subtypes != [warrior]
        || !token.type_line.supertypes.is_empty()
        || token.power != Some(crate::NumberExpr::Constant(1))
        || token.toughness != Some(crate::NumberExpr::Constant(1))
        || !token.abilities.is_empty()
        || !token.keywords.is_empty()
    {
        return None;
    }
    let linked = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))?;
    let mut delayed = expected;
    delayed.event = TriggerEventKind::StepOrPhase;
    delayed.step = Some(crate::TriggerStep::End);
    delayed.controller_scope = crate::TriggerControllerScope::Any;
    delayed.subject = TriggerSubject::Any;
    let mut metadata = linked.clone();
    metadata.link = None;
    (crate::ability_contract::unstaged_metadata(&metadata)
        && linked.kind == AbilityKind::Triggered
        && linked.active_zones.zones.as_slice() == [AbilityZone::Battlefield]
        && linked.trigger.as_deref() == Some(&delayed)
        && linked.targets.is_empty()
        && linked.static_contributions.is_empty()
        && linked.captures.is_empty()
        && linked.programs
            == (AbilityPrograms {
                resolution: linked.programs.resolution,
                ..AbilityPrograms::default()
            })
        && linked
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| *program == crate::mobilize_program::sacrifice_program()))
    .then_some(program)
}

/// One scheduled boundary, one creation of the attacking batch at it, and no
/// other action. The number of tokens is whatever the program reads.
fn creates_one_batch(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{ActionKind, Operation};
    let mut actions = program.operations.iter().filter_map(|operation| {
        let Operation::ApplyAction { kind, .. } = operation else {
            return None;
        };
        Some(*kind)
    });
    program.kind == vizier_rules::ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && actions.next() == Some(ActionKind::AttackingTokenBatchWithDelayedSacrifice)
        && actions.next().is_none()
}

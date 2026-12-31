//! Fresh physical spells are authored facts, never simulated gameplay casts.
use super::{EditorZone, PositionEditError, SemanticSetup};
use crate::state::MagicCost as _;
use crate::state::{
    CastMethod, GameInt, LockedCost, MagicEventKind, ModeId, ObjectRole, PaymentRecord,
    RegionPlacement, SpellState, StackChoices, VariableId, ZoneKind,
};
use crate::{DefinitionId, TargetSelection};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

#[path = "editor_spell_payment.rs"]
mod payment;
pub use payment::EditorPaidMana;
#[path = "editor_spell_support.rs"]
mod support;
pub use support::EditorSpellUnavailable;
#[path = "editor_spell_discovery.rs"]
mod discovery;
pub use discovery::{
    EditorSpellChoices, EditorSpellDiscovery, EditorSpellDivision, EditorSpellModes,
};

/// Declare a normal, default-face spell and its printed mana payment. This
/// records historical context without altering resources, turn usage or triggers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSpell {
    pub definition: DefinitionId,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub origin: EditorZone,
    pub modes: Vec<ModeId>,
    pub x: Option<GameInt>,
    pub targets: Vec<TargetSelection>,
    /// Index in the pinned card's production printed-cost options (e.g. hybrid).
    pub printed_cost_option: usize,
    pub paid_mana: Vec<EditorPaidMana>,
}

pub(super) fn construct(
    setup: &mut SemanticSetup,
    value: &EditorSpell,
) -> Result<(), PositionEditError> {
    super::stack::boundary(setup)?;
    let engine = setup.engine();
    support::validate(engine, value)?;
    if support::unavailable(engine, value.definition)?.is_some() {
        return Err(PositionEditError::UnsupportedSpellConstruction);
    }
    let mut choices = choices(value)?;
    let requirements = engine
        .pack
        .locked_mana_cost_options_with_variables(value.definition, &choices.variables)
        .and_then(|options| options.get(value.printed_cost_option).cloned())
        .ok_or(PositionEditError::InvalidSpellPayment)?;
    let payment = payment::record(&value.paid_mana, &requirements)?;
    let mut cost = LockedCost::mana(requirements);
    cost.chosen_variables.clone_from(&choices.variables);
    let object = stage(setup, value, &choices, cost, payment)?;
    let engine = setup.engine();
    let subject = crate::game::in_flight::InFlightSubject::Cast(object);
    let offers = offers(engine, object, &choices);
    let targets = crate::game::target_selection::validate(&offers, &value.targets)
        .ok_or(PositionEditError::InvalidSpellChoices)?;
    let before = choices.clone();
    choices.target_groups = targets.target_groups;
    choices.divisions = targets.divisions;
    engine
        .validate_in_flight_choices(subject, value.controller, &choices)
        .map_err(|_| PositionEditError::InvalidSpellChoices)?;
    if choices != before {
        setup
            .stage(vec![MagicEventKind::StackChoicesChanged {
                object,
                before: Box::new(before),
                after: Box::new(choices),
            }])
            .map_err(|_| PositionEditError::InvalidPosition)?;
    }
    super::stack::reopen_priority(setup)
}

fn choices(value: &EditorSpell) -> Result<StackChoices, PositionEditError> {
    let mut choices = crate::game::target_selection::declare(&value.targets)
        .ok_or(PositionEditError::InvalidSpellChoices)?;
    choices.modes.clone_from(&value.modes);
    choices.variables = value
        .x
        .map(|x| BTreeMap::from([(VariableId(0), x)]))
        .unwrap_or_default();
    Ok(choices)
}

fn stage(
    setup: &mut SemanticSetup,
    value: &EditorSpell,
    choices: &StackChoices,
    cost: LockedCost,
    payment: PaymentRecord,
) -> Result<ObjectId, PositionEditError> {
    let engine = setup.engine();
    let ability = support::ability(engine, value.definition)?;
    let role = ObjectRole::Spell(vizier_core::Shared::new(SpellState {
        controller: value.controller,
        cast_from: super::zone_location(engine, value.origin)?,
        cast_via: CastMethod::Normal,
        program: crate::game::query_spell_program::program_for_ability(
            &engine.pack,
            ability,
            choices,
        ),
        choices: choices.clone(),
        cost,
        payment,
        cast_event: engine.state.next_event,
    }));
    let stack = engine.location(ZoneKind::Stack, None);
    setup
        .add_physical_card(
            value.definition,
            value.owner,
            stack,
            role,
            RegionPlacement::Top,
        )
        .map_err(|_| PositionEditError::InvalidPosition)?;
    setup
        .engine()
        .stack_objects()
        .last()
        .copied()
        .ok_or(PositionEditError::InvalidStack)
}

fn offers(
    engine: &crate::MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Vec<crate::PendingTargetGroup> {
    let subject = crate::game::in_flight::InFlightSubject::Cast(object);
    let mut offers = engine.legal_target_groups_for_subject_with_choices(subject, choices);
    // A provisional spell must never become a target candidate for itself.
    for group in &mut offers {
        group
            .legal_targets
            .retain(|target| *target != crate::Target::Object(object));
    }
    offers
}

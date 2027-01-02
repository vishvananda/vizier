//! Binding the parameters of a program that names event values by role
//! (CR 603.2). Its other parameters read no value of the event, so "you" and
//! the source cannot take the event's player or object (CR 109.5, 113.7a).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefinition, DefinitionCatalog, EventRole, TriggerEventKind, event_parameter,
    reads_event_values, stores_player_on_request,
};
use vizier_core::PlayerId;
use vizier_rules::{Program, Register, ValueType};

use crate::game::EngineFault;
use crate::game::evaluator::RuntimeValue;
use crate::game::query::RulesQuery;
use crate::state::{ObjectReference, StackAbilityState, TypedValue};

/// How one parameter of a triggered program is bound.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum EventBinding<'a> {
    /// The program names no event value, or the ordinary rule of the
    /// parameter's type reads none.
    Ordinary,
    Player(PlayerId),
    Object(&'a ObjectReference),
    Number(i64),
    /// The ability's controller.
    Controller,
    /// The ability's source.
    Source,
    /// The event stored no value for the named role.
    Missing,
}

/// The second condition program, of an intervening "if" beside an event
/// condition.
pub(super) fn beside_program(
    trigger: &vizier_content_magic::TriggerDefinition,
) -> Option<vizier_content_magic::ProgramId> {
    if let Some(vizier_content_magic::TriggerConditionDefinition::Program(program)) =
        trigger.intervening_condition
    {
        Some(program)
    } else {
        None
    }
}

/// Whether the resolving program or the condition program names the player of
/// the event. An observer stores that player only for such an ability,
/// because an untagged program takes a stored player in the place of "you".
pub(super) fn names_event_player(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    [
        ability.programs.resolution,
        ability
            .trigger
            .as_ref()
            .and_then(|trigger| trigger.condition_program),
        ability
            .trigger
            .as_ref()
            .and_then(|trigger| beside_program(trigger)),
    ]
    .into_iter()
    .flatten()
    // The player is stored before the modes are chosen.
    .chain(
        ability
            .mode_choice
            .iter()
            .flat_map(|choice| choice.modes.iter().map(|mode| mode.program)),
    )
    .filter_map(|id| catalog.program(id))
    .any(|program| event_parameter(program, EventRole::Player).is_some())
}

/// Whether one observation by `event` stores the player only because the
/// ability names it.
pub(super) fn requests_event_player(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    event: TriggerEventKind,
) -> bool {
    ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| stores_player_on_request(event, trigger.subject, &trigger.captures))
        && names_event_player(catalog, ability)
}

/// Put the player of an observed event before its other values (CR 603.2,
/// 603.7c). The values stay as they are for an ability that names no player.
pub(super) fn add_event_player(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    event: TriggerEventKind,
    player: Option<PlayerId>,
    captured: &mut Vec<TypedValue>,
) -> Result<(), EngineFault> {
    if requests_event_player(catalog, ability, event) {
        let player = player.ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
        captured.insert(0, TypedValue::Player(player));
    }
    Ok(())
}

/// The number of leading stored players that the resolving program must not
/// take: the player that only the condition of the ability names.
pub(super) fn unnamed_players(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    program: &Program,
) -> usize {
    let stored = ability
        .trigger
        .as_ref()
        .is_some_and(|trigger| requests_event_player(catalog, ability, trigger.event));
    usize::from(stored && event_parameter(program, EventRole::Player).is_none())
}

/// Whether `parameter` is bound by role and not by its type and position.
pub(super) fn by_role(program: &Program, parameter: Register, captured: &[TypedValue]) -> bool {
    binding(program, parameter, captured) != EventBinding::Ordinary
}

/// The value of a parameter that `by_role` claims.
pub(super) fn value(
    engine: RulesQuery<'_>,
    program: &Program,
    ability: &StackAbilityState,
    parameter: Register,
) -> Option<RuntimeValue> {
    let player = |id| engine.player(id).map(|_| RuntimeValue::Player(id));
    let object = |reference: &ObjectReference| {
        engine
            .information_reference(reference)
            .map(RuntimeValue::Object)
    };
    match binding(program, parameter, &ability.captured) {
        EventBinding::Player(id) => player(id),
        EventBinding::Object(reference) => object(reference),
        EventBinding::Number(amount) => Some(RuntimeValue::Int(amount)),
        EventBinding::Controller => player(ability.controller),
        EventBinding::Source => object(&ability.source),
        EventBinding::Ordinary | EventBinding::Missing => None,
    }
}

/// The stored values are the lists of the event. A role reads the first value
/// of its type, which the compiler admits only for events that store that
/// value first.
pub(super) fn binding<'a>(
    program: &Program,
    parameter: Register,
    captured: &'a [TypedValue],
) -> EventBinding<'a> {
    if !reads_event_values(program) {
        return EventBinding::Ordinary;
    }
    let role = EventRole::ALL
        .into_iter()
        .find(|role| event_parameter(program, *role) == Some(parameter));
    // The values of the event, or those that the creator kept.
    let (event, kept) = crate::game::created_watchers::split_kept(captured);
    let captured = if role.is_some_and(|role| EventRole::KEPT.contains(&role)) {
        kept
    } else {
        event
    };
    match role {
        Some(EventRole::Player | EventRole::KeptPlayer) => captured
            .iter()
            .find_map(|value| {
                if let TypedValue::Player(player) = value {
                    Some(*player)
                } else {
                    None
                }
            })
            .map_or(EventBinding::Missing, EventBinding::Player),
        Some(EventRole::Object | EventRole::Dealer | EventRole::KeptObject) => captured
            .iter()
            .find_map(|value| {
                if let TypedValue::Object(object) = value {
                    Some(object)
                } else {
                    None
                }
            })
            .map_or(EventBinding::Missing, EventBinding::Object),
        Some(EventRole::Amount | EventRole::KeptNumber) => captured
            .iter()
            .find_map(|value| {
                if let TypedValue::Integer(amount) = value {
                    Some(amount.get())
                } else {
                    None
                }
            })
            .map_or(EventBinding::Missing, EventBinding::Number),
        None if parameter.value_type == ValueType::Object => EventBinding::Source,
        // A stored number that the program does not name is a flag or a count.
        None if parameter.value_type == ValueType::Int => EventBinding::Missing,
        None if parameter.value_type == ValueType::Player
            && !super::trigger_parameter_role::is_validated_target(program, parameter)
            && super::trigger_controller_binding::parameter(program) != Some(parameter) =>
        {
            EventBinding::Controller
        }
        None => EventBinding::Ordinary,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::GameInt;
    use vizier_content_magic::tag_event_parameter;
    use vizier_core::ObjectId;
    use vizier_rules::{Operation, ProgramKind};

    fn program(parameters: &[Register]) -> Program {
        Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: parameters.to_vec(),
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::default(),
            operations: vec![Operation::Return],
        }
    }

    #[test]
    fn an_untagged_controller_cannot_take_the_event_player() {
        let event = Register::new(0, ValueType::Player);
        let you = Register::new(1, ValueType::Player);
        let mut program = program(&[event, you]);
        tag_event_parameter(&mut program, EventRole::Player, event);
        let captured = [TypedValue::Player(PlayerId(1))];
        assert_eq!(
            binding(&program, event, &captured),
            EventBinding::Player(PlayerId(1))
        );
        assert_eq!(binding(&program, you, &captured), EventBinding::Controller);
    }

    #[test]
    fn an_untagged_source_cannot_take_the_event_object() {
        let event = Register::new(0, ValueType::Object);
        let source = Register::new(1, ValueType::Object);
        // The source comes first, so type and position would bind it wrongly.
        let mut program = program(&[source, event]);
        tag_event_parameter(&mut program, EventRole::Object, event);
        let stored = ObjectReference::Live(ObjectId::from_parts(1, 1));
        let captured = [TypedValue::Object(stored.clone())];
        assert_eq!(binding(&program, source, &captured), EventBinding::Source);
        assert_eq!(
            binding(&program, event, &captured),
            EventBinding::Object(&stored)
        );
    }

    #[test]
    fn a_named_role_reads_its_own_type_and_reports_an_absent_value() {
        let amount = Register::new(0, ValueType::Int);
        let player = Register::new(1, ValueType::Player);
        let mut program = program(&[amount, player]);
        tag_event_parameter(&mut program, EventRole::Amount, amount);
        tag_event_parameter(&mut program, EventRole::Player, player);
        let captured = [
            TypedValue::Player(PlayerId(2)),
            TypedValue::Integer(GameInt::new(3)),
        ];
        assert_eq!(
            binding(&program, amount, &captured),
            EventBinding::Number(3)
        );
        assert_eq!(binding(&program, player, &[]), EventBinding::Missing);
    }

    #[test]
    fn observed_object_keeps_its_incarnation_and_rejects_other_roles() {
        let object = Register::new(0, ValueType::Object);
        let source = Register::new(1, ValueType::Object);
        let player = Register::new(2, ValueType::Player);
        let mut program = program(&[source, object, player]);
        tag_event_parameter(&mut program, EventRole::Object, object);
        let departed = ObjectReference::LastKnown(crate::state::LastKnownId::from_index(7));
        let values = [TypedValue::Object(departed.clone())];
        assert_eq!(
            binding(&program, object, &values),
            EventBinding::Object(&departed)
        );
        assert_eq!(binding(&program, source, &values), EventBinding::Source);
        assert_eq!(binding(&program, player, &values), EventBinding::Controller);
        assert_eq!(
            binding(&program, object, &[TypedValue::Player(PlayerId(1))]),
            EventBinding::Missing
        );
        let reincarnation = ObjectReference::Live(ObjectId::from_parts(7, 2));
        assert_ne!(departed, reincarnation);
    }

    #[test]
    fn named_object_does_not_replace_announced_targets() {
        let event = Register::new(0, ValueType::Object);
        let target = Register::new(1, ValueType::Target);
        let target_player = Register::new(2, ValueType::Player);
        let mut program = program(&[event, target, target_player]);
        program.operations.insert(
            0,
            Operation::ValidateTarget {
                target: target_player,
                target_spec: 1,
            },
        );
        tag_event_parameter(&mut program, EventRole::Object, event);
        let values = [TypedValue::Object(ObjectReference::Live(
            ObjectId::from_parts(1, 1),
        ))];
        assert_eq!(binding(&program, target, &values), EventBinding::Ordinary);
        assert_eq!(
            binding(&program, target_player, &values),
            EventBinding::Ordinary
        );
    }

    #[test]
    fn a_program_without_roles_keeps_the_ordinary_rules() {
        let player = Register::new(0, ValueType::Player);
        let program = program(&[player]);
        assert_eq!(
            binding(&program, player, &[TypedValue::Player(PlayerId(1))]),
            EventBinding::Ordinary
        );
    }
}

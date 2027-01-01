//! A scheduled player parameter is bound at creation. An indexed sibling
//! receives no value from that registration (CR 603.7c, 603.7e).
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::state::TypedValue;
use vizier_content_magic::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, DELAYED_FOLLOWUP_LINK_ROLE, DefinitionCatalog,
    EventRole, ProgramId, TriggerEventKind, TriggerStep, TriggerSubject, event_parameter,
};
use vizier_rules::{
    ActionKind, Operation, Program, ProgramKind, QueryKind, Register, SCHEDULED_REFERENCE_CAPTURE,
    ScheduleBoundaryKind, ValueType,
};

pub(in crate::game) struct Schema {
    pub(in crate::game) program: ProgramId,
    pub(in crate::game) boundary: ScheduleBoundaryKind,
    pub(in crate::game) player: bool,
}

impl Schema {
    pub(in crate::game) fn valid<O, C>(&self, values: &[TypedValue<O, C>]) -> bool {
        if self.player {
            matches!(values, [TypedValue::Player(_)])
        } else {
            values.is_empty()
        }
    }
}

pub(in crate::game) fn schema(
    catalog: &DefinitionCatalog,
    child: &AbilityDefinition,
) -> Option<Schema> {
    let link = child.link?;
    let player = link.role == AbilityLinkRole::Pair;
    if !player && link.role != DELAYED_FOLLOWUP_LINK_ROLE {
        return None;
    }
    let parent = catalog
        .ability(catalog.linked_ability_with_role(child.id, AbilityLinkRole::LinkedReference)?)?;
    let first = catalog.ability(catalog.linked_ability_pair(parent.id)?)?;
    let named = catalog.program(first.programs.resolution?)?;
    let [drawer] = named.parameters.as_slice() else {
        return None;
    };
    if parent.kind != AbilityKind::Spell
        || child.owner != parent.owner
        || child.kind != AbilityKind::Triggered
        || child.link?.group != parent.link?.group
        || !child.token_definitions.is_empty()
        || event_parameter(named, EventRole::Player) != Some(*drawer)
    {
        return None;
    }
    if player {
        if first.id != child.id {
            return None;
        }
    } else {
        let payload = catalog.program(child.programs.resolution?)?;
        if catalog.linked_ability_with_role(parent.id, DELAYED_FOLLOWUP_LINK_ROLE) != Some(child.id)
            || !payload.captures.is_empty()
            || !matches!(payload.parameters.as_slice(), [p] if p.value_type == ValueType::Player)
        {
            return None;
        }
    }
    let program = parent.programs.resolution?;
    let boundary = registration(catalog.program(program)?, player)?;
    let trigger = child.trigger.as_ref()?;
    (trigger.event == TriggerEventKind::StepOrPhase
        && trigger.subject == TriggerSubject::Any
        && trigger.step == Some(TriggerStep::from(boundary.step))
        && trigger.additional_events.is_empty()
        && trigger.captures.is_empty())
    .then_some(Schema {
        program,
        boundary,
        player,
    })
}

/// The player is exactly the public controller query of an announced
/// target. Require both the written capture and the corresponding link.
fn registration(program: &Program, player: bool) -> Option<ScheduleBoundaryKind> {
    if program.kind != ProgramKind::Resolution {
        return None;
    }
    let mut first = None;
    let mut second = None;
    for (at, op) in program.operations.iter().enumerate() {
        let Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        } = op
        else {
            continue;
        };
        let before = &program.operations[..at];
        let [ability, timing, rest @ ..] = inputs.as_slice() else {
            return None;
        };
        if ability.value_type != ValueType::Ability || !program.parameters.contains(ability) {
            return None;
        }
        let boundary = before.iter().find_map(|op| {
            if let Operation::ConstScheduleBoundary { out, value } = op
                && out == timing
            {
                return Some(*value);
            }
            None
        })?;
        if rest.is_empty() {
            if first.is_some() || !player_capture(program, before) {
                return None;
            }
            first = Some(boundary);
        } else {
            let [index] = rest else { return None };
            if first.is_none()
                || second.is_some()
                || !before
                    .iter()
                    .any(|op| matches!(op, Operation::ConstInt { out, value: 1 } if out == index))
            {
                return None;
            }
            second = Some(boundary);
        }
    }
    if player { first } else { second }
}

fn player_capture(program: &Program, before: &[Operation]) -> bool {
    let [capture] = program.captures.as_slice() else {
        return false;
    };
    if capture.tag != SCHEDULED_REFERENCE_CAPTURE || capture.value_type != ValueType::Target {
        return false;
    }
    let mut player = None::<Register>;
    let mut reference = None;
    let mut captured = false;
    for op in before {
        if let Operation::Query {
            out,
            kind: QueryKind::TargetController,
            inputs,
        } = op
            && let [target] = inputs.as_slice()
            && program.parameters.contains(target)
            && target.value_type == ValueType::Target
            && before.iter().any(|op| {
                matches!(op,
                Operation::ValidateTarget { target: checked, .. } if checked == target)
            })
        {
            player = Some(*out);
        }
        if let Operation::AsTarget { out, input } = op
            && player == Some(*input)
        {
            reference = Some(*out);
        }
        if let Operation::Capture { capture_tag, value } = op {
            if captured || *capture_tag != capture.tag || Some(*value) != reference {
                return false;
            }
            captured = true;
        }
    }
    captured
}

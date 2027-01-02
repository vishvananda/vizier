//! CR 607. Admit one pair of player-link operations on a face. Only the
//! entering ability can write the note, and only its departure can read it.
use crate::{
    AbilityDefinition, AbilityKind, AbilityOwner, AbilityZone, DefinitionCatalog, TargetChooser,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, QueryKind, ValueType};

fn writes(op: &Operation) -> bool {
    matches!(
        op,
        Operation::ApplyAction {
            kind: ActionKind::RememberPlayer,
            ..
        }
    )
}

fn reads(op: &Operation) -> bool {
    matches!(
        op,
        Operation::Query {
            kind: QueryKind::RememberedPlayer,
            ..
        }
    )
}

fn roles(program: &Program) -> (bool, bool) {
    let writer = program
        .required_capabilities
        .contains(&Capability::CoreAction(ActionKind::RememberPlayer));
    let reader = program
        .required_capabilities
        .contains(&Capability::StateQuery)
        && crate::any_operation(&program.operations, &reads);
    (writer, reader)
}

fn validated_player(ability: &AbilityDefinition, program: &Program) -> bool {
    let [target] = ability.targets.as_slice() else {
        return false;
    };
    if target.minimum != 1
        || target.maximum != 1
        || target.chooser != TargetChooser::AbilityController
    {
        return false;
    }
    let mut validated = None;
    let mut noted = false;
    for op in &program.operations {
        if let Operation::ValidateTarget {
            target,
            target_spec: 1,
        } = op
            && target.value_type == ValueType::Player
            && program.parameters.contains(target)
        {
            validated = Some(*target);
        }
        if let Operation::ApplyAction {
            kind: ActionKind::RememberPlayer,
            inputs,
            item_bound,
            ..
        } = op
        {
            if noted
                || *item_bound != 1
                || inputs.len() != 1
                || inputs.first().copied() != validated
            {
                return false;
            }
            noted = true;
        } else if crate::any_operation(std::slice::from_ref(op), &writes) {
            return false;
        }
    }
    noted
}

pub(crate) fn valid(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return true;
    };
    let (writer, reader) = roles(program);
    if !writer && !reader {
        return true;
    }
    let AbilityOwner::Face(face) = ability.owner else {
        return false;
    };
    let (Some(face), Some(trigger)) = (catalog.face(face), ability.trigger.as_ref()) else {
        return false;
    };
    if writer == reader
        || program.kind != ProgramKind::TriggerResolution
        || ability.kind != AbilityKind::Triggered
        || ability.mode_choice.is_some()
        || !face.abilities.contains(&ability.id)
        || !trigger.additional_events.is_empty()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
    {
        return false;
    }
    if writer {
        if trigger.to_zone != Some(AbilityZone::Battlefield) || !validated_player(ability, program)
        {
            return false;
        }
    } else if trigger.from_zone != Some(AbilityZone::Battlefield)
        || !ability.targets.is_empty()
        || !program.operations.iter().any(reads)
    {
        return false;
    }
    let mut writers = 0;
    let mut readers = 0;
    for &id in &face.abilities {
        let Some(peer) = catalog.ability(id) else {
            return false;
        };
        if peer.owner == ability.owner
            && let Some(program) = peer.programs.resolution.and_then(|id| catalog.program(id))
        {
            let (peer_writes, peer_reads) = roles(program);
            writers += usize::from(peer_writes);
            readers += usize::from(peer_reads);
        }
    }
    writers == 1 && readers == 1
}

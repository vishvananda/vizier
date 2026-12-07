//! The Aura is a target and its new host is a resolution selection.
use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, Capability, IterationAuthority, Operation, Program, ProgramKind, Register,
    ValueType,
};

use crate::{
    AbilityDefinition, AbilityKind, CardTypeId, DefinitionCatalog, TargetPredicate, TriggerPlayer,
};

pub struct HostPolicy<'a> {
    pub types: &'a [CardTypeId],
    pub shares_original_type: bool,
}

#[must_use]
pub fn host_policy<'a>(
    catalog: &DefinitionCatalog,
    ability: &'a AbilityDefinition,
) -> Option<HostPolicy<'a>> {
    let choice = ability.resolution_object_choice.as_ref()?;
    if ability.mode_choice.is_some()
        || ability.trigger.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.resolution_subgame.is_some()
    {
        return None;
    }
    let [aura] = ability.targets.as_slice() else {
        return None;
    };
    let TargetPredicate::PermanentAttachedToTypes {
        required_subtypes,
        attached_to_types,
    } = &aura.predicate
    else {
        return None;
    };
    let TargetPredicate::PermanentTypes(types) = &choice.predicate else {
        return None;
    };
    if required_subtypes.as_slice() != [catalog.registries.subtypes.id_for("Aura")?]
        || attached_to_types != types
        || aura.minimum != 1
        || aura.maximum != 1
        || !aura.distinct
        || aura.chooser != crate::TargetChooser::AbilityController
        || choice.minimum != 1
        || choice.maximum != 1
        || choice.reveal
        || choice.chooser != TriggerPlayer::AbilityController
        || choice.source_player != TriggerPlayer::AbilityController
    {
        return None;
    }
    let creature = catalog.registries.card_types.id_for("Creature")?;
    let shares_original_type = match ability.kind {
        AbilityKind::Activated if types.as_slice() == [creature] => false,
        AbilityKind::Spell
            if types.as_slice() == [creature, catalog.registries.card_types.id_for("Land")?] =>
        {
            true
        }
        _ => return None,
    };
    (*catalog.program(ability.programs.resolution?)? == program()).then_some(HostPolicy {
        types,
        shares_original_type,
    })
}

#[must_use]
pub fn program() -> Program {
    let aura = Register::new(0, ValueType::Target);
    let chosen = Register::new(1, ValueType::ObjectSet);
    let host = Register::new(2, ValueType::Object);
    let target = Register::new(3, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![aura, chosen],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::AttachTargetToTarget),
            Capability::TargetValidation,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: aura,
                target_spec: 1,
            },
            Operation::ForEach {
                collection: chosen,
                item: host,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: host,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::AttachTargetToTarget,
                        inputs: vec![aura, target],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    }
}

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TargetControllerRelation, TargetPredicate,
};
use vizier_rules::{ActionKind, Operation, Program};

use super::fragments::{TokenBuilder, append_power_toughness_modifier, target_phrase};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("fight program"))?;
    if !contains_fight(program) {
        return Err(RulesTextErrorKind::InvalidProgramShape("fight action"));
    }
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape("fight target"));
    };
    let target_text = match &target.predicate {
        TargetPredicate::PermanentCharacteristics {
            controller: TargetControllerRelation::NotSourceController,
            exclude_source: false,
            ..
        } => "target creature you don't control",
        TargetPredicate::PermanentCharacteristics {
            controller: TargetControllerRelation::OpponentOfSourceController,
            exclude_source: true,
            ..
        } => "target creature an opponent controls",
        TargetPredicate::PermanentCharacteristics {
            controller: TargetControllerRelation::Any,
            exclude_source: true,
            ..
        } => "another target creature",
        TargetPredicate::PermanentTypes(types)
            if catalog
                .registries
                .card_types
                .id_for("Creature")
                .is_some_and(|kind| *types == [kind]) =>
        {
            "target creature"
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "fight target predicate",
            ));
        }
    };
    let optional = program
        .operations
        .iter()
        .any(|operation| matches!(operation, Operation::Choose { .. }));
    let mut output = TokenBuilder::default();
    if optional {
        output.text(format!(
            "When this creature enters, you may have it fight {target_text}."
        ));
    } else {
        output.text(format!(
            "When this creature enters, it fights {target_text}."
        ));
    }
    Ok(output.finish())
}

pub(super) fn render_pair(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "two target fight program",
        ))?;
    let [first, second] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape("two fight targets"));
    };
    if !contains_fight(program)
        || !matches!(first.predicate, TargetPredicate::PermanentTypes(_))
        || !matches!(
            second.predicate,
            TargetPredicate::CreatureWithoutSharedTypesWithTarget { target_group: 1 }
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "disjoint creature fight",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Choose two target creatures that share no creature types. Those creatures fight each other.");
    Ok(output.finish())
}

pub(super) fn render_controlled_pair(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [first, second] = controlled_pair_targets(ability)?;
    if !is_pair_program(program) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "two controlled fight targets",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("Target ");
    output.extend(target_phrase(catalog, first)?);
    output.text(" fights target ");
    output.extend(target_phrase(catalog, second)?);
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_modified_pair(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_modified_pair_with_link(catalog, ability, "It")
}

pub(super) fn render_modified_pair_explicit(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_modified_pair_with_link(catalog, ability, "Then it")
}

fn render_modified_pair_with_link(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    subject: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        RulesTextErrorKind::InvalidProgramShape("temporary modifier before controlled fight");
    let [first, second] = controlled_pair_targets(ability)?;
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [
        Operation::ValidateTarget {
            target: changed,
            target_spec: 1,
        },
        ..,
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            ..
        },
        Operation::ValidateTarget {
            target: other,
            target_spec: 2,
        },
        Operation::ApplyAction {
            kind: ActionKind::Fight,
            inputs,
            continuation_slot: None,
            item_bound: 2,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid);
    };
    let same_capture = program.operations.iter().any(|operation| {
        matches!(operation, Operation::Capture { capture_tag: 0, value } if value == changed)
    });
    if !same_capture || inputs.as_slice() != [*changed, *other] {
        return Err(invalid);
    }
    let pump = super::action_render::decode_pump(catalog, ability)?;
    if pump.duration != vizier_rules::DurationKind::UntilEndOfTurn {
        return Err(invalid);
    }
    let mut output = TokenBuilder::default();
    output.text("Target ");
    output.extend(target_phrase(catalog, first)?);
    output.text(" gets ");
    append_power_toughness_modifier(&mut output, pump.power, pump.toughness);
    output.text(" until end of turn. ");
    output.text(subject);
    output.text(" fights target ");
    output.extend(target_phrase(catalog, second)?);
    output.text(".");
    Ok(output.finish())
}

fn controlled_pair_targets(
    ability: &AbilityDefinition,
) -> Result<[&crate::TargetGroupDefinition; 2], RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("two controlled fight targets");
    let [first, second] = ability.targets.as_slice() else {
        return Err(invalid);
    };
    if ability.kind != crate::AbilityKind::Spell
        || !matches!(
            &first.predicate,
            TargetPredicate::PermanentCharacteristics {
                controller: TargetControllerRelation::SourceController,
                ..
            }
        )
        || !matches!(
            &second.predicate,
            TargetPredicate::PermanentCharacteristics {
                controller: TargetControllerRelation::NotSourceController
                    | TargetControllerRelation::OpponentOfSourceController,
                ..
            }
        )
        || [first, second]
            .into_iter()
            .any(|target| target.minimum != 1 || target.maximum != 1)
    {
        return Err(invalid);
    }
    Ok([first, second])
}

fn is_pair_program(program: &Program) -> bool {
    let [
        Operation::ValidateTarget {
            target: first,
            target_spec: 1,
        },
        Operation::ValidateTarget {
            target: second,
            target_spec: 2,
        },
        Operation::ApplyAction {
            kind: ActionKind::Fight,
            inputs,
            continuation_slot: None,
            item_bound: 2,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    inputs.as_slice() == [*first, *second]
}

pub(super) fn append_target_phrase(output: &mut TokenBuilder) {
    output.text("creature that shares no creature types with the first target");
}

fn contains_fight(program: &Program) -> bool {
    fn in_operations(operations: &[Operation]) -> bool {
        operations.iter().any(|operation| match operation {
            Operation::ApplyAction {
                kind: ActionKind::Fight,
                ..
            } => true,
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => in_operations(then_operations) || in_operations(else_operations),
            _ => false,
        })
    }
    in_operations(&program.operations)
}

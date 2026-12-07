use vizier_rules::{ActionKind, Operation, ProgramKind, QueryKind, RegionKind, ValueType};

use super::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, ProgramDecoder,
    RulesTextErrorKind, RulesTextToken, TokenBuilder,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("return target then surveil");
    let [target, controller, source_ability] = decoder.program.parameters.as_slice() else {
        return Err(invalid());
    };
    if target.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || source_ability.value_type != ValueType::Ability
        || decoder.program.kind != ProgramKind::Resolution
    {
        return Err(invalid());
    }
    let mut movement_program = decoder.program.clone();
    movement_program.operations.truncate(7);
    movement_program.operations.push(Operation::Return);
    let movement_decoder = ProgramDecoder::new(&movement_program)?;
    if movement_decoder.zone_move_target()? != AbilityZone::Hand {
        return Err(invalid());
    }
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Query {
            out: owner,
            kind: QueryKind::Owner,
            inputs: owner_inputs,
        },
        Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Hand,
            owner: Some(hand_owner),
        },
        Operation::ConstInt {
            out: ordinal,
            value: 0,
        },
        Operation::ConstBool {
            out: grant,
            value: false,
        },
        Operation::ConstBool {
            out: exile,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::RelocateObject,
            inputs: movement,
            continuation_slot: None,
            item_bound: 1,
        },
        tail @ ..,
    ] = decoder.program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if validated != target
        || owner_inputs != &[*target]
        || hand_owner != owner
        || movement
            != &[
                *target,
                *hand,
                *controller,
                *source_ability,
                *ordinal,
                *grant,
                *exile,
            ]
        || !matches!(
            tail,
            [
                Operation::ResolveRegion {
                    kind: RegionKind::Library,
                    ..
                },
                Operation::ResolveRegion {
                    kind: RegionKind::Graveyard,
                    ..
                },
                Operation::ConstInt { .. },
                Operation::ApplyAction {
                    kind: ActionKind::InspectLibraryTop,
                    continuation_slot: None,
                    ..
                },
                Operation::ApplyAction {
                    kind: ActionKind::ReorderRegionTop,
                    continuation_slot: Some(0),
                    ..
                },
                Operation::Return,
            ]
        )
    {
        return Err(invalid());
    }
    let mut program = decoder.program.clone();
    program.parameters = vec![*controller];
    program.operations = tail.to_vec();
    let tail_decoder = ProgramDecoder::new(&program)?;
    let mut tail_ability = ability.clone();
    tail_ability.activation = None;
    let mut output = TokenBuilder::default();
    output.extend(super::super::action_render::render_zone_move_with_decoder(
        catalog,
        face,
        ability,
        &movement_decoder,
    )?);
    output.text(" ");
    output.extend(super::surveil::render(
        catalog,
        face,
        &tail_ability,
        &tail_decoder,
    )?);
    Ok(output.finish())
}

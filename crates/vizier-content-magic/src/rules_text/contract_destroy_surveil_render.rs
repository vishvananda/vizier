use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

use super::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, ProgramDecoder, RulesTextErrorKind,
    RulesTextToken, TokenBuilder,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    decoder: &ProgramDecoder<'_>,
    separate_clauses: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("destroy target then surveil");
    let [target, controller] = decoder.program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstBool { out: boolean, .. },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        tail @ ..,
    ] = decoder.program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if decoder.program.kind != ProgramKind::Resolution
        || target.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || validated != target
        || inputs != &[*target, *boolean]
    {
        return Err(invalid());
    }
    let mut primary_program = decoder.program.clone();
    primary_program.parameters = vec![*target];
    primary_program.operations.truncate(3);
    primary_program.operations.push(Operation::Return);
    let primary_decoder = ProgramDecoder::new(&primary_program)?;
    let regeneration = primary_decoder.destroy_target()?;
    let mut tail_program = decoder.program.clone();
    tail_program.parameters = vec![*controller];
    tail_program.operations = tail.to_vec();
    let tail_decoder = ProgramDecoder::new(&tail_program)?;
    let mut output = TokenBuilder::default();
    output.extend(super::super::action_render::render_destroy_with_decoder(
        catalog,
        face,
        ability,
        regeneration,
        &primary_decoder,
    )?);
    output.text(if separate_clauses { "\n" } else { " " });
    output.extend(super::surveil::render(
        catalog,
        face,
        ability,
        &tail_decoder,
    )?);
    Ok(output.finish())
}

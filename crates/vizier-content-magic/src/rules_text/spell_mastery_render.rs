//! Render a spell mastery guard and its ordinary instructions from typed IR.
use super::{RulesTextToken, decode::ProgramDecoder, token::RulesTextErrorKind};
use crate::source_count_condition::decode_source_count_branch;
use crate::{AbilityDefinition, AbilitySource, CharacteristicCount, DefinitionCatalog};
use vizier_rules::{Operation, Program, RestrictionKind};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("spell mastery count branch")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let id = ability
        .programs
        .resolution
        .or_else(|| ability.programs.continuous.first().copied())
        .ok_or_else(invalid)?;
    let program = catalog.program(id).ok_or_else(invalid)?;
    let branch = decode_source_count_branch(program).ok_or_else(invalid)?;
    if branch.count != CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards
        || branch.minimum != 2
    {
        return Err(invalid());
    }
    let mut output = Vec::new();
    if !branch.prefix.is_empty() {
        if !branch.else_operations.is_empty() {
            return Err(invalid());
        }
        output.extend(render_ordinary(
            catalog,
            face,
            ability,
            program,
            branch.prefix,
        )?);
        output.push(RulesTextToken::Text("\n".into()));
    } else if !branch.else_operations.is_empty() {
        output.extend(render_ordinary(
            catalog,
            face,
            ability,
            program,
            branch.else_operations,
        )?);
        output.push(RulesTextToken::Text("\n".into()));
    }
    output.push(RulesTextToken::Text(
        "Spell mastery — If there are two or more instant and/or sorcery cards in your graveyard, "
            .into(),
    ));
    let mut enhanced = if let [
        Operation::EmitRestriction {
            kind: RestrictionKind::SpellCantBeCountered,
            inputs,
        },
    ] = branch.then_operations
    {
        if !inputs.is_empty() || !branch.prefix.is_empty() || !branch.else_operations.is_empty() {
            return Err(invalid());
        }
        vec![RulesTextToken::Text(
            "this spell can't be countered.".into(),
        )]
    } else {
        render_ordinary(catalog, face, ability, program, branch.then_operations)?
    };
    // After the condition the instruction is lower-case, except for a card's name.
    match enhanced.first_mut() {
        Some(RulesTextToken::Text(first)) => first
            .get_mut(..1)
            .ok_or_else(invalid)?
            .make_ascii_lowercase(),
        Some(RulesTextToken::PlayerReference(_, case)) => *case = super::TermCase::Lowercase,
        _ => {}
    }
    if !branch.else_operations.is_empty() {
        // An "instead" damage instruction retains the base's target declaration.
        let split = enhanced.iter().position(|token| matches!(token, RulesTextToken::Text(text) if text.starts_with(" damage to "))).ok_or_else(invalid)?;
        enhanced.truncate(split);
        enhanced.push(RulesTextToken::Text(" damage instead.".into()));
    }
    output.extend(enhanced);
    Ok(output)
}

fn render_ordinary(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    original: &Program,
    operations: &[Operation],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let id = ability.programs.resolution.ok_or_else(invalid)?;
    let mut ordinary = original.clone();
    ordinary.operations = operations.to_vec();
    ordinary.operations.push(Operation::Return);
    ordinary.parameters.retain(|parameter| {
        operations.iter().any(|operation| match operation {
            Operation::ValidateTarget { target, .. } => target == parameter,
            Operation::ResolveRegion { owner, .. } => owner.as_ref() == Some(parameter),
            Operation::ProposeEvent { inputs, .. }
            | Operation::ApplyAction { inputs, .. }
            | Operation::Query { inputs, .. } => inputs.contains(parameter),
            _ => false,
        })
    });
    let decoder = ProgramDecoder::new(&ordinary)?;
    let mut copied = catalog.clone();
    copied.programs[id.index() as usize] = ordinary.clone();
    if decoder.destroy_target().is_ok() {
        return super::action_render::render_destroy(
            &copied,
            face,
            ability,
            decoder.destroy_target()?,
        );
    }
    if decoder.counter_payment().is_ok() {
        return super::contract_render::render_counter_payment(
            &copied,
            face,
            ability,
            &decoder,
            "stack.counter_unless_payment",
        );
    }
    if let Ok(count) = decoder.scry_count(false) {
        return Ok(vec![RulesTextToken::Text(format!("Scry {count}."))]);
    }
    if decoder.proposal(vizier_rules::ProposalKind::Damage).is_ok() {
        return super::numeric_render::render_damage(&copied, face, ability);
    }
    if decoder
        .proposal(vizier_rules::ProposalKind::LifeChange)
        .is_ok()
    {
        return super::numeric_render::render_life_gain(&copied, face, ability, false);
    }
    if decoder.proposal(vizier_rules::ProposalKind::Draw).is_ok() {
        return super::numeric_render::render_draw(&copied, face, ability, false);
    }
    Err(invalid())
}

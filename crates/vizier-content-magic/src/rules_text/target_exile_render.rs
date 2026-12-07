use vizier_rules::ProgramKind;

use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TargetPredicate};

use super::fragments::TokenBuilder;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};

/// Renders a simultaneous fixed target set moving to the shared exile region.
pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return invalid("one fixed target group");
    };
    let TargetPredicate::PermanentTypes(types) = &target.predicate else {
        return invalid("permanent target set");
    };
    let [card_type] = types.as_slice() else {
        return invalid("one permanent target type");
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "target-set exile resolution",
        ))?;
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || target.minimum <= 1
        || target.minimum != target.maximum
        || !target.distinct
        || target.chooser != crate::TargetChooser::AbilityController
        || program.kind != ProgramKind::Resolution
        || !program
            .required_capabilities
            .contains(&vizier_rules::Capability::ZoneMoveProposal)
    {
        return invalid("fixed target-set exile");
    }
    let mut output = TokenBuilder::default();
    output.text("Exile ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(i64::from(target.minimum)),
        style: NumberStyle::Word,
    }));
    output.text(" target ");
    output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    output.text("s.");
    Ok(output.finish())
}

const fn invalid(shape: &'static str) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    Err(RulesTextErrorKind::InvalidProgramShape(shape))
}

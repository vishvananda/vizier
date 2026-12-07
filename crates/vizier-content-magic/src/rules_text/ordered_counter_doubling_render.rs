//! Render the ordered placement and doubling using the shared target renderer.
use super::fragments::{TokenBuilder, counter_indefinite_article, effect_recipient, number};
use super::{NumberStyle, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, TargetControllerRelation,
    TargetPredicate,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("place counters then double on target");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let (counter, seed) = crate::ordered_counter_doubling::decode(program).ok_or_else(invalid)?;
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Spell || target.minimum != 1 || target.maximum != 1 {
        return Err(invalid());
    }

    let mut output = TokenBuilder::default();
    output.text("Put ");
    if seed == 1 {
        output.text(counter_indefinite_article(counter));
    } else {
        output.token(number(i64::from(seed), NumberStyle::Word));
        output.text(" ");
    }
    output.token(RulesTextToken::Counter(counter));
    output.text(if seed == 1 { " on " } else { "s on " });
    output.extend(effect_recipient(catalog, face, ability, false)?);
    output.text(", then double the number of ");
    output.text(counter.source_name());
    output.text(" counters on ");
    output.text(
        if matches!(
            &target.predicate,
            TargetPredicate::PermanentCharacteristics {
                controller: TargetControllerRelation::SourceController,
                ..
            }
        ) {
            "that creature."
        } else {
            "it."
        },
    );
    Ok(output.finish())
}

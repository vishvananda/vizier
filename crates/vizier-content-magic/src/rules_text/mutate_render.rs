use super::{
    RulesTextBlock, RulesTextBlockSource, RulesTextError, RulesTextErrorKind,
    RulesTextRenderReport, RulesTextToken,
};
use crate::{DefinitionCatalog, FaceDefId};

pub(super) fn append_cost(
    catalog: &DefinitionCatalog,
    face: FaceDefId,
    report: &mut RulesTextRenderReport,
) {
    let Some(definition) = catalog.face(face) else {
        return;
    };
    let Some(mutate) = definition.mutate else {
        return;
    };
    let Some(cost) = catalog.cost(mutate.cost) else {
        report.errors.push(RulesTextError {
            card: definition.card,
            ability: None,
            mechanic: Some("casting.mutate".to_owned()),
            kind: RulesTextErrorKind::InvalidProgramShape("registered mutate cost"),
        });
        return;
    };
    let mut tokens = vec![RulesTextToken::Text("Mutate ".to_owned())];
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    report.blocks.push(RulesTextBlock {
        source: RulesTextBlockSource::Mutate(face),
        tokens,
    });
}

pub(super) fn append_permission(
    catalog: &DefinitionCatalog,
    face: FaceDefId,
    report: &mut RulesTextRenderReport,
) {
    if catalog
        .face(face)
        .and_then(|face| face.mutate)
        .is_some_and(|mutate| mutate.from_graveyard)
    {
        report.blocks.push(RulesTextBlock {
            source: RulesTextBlockSource::Mutate(face),
            tokens: vec![RulesTextToken::Text(
                "You may cast this card from your graveyard using its mutate ability.".to_owned(),
            )],
        });
    }
}

pub(super) fn render_return(
    catalog: &DefinitionCatalog,
    face: crate::AbilitySource<'_>,
    ability: &crate::AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("combat damage return with mutate");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != crate::TriggerEventKind::Damage
        || trigger.subject != crate::TriggerSubject::SourceCombatDamage
        || trigger.object_filter != Some(crate::TargetPredicate::Player)
        || !matches!(ability.targets.as_slice(), [target] if target.minimum == 1 && target.maximum == 1 && target.predicate == crate::TargetPredicate::SourceControllerGraveyardCreatureWithMutate)
    {
        return Err(invalid());
    }
    let mut payload = super::action_render::render_zone_move(catalog, face, ability)?;
    if let Some(RulesTextToken::Text(first)) = payload.first_mut() {
        *first = first.replacen("Return", "return", 1);
    }
    let mut output = super::fragments::TokenBuilder::default();
    output.text("Whenever ");
    output.extend(super::fragments::object_subject(catalog, face, false));
    output.text(" deals combat damage to a player, ");
    output.extend(payload);
    Ok(output.finish())
}

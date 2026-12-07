use crate::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilitySource, BasicLandType, DefinitionCatalog,
    ManaColor, ManaSymbol, NumberExpr, StaticOperation, decode_static_operation,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_prefix, activation_suffix, object_subject,
};
use super::{CanonicalAbility, RulesTextRenderer};
use super::{RulesTextBlock, RulesTextBlockSource, RulesTextErrorKind, RulesTextToken};

pub(super) fn render_temporary_basic_land_mana_addition(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell || ability.activation.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "temporary basic-land mana-addition spell ability",
        ));
    }
    let resolution = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "temporary basic-land mana-addition resolution program",
        ))?;
    let decoder = ProgramDecoder::new(resolution)?;
    decoder.require_action(vizier_rules::ActionKind::CreateContinuousEffect)?;
    if decoder.action_duration(vizier_rules::ActionKind::CreateContinuousEffect, 1)?
        != vizier_rules::DurationKind::UntilEndOfTurn
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "temporary basic-land mana-addition duration",
        ));
    }
    let [contribution] = ability.programs.continuous.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "temporary basic-land mana-addition contribution",
        ));
    };
    let contribution =
        catalog
            .program(*contribution)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered temporary basic-land mana-addition contribution",
            ))?;
    let StaticOperation::AddManaOnTap {
        land_type,
        output,
        amount: 1,
        marker_capture,
    } = decode_static_operation(contribution).map_err(|_| {
        RulesTextErrorKind::InvalidProgramShape(
            "typed temporary basic-land mana-addition contribution",
        )
    })?
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "temporary basic-land mana-addition contribution operands",
        ));
    };
    decoder.require_capture(marker_capture, vizier_rules::ValueType::Int)?;
    let mana = match output {
        ManaColor::White => crate::ManaKind::White,
        ManaColor::Blue => crate::ManaKind::Blue,
        ManaColor::Black => crate::ManaKind::Black,
        ManaColor::Red => crate::ManaKind::Red,
        ManaColor::Green => crate::ManaKind::Green,
        ManaColor::Colorless => crate::ManaKind::Colorless,
    };
    let article = if land_type == BasicLandType::Island {
        "an"
    } else {
        "a"
    };
    Ok(vec![
        RulesTextToken::Text(format!(
            "Until end of turn, whenever a player taps {article} {} for mana, that player adds an additional ",
            land_type.oracle_name(),
        )),
        RulesTextToken::ManaSymbol(ManaSymbol::Kind(mana)),
        RulesTextToken::Text(".".to_owned()),
    ])
}

pub(super) fn render_group(
    renderer: &RulesTextRenderer<'_>,
    face: AbilitySource<'_>,
    ability_ids: &[AbilityDefId],
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let first_id = *ability_ids
        .first()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "land mana ability group",
        ))?;
    let first = renderer
        .catalog
        .ability(first_id)
        .ok_or(RulesTextErrorKind::MissingAbility)?;
    let activation = first
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "activated land mana ability",
        ))?;
    let mut kinds = Vec::with_capacity(ability_ids.len());
    for id in ability_ids {
        let ability = renderer
            .catalog
            .ability(*id)
            .ok_or(RulesTextErrorKind::MissingAbility)?;
        if ability.activation.as_ref() != Some(activation) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "equivalent grouped land activation costs",
            ));
        }
        let mana = renderer.decode_mana(ability)?;
        if mana.amount != 1 {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one mana from grouped land ability",
            ));
        }
        kinds.push(mana.kind.ok_or(RulesTextErrorKind::InvalidProgramShape(
            "fixed grouped land mana kind",
        ))?);
    }
    let mut tokens = TokenBuilder::default();
    let intrinsic_basic_land_mana = ["Plains", "Island", "Swamp", "Mountain", "Forest"]
        .into_iter()
        .any(|name| {
            renderer
                .catalog
                .registries
                .subtypes
                .id_for(name)
                .is_some_and(|subtype| face.type_line.subtypes.contains(&subtype))
        });
    if intrinsic_basic_land_mana {
        tokens.text("(");
    }
    tokens.extend(activation_prefix(renderer.catalog, face, activation)?);
    tokens.text("Add ");
    for (index, kind) in kinds.into_iter().enumerate() {
        if index != 0 {
            tokens.text(" or ");
        }
        tokens.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind)));
    }
    tokens.text(if intrinsic_basic_land_mana { ".)" } else { "." });
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ability_ids.to_vec()),
        tokens: tokens.finish(),
    })
}

pub(super) fn render_mana_and_source_counter(
    renderer: &RulesTextRenderer<'_>,
    canonical: &CanonicalAbility,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let face = renderer
        .ability_source(ability.owner)
        .ok_or(RulesTextErrorKind::MissingFace)?;
    let activation = ability
        .activation
        .as_ref()
        .filter(|activation| activation.is_mana_ability)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "composed mana ability",
        ))?;
    if canonical.kind != AbilityKind::Activated || activation.mana_kind_choices.len() < 2 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "composed activated mana ability",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| renderer.catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "composed mana resolution program",
        ))?;
    let decoder = ProgramDecoder::new(program)?;
    let mana = decoder.composed_add_resource()?;
    let change = decoder.counter_change()?;
    let [source, _, _] = decoder.unique_proposal(vizier_rules::ProposalKind::CounterChange)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "composed mana counter proposal",
        ));
    };
    if mana.kind.is_some()
        || mana.amount != 1
        || change.amount != Some(NumberExpr::Constant(1))
        || source.value_type != vizier_rules::ValueType::Target
        || program.parameters.last() != Some(source)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "composed mana and source-counter operands",
        ));
    }
    let mut tokens = TokenBuilder::default();
    tokens.extend(ability_activation_prefix(renderer.catalog, face, ability)?);
    tokens.text("Add ");
    for (index, kind) in activation.mana_kind_choices.iter().enumerate() {
        if index != 0 {
            tokens.text(" or ");
        }
        tokens.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(*kind)));
    }
    tokens.text(". Put a ");
    tokens.token(RulesTextToken::Counter(change.counter));
    tokens.text(" on ");
    tokens.extend(object_subject(renderer.catalog, face, false));
    tokens.text(".");
    tokens.extend(activation_suffix(renderer.catalog, face, activation));
    Ok(RulesTextBlock {
        source: RulesTextBlockSource::Ability(canonical.id),
        tokens: tokens.finish(),
    })
}

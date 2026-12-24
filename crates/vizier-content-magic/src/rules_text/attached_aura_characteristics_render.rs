use super::fragments::TokenBuilder;
use super::{RulesTextBlock, RulesTextBlockSource, RulesTextToken};
use crate::{
    AbilityDefId, CardTypeChangeMode, DefinitionCatalog, ManaColor, PermanentType,
    StaticObjectRelation, StaticOperation, decode_static_operation,
};

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Option<RulesTextBlock> {
    if let Some(tokens) = super::attached_conditional_keyword_render::render(catalog, ids) {
        return tokens.ok().map(|tokens| RulesTextBlock {
            source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
            tokens,
        });
    }
    let mut selector = None;
    let mut operations = Vec::new();
    for id in ids {
        let ability = catalog.ability(*id)?;
        let [contribution] = ability.static_contributions.as_slice() else {
            return None;
        };
        if !plain_attached_creature(catalog, &contribution.selector)
            || contribution.condition.is_some()
            || selector.is_some_and(|selector| selector != &contribution.selector)
        {
            return None;
        }
        selector = Some(&contribution.selector);
        operations.push(decode_static_operation(catalog.program(contribution.program)?).ok()?);
    }
    let [
        StaticOperation::ModifyPowerToughness {
            power,
            toughness,
            keyword: None,
        },
        StaticOperation::AddColorSet(color_set),
        StaticOperation::ChangeSelectedCardTypes {
            card_types: [Some(PermanentType::Creature), None, None, None],
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::RetainExisting,
        },
    ] = operations.as_slice()
    else {
        return None;
    };
    let color = color_from_single_color_set(*color_set)?;
    let subtype_id = catalog.registries.subtypes.id_for(subtype)?;
    let mut output = TokenBuilder::default();
    output.text(format!(
        "Enchanted creature gets {power:+}/{toughness:+} and is a {} ",
        super::vocabulary::color_name(color)
    ));
    output.token(RulesTextToken::Subtype(
        subtype_id,
        super::token::TermCase::Canonical,
    ));
    output.text(" in addition to its other colors and types.");
    Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens: output.finish(),
    })
}

fn color_from_single_color_set(bits: u8) -> Option<ManaColor> {
    [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ]
    .into_iter()
    .find(|color| color.runtime_bit() == bits)
}

pub(super) fn plain_attached_creature(
    catalog: &DefinitionCatalog,
    selector: &crate::StaticSelectorDefinition,
) -> bool {
    let Some(creature) = catalog.registries.card_types.id_for("Creature") else {
        return false;
    };
    selector
        == &crate::StaticSelectorDefinition {
            permanent_types: vec![creature],
            type_match: crate::StaticTypeMatch::Any,
            excluded_permanent_types: Vec::new(),
            subtypes: Vec::new(),
            supertype: None,
            color: None,
            color_negated: false,
            controller: crate::StaticControllerScope::Any,
            tapped: None,
            source_tapped: None,
            object_filter: None,
            attacking: false,
            blocking: false,
            object_relation: StaticObjectRelation::AttachedToSource,
            predicate: None,
        }
}

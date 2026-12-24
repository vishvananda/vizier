//! Render one attached characteristic clause from its typed constituent programs.
use super::fragments::TokenBuilder;
use super::token::TermCase;
use super::{RulesTextBlock, RulesTextBlockSource, RulesTextToken};
use crate::{
    AbilityDefId, CardTypeChangeMode, DefinitionCatalog, GrantedKeyword, PermanentType,
    StaticObjectRelation, StaticOperation, decode_static_operation,
};

#[path = "attached_land_animation_render.rs"]
mod land_animation;

pub(super) fn render_group(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
) -> Option<RulesTextBlock> {
    let mut selector = None;
    let mut operations = Vec::new();
    for id in ids {
        let ability = catalog.ability(*id)?;
        let [contribution] = ability.static_contributions.as_slice() else {
            return None;
        };
        if contribution.selector.object_relation != StaticObjectRelation::AttachedToSource
            || contribution.condition.is_some()
            || selector.is_some_and(|selector| selector != &contribution.selector)
        {
            return None;
        }
        selector = Some(&contribution.selector);
        operations.push(decode_static_operation(catalog.program(contribution.program)?).ok()?);
    }
    if let Some(tokens) = base_keyword_subtype(catalog, ids, selector?, &operations)
        .or_else(|| land_animation::render(catalog, selector?, &operations))
    {
        return Some(RulesTextBlock {
            source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
            tokens,
        });
    }
    let mut output = TokenBuilder::default();
    match operations.as_slice() {
        [
            StaticOperation::ChangeSelectedCardTypes {
                card_types: [None, None, None, None],
                subtype: Some(subtype),
                type_change: CardTypeChangeMode::RetainExisting,
            },
            StaticOperation::ModifyPowerToughness {
                power,
                toughness,
                keyword: None,
            },
        ] => {
            let owner = catalog.ability(*ids.first()?)?.owner;
            let type_line = match owner {
                crate::AbilityOwner::Face(id) => &catalog.face(id)?.type_line,
                crate::AbilityOwner::Token(id) => &catalog.token(id)?.type_line,
            };
            let equipped = catalog
                .registries
                .subtypes
                .id_for("Equipment")
                .is_some_and(|id| type_line.subtypes.contains(&id));
            let subject = if equipped { "Equipped" } else { "Enchanted" };
            let article = if subtype.starts_with(['A', 'E', 'I', 'O', 'U']) {
                "an"
            } else {
                "a"
            };
            output.text(format!(
                "{subject} creature gets {power:+}/{toughness:+} and is {article} "
            ));
            output.token(RulesTextToken::Subtype(
                catalog.registries.subtypes.id_for(subtype)?,
                TermCase::Canonical,
            ));
            output.text(" in addition to its other types.");
        }
        [
            StaticOperation::ChangeSelectedCardTypes {
                card_types:
                    [
                        Some(PermanentType::Artifact),
                        Some(PermanentType::Creature),
                        None,
                        None,
                    ],
                subtype: Some(subtype),
                type_change: CardTypeChangeMode::Replace,
            },
            StaticOperation::RemoveAllAbilities {
                continues_until_end_of_turn_after_source_leaves: false,
            },
            StaticOperation::SetConstantBasePowerToughness { power, toughness },
            StaticOperation::GrantSelectedKeyword(keyword),
        ] => {
            output.text("Enchanted creature is an ");
            output.token(RulesTextToken::Subtype(
                catalog.registries.subtypes.id_for(subtype)?,
                TermCase::Canonical,
            ));
            output.text(format!(
                " artifact creature with base power and toughness {power}/{toughness} and has "
            ));
            output.token(RulesTextToken::Keyword(
                catalog.registries.keywords.id_for(keyword.oracle_name())?,
                TermCase::Lowercase,
            ));
            output.text(", and it loses all other abilities, card types, and creature types.");
        }
        [
            StaticOperation::ChangeSelectedCardTypes {
                card_types: [Some(PermanentType::Creature), None, None, None],
                subtype: Some("Wall"),
                type_change: CardTypeChangeMode::RetainExisting,
            },
            StaticOperation::RemoveAllAbilities {
                continues_until_end_of_turn_after_source_leaves: false,
            },
            StaticOperation::SetConstantBasePowerToughness { power, toughness },
            StaticOperation::GrantSelectedKeyword(GrantedKeyword::Defender),
            StaticOperation::AddColorSet(2),
        ] => {
            output.text(format!("Enchanted creature has base power and toughness {power}/{toughness}, has defender, loses all other abilities, and is a blue "));
            output.token(RulesTextToken::Subtype(
                catalog.registries.subtypes.id_for("Wall")?,
                TermCase::Canonical,
            ));
            output.text(" in addition to its other colors and types.");
        }
        [
            StaticOperation::RemoveAllAbilities {
                continues_until_end_of_turn_after_source_leaves: false,
            },
            StaticOperation::ModifyPowerToughness {
                power,
                toughness,
                keyword: None,
            },
        ] => {
            output.text("Enchanted creature gets ");
            if *power <= 0 && *toughness <= 0 {
                output.text(format!(
                    "-{}/-{}",
                    power.unsigned_abs(),
                    toughness.unsigned_abs()
                ));
            } else {
                output.text(format!("{power:+}/{toughness:+}"));
            }
            output.text(" and loses all abilities.");
        }
        _ => return None,
    }
    Some(RulesTextBlock {
        source: RulesTextBlockSource::AbilityGroup(ids.to_vec()),
        tokens: output.finish(),
    })
}

/// The type, base and keyword layers of a single Aura clause retain one sentence.
fn base_keyword_subtype(
    catalog: &DefinitionCatalog,
    ids: &[AbilityDefId],
    selector: &crate::StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Option<Vec<RulesTextToken>> {
    let [
        StaticOperation::ChangeSelectedCardTypes {
            card_types: [None, None, None, None],
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::RetainExisting,
        },
        StaticOperation::SetConstantBasePowerToughness { power, toughness },
        StaticOperation::GrantSelectedKeyword(keyword),
    ] = operations
    else {
        return None;
    };
    let first = catalog.ability(*ids.first()?)?;
    if !ids.iter().all(|id| {
        catalog.ability(*id).is_some_and(|ability| {
            ability.kind == crate::AbilityKind::Static && ability.owner == first.owner
        })
    }) {
        return None;
    }
    let types = match first.owner {
        crate::AbilityOwner::Face(id) => &catalog.face(id)?.type_line,
        crate::AbilityOwner::Token(id) => &catalog.token(id)?.type_line,
    };
    if !types
        .subtypes
        .contains(&catalog.registries.subtypes.id_for("Aura")?)
    {
        return None;
    }
    let expected = crate::StaticSelectorDefinition {
        permanent_types: vec![catalog.registries.card_types.id_for("Creature")?],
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
    };
    if selector != &expected {
        return None;
    }
    let mut output = TokenBuilder::default();
    output.text(format!(
        "Enchanted creature has base power and toughness {power}/{toughness}, has "
    ));
    output.token(RulesTextToken::Keyword(
        catalog.registries.keywords.id_for(keyword.oracle_name())?,
        TermCase::Lowercase,
    ));
    output.text(if subtype.starts_with(['A', 'E', 'I', 'O', 'U']) {
        ", and is an "
    } else {
        ", and is a "
    });
    output.token(RulesTextToken::Subtype(
        catalog.registries.subtypes.id_for(subtype)?,
        TermCase::Canonical,
    ));
    output.text(" in addition to its other types.");
    Some(output.finish())
}

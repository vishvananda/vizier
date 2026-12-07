//! Gift's printed parameter is face metadata, not an intrinsic creature keyword.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{ReminderPolicy, RulesTextBlock, RulesTextBlockSource, RulesTextToken};
use crate::{DefinitionCatalog, FaceDefinition, GiftKind};

pub(super) fn block(
    catalog: &DefinitionCatalog,
    face: &FaceDefinition,
    policy: ReminderPolicy,
) -> Option<RulesTextBlock> {
    let gift = face.gift?;
    let mut text = gift.oracle_text().to_owned();
    if policy == ReminderPolicy::Standard {
        let permanent = !["Instant", "Sorcery"].into_iter().any(|kind| {
            catalog
                .registries
                .card_types
                .id_for(kind)
                .is_some_and(|id| face.type_line.card_types.contains(&id))
        });
        text.push_str(" (You may promise an opponent a gift as you cast this spell. If you do, ");
        if permanent {
            text.push_str("when it enters, ");
        } else {
            text.push_str("before its other effects, ");
        }
        text.push_str(match gift {
            GiftKind::Food => "they create a Food token",
            GiftKind::Card => "they draw a card",
            GiftKind::TappedFish => "they create a tapped 1/1 blue Fish creature token",
            GiftKind::ExtraTurn => "they take an extra turn after this one",
            GiftKind::Treasure => "they create a Treasure token",
            GiftKind::Octopus => "they create an 8/8 blue Octopus creature token",
        });
        text.push_str(".)");
    }
    Some(RulesTextBlock {
        source: RulesTextBlockSource::Gift(face.id),
        tokens: vec![RulesTextToken::Text(text)],
    })
}

pub(super) fn ability(
    renderer: &super::RulesTextRenderer<'_>,
    ability: &crate::AbilityDefinition,
) -> Result<Option<RulesTextBlock>, super::RulesTextErrorKind> {
    use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind};
    if renderer.mechanic_name(ability) == Some("trigger.gift_entry") {
        return Ok(Some(RulesTextBlock {
            source: RulesTextBlockSource::Ability(ability.id),
            tokens: Vec::new(),
        }));
    }
    let Some(id) = ability.programs.resolution else {
        return Ok(None);
    };
    let Some(program) = renderer.catalog.program(id) else {
        return Ok(None);
    };
    if crate::ordered_gift_phase_program::token_count(program).is_some() {
        let mut catalog = renderer.catalog.clone();
        let mut token_program = program.clone();
        token_program.operations = vec![
            program.operations[2].clone(),
            program.operations[3].clone(),
            Operation::Return,
        ];
        catalog.programs[id.index() as usize] = token_program;
        let mut nested = super::RulesTextRenderer::new(&catalog, renderer.reminder_policy);
        nested.shared_budget = Some(renderer.shared_budget.unwrap_or(&renderer.render_budget));
        let mut block = nested.render_ability(ability)?;
        block.tokens.push(RulesTextToken::Text(
            " If the gift was promised, all permanents you control phase out, and until your next turn, your life total can't change and you gain protection from everything.\nExile ".to_owned(),
        ));
        let face = nested
            .ability_source(ability.owner)
            .ok_or(super::RulesTextErrorKind::MissingFace)?;
        block
            .tokens
            .extend(crate::rules_text::fragments::source_subject(
                &catalog, face, ability, false,
            ));
        block.tokens.push(RulesTextToken::Text(".".to_owned()));
        return Ok(Some(block));
    }
    let has_prefix = matches!(
        program.operations.first(),
        Some(Operation::Query {
            kind: QueryKind::GiftWasPromised,
            ..
        })
    );
    let promised_trigger = ability.trigger.as_ref().is_some_and(|trigger| {
        trigger.intervening_condition == Some(crate::TriggerConditionDefinition::SourceGiftPromised)
    });
    // This renderer handles the complete entry sentence, including its condition.
    if promised_trigger
        && renderer.mechanic_name(ability)
            == Some("attachment.source_enters_attach_target_creature_you_control")
    {
        return Ok(None);
    }
    if !has_prefix && !promised_trigger {
        return Ok(None);
    }
    let mut primary = program.clone();
    if has_prefix {
        primary.operations.drain(0..2);
    }
    let mut suffix = String::new();
    let count = primary.operations.len();
    if count >= 3
        && matches!(
            primary.operations[count - 3],
            Operation::Query {
                kind: QueryKind::GiftWasPromised,
                ..
            }
        )
        && let Operation::If {
            then_operations,
            else_operations,
            ..
        } = &primary.operations[count - 2]
    {
        let (positive, branch) = if then_operations.is_empty() {
            (false, else_operations)
        } else {
            (true, then_operations)
        };
        if branch.iter().any(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::CreateContinuousEffect,
                    ..
                }
            )
        }) {
            suffix.push_str(" If the gift was promised, players can't cast spells this turn.");
        } else if let [
            Operation::ConstInt { value, .. },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                ..
            },
        ] = branch.as_slice()
        {
            suffix = format!(
                " If the gift {} promised, you lose {} life.",
                if positive { "was" } else { "wasn't" },
                -value
            );
        }
        primary.operations.truncate(count - 3);
        primary.operations.push(Operation::Return);
    }
    let conditional_target = ability.targets.iter().any(|target| {
        matches!(
            target.predicate,
            crate::TargetPredicate::GiftConditionalSpellTypes(_)
        )
    });
    if conditional_target {
        suffix.push_str(" If the gift was promised, instead counter target spell.");
    }
    let mut catalog = renderer.catalog.clone();
    let index = id.index() as usize;
    catalog.programs[index] = primary;
    let mut ordinary = ability.clone();
    for target in &mut ordinary.targets {
        if let crate::TargetPredicate::GiftConditionalSpellTypes(types) = &target.predicate {
            target.predicate = crate::TargetPredicate::SpellTypes(types.clone());
        }
    }
    if promised_trigger {
        ordinary
            .trigger
            .as_mut()
            .expect("checked gift trigger")
            .intervening_condition = None;
    }
    let mut nested = super::RulesTextRenderer::new(&catalog, renderer.reminder_policy);
    nested.shared_budget = Some(renderer.shared_budget.unwrap_or(&renderer.render_budget));
    let mut block = nested.render_ability(&ordinary)?;
    if promised_trigger {
        let face = nested
            .ability_source(ordinary.owner)
            .ok_or(super::RulesTextErrorKind::MissingFace)?;
        let mut prefix = crate::rules_text::fragments::TokenBuilder::default();
        crate::rules_text::trigger_render::append_simple_trigger_prefix(
            &mut prefix,
            &catalog,
            face,
            &ordinary,
            ordinary.trigger.as_ref().expect("gift trigger"),
        )?;
        prefix.text(", if the gift was promised, ");
        if let Some(RulesTextToken::Text(text)) = block.tokens.first_mut()
            && let Some(first) = text.get_mut(..1)
        {
            first.make_ascii_lowercase();
        }
        prefix.extend(block.tokens);
        block.tokens = prefix.finish();
    }
    block.tokens.push(RulesTextToken::Text(suffix));
    Ok(Some(block))
}

pub(super) fn append(
    catalog: &DefinitionCatalog,
    face: &FaceDefinition,
    policy: ReminderPolicy,
    report: &mut super::RulesTextRenderReport,
) {
    if let Some(block) = block(catalog, face, policy) {
        report.blocks.push(block);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn gift_text_retains_the_parameter_and_delivery_boundary() {
        let mut catalog = crate::load_cardpack(include_bytes!(
            "../../../../fixtures/cardpacks/supported-playtest.vzc"
        ))
        .unwrap()
        .catalog;
        let creature = catalog.registries.card_types.id_for("Creature").unwrap();
        let instant = catalog.registries.card_types.id_for("Instant").unwrap();
        for kind in [
            GiftKind::Food,
            GiftKind::Card,
            GiftKind::TappedFish,
            GiftKind::ExtraTurn,
            GiftKind::Treasure,
            GiftKind::Octopus,
        ] {
            for (card_type, boundary) in [
                (creature, "when it enters"),
                (instant, "before its other effects"),
            ] {
                let face = &mut catalog.faces[0];
                face.gift = Some(kind);
                face.type_line.card_types = [card_type].into();
                let face = face.clone();
                let terse = block(&catalog, &face, ReminderPolicy::None).unwrap();
                assert_eq!(terse.source, RulesTextBlockSource::Gift(face.id));
                assert_eq!(
                    terse.tokens[0].plain_text(&catalog).unwrap(),
                    kind.oracle_text()
                );
                let reminder = block(&catalog, &face, ReminderPolicy::Standard).unwrap();
                assert!(
                    reminder.tokens[0]
                        .plain_text(&catalog)
                        .unwrap()
                        .contains(boundary)
                );
            }
        }
        catalog.faces[0].gift = None;
        assert_eq!(
            block(&catalog, &catalog.faces[0], ReminderPolicy::None),
            None
        );
    }
}

//! Spell-cast subject and controller prefixes.
use super::{
    DefinitionCatalog, NumberExpr, NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken,
    TargetPredicate, TermCase, TokenBuilder, TriggerControllerScope, TriggerDefinition,
};
pub(in crate::rules_text) fn append_spell_cast_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
) -> Result<(), RulesTextErrorKind> {
    append_spell_cast_prefix_case(output, catalog, trigger, true)
}

pub(in crate::rules_text) fn append_spell_cast_prefix_lowercase(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
) -> Result<(), RulesTextErrorKind> {
    append_spell_cast_prefix_case(output, catalog, trigger, false)
}

fn append_spell_cast_prefix_case(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
    sentence_start: bool,
) -> Result<(), RulesTextErrorKind> {
    output.text(if sentence_start {
        "Whenever "
    } else {
        "whenever "
    });
    output.text(match trigger.controller_scope {
        TriggerControllerScope::Any => "a player",
        TriggerControllerScope::OpponentOfSourceController => "an opponent",
        TriggerControllerScope::SourceController => "you",
        TriggerControllerScope::ChosenPlayer | TriggerControllerScope::AttachedController => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "spell trigger controller scope",
            ));
        }
    });
    output.text(
        if trigger.controller_scope == TriggerControllerScope::SourceController {
            " cast "
        } else {
            " casts "
        },
    );
    if let Some(crate::TriggerObservationCondition::QualifiedSpellCastOrdinal {
        qualifier,
        ordinal,
    }) = trigger.observation_condition
    {
        output.text(match trigger.controller_scope {
            TriggerControllerScope::SourceController => "your ",
            TriggerControllerScope::OpponentOfSourceController => "their ",
            TriggerControllerScope::Any
            | TriggerControllerScope::ChosenPlayer
            | TriggerControllerScope::AttachedController => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "qualified cast controller",
                ));
            }
        });
        append_ordinal(output, ordinal);
        output.text(match qualifier {
            crate::SpellCastQualifier::ManaCostContainsX => " spell with ",
            crate::SpellCastQualifier::Enchantment => " enchantment spell",
            crate::SpellCastQualifier::Noncreature => " noncreature spell",
            crate::SpellCastQualifier::Instant => " instant spell",
            crate::SpellCastQualifier::InstantOrSorcery => " instant or sorcery spell",
            crate::SpellCastQualifier::Multicolored => " multicolored spell",
        });
        if qualifier == crate::SpellCastQualifier::ManaCostContainsX {
            output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Variable));
            output.text(" in its mana cost");
        }
        output.text(" each turn");
        return Ok(());
    }
    match &trigger.object_filter {
        Some(TargetPredicate::SpellColors(colors)) => {
            let [color] = colors.as_slice() else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one spell trigger color",
                ));
            };
            output.text("a ");
            output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
        }
        Some(TargetPredicate::SpellSubtypes(subtypes)) => {
            let first = subtypes
                .first()
                .and_then(|id| catalog.registries.subtypes.get(*id))
                .ok_or(RulesTextErrorKind::InvalidProgramShape("cast subtype list"))?;
            output.text(
                if first.external_id.starts_with(['A', 'E', 'I', 'O', 'U']) {
                    "an "
                } else {
                    "a "
                },
            );
            crate::rules_text::fragments::append_subtypes(output, subtypes, " or ");
        }
        Some(TargetPredicate::SpellTypes(types)) => {
            let Some(card_type) = types.first() else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one spell trigger card type",
                ));
            };
            let starts_with_vowel = catalog
                .registries
                .card_types
                .get(*card_type)
                .and_then(|entry| entry.external_id.as_bytes().first())
                .is_some_and(|first| matches!(first, b'A' | b'E' | b'I' | b'O' | b'U'));
            output.text(if starts_with_vowel { "an " } else { "a " });
            super::super::fragments::append_card_type_list(output, types, "or");
        }
        Some(TargetPredicate::Spell) => output.text("a"),
        Some(TargetPredicate::SpellNoncreature) => output.text("a noncreature"),
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "spell color or card-type trigger filter",
            ));
        }
    }
    output.text(" spell");
    if trigger.observation_condition
        == Some(crate::TriggerObservationCondition::SpellCastOutsideHand)
    {
        output.text(" from anywhere other than your hand");
    } else if let Some(crate::TriggerObservationCondition::SpellManaValueAtMost(maximum)) =
        trigger.observation_condition
    {
        output.text(" with mana value ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(i64::from(maximum)),
            style: NumberStyle::Digits,
        }));
        output.text(" or less");
    } else if let Some(crate::TriggerObservationCondition::SpellCardProperty(property)) =
        trigger.observation_condition
    {
        match property {
            vizier_rules::CardProperty::DoubleFaced => output.text(" that is double-faced"),
            vizier_rules::CardProperty::ManaCostContainsX => {
                output.text(" with ");
                output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Variable));
                output.text(" in its mana cost");
            }
        }
    }
    if trigger.from_zone == Some(crate::AbilityZone::Graveyard) {
        output.text(" from a graveyard");
    }
    Ok(())
}

fn append_ordinal(output: &mut TokenBuilder, ordinal: u32) {
    let word = match ordinal {
        1 => "first",
        2 => "second",
        3 => "third",
        4 => "fourth",
        5 => "fifth",
        6 => "sixth",
        7 => "seventh",
        8 => "eighth",
        9 => "ninth",
        10 => "tenth",
        _ => {
            let suffix = match (ordinal % 100, ordinal % 10) {
                (11..=13, _) => "th",
                (_, 1) => "st",
                (_, 2) => "nd",
                (_, 3) => "rd",
                _ => "th",
            };
            output.text(format!("{ordinal}{suffix}"));
            return;
        }
    };
    output.text(word);
}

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
    // "Play a card" is not "cast a spell": a cast copy does not count.
    if trigger
        .observation_condition
        .as_ref()
        .is_some_and(crate::TriggerObservationCondition::marks_card_play)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape("card play trigger"));
    }
    output.text(if sentence_start {
        "Whenever "
    } else {
        "whenever "
    });
    if let Some(crate::TriggerObservationCondition::TurnSpellOrdinal { qualifier, ordinal }) =
        trigger.observation_condition
    {
        if trigger.controller_scope != TriggerControllerScope::Any {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "ordinal of all players' casts",
            ));
        }
        output.text("the ");
        append_ordinal(output, ordinal);
        match qualifier {
            Some(qualifier) => append_counted_spell(output, qualifier),
            None => output.text(" spell"),
        }
        output.text(" of a turn is cast");
        return Ok(());
    }
    output.text(match trigger.controller_scope {
        TriggerControllerScope::Any => "a player",
        TriggerControllerScope::OpponentOfSourceController => "an opponent",
        TriggerControllerScope::SourceController => "you",
        TriggerControllerScope::ChosenPlayer => "the chosen player",
        TriggerControllerScope::AttachedController => "enchanted player",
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
        if ordinal == 0 {
            output.text(match qualifier {
                crate::SpellCastQualifier::Enchantment
                | crate::SpellCastQualifier::Instant
                | crate::SpellCastQualifier::InstantOrSorcery => "an",
                crate::SpellCastQualifier::ManaCostContainsX
                | crate::SpellCastQualifier::Noncreature
                | crate::SpellCastQualifier::Multicolored => "a",
            });
            append_counted_spell(output, qualifier);
            output.text(" other than ");
            output.text(first_of_the_caster(trigger.controller_scope));
            append_counted_spell(output, qualifier);
            output.text(
                if trigger.controller_scope == TriggerControllerScope::SourceController {
                    " each turn"
                } else {
                    " that player casts each turn"
                },
            );
            return Ok(());
        }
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
        append_counted_spell(output, qualifier);
        output.text(" each turn");
        return Ok(());
    }
    match &trigger.object_filter {
        Some(TargetPredicate::SpellColors(colors)) => {
            if colors.is_empty() {
                return Err(RulesTextErrorKind::InvalidProgramShape("cast color list"));
            }
            output.text("a ");
            if colors.len() <= 2 {
                crate::rules_text::fragments::append_canonical_oracle_colors(output, colors);
            } else {
                for (index, color) in colors.iter().enumerate() {
                    if index != 0 {
                        output.text(if index + 1 == colors.len() {
                            ", or "
                        } else {
                            ", "
                        });
                    }
                    output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
                }
            }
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
        None if trigger.observation_condition
            == Some(crate::TriggerObservationCondition::SpellCastOrdinal(0)) =>
        {
            output.text("a");
        }
        Some(TargetPredicate::SpellNoncreature) => output.text("a noncreature"),
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "spell color or card-type trigger filter",
            ));
        }
    }
    output.text(" spell");
    if trigger.observation_condition
        == Some(crate::TriggerObservationCondition::SpellCastOrdinal(0))
    {
        output.text(" other than ");
        output.text(first_of_the_caster(trigger.controller_scope));
        output.text(
            if trigger.controller_scope == TriggerControllerScope::SourceController {
                " spell each turn"
            } else {
                " spell that player casts each turn"
            },
        );
    } else if trigger.observation_condition
        == Some(crate::TriggerObservationCondition::SpellCastOutsideHand)
    {
        output.text(" from anywhere other than your hand");
    } else if trigger.observation_condition
        == Some(crate::TriggerObservationCondition::SpellCastFromHand)
    {
        output.text(" from your hand");
    } else if let Some(
        crate::TriggerObservationCondition::SpellManaValueAtMost(bound)
        | crate::TriggerObservationCondition::SpellManaValueAtLeast(bound),
    ) = trigger.observation_condition
    {
        output.text(" with mana value ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(i64::from(bound)),
            style: NumberStyle::Digits,
        }));
        output.text(
            if matches!(
                trigger.observation_condition,
                Some(crate::TriggerObservationCondition::SpellManaValueAtLeast(_))
            ) {
                " or greater"
            } else {
                " or less"
            },
        );
    } else if let Some(crate::TriggerObservationCondition::SpellCardProperty(property)) =
        trigger.observation_condition
    {
        match property {
            vizier_rules::CardProperty::DoubleFaced => output.text(" that is double-faced"),
            vizier_rules::CardProperty::WasKicked => output.text(" that was kicked"),
            vizier_rules::CardProperty::ManaCostContainsX => {
                output.text(" with ");
                output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Variable));
                output.text(" in its mana cost");
            }
            vizier_rules::CardProperty::Transformed => output.text(" that is transformed"),
            vizier_rules::CardProperty::ManaCostContainsHybrid => {
                output.text(" with hybrid mana in its mana cost");
            }
            vizier_rules::CardProperty::ManaCostContainsPhyrexian => {
                output.text(" with Phyrexian mana in its mana cost");
            }
        }
    }
    if trigger.from_zone == Some(crate::AbilityZone::Graveyard) {
        output.text(" from a graveyard");
    }
    Ok(())
}

/// The first cast that ordinal `0` leaves out, before what it counts.
fn first_of_the_caster(scope: TriggerControllerScope) -> &'static str {
    match scope {
        TriggerControllerScope::SourceController => "your first",
        TriggerControllerScope::Any
        | TriggerControllerScope::OpponentOfSourceController
        | TriggerControllerScope::ChosenPlayer
        | TriggerControllerScope::AttachedController => "the first",
    }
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

/// The spells that an ordinal counts, after the number.
fn append_counted_spell(output: &mut TokenBuilder, qualifier: crate::SpellCastQualifier) {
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
}

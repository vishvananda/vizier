//! Rules text of protection from multicolored and from an object predicate.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{
    IntegerComparison, ObjectNumber, ObjectPredicate, ObjectQuality, SharedQuality,
};

use crate::{DefinitionCatalog, RuleOperand, StaticSelectorDefinition};

use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use super::static_subject;

const INVALID: RulesTextErrorKind = RulesTextErrorKind::InvalidProgramShape("protection quality");

fn render(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    source_attachment_exempt: bool,
    quality: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    if selector.is_some() {
        let (subject, singular) = static_subject(catalog, selector, true)?;
        output.extend(subject);
        output.text(if singular {
            " has protection from "
        } else {
            " have protection from "
        });
        output.text(quality);
        output.text(".");
    } else {
        output.text("Protection from ");
        output.text(quality);
        if source_attachment_exempt {
            output.text(".");
        }
    }
    if source_attachment_exempt {
        output.text(" This effect doesn't remove this Aura.");
    }
    Ok(output.finish())
}

fn subtype_word(operands: &[RuleOperand], input: u16) -> Result<&str, RulesTextErrorKind> {
    match operands.get(usize::from(input)) {
        Some(RuleOperand::Word(word)) => Ok(word.as_str()),
        Some(
            RuleOperand::You
            | RuleOperand::Source
            | RuleOperand::ChosenPlayer
            | RuleOperand::SourcePower
            | RuleOperand::SourceToughness
            | RuleOperand::HostPower
            | RuleOperand::HostToughness
            | RuleOperand::Number(_)
            | RuleOperand::Counted { .. },
        )
        | None => Err(INVALID),
    }
}

/// The words after "protection from". A disjunction names each quality
/// (rule 702.16g).
fn quality_words(
    predicate: &ObjectPredicate,
    operands: &[RuleOperand],
) -> Result<String, RulesTextErrorKind> {
    Ok(match predicate {
        ObjectPredicate::Any(members) => members
            .iter()
            .map(|member| quality_words(member, operands))
            .collect::<Result<Vec<_>, _>>()?
            .join(" and from "),
        // An empty conjunction is "everything" (rule 702.16j).
        ObjectPredicate::All(members) if members.is_empty() => "everything".to_owned(),
        ObjectPredicate::All(members) => qualified_noun(members, operands)?,
        ObjectPredicate::CardTypes(mask) => type_nouns(*mask).join(" and from "),
        ObjectPredicate::Subtype(input) => {
            let word = subtype_word(operands, *input)?;
            // A spell type is printed as it is: "from Arcane".
            if matches!(word, "Adventure" | "Arcane" | "Lesson" | "Omen" | "Trap") {
                word.to_owned()
            } else {
                super::super::subtype_plural::plural(word)
            }
        }
        ObjectPredicate::Supertype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Not(_) => adjective(predicate, operands)?,
        ObjectPredicate::SharesWithExiled { quality, .. } => match quality {
            SharedQuality::Of(ObjectQuality::CardType) => {
                "each of the exiled card's card types".to_owned()
            }
            SharedQuality::Of(ObjectQuality::Color) => {
                "each of the exiled card's colors".to_owned()
            }
            SharedQuality::Of(ObjectQuality::CreatureType) => {
                "each of the exiled card's creature types".to_owned()
            }
            SharedQuality::Of(ObjectQuality::Name) => "the exiled card's name".to_owned(),
            SharedQuality::Of(ObjectQuality::CounterKind) => {
                "each of the exiled card's counter types".to_owned()
            }
            SharedQuality::Of(ObjectQuality::CardTypeSet | ObjectQuality::ColorSet)
            | SharedQuality::CardTypeAmong(_) => {
                return Err(INVALID);
            }
        },
        ObjectPredicate::Token => "tokens".to_owned(),
        ObjectPredicate::Compare {
            number,
            comparison,
            value,
        } => {
            let number = match number {
                ObjectNumber::ManaValue => "mana value",
                ObjectNumber::ColorCount => {
                    return Ok(color_count(*comparison, *value)?.to_owned());
                }
                ObjectNumber::Power
                | ObjectNumber::Toughness
                | ObjectNumber::PowerPlusToughness
                | ObjectNumber::BasePower
                | ObjectNumber::BaseToughness
                | ObjectNumber::CommandZoneCasts
                | ObjectNumber::ToxicValue
                | ObjectNumber::CastPositionThisTurn
                | ObjectNumber::ControllerGraveyardCardCount => return Err(INVALID),
            };
            let bound = match comparison {
                IntegerComparison::Equal => format!("{value}"),
                IntegerComparison::NotEqual => format!("other than {value}"),
                IntegerComparison::LessThan => format!("less than {value}"),
                IntegerComparison::LessThanOrEqual => format!("{value} or less"),
                IntegerComparison::GreaterThan => format!("greater than {value}"),
                IntegerComparison::GreaterThanOrEqual => format!("{value} or greater"),
            };
            format!("{number} {bound}")
        }
        ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_) => return Err(INVALID),
    })
}

fn color_count(
    comparison: IntegerComparison,
    value: i64,
) -> Result<&'static str, RulesTextErrorKind> {
    match (comparison, value) {
        (IntegerComparison::Equal, 1) => Ok("monocolored"),
        (IntegerComparison::GreaterThanOrEqual, 2) | (IntegerComparison::GreaterThan, 1) => {
            Ok("multicolored")
        }
        _ => Err(INVALID),
    }
}

/// A word that can precede a card type noun.
fn adjective(
    predicate: &ObjectPredicate,
    operands: &[RuleOperand],
) -> Result<String, RulesTextErrorKind> {
    Ok(match predicate {
        ObjectPredicate::Not(member) => match member.as_ref() {
            ObjectPredicate::Subtype(_) => format!("non-{}", adjective(member, operands)?),
            ObjectPredicate::Supertype(_) | ObjectPredicate::Colors(_) => {
                format!("non{}", adjective(member, operands)?)
            }
            ObjectPredicate::CardTypes(mask) => {
                let [kind] = types(*mask)[..] else {
                    return Err(INVALID);
                };
                format!("non{}", kind.oracle_name().to_ascii_lowercase())
            }
            ObjectPredicate::All(_)
            | ObjectPredicate::Any(_)
            | ObjectPredicate::Not(_)
            | ObjectPredicate::Colorless
            | ObjectPredicate::Keyword(_)
            | ObjectPredicate::ControlledBy(_)
            | ObjectPredicate::ControlledByOpponentOf(_)
            | ObjectPredicate::ControlledByMonarch
            | ObjectPredicate::OwnedBy(_)
            | ObjectPredicate::OwnedByOpponentOf(_)
            | ObjectPredicate::SameObject(_)
            | ObjectPredicate::Compare { .. }
            | ObjectPredicate::CompareInput { .. }
            | ObjectPredicate::ParityInput { .. }
            | ObjectPredicate::Modified
            | ObjectPredicate::HasCounter
            | ObjectPredicate::CounterCount { .. }
            | ObjectPredicate::Token
            | ObjectPredicate::Tapped
            | ObjectPredicate::Attacking
            | ObjectPredicate::Blocking
            | ObjectPredicate::State(_)
            | ObjectPredicate::ChosenBySource { .. }
            | ObjectPredicate::HasColorInput(_)
            | ObjectPredicate::CardProperty(_)
            | ObjectPredicate::HasCardNameInput(_)
            | ObjectPredicate::HasCardTypeInput(_)
            | ObjectPredicate::AttachedTo(_)
            | ObjectPredicate::KeywordFamily(_)
            | ObjectPredicate::AttackingPlayer { .. }
            | ObjectPredicate::InSet { .. }
            | ObjectPredicate::AttachedToPlayer { .. }
            | ObjectPredicate::HasAttached(_)
            | ObjectPredicate::InBlockWith { .. }
            | ObjectPredicate::ActedWith { .. }
            | ObjectPredicate::CountersPut { .. }
            | ObjectPredicate::SharesWithExiled { .. }
            | ObjectPredicate::SharesWithPresent { .. }
            | ObjectPredicate::ExtremeAmongPresent { .. }
            | ObjectPredicate::PairedWith(_)
            | ObjectPredicate::ManaSpentFrom { .. }
            | ObjectPredicate::TargetsPermanent(_)
            | ObjectPredicate::TargetsPlayer(_)
            | ObjectPredicate::OnStack(_)
            | ObjectPredicate::AbilityOf(_)
            | ObjectPredicate::CastFrom { .. }
            | ObjectPredicate::DamagedThisTurnBy(_)
            | ObjectPredicate::ConvokedSource(_)
            | ObjectPredicate::DamagedPlayerThisTurn(_)
            | ObjectPredicate::NonManaActivatedAbility
            | ObjectPredicate::HasBasicLandType
            | ObjectPredicate::BlockRelation { .. }
            | ObjectPredicate::Shares { .. }
            | ObjectPredicate::CardName(_)
            | ObjectPredicate::CountsAsNamed(_) => return Err(INVALID),
        },
        ObjectPredicate::Subtype(input) => subtype_word(operands, *input)?.to_owned(),
        ObjectPredicate::Supertype(tag) => crate::Supertype::from_runtime_tag(*tag)
            .ok_or(INVALID)?
            .oracle_name()
            .to_ascii_lowercase(),
        ObjectPredicate::Colors(mask) => {
            let colors = crate::ColorSet::from_bits(*mask).map_err(|_| INVALID)?;
            crate::ManaColor::ALL
                .into_iter()
                .filter(|color| colors.contains(*color))
                .map(color_word)
                .collect::<Result<Vec<_>, _>>()?
                .join(" and from ")
        }
        ObjectPredicate::Colorless => "colorless".to_owned(),
        ObjectPredicate::Compare {
            number: ObjectNumber::ColorCount,
            comparison,
            value,
        } => color_count(*comparison, *value)?.to_owned(),
        ObjectPredicate::All(_)
        | ObjectPredicate::Any(_)
        | ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_) => return Err(INVALID),
    })
}

/// A conjunction is its adjectives and then its one card type noun.
fn qualified_noun(
    members: &[ObjectPredicate],
    operands: &[RuleOperand],
) -> Result<String, RulesTextErrorKind> {
    let mut words = Vec::new();
    let mut noun = None;
    for member in members {
        if let ObjectPredicate::CardTypes(mask) = member {
            let [only] = <[String; 1]>::try_from(type_nouns(*mask)).map_err(|_| INVALID)?;
            if noun.replace(only).is_some() {
                return Err(INVALID);
            }
        } else {
            words.push(adjective(member, operands)?);
        }
    }
    words.push(noun.ok_or(INVALID)?);
    Ok(words.join(" "))
}

fn types(mask: u8) -> Vec<crate::RegionCardType> {
    crate::RegionCardType::ALL
        .into_iter()
        .filter(|kind| kind.runtime_bit() & mask != 0)
        .collect()
}

fn type_nouns(mask: u8) -> Vec<String> {
    types(mask)
        .into_iter()
        .map(|kind| {
            if kind == crate::RegionCardType::Sorcery {
                "sorceries".to_owned()
            } else {
                format!("{}s", kind.oracle_name().to_ascii_lowercase())
            }
        })
        .collect()
}

fn color_word(color: crate::ManaColor) -> Result<&'static str, RulesTextErrorKind> {
    match color {
        crate::ManaColor::White => Ok("white"),
        crate::ManaColor::Blue => Ok("blue"),
        crate::ManaColor::Black => Ok("black"),
        crate::ManaColor::Red => Ok("red"),
        crate::ManaColor::Green => Ok("green"),
        crate::ManaColor::Colorless => Err(INVALID),
    }
}

pub(super) fn render_operation(
    catalog: &DefinitionCatalog,
    contribution: Option<&crate::StaticContribution>,
    operation: &crate::StaticOperation,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let selector = contribution.map(|value| &value.selector);
    if let crate::StaticOperation::ProtectionFromColor {
        color,
        source_attachment_exempt,
    } = operation
    {
        super::control::render_protection(catalog, selector, *color, *source_attachment_exempt)
    } else if let crate::StaticOperation::ProtectionFromMulticolored {
        source_attachment_exempt,
    } = operation
    {
        render(catalog, selector, *source_attachment_exempt, "multicolored")
    } else if let crate::StaticOperation::ProtectionFromObjects { quality, operands } = operation {
        render(catalog, selector, false, &quality_words(quality, operands)?)
    } else if let crate::StaticOperation::ProtectionFromSharedColors { among_controlled } =
        operation
    {
        let colors = if *among_controlled {
            "each color among permanents you control"
        } else {
            "each of its colors"
        };
        render(catalog, selector, false, colors)
    } else {
        Err(RulesTextErrorKind::InvalidProgramShape(
            "protection contribution",
        ))
    }
}

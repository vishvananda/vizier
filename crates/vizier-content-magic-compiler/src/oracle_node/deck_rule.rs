//! Owner of `ir::DeckRule` and of `ir::Ability::CommanderDeckRule`: rules for
//! building a deck (rules 100.2a, 702.124 and 903). Each one is typed data of
//! the card and does nothing during a game. A rule that also changes the game
//! is refused by name.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::{CardType, SubType};

use super::context::{Lowered, Lowering, NodeCapability};
use super::{NodeAbility, partner};
use crate::{
    CardDeckRestriction, CommanderAllowance, CommanderCardGroup, CommanderCharacter,
    CommanderPairing, PartnerAbility,
};

pub(super) fn lower(lowering: &mut Lowering, rule: &ir::DeckRule) -> Lowered<NodeAbility> {
    use ir::DeckRule;
    let gap = match rule {
        DeckRule::Partner(kind) => return partner::lower(lowering, kind),
        DeckRule::CanBeCommander => {
            return Ok(NodeAbility::DeckRule(CardDeckRestriction::CanBeCommander));
        }
        DeckRule::AnyNumberOfCopies => {
            return Ok(NodeAbility::DeckRule(CardDeckRestriction::UnlimitedCopies));
        }
        DeckRule::RemoveUnlessPlayingForAnte => {
            return Ok(NodeAbility::DeckRule(CardDeckRestriction::RequiresAnte));
        }
        DeckRule::ChooseBackground => {
            return Ok(NodeAbility::DeckRule(CardDeckRestriction::Partner(
                PartnerAbility::ChooseBackground,
            )));
        }
        DeckRule::DoctorsCompanion => {
            return Ok(NodeAbility::DeckRule(CardDeckRestriction::Partner(
                PartnerAbility::DoctorsCompanion,
            )));
        }
        DeckRule::CommanderPair {
            grants_source_eligibility,
            partner: ir::CommanderPartner::Character(name),
        } => {
            if let Some(character) = CommanderCharacter::ALL
                .into_iter()
                .find(|character| character.name() == name)
            {
                return Ok(NodeAbility::DeckRule(CardDeckRestriction::CommanderPair(
                    CommanderPairing {
                        eligible: *grants_source_eligibility,
                        character,
                    },
                )));
            }
            "commander pair with an unlisted character"
        }
        // The card's catalog identity of the other commander is not bound
        // without the trigger of "Partner with".
        DeckRule::CommanderPair {
            grants_source_eligibility: _,
            partner: ir::CommanderPartner::NamedCard(_),
        } => "commander pair named by a card name",
        DeckRule::UpToCopies(ir::Expr::Constant(limit)) => {
            if let Ok(limit) = u8::try_from(*limit) {
                return Ok(NodeAbility::DeckRule(CardDeckRestriction::CopyLimit(limit)));
            }
            "copy limit that is not a small number"
        }
        DeckRule::UpToCopies(_) => "copy limit that is not a small number",
        DeckRule::CommanderNamedPregameSubstitution { .. } => {
            "card substitution before the game begins"
        }
        DeckRule::CommanderWithCreatedToken { .. } => "token that becomes a commander",
        DeckRule::Banned => "format ban",
        // The grammar states these as commander deck rules.
        DeckRule::NoMaximumDeckSize
        | DeckRule::AnyBasicLands
        | DeckRule::AnyCards(_)
        | DeckRule::AnyCardsWithOneAdditionalColor(_) => "deck rule outside a commander deck",
    };
    Err(lowering.refuse("DeckRule", rule, NodeCapability::Engine(gap)))
}

pub(super) fn commander(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    rule: &ir::Operand,
) -> Lowered<NodeAbility> {
    let allowance = match rule {
        ir::Operand::Term {
            family,
            form,
            operands,
        } if family == "DeckConstruction" => allowance(form, operands),
        ir::Operand::Term { family, .. } if family == "DeckBuildingAction" => {
            return Err(lowering.refuse(
                "Ability",
                ability,
                NodeCapability::Engine("color chosen before the game begins"),
            ));
        }
        ir::Operand::Absent
        | ir::Operand::Bool(_)
        | ir::Operand::Integer(_)
        | ir::Operand::Text(_)
        | ir::Operand::List(_)
        | ir::Operand::Record(_)
        | ir::Operand::Form(_)
        | ir::Operand::Vocabulary { .. }
        | ir::Operand::Term { .. }
        | ir::Operand::Object(_)
        | ir::Operand::Objects(_)
        | ir::Operand::Recipients(_)
        | ir::Operand::Player(_)
        | ir::Operand::Players(_)
        | ir::Operand::Number(_)
        | ir::Operand::Condition(_)
        | ir::Operand::Duration(_)
        | ir::Operand::Cost(_)
        | ir::Operand::Ability(_)
        | ir::Operand::Program(_)
        | ir::Operand::Filter(_)
        | ir::Operand::Comparison(_, _)
        | ir::Operand::NumberTest(_)
        | ir::Operand::Event(_)
        | ir::Operand::Result(_)
        | ir::Operand::Stickers(_)
        | ir::Operand::CopyExceptions(_)
        | ir::Operand::OptionalCastCostOnEntry { .. } => None,
    };
    match allowance {
        Some(allowance) => Ok(NodeAbility::DeckRule(CardDeckRestriction::CommanderDeck(
            allowance,
        ))),
        None => Err(lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("commander deck rule with an unlisted card group"),
        )),
    }
}

fn allowance(form: &str, operands: &[ir::Operand]) -> Option<CommanderAllowance> {
    match (form, operands) {
        ("CanHaveAnyBasicLandCards", []) => Some(CommanderAllowance::AnyBasicLands),
        ("HasNoMaximumDeckSize", []) => Some(CommanderAllowance::NoMaximumDeckSize),
        ("CanHaveAnyCards", [ir::Operand::Filter(filter)]) => {
            card_group(filter).map(CommanderAllowance::AnyColorIdentity)
        }
        ("CanHaveAnyCardsWithOneSingleAdditionalColor", [ir::Operand::Filter(filter)]) => {
            card_group(filter).map(CommanderAllowance::OneAdditionalColor)
        }
        _ => None,
    }
}

/// The closed set of card groups that the printed deck rules name.
fn card_group(filter: &ir::ObjectFilter) -> Option<CommanderCardGroup> {
    use ir::ObjectFilter as Filter;
    if matches!(filter, Filter::CardType(CardType::Land)) {
        Some(CommanderCardGroup::Lands)
    } else if matches!(filter, Filter::Subtype(SubType::Aura)) {
        Some(CommanderCardGroup::Auras)
    } else if matches!(filter, Filter::Subtype(SubType::Angel)) {
        Some(CommanderCardGroup::Angels)
    } else if matches!(filter, Filter::Subtype(SubType::Phyrexian)) {
        Some(CommanderCardGroup::Phyrexians)
    } else if matches!(
        filter,
        Filter::RepresentsCharacterTrait(ir::CharacterTrait::Transgender)
    ) {
        Some(CommanderCardGroup::TransCharacters)
    } else if matches!(filter, Filter::AnyOf(parts) if parts.len() == 2
        && parts.iter().any(|part| matches!(part, Filter::CardType(CardType::Instant)))
        && parts.iter().any(|part| matches!(part, Filter::CardType(CardType::Sorcery))))
    {
        Some(CommanderCardGroup::InstantsAndSorceries)
    } else if matches!(filter, Filter::AnyOf(parts) if parts.len() == 2
        && parts.iter().any(|part| matches!(part, Filter::Subtype(SubType::Equipment)))
        && parts.iter().any(artifact_creature))
    {
        Some(CommanderCardGroup::ArtifactCreaturesAndEquipment)
    } else if matches!(filter, Filter::AllOf(parts) if parts.len() == 2
        && parts.iter().any(|part| matches!(part, Filter::CardType(CardType::Creature)))
        && parts.iter().any(mana_value_seven_or_greater))
    {
        Some(CommanderCardGroup::CreaturesWithManaValueSevenOrGreater)
    } else {
        None
    }
}

fn artifact_creature(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter as Filter;
    matches!(filter, Filter::AllOf(parts) if parts.len() == 2
        && parts.iter().any(|part| matches!(part, Filter::CardType(CardType::Artifact)))
        && parts.iter().any(|part| matches!(part, Filter::CardType(CardType::Creature))))
}

fn mana_value_seven_or_greater(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::Property {
            property: ir::Property::ManaValue,
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(7),
            },
        }
    )
}

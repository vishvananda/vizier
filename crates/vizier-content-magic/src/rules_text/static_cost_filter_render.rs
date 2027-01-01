//! Rules text of the static rules that carry an object predicate: spell cost
//! adjustments and permissions to play cards from a zone.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{EntryValueKind, IntegerComparison, ObjectNumber, ObjectPredicate};

use super::fragments::TokenBuilder;
use super::{RulesTextErrorKind, RulesTextToken};

const INVALID: RulesTextErrorKind = RulesTextErrorKind::InvalidProgramShape("spell cost filter");

/// The spells that a cost change names: its payers and its filter.
fn adjusted_spells(
    payer: crate::SpellCostPayer,
    predicate: Option<&ObjectPredicate>,
    words: crate::SpellFilterWords<'_>,
) -> Result<TokenBuilder, RulesTextErrorKind> {
    let words = words.iter().collect::<Vec<_>>();
    let mut output = TokenBuilder::default();
    output.text("Spells");
    match payer {
        crate::SpellCostPayer::Any => {}
        crate::SpellCostPayer::SourceController => output.text(" you cast"),
        crate::SpellCostPayer::Opponent => output.text(" your opponents cast"),
        crate::SpellCostPayer::Nonactive => output.text(" cast on other players' turns"),
        crate::SpellCostPayer::SourceAttachedPlayer => output.text(" enchanted player casts"),
    }
    if let Some(predicate) = predicate {
        output.text(" that ");
        output.text(clause(predicate, &words, false)?);
    }
    Ok(output)
}

/// A cost change by an additional payment of life.
pub(super) fn additional_life_adjustment(
    payer: crate::SpellCostPayer,
    predicate: Option<&ObjectPredicate>,
    words: crate::SpellFilterWords<'_>,
    life: u32,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = adjusted_spells(payer, predicate, words)?;
    output.text(" cost an additional ");
    output.token(super::fragments::number(
        i64::from(life),
        super::token::NumberStyle::Digits,
    ));
    output.text(" life to cast.");
    Ok(output.finish())
}

pub(super) fn filtered_spell_adjustment(
    payer: crate::SpellCostPayer,
    predicate: Option<&ObjectPredicate>,
    words: crate::SpellFilterWords<'_>,
    generic: u32,
    colored: Option<crate::ColoredCostReduction>,
    increase: bool,
    counted: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = adjusted_spells(payer, predicate, words)?;
    output.text(" cost ");
    if generic > 0 || colored.is_none() {
        output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
            generic,
        )));
    }
    if let Some(colored) = colored {
        let kinds = [
            crate::ManaKind::White,
            crate::ManaKind::Blue,
            crate::ManaKind::Black,
            crate::ManaKind::Red,
            crate::ManaKind::Green,
        ];
        for (kind, units) in kinds.into_iter().zip(colored.units) {
            for _ in 0..units {
                output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Kind(kind)));
            }
        }
    }
    output.text(if increase {
        " more to cast"
    } else {
        " less to cast"
    });
    output.text(if counted {
        " for each one it counts."
    } else {
        "."
    });
    if colored.is_some_and(|colored| !colored.spills_into_generic) {
        output.text(" This effect reduces only the amount of colored mana you pay.");
    }
    Ok(output.finish())
}

/// One sentence for each permission of the ability.
pub(super) fn play_permissions(
    permissions: &[crate::StaticPlayPermission<'_>],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    use vizier_rules::{
        EntryTerm, ExileMark, GrantMana, PlayActions, PlayFrequency, PlayPermissionCards,
        PlayWindow, PlayZone, RecordOwner,
    };
    let mut sentences = Vec::with_capacity(permissions.len());
    for row in permissions {
        let permission = row.permission;
        let lead = match (permission.frequency, permission.window) {
            (PlayFrequency::OnceEachTurn, PlayWindow::EachPlayersTurn) => {
                "Once during each player's turn, that player may"
            }
            (PlayFrequency::OnceEachTurn, PlayWindow::OwnTurn) => {
                "Once during each of your turns, you may"
            }
            (PlayFrequency::OnceEachTurn, PlayWindow::AnyTurn) => "Once each turn, you may",
            (PlayFrequency::Unlimited, PlayWindow::OwnTurn) => "During your turn, you may",
            (PlayFrequency::Unlimited, PlayWindow::AnyTurn) => "You may",
            // A static permission states no count of uses, and only a grant
            // asks about the game.
            (PlayFrequency::Unlimited, PlayWindow::EachPlayersTurn)
            | (PlayFrequency::Total(_), _)
            | (
                _,
                PlayWindow::Attacked(_)
                | PlayWindow::AttackedWithSource
                | PlayWindow::Controls
                | PlayWindow::CastSpell
                | PlayWindow::LoreOnSource,
            ) => {
                return Err(RulesTextErrorKind::InvalidProgramShape("play permission"));
            }
        };
        let shared = permission.window == PlayWindow::EachPlayersTurn;
        let action = match permission.actions {
            PlayActions::Spells if shared => "cast a spell",
            PlayActions::LandsAndSpells if shared => "play a land or cast a spell",
            PlayActions::Lands => "play lands",
            PlayActions::Spells => "cast spells",
            PlayActions::LandsAndSpells => "play lands and cast spells",
            PlayActions::SpellsAsFlash => "cast spells, with flash,",
        };
        let object = match permission.cards {
            PlayPermissionCards::OwnCard => "cast this card".to_owned(),
            // A grant is made by a resolution, never by a static ability.
            PlayPermissionCards::Granted => {
                return Err(RulesTextErrorKind::InvalidProgramShape("play permission"));
            }
            PlayPermissionCards::ZoneCards
            | PlayPermissionCards::ExiledWith(_)
            | PlayPermissionCards::Marked(_) => {
                let marked = row.predicate.and_then(crate::marked_play_predicate);
                let face = if let PlayPermissionCards::Marked(_) = permission.cards {
                    marked.and_then(|(_, face)| face)
                } else {
                    row.predicate
                };
                let named = match face {
                    Some(predicate) => {
                        let words = row.words.iter().collect::<Vec<_>>();
                        format!("{action} that {}", clause(predicate, &words, false)?)
                    }
                    None => action.to_owned(),
                };
                if let PlayPermissionCards::ExiledWith(owner) = permission.cards {
                    let owned = match owner {
                        RecordOwner::Any => "",
                        RecordOwner::Permitted if shared => "they own ",
                        RecordOwner::Permitted => "you own ",
                        RecordOwner::NotPermitted => "they don't own ",
                    };
                    if shared {
                        format!("{named} from among the cards {owned}exiled with this")
                    } else {
                        format!("{named}, from among the cards {owned}exiled with this,")
                    }
                } else if let PlayPermissionCards::Marked(mark) = permission.cards
                    && let Some((kind, _)) = marked
                {
                    let owner = match mark {
                        ExileMark::Owned => " you own",
                        ExileMark::NotOwned => " you don't own",
                        ExileMark::Any => "",
                    };
                    let counter = kind.source_phrase();
                    format!("{named}, from among the cards{owner} with a {counter} on them,")
                } else {
                    named
                }
            }
        };
        let zone = match permission.zone {
            PlayZone::Graveyard => "your graveyard",
            PlayZone::Exile => "exile",
            PlayZone::LibraryTop => "the top of your library",
            PlayZone::GraveyardOrExile => "your graveyard or exile",
        };
        if shared {
            sentences.push(format!("{lead} {object}."));
            match permission.terms.mana {
                GrantMana::AnyType => sentences.push("Mana of any type can be spent to cast a spell this way.".to_owned()),
                GrantMana::AnyColor => sentences.push("That player may spend mana as though it were mana of any color to cast a spell this way.".to_owned()),
                GrantMana::Normal => {}
                GrantMana::ColorlessAsAnyColor => return Err(RulesTextErrorKind::InvalidProgramShape("play permission")),
            }
        } else {
            sentences.push(format!("{lead} {object} from {zone}."));
        }
        sentences.extend(
            match permission.terms.entry {
                EntryTerm::None => None,
                EntryTerm::Finality => Some(
                    "If you cast a spell this way, that permanent enters with a finality counter on it.",
                ),
                EntryTerm::PlusOne => Some(
                    "If you cast a spell this way, that permanent enters with an additional +1/+1 counter on it.",
                ),
                EntryTerm::TwoPlusOne => Some(
                    "If you cast a spell this way, that permanent enters with two additional +1/+1 counters on it.",
                ),
                EntryTerm::PlusOneCreature => Some(
                    "If you cast a creature spell this way, that creature enters with an additional +1/+1 counter on it.",
                ),
                EntryTerm::Tapped => Some(
                    "If you cast a spell this way, that permanent enters tapped.",
                ),
            }
            .map(str::to_owned),
        );
        if permission.terms.graveyard == vizier_rules::SpellGraveyard::Exile {
            sentences.push(
                "If a spell cast this way would be put into your graveyard, exile it instead."
                    .to_owned(),
            );
        }
    }
    Ok(vec![RulesTextToken::Text(sentences.join(" "))])
}

/// A verb phrase about the spell. Negation moves to the atoms.
fn clause(
    predicate: &ObjectPredicate,
    words: &[&str],
    negated: bool,
) -> Result<String, RulesTextErrorKind> {
    let be = if negated { "aren't" } else { "are" };
    let have = if negated { "don't have" } else { "have" };
    let join = |members: &[ObjectPredicate], conjunction: bool| {
        let clauses = members
            .iter()
            .map(|member| clause(member, words, negated))
            .collect::<Result<Vec<_>, _>>()?;
        Ok::<_, RulesTextErrorKind>(clauses.join(if conjunction == negated {
            " or "
        } else {
            " and "
        }))
    };
    Ok(match predicate {
        ObjectPredicate::All(members) => join(members, true)?,
        ObjectPredicate::Any(members) => join(members, false)?,
        ObjectPredicate::Not(member) => clause(member, words, !negated)?,
        ObjectPredicate::CardTypes(mask) => {
            let types = crate::RegionCardType::ALL
                .into_iter()
                .filter(|kind| kind.runtime_bit() & mask != 0)
                .map(|kind| kind.oracle_name().to_ascii_lowercase())
                .collect::<Vec<_>>();
            format!("{be} {}", types.join(" or "))
        }
        ObjectPredicate::Supertype(tag) => {
            let supertype = crate::Supertype::from_runtime_tag(*tag).ok_or(INVALID)?;
            format!("{be} {}", supertype.oracle_name().to_ascii_lowercase())
        }
        ObjectPredicate::Subtype(input) => {
            let word = words.get(usize::from(*input)).ok_or(INVALID)?;
            format!("{be} {word}")
        }
        ObjectPredicate::Colors(mask) => {
            let colors = crate::ColorSet::from_bits(*mask).map_err(|_| INVALID)?;
            let names = crate::ManaColor::ALL
                .into_iter()
                .filter(|color| colors.contains(*color))
                .map(color_word)
                .collect::<Vec<_>>();
            format!("{be} {}", names.join(" or "))
        }
        ObjectPredicate::Colorless => format!("{be} colorless"),
        ObjectPredicate::ChosenBySource { kind, .. } => match kind {
            EntryValueKind::Color => format!("{be} the chosen color"),
            EntryValueKind::CardName(_) => format!("{be} of the chosen name"),
            EntryValueKind::CreatureType
            | EntryValueKind::BasicLandType
            | EntryValueKind::CardType => format!("{be} of the chosen type"),
            EntryValueKind::Opponent
            | EntryValueKind::Player
            | EntryValueKind::LookedAtOpponent
            | EntryValueKind::Listed(_)
            | EntryValueKind::AnchorWords { .. }
            | EntryValueKind::ColorExceptWhite
            | EntryValueKind::ColorExceptBlue
            | EntryValueKind::ColorExceptBlack
            | EntryValueKind::ColorExceptRed
            | EntryValueKind::ColorExceptGreen
            | EntryValueKind::ControllingOpponent
            | EntryValueKind::Parity
            | EntryValueKind::OtherCreature => return Err(INVALID),
        },
        ObjectPredicate::Keyword(tag) => {
            let keyword = crate::GrantedKeyword::from_runtime_tag(*tag).ok_or(INVALID)?;
            format!("{have} {}", keyword.oracle_name().to_ascii_lowercase())
        }
        ObjectPredicate::Compare {
            number: ObjectNumber::ColorCount,
            comparison: IntegerComparison::GreaterThan,
            value: 1,
        } => format!("{be} multicolored"),
        ObjectPredicate::Compare {
            number: ObjectNumber::ColorCount,
            comparison: IntegerComparison::Equal,
            value: 1,
        } => format!("{be} monocolored"),
        ObjectPredicate::Compare {
            number,
            comparison,
            value,
        } => {
            let number = match number {
                ObjectNumber::Power => "power",
                ObjectNumber::Toughness => "toughness",
                ObjectNumber::ManaValue => "mana value",
                ObjectNumber::ColorCount => "number of colors",
                ObjectNumber::PowerPlusToughness => "total power and toughness",
                ObjectNumber::BasePower => "base power",
                ObjectNumber::BaseToughness => "base toughness",
                ObjectNumber::CastPositionThisTurn | ObjectNumber::ControllerGraveyardCardCount => {
                    return Err(INVALID);
                }
                ObjectNumber::ToxicValue => "total toxic value",
                ObjectNumber::CommandZoneCasts => "number of casts from the command zone",
            };
            let bound = match comparison {
                IntegerComparison::Equal => format!("{value}"),
                IntegerComparison::NotEqual => format!("other than {value}"),
                IntegerComparison::LessThan => format!("less than {value}"),
                IntegerComparison::LessThanOrEqual => format!("{value} or less"),
                IntegerComparison::GreaterThan => format!("greater than {value}"),
                IntegerComparison::GreaterThanOrEqual => format!("{value} or greater"),
            };
            format!("{have} {number} {bound}")
        }
        ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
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

const fn color_word(color: crate::ManaColor) -> &'static str {
    match color {
        crate::ManaColor::White => "white",
        crate::ManaColor::Blue => "blue",
        crate::ManaColor::Black => "black",
        crate::ManaColor::Red => "red",
        crate::ManaColor::Green => "green",
        crate::ManaColor::Colorless => "colorless",
    }
}

/// A change of what activated abilities cost, in the words of its operands.
pub(super) fn activation_adjustment(
    payer: crate::SpellCostPayer,
    predicate: Option<&ObjectPredicate>,
    words: crate::SpellFilterWords<'_>,
    control: crate::ActivationSourceControl,
    class: crate::ActivationClass,
    modification: crate::StaticGenericCostModification,
    counted: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (amount, increase, minimum) = match modification {
        crate::StaticGenericCostModification::Increase(amount)
        | crate::StaticGenericCostModification::LoyaltyCounters(amount) => (amount, true, 0),
        crate::StaticGenericCostModification::Reduce {
            amount,
            minimum_total_mana,
        } => (amount, false, minimum_total_mana),
        crate::StaticGenericCostModification::IncreaseColored { .. } => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "colored activation cost change",
            ));
        }
    };
    let words = words.iter().collect::<Vec<_>>();
    let mut output = TokenBuilder::default();
    output.text(match class {
        crate::ActivationClass::Any => "Activated abilities",
        crate::ActivationClass::Nonmana => "Activated abilities that aren't mana abilities",
        crate::ActivationClass::Equip => "Equip abilities",
        crate::ActivationClass::Cycling => "Cycling abilities",
        crate::ActivationClass::Boast => "Boast abilities",
        crate::ActivationClass::Exhaust => "Exhaust abilities",
        crate::ActivationClass::PowerUp => "Power-up abilities",
        crate::ActivationClass::Loyalty => "Loyalty abilities",
        crate::ActivationClass::Ninjutsu => "Ninjutsu abilities",
        crate::ActivationClass::Unlock => "Unlock costs",
        crate::ActivationClass::Plot => "Plot costs",
    });
    match payer {
        crate::SpellCostPayer::Any => {}
        crate::SpellCostPayer::SourceController => output.text(" you activate"),
        crate::SpellCostPayer::Opponent => output.text(" your opponents activate"),
        crate::SpellCostPayer::Nonactive => output.text(" activated on other players' turns"),
        crate::SpellCostPayer::SourceAttachedPlayer => output.text(" enchanted player activates"),
    }
    if let Some(predicate) = predicate {
        output.text(" of objects that ");
        output.text(clause(predicate, &words, false)?);
    }
    match control {
        crate::ActivationSourceControl::Any => {}
        crate::ActivationSourceControl::You => output.text(" you control"),
        crate::ActivationSourceControl::Opponent => output.text(" your opponents control"),
        crate::ActivationSourceControl::YourGraveyard => output.text(" in your graveyard"),
    }
    if matches!(
        modification,
        crate::StaticGenericCostModification::LoyaltyCounters(_)
    ) {
        output.text(format!(" cost an additional [+{amount}] to activate."));
        return Ok(output.finish());
    }
    output.text(" cost ");
    output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(
        amount,
    )));
    output.text(if increase {
        " more to activate."
    } else if counted {
        " less to activate for each one it counts."
    } else if minimum == 0 {
        " less to activate."
    } else {
        " less to activate, but not less than one mana."
    });
    Ok(output.finish())
}

//! The permitted uses of restricted mana in words (CR 106.6). The card text,
//! the label of a pool and the observation name all read this one form.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;

use super::{
    CardTypeId, ManaColor, ManaPayments, ManaSpendAtom, ManaSpendFact, ManaSpendLiteral,
    ManaSpendQuality, ManaSpendSubjectFact, ManaSpendTerm, SemanticRegistries, SubtypeId,
};

/// One piece of the words. A renderer that has a typed token for an identity
/// uses it, and the other pieces carry their own spaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManaWord {
    Text(String),
    CardType(CardTypeId),
    Subtype(SubtypeId),
    Color(ManaColor),
    /// The X of a mana cost.
    VariableSymbol,
    /// The symbol {C}.
    ColorlessSymbol,
}

type Literal = ManaSpendLiteral<ManaSpendQuality>;

/// The payments of one group and what must be true of them.
struct Clause {
    payments: u8,
    literals: Vec<Literal>,
}

/// The groups of a unit's terms. Those that cast a spell come first.
fn clauses(terms: &[ManaSpendTerm<ManaSpendQuality>]) -> Vec<Clause> {
    let mut groups = BTreeMap::<u8, Clause>::new();
    for term in terms {
        let clause = groups.entry(term.group).or_insert_with(|| Clause {
            payments: term.payments,
            literals: Vec::new(),
        });
        if term.negated || term.atom != ManaSpendAtom::Quality(ManaSpendQuality::Any) {
            clause.literals.push(Literal {
                atom: term.atom,
                negated: term.negated,
            });
        }
    }
    let mut clauses = groups.into_values().collect::<Vec<_>>();
    clauses.sort_by_key(|clause| clause.payments & ManaPayments::CAST == 0);
    clauses
}

/// The card type of a clause that says nothing else.
fn only_card_type(clause: &Clause) -> Option<CardTypeId> {
    if let [literal] = clause.literals.as_slice()
        && !literal.negated
        && let ManaSpendAtom::Quality(ManaSpendQuality::CardType(kind)) = literal.atom
    {
        Some(kind)
    } else {
        None
    }
}

/// The card type that "can't be spent to cast non-T spells" spares.
fn spared_card_type(clauses: &[Clause]) -> Option<CardTypeId> {
    let [first, second] = clauses else {
        return None;
    };
    (first.payments == ManaPayments::CAST
        && second.payments == ManaPayments::NOT_CAST
        && second.literals.is_empty())
    .then(|| only_card_type(first))
    .flatten()
}

fn spends_nothing_on_spells(clauses: &[Clause]) -> bool {
    matches!(clauses, [only] if only.payments == ManaPayments::NOT_CAST && only.literals.is_empty())
}

/// The printed wording for Equipment, which names one spell and one ability.
fn equipment_pair(clauses: &[Clause], registries: &SemanticRegistries) -> bool {
    let [spell, ability] = clauses else {
        return false;
    };
    let Some(equipment) = registries.subtypes.id_for("Equipment") else {
        return false;
    };
    spell.payments == ManaPayments::CAST
        && spell.literals
            == [Literal {
                atom: ManaSpendAtom::Quality(ManaSpendQuality::Subtype(equipment)),
                negated: false,
            }]
        && ability.payments == ManaPayments::ACTIVATE
        && ability.literals
            == [Literal {
                atom: ManaSpendAtom::Subject(ManaSpendSubjectFact::Equip),
                negated: false,
            }]
}

fn text(words: &mut Vec<ManaWord>, value: impl Into<String>) {
    words.push(ManaWord::Text(value.into()));
}

/// The place of a quality before the noun, or `None` where it follows it.
fn before_noun(literal: Literal) -> Option<u8> {
    let rank = match literal.atom {
        ManaSpendAtom::Quality(quality) => match quality {
            ManaSpendQuality::Fact(ManaSpendFact::Commander) => 1,
            ManaSpendQuality::Fact(
                ManaSpendFact::ManaValueAtLeast(_)
                | ManaSpendFact::ExactColorCount(_)
                | ManaSpendFact::VariableCost
                | ManaSpendFact::NoAbilities
                | ManaSpendFact::ChosenCreatureType,
            )
            | ManaSpendQuality::Any => return None,
            ManaSpendQuality::Supertype(_) => 3,
            ManaSpendQuality::Color(_)
            | ManaSpendQuality::Colorless
            | ManaSpendQuality::Multicolored => 4,
            ManaSpendQuality::Subtype(_) => 5,
            ManaSpendQuality::CardType(_) => 6,
        },
        ManaSpendAtom::Subject(fact) => match fact {
            ManaSpendSubjectFact::FaceDown if !literal.negated => 2,
            ManaSpendSubjectFact::Manifested | ManaSpendSubjectFact::Kicked => 2,
            ManaSpendSubjectFact::FaceDown
            | ManaSpendSubjectFact::Owned
            | ManaSpendSubjectFact::CastFromHand
            | ManaSpendSubjectFact::CastFromGraveyard
            | ManaSpendSubjectFact::CastFromExile
            | ManaSpendSubjectFact::Devoid
            | ManaSpendSubjectFact::Flashback
            | ManaSpendSubjectFact::Freerunning
            | ManaSpendSubjectFact::Disturb
            | ManaSpendSubjectFact::MorphCost
            | ManaSpendSubjectFact::PowerUp
            | ManaSpendSubjectFact::Equip
            | ManaSpendSubjectFact::CostHasX
            | ManaSpendSubjectFact::CostHasColorless => return None,
        },
    };
    Some(if literal.negated { 0 } else { rank })
}

fn prefix_word(
    words: &mut Vec<ManaWord>,
    literal: Literal,
    registries: &SemanticRegistries,
) -> Option<()> {
    let negated = literal.negated;
    let non = if negated { "non" } else { "" };
    match literal.atom {
        ManaSpendAtom::Quality(quality) => match quality {
            ManaSpendQuality::CardType(id) => {
                registries.card_types.get(id)?;
                if negated {
                    text(words, non);
                }
                words.push(ManaWord::CardType(id));
            }
            ManaSpendQuality::Subtype(id) => {
                registries.subtypes.get(id)?;
                if negated {
                    text(words, "non-");
                }
                words.push(ManaWord::Subtype(id));
            }
            ManaSpendQuality::Supertype(id) => {
                let name = registries
                    .supertypes
                    .get(id)?
                    .external_id
                    .to_ascii_lowercase();
                text(words, format!("{non}{name}"));
            }
            ManaSpendQuality::Color(color) => {
                if color == ManaColor::Colorless {
                    return None;
                }
                if negated {
                    text(words, non);
                }
                words.push(ManaWord::Color(color));
            }
            // "One or more colors".
            ManaSpendQuality::Colorless => {
                text(words, if negated { "colored" } else { "colorless" });
            }
            ManaSpendQuality::Multicolored => text(words, format!("{non}multicolored")),
            ManaSpendQuality::Fact(ManaSpendFact::Commander) => {
                text(words, format!("{non}commander"));
            }
            ManaSpendQuality::Fact(
                ManaSpendFact::ManaValueAtLeast(_)
                | ManaSpendFact::ExactColorCount(_)
                | ManaSpendFact::VariableCost
                | ManaSpendFact::NoAbilities
                | ManaSpendFact::ChosenCreatureType,
            )
            | ManaSpendQuality::Any => return None,
        },
        ManaSpendAtom::Subject(fact) => match fact {
            ManaSpendSubjectFact::FaceDown => text(words, "face-down"),
            ManaSpendSubjectFact::Manifested => text(words, format!("{non}manifested")),
            ManaSpendSubjectFact::Kicked => text(words, format!("{non}kicked")),
            ManaSpendSubjectFact::Owned
            | ManaSpendSubjectFact::CastFromHand
            | ManaSpendSubjectFact::CastFromGraveyard
            | ManaSpendSubjectFact::CastFromExile
            | ManaSpendSubjectFact::Devoid
            | ManaSpendSubjectFact::Flashback
            | ManaSpendSubjectFact::Freerunning
            | ManaSpendSubjectFact::Disturb
            | ManaSpendSubjectFact::MorphCost
            | ManaSpendSubjectFact::PowerUp
            | ManaSpendSubjectFact::Equip
            | ManaSpendSubjectFact::CostHasX
            | ManaSpendSubjectFact::CostHasColorless => return None,
        },
    }
    text(words, " ");
    Some(())
}

/// The words that follow the noun. `from_own` is a spell that is both cast
/// from a graveyard and owned by the player who pays.
fn after_noun(words: &mut Vec<ManaWord>, literal: Literal, from_own: bool) -> Option<()> {
    let pick = |yes: &'static str, no: &'static str| if literal.negated { no } else { yes };
    match literal.atom {
        ManaSpendAtom::Quality(quality) => match quality {
            ManaSpendQuality::Fact(ManaSpendFact::ManaValueAtLeast(value)) => {
                if literal.negated {
                    text(words, format!(" with mana value less than {value}"));
                } else {
                    text(words, format!(" with mana value {value} or greater"));
                }
            }
            ManaSpendQuality::Fact(ManaSpendFact::ExactColorCount(value)) => {
                text(
                    words,
                    format!(
                        " with {}exactly {value} colors",
                        if literal.negated { "not " } else { "" }
                    ),
                );
            }
            ManaSpendQuality::Fact(ManaSpendFact::VariableCost) => {
                text(words, pick(" with ", " without "));
                words.push(ManaWord::VariableSymbol);
                text(words, " in their mana costs");
            }
            ManaSpendQuality::Fact(ManaSpendFact::NoAbilities) => {
                text(words, pick(" with no abilities", " with abilities"));
            }
            ManaSpendQuality::Fact(ManaSpendFact::ChosenCreatureType) => {
                text(
                    words,
                    pick(" of the chosen type", " not of the chosen type"),
                );
            }
            ManaSpendQuality::Fact(ManaSpendFact::Commander)
            | ManaSpendQuality::Any
            | ManaSpendQuality::CardType(_)
            | ManaSpendQuality::Subtype(_)
            | ManaSpendQuality::Supertype(_)
            | ManaSpendQuality::Color(_)
            | ManaSpendQuality::Colorless
            | ManaSpendQuality::Multicolored => return None,
        },
        ManaSpendAtom::Subject(fact) => match fact {
            ManaSpendSubjectFact::FaceDown => text(words, " that aren't face down"),
            ManaSpendSubjectFact::Owned if from_own => {}
            ManaSpendSubjectFact::Owned => text(words, pick(" you own", " you don't own")),
            ManaSpendSubjectFact::CastFromHand => {
                text(
                    words,
                    pick(" from your hand", " from anywhere other than your hand"),
                );
            }
            ManaSpendSubjectFact::CastFromGraveyard if from_own => {
                text(words, " from your graveyard");
            }
            ManaSpendSubjectFact::CastFromGraveyard => {
                text(
                    words,
                    pick(" from a graveyard", " from anywhere other than a graveyard"),
                );
            }
            ManaSpendSubjectFact::CastFromExile => {
                text(
                    words,
                    pick(" from exile", " from anywhere other than exile"),
                );
            }
            ManaSpendSubjectFact::Devoid => {
                text(words, pick(" with devoid", " without devoid"));
            }
            ManaSpendSubjectFact::Flashback => {
                text(words, pick(" with flashback", " without flashback"));
            }
            ManaSpendSubjectFact::Freerunning => {
                text(words, pick(" with freerunning", " without freerunning"));
            }
            ManaSpendSubjectFact::Disturb => {
                text(
                    words,
                    pick(
                        " for their disturb costs",
                        " other than for their disturb costs",
                    ),
                );
            }
            ManaSpendSubjectFact::MorphCost => {
                text(
                    words,
                    pick(
                        " for their morph costs",
                        " other than for their morph costs",
                    ),
                );
            }
            fact @ (ManaSpendSubjectFact::CostHasX | ManaSpendSubjectFact::CostHasColorless) => {
                text(
                    words,
                    pick(" whose cost contains ", " whose cost doesn't contain "),
                );
                words.push(cost_symbol(fact == ManaSpendSubjectFact::CostHasX));
            }
            ManaSpendSubjectFact::Manifested
            | ManaSpendSubjectFact::PowerUp
            | ManaSpendSubjectFact::Equip
            | ManaSpendSubjectFact::Kicked => return None,
        },
    }
    Some(())
}

/// "Elf creature spells with no abilities".
fn noun_phrase(
    words: &mut Vec<ManaWord>,
    literals: &[Literal],
    noun: &str,
    registries: &SemanticRegistries,
) -> Option<()> {
    let mut prefixes = literals
        .iter()
        .filter_map(|literal| before_noun(*literal).map(|rank| (rank, *literal)))
        .collect::<Vec<_>>();
    prefixes.sort_by_key(|(rank, _)| *rank);
    for (_, literal) in prefixes {
        prefix_word(words, literal, registries)?;
    }
    text(words, noun);
    let subject = |fact| {
        literals.contains(&Literal {
            atom: ManaSpendAtom::Subject(fact),
            negated: false,
        })
    };
    let from_own =
        subject(ManaSpendSubjectFact::Owned) && subject(ManaSpendSubjectFact::CastFromGraveyard);
    // Qualities of the object come before facts of the payment.
    let mut suffixes = literals
        .iter()
        .copied()
        .filter(|literal| before_noun(*literal).is_none())
        .collect::<Vec<_>>();
    suffixes.sort_by_key(|literal| matches!(literal.atom, ManaSpendAtom::Subject(_)));
    for literal in suffixes {
        after_noun(words, literal, from_own)?;
    }
    Some(())
}

/// The word that names a kind of ability, with whether it is negated.
fn ability_kind(literal: Literal) -> Option<(&'static str, bool)> {
    let word = match literal.atom {
        ManaSpendAtom::Subject(ManaSpendSubjectFact::PowerUp) => "power-up",
        ManaSpendAtom::Subject(ManaSpendSubjectFact::Equip) => "equip",
        ManaSpendAtom::Subject(
            ManaSpendSubjectFact::FaceDown
            | ManaSpendSubjectFact::Owned
            | ManaSpendSubjectFact::CastFromHand
            | ManaSpendSubjectFact::CastFromGraveyard
            | ManaSpendSubjectFact::CastFromExile
            | ManaSpendSubjectFact::Devoid
            | ManaSpendSubjectFact::Flashback
            | ManaSpendSubjectFact::Freerunning
            | ManaSpendSubjectFact::Disturb
            | ManaSpendSubjectFact::Manifested
            | ManaSpendSubjectFact::MorphCost
            | ManaSpendSubjectFact::CostHasX
            | ManaSpendSubjectFact::CostHasColorless
            | ManaSpendSubjectFact::Kicked,
        )
        | ManaSpendAtom::Quality(_) => return None,
    };
    Some((word, literal.negated))
}

fn cost_symbol(variable: bool) -> ManaWord {
    if variable {
        ManaWord::VariableSymbol
    } else {
        ManaWord::ColorlessSymbol
    }
}

/// The symbol of a clause that says only what the paid cost contains.
fn paid_cost_symbol(clause: &Clause) -> Option<ManaWord> {
    let [literal] = clause.literals.as_slice() else {
        return None;
    };
    if clause.payments != ManaPayments::ALL || literal.negated {
        return None;
    }
    if literal.atom == ManaSpendAtom::Subject(ManaSpendSubjectFact::CostHasX) {
        Some(cost_symbol(true))
    } else {
        (literal.atom == ManaSpendAtom::Subject(ManaSpendSubjectFact::CostHasColorless))
            .then(|| cost_symbol(false))
    }
}

fn activation(
    words: &mut Vec<ManaWord>,
    clause: &Clause,
    registries: &SemanticRegistries,
) -> Option<()> {
    let noun = match clause.payments & ManaPayments::ACTIVATE {
        ManaPayments::ACTIVATE => "sources",
        ManaPayments::ACTIVATE_PERMANENT => "permanents",
        _ => "cards that aren't permanents",
    };
    text(words, "activate ");
    let mut source = Vec::new();
    for literal in &clause.literals {
        match ability_kind(*literal) {
            Some((kind, false)) => text(words, format!("{kind} ")),
            Some((_, true)) => {}
            None => source.push(*literal),
        }
    }
    text(words, "abilities");
    for literal in &clause.literals {
        if let Some((kind, true)) = ability_kind(*literal) {
            text(words, format!(" that aren't {kind} abilities"));
        }
    }
    // With no quality over every source, the wording names none.
    if !source.is_empty() || clause.payments & ManaPayments::ACTIVATE != ManaPayments::ACTIVATE {
        text(words, " of ");
        noun_phrase(words, &source, noun, registries)?;
    }
    Some(())
}

fn clause_words(
    words: &mut Vec<ManaWord>,
    clause: &Clause,
    registries: &SemanticRegistries,
) -> Option<()> {
    let payments = clause.payments;
    if let Some(symbol) = paid_cost_symbol(clause) {
        text(words, "pay costs that contain ");
        words.push(symbol);
        return Some(());
    }
    if payments == ManaPayments::NOT_CAST {
        text(words, "pay costs other than casting spells");
        return clause.literals.is_empty().then_some(());
    }
    let mut verbs = 0_u8;
    let mut verb = |words: &mut Vec<ManaWord>| {
        if verbs != 0 {
            text(words, " or ");
        }
        verbs += 1;
    };
    if payments & ManaPayments::CAST != 0 {
        verb(words);
        text(words, "cast ");
        noun_phrase(words, &clause.literals, "spells", registries)?;
    }
    if payments & ManaPayments::ACTIVATE != 0 {
        verb(words);
        activation(words, clause, registries)?;
    }
    if payments & ManaPayments::CUMULATIVE_UPKEEP != 0 {
        verb(words);
        text(words, "pay cumulative upkeep costs");
    }
    if payments & ManaPayments::UNLOCK_DOOR != 0 {
        verb(words);
        text(words, "unlock doors");
    }
    if payments & ManaPayments::TURN_FACE_UP != 0 {
        verb(words);
        if clause.literals.is_empty() {
            text(words, "turn permanents face up");
        } else if let [literal] = clause.literals.as_slice()
            && !literal.negated
            && literal.atom == ManaSpendAtom::Subject(ManaSpendSubjectFact::MorphCost)
        {
            text(words, "pay morph costs");
        } else {
            text(words, "turn ");
            noun_phrase(words, &clause.literals, "permanents", registries)?;
            text(words, " face up");
        }
    }
    if payments & ManaPayments::FORETELL != 0 {
        verb(words);
        text(words, "foretell cards");
    }
    if payments & ManaPayments::OTHER != 0 {
        verb(words);
        text(words, "pay other costs");
    }
    (verbs != 0).then_some(())
}

/// What the unit can be spent to do, after "to".
fn use_words(clauses: &[Clause], registries: &SemanticRegistries) -> Option<Vec<ManaWord>> {
    let mut words = Vec::new();
    if clauses.is_empty() {
        return None;
    }
    if let Some(kind) = spared_card_type(clauses) {
        text(&mut words, "cast ");
        words.push(ManaWord::CardType(kind));
        text(&mut words, " spells or pay nonspell costs");
        return Some(words);
    }
    if equipment_pair(clauses, registries) {
        text(
            &mut words,
            "cast an Equipment spell or activate an equip ability",
        );
        return Some(words);
    }
    if let [first, second] = clauses
        && first.payments == ManaPayments::CAST
        && second.payments == ManaPayments::CAST
        && let Some(one) = only_card_type(first)
        && let Some(other) = only_card_type(second)
    {
        text(&mut words, "cast ");
        words.push(ManaWord::CardType(one));
        text(&mut words, " or ");
        words.push(ManaWord::CardType(other));
        text(&mut words, " spells");
        return Some(words);
    }
    for (index, clause) in clauses.iter().enumerate() {
        if index != 0 {
            text(&mut words, " or ");
        }
        clause_words(&mut words, clause, registries)?;
    }
    Some(words)
}

/// The sentence that a card prints for these terms, with its leading space.
#[must_use]
pub fn mana_spend_sentence(
    terms: &[ManaSpendTerm<ManaSpendQuality>],
    registries: &SemanticRegistries,
) -> Option<Vec<ManaWord>> {
    let clauses = clauses(terms);
    let mut words = Vec::new();
    if spends_nothing_on_spells(&clauses) {
        text(&mut words, " This mana can't be spent to cast spells.");
        return Some(words);
    }
    if let Some(kind) = spared_card_type(&clauses) {
        text(&mut words, " This mana can't be spent to cast non");
        words.push(ManaWord::CardType(kind));
        text(&mut words, " spells.");
        return Some(words);
    }
    if let [only] = clauses.as_slice()
        && let Some(symbol) = paid_cost_symbol(only)
    {
        text(&mut words, " Spend this mana only on costs that contain ");
        words.push(symbol);
        text(&mut words, ".");
        return Some(words);
    }
    text(&mut words, " Spend this mana only to ");
    if let [only] = clauses.as_slice()
        && only.payments == ManaPayments::ACTIVATE_PERMANENT
        && let Some(kind) = only_card_type(only)
    {
        text(&mut words, "activate abilities of ");
        words.push(ManaWord::CardType(kind));
        text(&mut words, "s.");
        return Some(words);
    }
    words.extend(use_words(&clauses, registries)?);
    text(&mut words, ".");
    Some(words)
}

/// The permitted uses in plain words, such as "cast legendary spells".
#[must_use]
pub fn mana_spend_label(
    terms: &[ManaSpendTerm<ManaSpendQuality>],
    registries: &SemanticRegistries,
) -> Option<String> {
    let lower = |name: &str| name.to_ascii_lowercase();
    use_words(&clauses(terms), registries)?
        .into_iter()
        .map(|word| {
            Some(match word {
                ManaWord::Text(value) => value,
                ManaWord::CardType(id) => lower(&registries.card_types.get(id)?.external_id),
                ManaWord::Subtype(id) => lower(&registries.subtypes.get(id)?.external_id),
                ManaWord::Color(color) => match color {
                    ManaColor::White => "white",
                    ManaColor::Blue => "blue",
                    ManaColor::Black => "black",
                    ManaColor::Red => "red",
                    ManaColor::Green => "green",
                    ManaColor::Colorless => return None,
                }
                .to_owned(),
                ManaWord::VariableSymbol => "X".to_owned(),
                ManaWord::ColorlessSymbol => "C".to_owned(),
            })
        })
        .collect()
}

/// The stable observation name, such as `cast_dragon_creature_spells`.
#[must_use]
pub fn mana_spend_name(
    terms: &[ManaSpendTerm<ManaSpendQuality>],
    registries: &SemanticRegistries,
) -> Option<String> {
    // A spending condition can eliminate every alternative of a unit.
    if let [term] = terms
        && term.negated
        && term.atom == ManaSpendAtom::Quality(ManaSpendQuality::Any)
    {
        return Some("cannot_be_spent".to_owned());
    }
    mana_spend_label(terms, registries).map(|label| label.to_ascii_lowercase().replace(' ', "_"))
}

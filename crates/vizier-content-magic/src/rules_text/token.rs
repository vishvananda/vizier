use std::fmt::{self, Write};

use crate::{
    AbilityDefId, AbilityZone, CardCastingRestriction, CardDefId, CardNameId, CardTypeId,
    CounterKind, DefinitionCatalog, GrantedKeyword, KeywordAbilityId, ManaColor, ManaSymbol,
    NumberExpr, NumberVariable, SubtypeId,
};

use super::vocabulary::{color_name, mana_symbol_text};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReminderPolicy {
    None,
    Standard,
    Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberStyle {
    Digits,
    Word,
    SignedModifier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TermCase {
    Canonical,
    Lowercase,
    Capitalized,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NumberToken {
    pub expression: NumberExpr,
    pub style: NumberStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerReference {
    You,
    YourOpponent,
    TargetPlayer,
    TargetOpponent,
    ActivePlayer,
    DefendingPlayer,
    ThatPlayer,
    ItsController,
    ItsOwner,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RulesTextSubstitution {
    BasicLandType {
        from: crate::BasicLandType,
        to: crate::BasicLandType,
    },
    Color {
        from: ManaColor,
        to: ManaColor,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesTextToken {
    Text(String),
    ManaSymbol(ManaSymbol),
    TapSymbol,
    UntapSymbol,
    Number(NumberToken),
    CardName(CardNameId),
    /// A self-reference using the source name before its first comma.
    /// A self-reference using the part of the current name before its comma.
    ShortCardName(CardNameId),
    /// A literal name, not a self-reference rewritten for the current object.
    LiteralCardName(CardNameId),
    Keyword(KeywordAbilityId, TermCase),
    CardType(CardTypeId, TermCase),
    Subtype(SubtypeId, TermCase),
    Color(ManaColor, TermCase),
    Zone(AbilityZone),
    PlayerReference(PlayerReference, TermCase),
    Counter(CounterKind),
    /// A color word or subtype that a display template spells.
    Word(super::DisplayWord),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesTextBlockSource {
    ExactSource(CardDefId),
    SplitDivider(CardDefId),
    CastingRestriction(CardCastingRestriction),
    CommanderPermission(CardDefId),
    UnlimitedCopies(CardDefId),
    Gift(crate::FaceDefId),
    Kicker(crate::FaceDefId),
    Buyback(crate::FaceDefId),
    Disturb(crate::FaceDefId),
    ConvertedCast(crate::FaceDefId),
    Escape(crate::FaceDefId),
    Flashback(crate::FaceDefId),
    Harmonize(crate::FaceDefId),
    Freerunning(crate::FaceDefId),
    Prowl(crate::FaceDefId),
    Spectacle(crate::FaceDefId),
    Mayhem(crate::FaceDefId),
    Splice(crate::FaceDefId),
    Sneak(crate::FaceDefId),
    Suspend(crate::FaceDefId),
    Madness(crate::FaceDefId),
    Miracle(crate::FaceDefId),
    Mutate(crate::FaceDefId),
    GraveyardDiscard(crate::FaceDefId),
    Prototype(crate::FaceDefId),
    IntrinsicKeywords(Vec<KeywordAbilityId>),
    MixedClause {
        keywords: Vec<KeywordAbilityId>,
        abilities: Vec<AbilityDefId>,
    },
    Ability(AbilityDefId),
    AbilityGroup(Vec<AbilityDefId>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesTextBlock {
    pub source: RulesTextBlockSource,
    pub tokens: Vec<RulesTextToken>,
}

impl RulesTextBlock {
    /// Resolves typed display atoms to canonical English text.
    ///
    /// # Errors
    ///
    /// Returns an error when a token refers to a missing semantic registry
    /// entry.
    pub fn plain_text(&self, catalog: &DefinitionCatalog) -> Result<String, RulesTextErrorKind> {
        let mut result = String::new();
        for token in &self.tokens {
            token.write_plain_text(catalog, &mut result)?;
        }
        Ok(result)
    }
}

impl RulesTextToken {
    /// Resolves one typed display atom to canonical English text.
    ///
    /// # Errors
    ///
    /// Returns an error when the token refers to a missing registry entry.
    pub fn plain_text(&self, catalog: &DefinitionCatalog) -> Result<String, RulesTextErrorKind> {
        let mut output = String::new();
        self.write_plain_text(catalog, &mut output)?;
        Ok(output)
    }

    #[must_use]
    pub const fn token_kind(&self) -> RulesTextTokenKind {
        match self {
            Self::Text(_) => RulesTextTokenKind::Text,
            Self::ManaSymbol(_) => RulesTextTokenKind::ManaSymbol,
            Self::TapSymbol => RulesTextTokenKind::TapSymbol,
            Self::UntapSymbol => RulesTextTokenKind::UntapSymbol,
            Self::Number(_) => RulesTextTokenKind::Number,
            Self::CardName(_) | Self::ShortCardName(_) | Self::LiteralCardName(_) => {
                RulesTextTokenKind::CardName
            }
            Self::Keyword(_, _) => RulesTextTokenKind::Keyword,
            Self::CardType(_, _) => RulesTextTokenKind::CardType,
            Self::Subtype(_, _) => RulesTextTokenKind::Subtype,
            Self::Color(_, _) => RulesTextTokenKind::Color,
            Self::Zone(_) => RulesTextTokenKind::Zone,
            Self::PlayerReference(_, _) => RulesTextTokenKind::PlayerReference,
            Self::Counter(_) => RulesTextTokenKind::Counter,
            Self::Word(word) => match word.value {
                super::DisplayWordValue::Color(_) => RulesTextTokenKind::Color,
                super::DisplayWordValue::Subtype(_) => RulesTextTokenKind::Subtype,
            },
        }
    }

    fn write_plain_text(
        &self,
        catalog: &DefinitionCatalog,
        output: &mut String,
    ) -> Result<(), RulesTextErrorKind> {
        match self {
            Self::Text(value) => output.push_str(value),
            Self::ManaSymbol(symbol) => output.push_str(&mana_symbol_text(symbol)),
            Self::TapSymbol => output.push_str("{T}"),
            Self::UntapSymbol => output.push_str("{Q}"),
            Self::Number(number) => write_number(output, number),
            Self::CardName(id) | Self::LiteralCardName(id) => output.push_str(registry_value(
                catalog.registries.card_names.get(*id),
                SemanticTokenKind::CardName,
            )?),
            Self::ShortCardName(id) => {
                let name = registry_value(
                    catalog.registries.card_names.get(*id),
                    SemanticTokenKind::CardName,
                )?;
                let short = crate::short_card_name(name);
                output.push_str(short);
            }
            Self::Keyword(id, case) => write_term(
                output,
                registry_value(
                    catalog.registries.keywords.get(*id),
                    SemanticTokenKind::Keyword,
                )?,
                *case,
            ),
            Self::CardType(id, case) => write_term(
                output,
                registry_value(
                    catalog.registries.card_types.get(*id),
                    SemanticTokenKind::CardType,
                )?,
                *case,
            ),
            Self::Subtype(id, case) => write_term(
                output,
                registry_value(
                    catalog.registries.subtypes.get(*id),
                    SemanticTokenKind::Subtype,
                )?,
                *case,
            ),
            Self::Color(color, case) => write_term(output, color_name(*color), *case),
            Self::Zone(zone) => output.push_str(zone_text(*zone)),
            Self::PlayerReference(reference, case) => {
                write_term(output, player_text(*reference), *case);
            }
            Self::Counter(counter) => output.push_str(counter_text(*counter)),
            Self::Word(word) => output.push_str(&word.text),
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulesTextTokenKind {
    Text,
    ManaSymbol,
    TapSymbol,
    UntapSymbol,
    Number,
    CardName,
    Keyword,
    CardType,
    Subtype,
    Color,
    Zone,
    PlayerReference,
    Counter,
}

fn write_term(output: &mut String, value: &str, case: TermCase) {
    match case {
        TermCase::Canonical => output.push_str(value),
        TermCase::Lowercase => output.push_str(&value.to_ascii_lowercase()),
        TermCase::Capitalized => {
            let mut characters = value.chars();
            if let Some(first) = characters.next() {
                output.extend(first.to_uppercase());
                output.extend(characters);
            }
        }
    }
}

fn registry_value(
    entry: Option<&crate::model::RegistryEntry>,
    kind: SemanticTokenKind,
) -> Result<&str, RulesTextErrorKind> {
    entry
        .map(|entry| entry.external_id.as_str())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(kind))
}

pub(super) fn write_number(output: &mut String, number: &NumberToken) {
    match (&number.expression, number.style) {
        (NumberExpr::Constant(value), NumberStyle::Word) => {
            if let Some(word) = super::vocabulary::cardinal_word(*value) {
                output.push_str(word);
            } else {
                let _ = write!(output, "{value}");
            }
        }
        (NumberExpr::Constant(value), NumberStyle::SignedModifier) => {
            let _ = write!(output, "{value:+}");
        }
        (expression, NumberStyle::SignedModifier) => {
            output.push('+');
            write_number_expression(output, expression);
        }
        (expression, _) => write_number_expression(output, expression),
    }
}

fn write_number_expression(output: &mut String, expression: &NumberExpr) {
    match expression {
        NumberExpr::Extension(crate::NumberQuery::SelectedManaSymbols { color, per_symbol }) => {
            let _ = write!(
                output,
                "{per_symbol} times the number of {} mana symbols in the revealed cards' mana costs",
                super::color_name(*color)
            );
        }
        NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower) => {
            output.push_str("the sacrificed creature's power");
        }
        NumberExpr::Extension(crate::NumberQuery::GrantingObjectCounterCount(counter)) => {
            let _ = write!(
                output,
                "the number of {} counters on the granting object",
                counter.source_name()
            );
        }
        NumberExpr::Extension(crate::NumberQuery::SourceCounterCount(counter)) => {
            let _ = write!(
                output,
                "the number of {} counters on this source",
                counter.source_name()
            );
        }
        NumberExpr::Constant(value) => {
            let _ = write!(output, "{value}");
        }
        NumberExpr::Variable(
            NumberVariable::ChosenX
            | NumberVariable::TargetManaValue
            | NumberVariable::ControllerSpeed,
        ) => {
            output.push('X');
        }
        NumberExpr::Variable(NumberVariable::Star) => output.push('*'),
        NumberExpr::Extension(crate::NumberQuery::ControllerOpponentsAttackedThisCombat) => {
            output.push_str("the number of opponents you attacked this combat");
        }
        NumberExpr::Extension(crate::NumberQuery::ControllerNonhandSpellsCastThisTurn) => {
            output.push_str(
                "the number of spells you've cast this turn from anywhere other than your hand",
            );
        }
        NumberExpr::Extension(crate::NumberQuery::ControllerAttackingCreatureCount) => {
            output.push_str("the number of attacking creatures");
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledCreaturesWithCounterCount(counter)) => {
            output.push_str("the number of creatures you control with a ");
            output.push_str(counter.source_phrase());
            output.push_str(" counter on it");
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledPermanentColorCount) => {
            output.push_str("the number of colors among permanents you control");
        }
        NumberExpr::Extension(crate::NumberQuery::TimesKicked(multiplier)) => {
            let _ = write!(output, "{multiplier} for each time it was kicked");
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledColoredCreaturesCount(color)) => {
            output.push_str("the number of ");
            output.push_str(super::color_name(*color));
            output.push_str(" creatures you control");
        }
        NumberExpr::Extension(crate::NumberQuery::GraveyardCardTypeCount(kind)) => {
            output.push_str("the number of ");
            output.push_str(&kind.oracle_name().to_ascii_lowercase());
            output.push_str(" cards in your graveyard");
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledBasicLandTypeCount) => {
            output.push_str("the number of basic land types among lands you control");
        }
        NumberExpr::Extension(crate::NumberQuery::ControllerHandCardCount) => {
            output.push_str("the number of cards in your hand");
        }
        NumberExpr::Extension(crate::NumberQuery::ControllerCommanderColorCount) => {
            output.push_str("the number of colors in your commanders' color identity");
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledCreatureCount) => {
            output.push_str("the number of creatures you control");
        }
        NumberExpr::Add(left, right) => {
            write_number_expression(output, left);
            output.push_str(" + ");
            write_number_expression(output, right);
        }
        NumberExpr::Subtract(left, right) => {
            write_number_expression(output, left);
            output.push_str(" - ");
            write_number_expression(output, right);
        }
    }
}

const fn zone_text(zone: AbilityZone) -> &'static str {
    match zone {
        AbilityZone::Any => "any zone",
        AbilityZone::Library => "library",
        AbilityZone::Hand => "hand",
        AbilityZone::Battlefield => "battlefield",
        AbilityZone::Graveyard => "graveyard",
        AbilityZone::Stack => "stack",
        AbilityZone::Exile => "exile",
        AbilityZone::Command => "command zone",
        AbilityZone::Ante => "ante",
        AbilityZone::Sideboard => "sideboard",
    }
}

const fn player_text(reference: PlayerReference) -> &'static str {
    match reference {
        PlayerReference::You => "you",
        PlayerReference::YourOpponent => "your opponent",
        PlayerReference::TargetPlayer => "target player",
        PlayerReference::TargetOpponent => "target opponent",
        PlayerReference::ActivePlayer => "the active player",
        PlayerReference::DefendingPlayer => "defending player",
        PlayerReference::ThatPlayer => "that player",
        PlayerReference::ItsController => "its controller",
        PlayerReference::ItsOwner => "its owner",
    }
}

pub(super) const fn counter_text(counter: CounterKind) -> &'static str {
    counter.source_phrase()
}

pub(super) fn blocker_suffix(keyword: GrantedKeyword) -> String {
    format!(
        " can't be blocked by creatures with {}.",
        keyword.oracle_name().to_ascii_lowercase()
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticTokenKind {
    CardName,
    Keyword,
    CardType,
    Subtype,
    Expansion,
    /// A color word with no spelling in the requested form.
    Color,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesTextErrorKind {
    MissingCard,
    MissingFace,
    MissingAbility,
    MissingMechanic,
    MissingSourceText,
    MissingSemanticToken(SemanticTokenKind),
    UnsupportedMechanic,
    InvalidProgramShape(&'static str),
}

impl fmt::Display for RulesTextErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCard => formatter.write_str("card definition is missing"),
            Self::MissingFace => formatter.write_str("default face definition is missing"),
            Self::MissingAbility => formatter.write_str("ability definition is missing"),
            Self::MissingMechanic => formatter.write_str("mechanic registry entry is missing"),
            Self::MissingSourceText => formatter.write_str("exact source text is missing"),
            Self::MissingSemanticToken(kind) => {
                write!(formatter, "{kind:?} registry entry is missing")
            }
            Self::UnsupportedMechanic => formatter.write_str("mechanic has no rules-text decoder"),
            Self::InvalidProgramShape(expected) => {
                write!(formatter, "ability program does not match {expected}")
            }
        }
    }
}

impl std::error::Error for RulesTextErrorKind {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesTextCoverageError {
    pub errors: Vec<RulesTextError>,
}

impl fmt::Display for RulesTextCoverageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{} public rules-text definition(s) are not renderable",
            self.errors.len()
        )?;
        for error in &self.errors {
            write!(formatter, "; card {}", error.card.index())?;
            if let Some(ability) = error.ability {
                write!(formatter, " ability {}", ability.index())?;
            }
            if let Some(mechanic) = &error.mechanic {
                write!(formatter, " ({mechanic})")?;
            }
            write!(formatter, ": {}", error.kind)?;
        }
        Ok(())
    }
}

impl std::error::Error for RulesTextCoverageError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesTextError {
    pub card: CardDefId,
    pub ability: Option<AbilityDefId>,
    pub mechanic: Option<String>,
    pub kind: RulesTextErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesTextRenderReport {
    pub blocks: Vec<RulesTextBlock>,
    pub errors: Vec<RulesTextError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentRulesTextError {
    pub ability: Option<AbilityDefId>,
    pub kind: RulesTextErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentRulesTextReport {
    pub blocks: Vec<RulesTextBlock>,
    pub errors: Vec<CurrentRulesTextError>,
}

impl CurrentRulesTextReport {
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.errors.is_empty()
    }

    /// Joins successfully rendered current blocks with canonical line breaks.
    ///
    /// # Errors
    ///
    /// Returns an error if a typed token refers to a missing registry entry.
    pub fn plain_text(&self, catalog: &DefinitionCatalog) -> Result<String, RulesTextErrorKind> {
        self.blocks
            .iter()
            .map(|block| block.plain_text(catalog))
            .collect::<Result<Vec<_>, _>>()
            .map(|lines| lines.join("\n"))
    }
}

impl RulesTextRenderReport {
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.errors.is_empty()
    }

    /// Joins successfully rendered blocks with Oracle line boundaries.
    ///
    /// # Errors
    ///
    /// Returns an error if a typed token refers to a missing registry entry.
    pub fn plain_text(&self, catalog: &DefinitionCatalog) -> Result<String, RulesTextErrorKind> {
        self.blocks
            .iter()
            .map(|block| block.plain_text(catalog))
            .collect::<Result<Vec<_>, _>>()
            .map(|lines| lines.join("\n"))
    }
}

#[cfg(test)]
mod commander_color_count_tests {
    use super::*;

    #[test]
    fn renders_commander_color_identity_count() {
        let number = NumberToken {
            expression: NumberExpr::Extension(crate::NumberQuery::ControllerCommanderColorCount),
            style: NumberStyle::Digits,
        };
        let mut text = String::new();
        write_number(&mut text, &number);
        assert_eq!(
            text,
            "the number of colors in your commanders' color identity"
        );
    }
}

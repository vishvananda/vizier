//! The fact that the engine lacks for a filter that the shared predicate
//! does not hold.
//!
//! Work: constant.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

/// The name of the gap. A variant that another arm of the filter lowers has
/// no gap of its own, and it names the state that the arm needs.
pub(super) fn gap(filter: &ir::ObjectFilter) -> &'static str {
    use ir::ObjectFilter as F;
    match filter {
        F::ExiledWith(..) => "test of one object against an exile record",
        F::Primitive { .. } => "filter that the grammar does not type",
        F::Condition(..) => "condition about a candidate",
        F::Cast { .. } => "cast record",
        F::EnteredFrom(..) => "origin zone of a battlefield entry",
        F::TargetsAny(..) => "targets",
        F::OnStack(..) => "kind of a spell or ability on the stack as a filter",
        F::AbilityOf(..) => "source of an ability on the stack as a filter",
        F::HasActivatedAbility(..) => "activated abilities of an object",
        F::NthCast { .. } => "record of the qualities of each spell cast this turn",
        F::KickedWith(..) => "record of which kicker cost was paid",
        F::ManaSpentFrom(..) => "quality of a source of mana",
        F::ManaSpent { .. } => "record of the mana spent on an object",
        F::AlternateCostPaid(..) => "record of the alternative cost of an object",
        F::ChosenFilter => "filter that an earlier choice made",
        F::ManaCostIs(..) => "exact printed mana cost",
        F::ManaSymbolInCost(..) => "mana symbols of a printed cost",
        F::BandedWith(..) => "band membership",
        F::ProtectedBy(..) => "battle protector",
        F::NameFirstPrintedIn(..) => "first printing of a card name",
        F::InStartingDeck(..) => "starting deck of a player",
        F::CanTargetOnly(..) | F::TargetableBy(..) => "legal targets of a spell",
        F::WouldDestroy(..) => "what a spell would destroy",
        F::CouldEnchant(..) => "what an Aura could enchant",
        F::CouldBeEnchantedBy(..) => "which Auras could enchant an object",
        F::CouldProduce(..) | F::CouldProduceManaOf(..) => "mana that an object could produce",
        F::ExiledBy { .. } => "record of who exiled a card",
        F::Noted(..) | F::DraftNoted(..) => "noted draft information",
        F::ChosenBy { .. } => "choice that another player made",
        F::ChosenOn { .. } => "choice that another object keeps",
        F::InSector(..) => "space sculptor sector",
        F::NthChosen(..) => "order of a choice",
        F::CastFromAmong(..) => "set that a spell was cast from",
        F::TargetCount(..) => "number of targets of a spell",
        F::SharesColorWithMana(..) => "colors of spent mana",
        F::ManaCostPayableWith(..) => "whether mana can pay a cost",
        F::TargetedBy(..) => "what another spell targets",
        F::ColorOutsideCommanderIdentity(..) => "commander color identity",
        F::AssimilatedWith(..) => "assimilation record",
        F::CommanderOf(..) => "commander of a named player",
        F::RepresentsCharacter(..) | F::RepresentsAnimal(..) | F::RepresentsCharacterTrait(..) => {
            "what a card depicts"
        }
        F::PrintingHas(..) | F::IllustratedByChoice(..) => "facts of a printing",
        F::CastPaymentParticipant { .. } => "record of what helped to pay a cost",
        F::HasUnsharedCreatureTypeFrom { .. } => "creature type that no object of a set has",
        F::NameFromChoice(..) => "name that an earlier instruction chose",
        F::SharesPlaneAffiliationColor { .. } => "plane affiliation",
        F::HasReminderText => "reminder text",
        F::ControlledContinuouslySince { .. } => "control history of a permanent",
        F::HasDefinedCharacteristics => "characteristic-defining ability of an object",
        // The relation of `CreatedWith` also holds cards, and the engine
        // selects tokens only.
        F::CreatedWith(..) => "record of the nontokens that an object put onto the battlefield",
        F::MadeBy(..) => "record of the permanents that an ability made",
        F::WasAttachedTo(..) => "attachments that a departed object had",
        F::AttachedCount { .. } => "number of attachments",
        F::InPile(..) => "object pile",
        F::IsCard => "card or copy of a spell",
        // Two paths of single instructions read a damage receipt. The
        // predicate has no set of the recipients.
        F::DamagedBy(..) => "recipients of an earlier damage instruction",
        F::DealtExcessBy(..) => "excess damage of an earlier instruction",
        F::AttackingSame(..) => "defender that a departed attacker had",
        F::NameMatches(..) => "text match on a name",
        F::InSet(..)
        | F::Name(..)
        | F::InZone(..)
        | F::BlockedByObject(..)
        | F::AttackingDefender(..)
        | F::Chosen(..)
        | F::Any
        | F::AllOf(..)
        | F::AnyOf(..)
        | F::Not(..)
        | F::CardType(..)
        | F::Supertype(..)
        | F::Subtype(..)
        | F::Color(..)
        | F::Colorless
        | F::HasKeyword(..)
        | F::HasKeywordFamily(..)
        | F::ControlledBy(..)
        | F::OwnedBy(..)
        | F::SameObject(..)
        | F::SharesNameWith(..)
        | F::Property { .. }
        | F::Counters { .. }
        | F::Token
        | F::Tapped
        | F::Attacking
        | F::Blocking
        | F::Modified
        | F::Shares { .. }
        | F::SharesNameWithAny(..)
        | F::SharesNameWithAnother(..)
        | F::ArrivedThisTurn { .. }
        | F::SharesWithAny { .. }
        | F::SharesWithEach { .. }
        | F::State(..)
        | F::AttachedTo(..)
        | F::BlockingObject(..)
        | F::HasAttached(..)
        | F::BlockingAny(..)
        | F::BlockedByAny(..)
        | F::PairedWith(..)
        | F::AttachedToPlayer(..)
        | F::Extreme { .. }
        | F::SharesColorWith(..)
        | F::SharesColorWithAny(..)
        | F::History { .. }
        | F::SharesTypeFrom { .. }
        | F::SameCard(..)
        | F::SharesMostCommonColor(..)
        | F::MatchesAnyCreatureType { .. }
        | F::HasBasicLandType
        | F::MostCommonCreatureTypeIn(..) => "filter that its own reader did not accept",
    }
}

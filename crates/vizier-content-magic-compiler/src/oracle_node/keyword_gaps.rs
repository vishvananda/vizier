//! The engine part that each keyword action lacks, when no arm of the
//! keyword owner lowers it.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::context::NodeCapability;

pub(super) fn gap(action: &ir::KeywordAction) -> NodeCapability {
    use ir::KeywordAction as A;
    NodeCapability::Engine(match action {
        // Rule 724.2: the procedure that ends the turn, but to the next
        // phase.
        A::EndCombat => "no procedure that ends the combat phase",
        A::TapOrUntap { .. } => "no mandatory choice to tap or untap",
        // Every Attraction has a visit ability, and its lit numbers belong to
        // the printing (rule 717.1), so no Attraction deck can be built.
        A::OpenAttraction { .. } | A::VisitAttractions | A::ClaimPrize => {
            "no attraction deck without the lit numbers of each printing"
        }
        A::GetTickets { .. } => "no ticket counters or stickers",
        A::Awaken { .. } => "no awaken action outside the awaken cost",
        A::Planeswalk
        | A::ChaosEnsues
        | A::RollPlanarDie
        | A::TopOfPlanarDeckToBottom
        | A::RevealTopOfPlanarDeck
        | A::PlanarDeckChaos
        | A::PlanarDeckPlaneswalkWithoutLeaving
        | A::PlanarDeckPickPlane { .. }
        | A::PlanarDeckPlaneswalkToEach { .. }
        | A::PlanarDeckChaosEach { .. } => "no planar deck",
        A::Suspect { .. } => "no suspect action on one object",
        A::Unsuspect { .. } => "no removal of the suspected designation",
        A::Endure { .. } => "no endure amount computed on resolution",
        A::TimeTravel { .. } => "no time travel inside another program",
        A::Intensify { .. } => "no digital intensity",
        A::Forage => "no choice between the two ways to forage",
        A::Harness { .. } => "no harnessed designation",
        A::Fateseal { .. } => "no reorder of another player's library",
        A::Cipher { .. } => "no encoding outside the resolving cipher spell",
        // Rule 702.50a: the copy is of the spell, which has left the stack,
        // with its modes, targets and announced values.
        A::Epic => "no copy of a resolved spell at each upkeep",
        A::Paradigm { .. } => "no paradigm of another object than the resolving spell",
        A::CollectEvidence { .. } => "no evidence collected outside an optional payment",
        A::PhaseIn { .. } => "no action that phases a permanent in",
        A::Ungoad { .. } => "no removal of goad",
        A::UnlockDoor { .. } => "no instruction that unlocks a door",
        A::LockOrUnlockDoor { .. } => "no action that locks a door",
        A::Assimilate { .. } => "no assimilate action",
        A::ReverseTurnOrder => "no reversal of the turn order",
        A::LoseUnspentMana => "no instruction that empties a mana pool",
        A::DoubleUnspentMana => "no instruction that doubles unspent mana",
        A::DrawGame => "no action that ends the game as a draw",
        A::ShuffleGraveyard | A::ReorderGraveyard => "no reorder of a graveyard",
        A::TakeExtraTurnAfterNext => "no extra turn after the next turn",
        A::TakeExtraTurnSkippingUntap => "no extra turn without an untap step",
        A::ChooseDamageNumber => "no choice of a damage number on resolution",
        A::ChooseSector => "no sectors",
        A::ChooseProtection => "no choice of a protection quality",
        A::SetStake { .. } | A::DoubleStake => "no stake value",
        A::ChooseCopy => "no choice of a copy on resolution",
        A::ShuffleIfSearched => "no record that a library was searched",
        A::SetRepeatablePlayers => "no players who may repeat a process",
        A::SetSchemeInMotion { .. } => "no scheme deck",
        A::DiscardAnyNumberAtRandom => "no random discard of a chosen number",
        A::RemainingToBottomAtRandom => "no receipt of the cards that a look left",
        A::ActivateManaAbility { .. } => "no instruction that activates a mana ability",
        A::TurnPileFaceUp => "no face-down piles",
        A::RemoveAllDamage { .. } => "no action that removes damage",
        // The keyword owner handles these in its own arms.
        A::PlaySubgame
        | A::Ascend
        | A::RingTempts
        | A::EmpowerJace { .. }
        | A::Unattach { .. }
        | A::LoseGame
        | A::EndTheTurn
        | A::WinGame
        | A::RemoveFromCombat { .. }
        | A::RemoveFromCombatUnblocking { .. }
        | A::Airbend { .. }
        | A::Earthbend { .. }
        | A::PhaseOut { .. }
        | A::GainEnergy { .. }
        | A::Learn
        | A::Blight { .. }
        | A::Investigate { .. }
        | A::Proliferate { .. }
        | A::Populate { .. }
        | A::Explore { .. }
        | A::BecomeDay
        | A::BecomeNight
        | A::BecomeBlocked { .. }
        | A::BecomeMonarch
        | A::TakeInitiative
        | A::Fight { .. }
        | A::Transform { .. }
        | A::Convert { .. }
        | A::Amass { .. }
        | A::ManifestDread { .. }
        | A::Discover { .. }
        | A::Bolster { .. }
        | A::Venture
        | A::Incubate { .. }
        | A::Recruit
        | A::Monstrosity { .. }
        | A::Adapt { .. }
        | A::Connive { .. }
        | A::TakeExtraTurn { .. }
        | A::Prepare { .. }
        | A::Unprepare { .. }
        | A::Detain { .. }
        | A::Goad { .. }
        | A::Flip { .. }
        | A::TurnFaceUp { .. }
        | A::TurnFaceDown { .. }
        | A::RollDie { .. }
        | A::RollTwoInOrder { .. }
        | A::RollKeepHighest { .. }
        | A::RerollStoredDice
        | A::RollAndStoreD6 { .. }
        | A::ExchangeControl { .. }
        | A::Skip { .. }
        | A::AdditionalPhase { .. }
        | A::Saddle { .. } => "no lowering of this form of the action",
    })
}

//! What the engine lacks for an event of an object that has no lowering.

use oracle_ir_grammar::model::ir;

/// The gap that stops an event of two objects. The blocking pairs and the
/// transformation have observers.
pub(super) fn pair_event_gap(relation: ir::PairEvent) -> &'static str {
    match relation {
        ir::PairEvent::Blocks | ir::PairEvent::BecomesBlockedBy => "combat pair observer",
        ir::PairEvent::TransformsInto => "transformation observer",
        ir::PairEvent::Crews => "crew assignment observer",
        ir::PairEvent::Saddles => "saddle assignment observer",
        ir::PairEvent::BecomesAttachedTo | ir::PairEvent::EntersAttachedTo => "attachment observer",
        ir::PairEvent::BecomesUnattachedFrom => "unattachment observer",
        ir::PairEvent::Exploits => "exploit pair observer",
        ir::PairEvent::Enlists => "enlisted pair observer",
        ir::PairEvent::Mentors => "mentor pair observer",
        ir::PairEvent::ChampionedWith => "champion",
        ir::PairEvent::Stations => "station assignment observer",
    }
}

/// The gap that stops this object event, for the subject or observer that the
/// caller could not serve.
pub(super) fn object_event_gap(event: ir::ObjectEvent) -> &'static str {
    match event {
        ir::ObjectEvent::LeavesBattlefield
        | ir::ObjectEvent::LeavesWithoutDying
        | ir::ObjectEvent::Attacks
        | ir::ObjectEvent::AttacksAlone
        | ir::ObjectEvent::Blocks
        | ir::ObjectEvent::BecomesBlocked
        | ir::ObjectEvent::BecomesTapped
        | ir::ObjectEvent::BecomesUntapped
        | ir::ObjectEvent::TurnsFaceUp
        | ir::ObjectEvent::Transforms
        | ir::ObjectEvent::Plotted => "this object event for an observer outside the battlefield",
        ir::ObjectEvent::AttacksAndIsNotBlocked => {
            "described permanent at the unblocked attacker observer"
        }
        ir::ObjectEvent::BecomesMonstrous => "described permanent at the monstrosity observer",
        ir::ObjectEvent::Mutates => "mutate",
        ir::ObjectEvent::Specializes => "specialize",
        ir::ObjectEvent::TappedForMana => "described permanent at the mana observer",
        ir::ObjectEvent::LeavesGraveyard => "look back for one card that leaves a graveyard",
        ir::ObjectEvent::Crewed => "crewed event observer",
        ir::ObjectEvent::Explores => "explore event observer",
        ir::ObjectEvent::PhasesIn | ir::ObjectEvent::PhasesOut => {
            "phasing observer of another permanent"
        }
        ir::ObjectEvent::Connives => "connive event observer",
        ir::ObjectEvent::Fights => "fight event observer",
        ir::ObjectEvent::BecomesRenowned => "renowned event observer",
        ir::ObjectEvent::BecomesSaddled => "saddled event observer",
        ir::ObjectEvent::Evolves => "evolve event observer",
        ir::ObjectEvent::Devoured => "devour event observer",
        ir::ObjectEvent::Destroyed => "destroy event observer",
        ir::ObjectEvent::Sacrificed => "sacrifice observer for an object event",
        ir::ObjectEvent::Trains => "training event observer",
        ir::ObjectEvent::CumulativeUpkeepPaid => "cumulative upkeep payment observer",
        ir::ObjectEvent::EchoPaid => "echo payment observer",
        ir::ObjectEvent::TappedForTeamwork => "teamwork event observer",
        ir::ObjectEvent::FinalChapterResolves => "chapter resolution observer",
        ir::ObjectEvent::FinalChapterTriggers => "chapter trigger observer",
        ir::ObjectEvent::Countered => "counter spell event observer",
    }
}

/// What is missing for an event that the engine has no observer for.
pub(super) fn unobserved_event(event: &ir::EventSpec) -> &'static str {
    match event {
        ir::EventSpec::Primitive { .. } => "primitive event observer",
        ir::EventSpec::FirstForObjectEachTurn(..) => "turn history of the events of one object",
        ir::EventSpec::FirstEachGame(..) => "event count of the whole game",
        ir::EventSpec::NthCounter { .. } => {
            "counter threshold observer for this permanent or number"
        }
        ir::EventSpec::Caused { .. } => "cause of an event at observation",
        ir::EventSpec::ZoneChangeFromElsewhere { .. } => {
            "zone change observer with excluded origin zones"
        }
        ir::EventSpec::AttackUnblocked { .. } => {
            "unblocked observer that tests the defender or a group"
        }
        ir::EventSpec::AllAttack(..) => "declaration in which every matching creature attacks",
        ir::EventSpec::OntoStack(..) => "observer of everything that is put onto the stack",
        ir::EventSpec::Resolves(..) => "resolution event observer",
        ir::EventSpec::CausesTrigger { .. } => {
            "observer of the abilities that an event makes trigger"
        }
        ir::EventSpec::ExploresCard { .. } => "revealed card in the explore event",
        ir::EventSpec::TappedForManaOf { .. } => "mana kind in the mana event",
        ir::EventSpec::ManaAdded { .. } => "mana addition event observer",
        ir::EventSpec::TargetsChosen { .. } => "target choice event observer",
        ir::EventSpec::ControlChanges { .. } => "former controller at the control observer",
        ir::EventSpec::CountersOnPlayer { .. } => "player counter event observer",
        ir::EventSpec::AttacksWith { .. } => "declaration that relates one attacker to the others",
        ir::EventSpec::AttacksAsGroup { .. } => "group test of the declared attackers",
        ir::EventSpec::SpellTargeting { .. } => "announced targets of a spell at the cast observer",
        ir::EventSpec::SpellOrActivation { .. } => "one observer of casts and activations",
        ir::EventSpec::PaysToActivate { .. } => "activation payment at observation",
        ir::EventSpec::WhileActivating { .. } => "event during an activation",
        ir::EventSpec::StateWithPlayer { .. } => "state trigger that captures a player",
        ir::EventSpec::WithOtherObject { .. } => "second object captured at observation",
        ir::EventSpec::OptionalCostUnpaid { .. } => "closed payment opportunity event",
        // Another owner lowers or refuses each of these.
        ir::EventSpec::Activated { .. }
        | ir::EventSpec::Discard { .. }
        | ir::EventSpec::ZoneChange { .. }
        | ir::EventSpec::Object { .. }
        | ir::EventSpec::Spell { .. }
        | ir::EventSpec::Turn { .. }
        | ir::EventSpec::Damage(..)
        | ir::EventSpec::State { .. }
        | ir::EventSpec::AnyOf(..)
        | ir::EventSpec::Filtered { .. }
        | ir::EventSpec::SagaChapter(..)
        | ir::EventSpec::FirstEachTurn(..)
        | ir::EventSpec::Player { .. }
        | ir::EventSpec::NthEachTurn { .. }
        | ir::EventSpec::Pair { .. }
        | ir::EventSpec::BecomesTarget { .. }
        | ir::EventSpec::Attack { .. }
        | ir::EventSpec::Batch { .. }
        | ir::EventSpec::Counters { .. }
        | ir::EventSpec::ClassLevel { .. }
        | ir::EventSpec::ObjectBecomes(..) => "event without an observer",
    }
}

/// What is missing for a player act that has no observer, or not for this form.
pub(super) fn unobserved_act(event: ir::PlayerEvent) -> &'static str {
    match event {
        ir::PlayerEvent::MillsCard | ir::PlayerEvent::Mills => "mill event observer",
        ir::PlayerEvent::BecomesMonarch => "monarch event observer",
        ir::PlayerEvent::BecomesTarget => "player targeting event observer",
        ir::PlayerEvent::Conjures | ir::PlayerEvent::ConjuresOther => "conjure mechanic",
        ir::PlayerEvent::Bends => "bending mechanic",
        ir::PlayerEvent::PutsSticker
        | ir::PlayerEvent::PutsNameSticker
        | ir::PlayerEvent::PutsAbilitySticker
        | ir::PlayerEvent::PutsArtSticker
        | ir::PlayerEvent::PlacesSticker
        | ir::PlayerEvent::OpensAttraction
        | ir::PlayerEvent::ClaimsPrize
        | ir::PlayerEvent::VisitsAttraction
        | ir::PlayerEvent::RollsToVisit => "sticker and attraction mechanics",
        ir::PlayerEvent::RollsNatural20 | ir::PlayerEvent::RollsHighestNatural => {
            "die roll event observer"
        }
        ir::PlayerEvent::RollsPlanarDie
        | ir::PlayerEvent::RollsPlanarBlank
        | ir::PlayerEvent::ChaosEnsues
        | ir::PlayerEvent::Planeswalks
        | ir::PlayerEvent::PlaneswalksAway
        | ir::PlayerEvent::EncountersPhenomenon => "no planar deck",
        ir::PlayerEvent::SetsSchemeInMotion => "no scheme deck",
        ir::PlayerEvent::WinsCoinFlip
        | ir::PlayerEvent::LosesCoinFlip
        | ir::PlayerEvent::FlipsCoins => "coin flip event observer",
        ir::PlayerEvent::Expends => "spending threshold observer",
        ir::PlayerEvent::PlaysLand
        | ir::PlayerEvent::PlaysCard
        | ir::PlayerEvent::PlaysCardFromExile
        | ir::PlayerEvent::PlaysLandFromExile
        | ir::PlayerEvent::PlaysLandNotFromHand => "origin of a played card at its observer",
        ir::PlayerEvent::EntersUnderControl
        | ir::PlayerEvent::EntersUnplayed
        | ir::PlayerEvent::PutsOntoBattlefield => {
            "observer of entries for the player who controls them"
        }
        ir::PlayerEvent::GainsLife
        | ir::PlayerEvent::LosesLife
        | ir::PlayerEvent::RollsDice
        | ir::PlayerEvent::RollsADie
        | ir::PlayerEvent::Draws
        | ir::PlayerEvent::DrawsCard
        | ir::PlayerEvent::DrawsRevealedCard
        | ir::PlayerEvent::RevealsFirstCardDrawn
        | ir::PlayerEvent::Scries
        | ir::PlayerEvent::Surveils
        | ir::PlayerEvent::Proliferates
        | ir::PlayerEvent::CommitsCrime
        | ir::PlayerEvent::CompletesDungeon
        | ir::PlayerEvent::GetsEnergy
        | ir::PlayerEvent::CreatesToken
        | ir::PlayerEvent::Shuffles
        | ir::PlayerEvent::Exerts
        | ir::PlayerEvent::TapsForMana
        | ir::PlayerEvent::TapsPermanent
        | ir::PlayerEvent::Attacks
        | ir::PlayerEvent::Sacrifices
        | ir::PlayerEvent::DayNightChanges => {
            "this player relation or object at the observer of the act"
        }
        ir::PlayerEvent::Investigates
        | ir::PlayerEvent::SearchesLibrary
        | ir::PlayerEvent::LosesGame
        | ir::PlayerEvent::UnlocksDoor
        | ir::PlayerEvent::FullyUnlocksRoom
        | ir::PlayerEvent::FinishVoting
        | ir::PlayerEvent::GameBegins
        | ir::PlayerEvent::LosesControl
        | ir::PlayerEvent::RingTempts
        | ir::PlayerEvent::Seeks
        | ir::PlayerEvent::Discovers
        | ir::PlayerEvent::Clashes
        | ir::PlayerEvent::WinsClash
        | ir::PlayerEvent::CollectsEvidence
        | ir::PlayerEvent::ChoosesRingBearer
        | ir::PlayerEvent::SolvesCase
        | ir::PlayerEvent::SelectsTargetsAtRandom
        | ir::PlayerEvent::SelectsModeAtRandom
        | ir::PlayerEvent::Forages
        | ir::PlayerEvent::Foretells
        | ir::PlayerEvent::PaysLife
        | ir::PlayerEvent::GivesGift
        | ir::PlayerEvent::TurnsFaceUp
        | ir::PlayerEvent::SacrificesForEmerge
        | ir::PlayerEvent::PaysCumulativeUpkeep
        | ir::PlayerEvent::DeclinesCumulativeUpkeep
        | ir::PlayerEvent::ManifestsDread
        | ir::PlayerEvent::FacesDilemma
        | ir::PlayerEvent::DiscardsAtRandom
        | ir::PlayerEvent::BottomsWhileScrying
        | ir::PlayerEvent::UntapsDuringUntapStep
        | ir::PlayerEvent::Guesses
        | ir::PlayerEvent::GroupsIntoPiles
        | ir::PlayerEvent::UntapsPermanent => "observer of this player act",
    }
}

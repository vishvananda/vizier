//! The acts that a continuous prohibition can forbid (rule 101.2).

#![forbid(clippy::wildcard_enum_match_arm)]

use crate::CounterKind;

/// The players that a static rule about players names, relative to the object
/// whose ability states it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProhibitedPlayers {
    EachPlayer,
    Controller,
    Opponents,
    EnchantedPlayer,
    /// The player that the object attacks (rule 508.5). No player while it
    /// does not attack.
    DefendingPlayer,
    /// Each player during the turn of another player.
    NotActive,
}

/// What a prohibition forbids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProhibitedAct {
    /// A block of the object that receives the contribution by a blocker
    /// that satisfies the predicate (rule 509.1b).
    BlockAffected,
    /// Casting a spell that satisfies the predicate (rule 601.3).
    CastSpell(ProhibitedPlayers),
    /// Gaining life (rule 119.7).
    GainLife(ProhibitedPlayers),
    /// Losing life, also as a cost (rules 119.8 and 118.3).
    LoseLife(ProhibitedPlayers),
    /// Gaining or losing life, so the total cannot change (rules 119.7 and
    /// 119.8).
    ChangeLife(ProhibitedPlayers),
    /// Losing the game, other than by concession (rules 104.3a and 810.8a).
    LoseGame(ProhibitedPlayers),
    /// Winning the game by an effect that states it (rules 104.2a and 810.8a).
    WinGame(ProhibitedPlayers),
    /// A block of any attacker by a creature that satisfies the predicate
    /// (rule 509.1b). A player that the predicate names is a captured input.
    Block,
    /// Casting a spell that satisfies the predicate at any time the player
    /// could not cast a sorcery (rules 117.1a, 307.1 and 307.5).
    CastSpellOutsideSorceryTiming(ProhibitedPlayers),
    /// Casting a spell that satisfies the predicate during a turn of another
    /// player (rule 101.2).
    CastSpellOutsideOwnTurn(ProhibitedPlayers),
    /// Beginning to activate an ability of this class (rules 101.2 and
    /// 602.5). Without players, the ability is one of the object that
    /// receives the rule. With them, it is an ability that one of them
    /// activates, and a predicate reads its source on the battlefield.
    Activate(ActivationClass, Option<ProhibitedPlayers>),
    /// Playing a land (rules 101.2 and 305.2).
    PlayLand(ProhibitedPlayers),
    /// Searching a library (rule 101.2). The rest of an effect that states
    /// a search still happens (rule 101.3).
    SearchLibraries(ProhibitedPlayers),
    /// Tapping the object that receives the rule to crew a Vehicle (rule
    /// 702.122a).
    Crew,
    /// A block by the object that receives the contribution of an attacker
    /// that satisfies the predicate (rule 509.1b).
    BlockByAffected,
    /// "If it attacks, creatures that match the predicate attack if able":
    /// a requirement on the other creatures of the declaration, which holds
    /// while the object that receives the rule is declared (rule 508.1d).
    DragsAttackers,
    /// The affected permanent can't attack unless a creature that the
    /// predicate describes also attacks (rule 508.1c).
    AttackNeedsCompanion,
    /// The affected permanent can't block unless a creature that the
    /// predicate describes also blocks (rule 509.1b).
    BlockNeedsCompanion,
    /// The untapping, during its controller's untap step, of a permanent
    /// that satisfies the predicate; without one, of every permanent (rule
    /// 502.3).
    UntapStep,
    /// The untapped entry of a permanent that satisfies the predicate (rule
    /// 614.1d); without one, of every permanent.
    EntersUntapped,
    /// [`Self::EntersUntapped`] for a permanent that enters under the
    /// control of an opponent.
    EntersUntappedUnderOpponent,
    /// [`Self::EntersUntapped`] for a permanent that enters under the control
    /// of the controller of the rule's source.
    EntersUntappedUnderController,
    /// The tapped entry of a permanent that satisfies the predicate (rule
    /// 614.1d); without one, of every permanent.
    EntersTapped,
    /// [`Self::EntersTapped`] for a permanent that enters under the control
    /// of an opponent.
    EntersTappedUnderOpponent,
    /// [`Self::EntersTapped`] for a permanent that enters under the control of
    /// the controller of the rule's source.
    EntersTappedUnderController,
    /// "If it would enter and it wasn't cast, exile it instead" (rules 614.1a
    /// and 614.12). The rule names the permanent as it would exist.
    EntersUncastExiled,
    /// No prohibition: a card in a graveyard that a spell of the name in the
    /// predicate counts as a card of that name. It is held here because it
    /// names one predicate of the card, as a rule of an entry does.
    CountsAsNamed,
    /// Countering a spell of these players that satisfies the predicate
    /// (rule 701.6a); without one, every spell of theirs.
    CounterSpell(ProhibitedPlayers),
    /// No prohibition: a limit on activation that these players can go
    /// beyond, for abilities of the permanents that they control and that
    /// the predicate describes. It is held here because it names an act, its
    /// players and its sources as [`Self::Activate`] does.
    LiftActivationLimit(ActivationAllowance, ProhibitedPlayers),
    /// Casting a spell that satisfies the predicate after casting one that
    /// does in the same turn; without one, casting a second spell (rule
    /// 101.2).
    CastAnotherSpell(ProhibitedPlayers),
    /// A rule that a resolving spell or ability states for each permanent
    /// that satisfies the predicate while the rule lasts. The rule changes no
    /// characteristic, so a permanent that starts to match later is also
    /// bound (rule 611.2c).
    Live(LiveRule, LiveWindow),
    /// A cost that a resolved spell or ability states for each permanent
    /// that satisfies the predicate, as it is declared in this way (rules
    /// 508.1h and 509.1d). The second capture is the amount for one creature
    /// in its [`CombatCostUnit`], which the effect fixed as it began (rule
    /// 608.2h).
    Tax(CombatTax, CombatCostUnit),
    /// Counting the object that receives the rule for the legend rule (rule
    /// 704.5j).
    LegendRule,
    /// Removing the damage from the object that receives the rule in a
    /// cleanup step (rule 514.2).
    DamageRemoval,
    /// The hexproof of the object that receives the rule does not stop the
    /// spells and abilities of the controller of the rule's source: "can be
    /// the targets of ... as though they didn't have hexproof" (rule 702.11).
    IgnoredHexproof,
    /// This evasion ability of the object that receives the rule limiting its
    /// blockers: it can be blocked as though it lacked the ability (rules
    /// 509.1b and 609.4).
    EvasionOfRecipient(BlockEvasion),
    /// This evasion ability of an attacker limiting the object that receives
    /// the rule: that creature can block as though the attacker lacked it.
    EvasionAgainstRecipient(BlockEvasion),
    /// The object that receives the rule untaps in the untap step of each
    /// player other than its controller too (rule 502.3).
    UntapInOtherSteps,
    /// A requirement, not a prohibition: the object that receives the rule
    /// must be blocked by creatures that satisfy the predicate, by each one
    /// able to when `each`, and else by one of them if able (rule 509.1c).
    RequireBlockBy { each: bool },
    /// A combat rule about what a player controls or is, read as attackers or
    /// blockers are declared (rules 508.1c and 509.1b).
    ByPlayer(PlayerCombatRule),
    /// The object that receives the rule can't be the target of these spells
    /// or abilities whose source satisfies the predicate (rules 115.4 and
    /// 702.11b); without a predicate, of any source.
    BeTargeted(TargetedBy),
    /// The object that receives the rule can't change in this way (rule
    /// 101.2).
    Change(ObjectChange),
    /// No prohibition: the attacker that receives the rule must be blocked by
    /// two or more creatures if able (rule 509.1c).
    RequireTwoBlockers,
    /// No more creatures than the cap can attack each combat (rules 508.1c
    /// and 508.1d). The permanent that receives the rule is the cap's source.
    AttackedAtMost(AttackCap),
    /// No more creatures than the limit can attack, or block, in each combat
    /// (rules 508.1c, 508.1d, 509.1b and 509.1c).
    DeclaredAtMost(DeclarationCap),
    /// No prohibition: a permission to exert the object that receives it as
    /// it attacks (rule 701.43a). An ability that triggers on the exert is
    /// not needed.
    MayExert,
    /// A requirement, not a prohibition: each opponent of the controller of
    /// the permanent that receives the rule attacks with at least one
    /// creature each combat if able (rule 508.1d). With `of_controller`, that
    /// creature attacks the controller or one of their planeswalkers.
    DemandsAttack { of_controller: bool },
    /// No prohibition: the object that receives the rule pays this tap cost
    /// with its toughness rather than its power (rules 702.122a and
    /// 702.171a). It is held here because it names an act of one object.
    PaysWithToughness(ToughnessPayment),
    /// Spending mana as though it were mana of any color or type to pay what
    /// satisfies the predicate (rule 609.4b).
    SpendAsAny(SpendScope, ProhibitedPlayers),
    /// No prohibition: a replacement of a counted event, whose inputs state a
    /// [`crate::CountRule`] and whose predicate describes what it changes
    /// (rules 614.1a and 616.1). It is held here because it carries an object
    /// predicate with its operands.
    ReplaceCount,
    /// Cards in graveyards can't be the targets of spells or abilities.
    TargetedInGraveyards,
    /// The objects that receive a timed rule can't be the targets of spells
    /// that have one of these colors (rules 115.4 and 608.2b). With
    /// `opponents`, only of those that an opponent of the rule's controller
    /// controls. The bits of `colors` are those of a color set.
    KeptFromColoredSpells { colors: u8, opponents: bool },
    /// Damage can't be prevented (rule 615.12): all damage, or with
    /// `of_recipient` the damage that the object which receives the rule
    /// deals. With `combat_only`, only combat damage.
    DamageUnpreventable {
        combat_only: bool,
        of_recipient: bool,
    },
    /// Counters of this kind, or of any kind, can't be put on the object
    /// that receives the contribution (rule 122.1).
    ReceiveCounters(Option<CounterKind>),
    /// Counters of this kind can't be removed from the object.
    KeepsCounters(CounterKind),
    /// The players of the set can't get counters.
    GetCounters(ProhibitedPlayers),
    /// The players of the set can't get poison counters.
    GetPoisonCounters(ProhibitedPlayers),
    /// The players of the set can't draw cards (rule 101.2, 614.17c).
    Draw(ProhibitedPlayers),
    /// Sacrificing a permanent because of a spell or ability that an
    /// opponent of the player controls (rule 101.2).
    MadeToSacrifice(ProhibitedPlayers),
    /// [`Self::MadeToSacrifice`] for discarding a card.
    MadeToDiscard(ProhibitedPlayers),
    /// Paying life to cast a spell (rules 101.2 and 119.4).
    PayLifeForSpell(ProhibitedPlayers),
    /// Paying life to activate an ability, also a mana ability.
    PayLifeForAbility(ProhibitedPlayers),
    /// Paying life to activate an ability that is not a mana ability.
    PayLifeForNonManaAbility(ProhibitedPlayers),
    /// Sacrificing a permanent that satisfies the predicate to cast a spell
    /// (rules 101.2 and 701.21a).
    SacrificeForSpell(ProhibitedPlayers),
    /// [`Self::SacrificeForSpell`] to activate an ability.
    SacrificeForAbility(ProhibitedPlayers),
    /// The object can't have or gain the keyword that the runtime tag of the
    /// content crate names (rule 613.1f).
    HaveKeyword(u8),
    /// The described cards in these zones can't enter the battlefield. The
    /// bits are `FROM_GRAVEYARD` and its companions (rule 101.2).
    EnterBattlefieldFrom(u8),
    /// The object can be attached only to a permanent matching the predicate
    /// (rules 301.5 and 704.5n).
    AttachOnlyTo,
}

/// The payments that a permission to spend mana as any kind covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpendScope {
    /// Activation costs, described by their sources, in the place of the
    /// costs of described spells.
    pub abilities: bool,
    /// Mana of any type in the place of mana of any color.
    pub types: bool,
}

/// The first act tag of the permissions to spend mana as any kind.
const SPEND_TAGS: u8 = 28;

impl SpendScope {
    const fn tag(self) -> u8 {
        SPEND_TAGS
            + match (self.abilities, self.types) {
                (false, false) => 0,
                (false, true) => 1,
                (true, false) => 2,
                (true, true) => 3,
            }
    }

    /// Refuses every unknown tag.
    const fn from_tag(tag: u8) -> Option<Self> {
        let (abilities, types) = match tag {
            28 => (false, false),
            29 => (false, true),
            30 => (true, false),
            31 => (true, true),
            _ => return None,
        };
        Some(Self { abilities, types })
    }
}

/// A limit on the attackers of one defender.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AttackCap {
    /// One to [`MAXIMUM_ATTACK_CAP`].
    pub limit: u8,
    /// The limit is of the permanent itself and not of its controller.
    pub itself: bool,
}

/// The largest limit that a printed cap states here.
pub const MAXIMUM_ATTACK_CAP: u8 = 4;

/// The second tags of the caps follow this tag, under the act tag 46: first
/// those of the controller and then those of the permanent.
const CAP_TAGS: u8 = 60;

impl AttackCap {
    #[must_use]
    pub const fn tag(self) -> u8 {
        CAP_TAGS + self.limit + if self.itself { MAXIMUM_ATTACK_CAP } else { 0 }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        if tag <= CAP_TAGS || tag > CAP_TAGS + 2 * MAXIMUM_ATTACK_CAP {
            return None;
        }
        let itself = tag > CAP_TAGS + MAXIMUM_ATTACK_CAP;
        Some(Self {
            limit: tag - CAP_TAGS - if itself { MAXIMUM_ATTACK_CAP } else { 0 },
            itself,
        })
    }
}

/// A limit on the creatures of one declaration, over all players.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DeclarationCap {
    /// One to [`MAXIMUM_ATTACK_CAP`].
    pub limit: u8,
    /// The limit is of blockers and not of attackers.
    pub blocking: bool,
}

/// The second tags of the declaration limits follow this tag, under the act
/// tag 46: first those of attackers and then those of blockers.
const DECLARATION_TAGS: u8 = CAP_TAGS + 2 * MAXIMUM_ATTACK_CAP;

impl DeclarationCap {
    #[must_use]
    pub const fn tag(self) -> u8 {
        DECLARATION_TAGS + self.limit + if self.blocking { MAXIMUM_ATTACK_CAP } else { 0 }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        if tag <= DECLARATION_TAGS || tag > DECLARATION_TAGS + 2 * MAXIMUM_ATTACK_CAP {
            return None;
        }
        let blocking = tag > DECLARATION_TAGS + MAXIMUM_ATTACK_CAP;
        Some(Self {
            limit: tag - DECLARATION_TAGS - if blocking { MAXIMUM_ATTACK_CAP } else { 0 },
            blocking,
        })
    }
}

/// A cost that taps creatures with a least total power.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ToughnessPayment {
    Crew,
    Saddle,
}

impl ToughnessPayment {
    /// The second tag under the act tag 46.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Crew => 50,
            Self::Saddle => 51,
        }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            50 => Some(Self::Crew),
            51 => Some(Self::Saddle),
            _ => None,
        }
    }
}

/// A change of one permanent that a rule keeps from happening.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectChange {
    /// Rule 701.27.
    Transform,
    /// Rule 708.7.
    TurnFaceUp,
    /// Rule 701.21a.
    Sacrifice,
    /// Rule 701.26b.
    BecomeUntapped,
    /// Rule 701.60.
    BecomeSuspected,
    /// Rule 301.5: no Equipment can be attached to it.
    BecomeEquipped,
    /// "This spell can't be copied" (rule 101.2). A spell has the rule while
    /// it is on the stack, and an effect that would copy it makes no copy.
    BeCopied,
}

impl ObjectChange {
    /// The act tag and the second tag.
    #[must_use]
    pub const fn tags(self) -> (u8, u8) {
        match self {
            Self::Transform => (46, 40),
            Self::TurnFaceUp => (46, 41),
            Self::Sacrifice => (CHANGE_TAG, 1),
            Self::BecomeUntapped => (CHANGE_TAG, 2),
            Self::BecomeSuspected => (CHANGE_TAG, 3),
            Self::BecomeEquipped => (CHANGE_TAG, 4),
            Self::BeCopied => (CHANGE_TAG, 5),
        }
    }

    /// Refuses every unknown pair of tags.
    #[must_use]
    pub const fn from_tags(act: u8, tag: u8) -> Option<Self> {
        match (act, tag) {
            (46, 40) => Some(Self::Transform),
            (46, 41) => Some(Self::TurnFaceUp),
            (CHANGE_TAG, 1) => Some(Self::Sacrifice),
            (CHANGE_TAG, 2) => Some(Self::BecomeUntapped),
            (CHANGE_TAG, 3) => Some(Self::BecomeSuspected),
            (CHANGE_TAG, 4) => Some(Self::BecomeEquipped),
            (CHANGE_TAG, 5) => Some(Self::BeCopied),
            _ => None,
        }
    }
}

/// The act tag of the changes that have no second tag under the act tag 46.
const CHANGE_TAG: u8 = 53;

/// The stack objects that a targeting rule keeps from its object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TargetedBy {
    pub spells: bool,
    pub abilities: bool,
    /// Only those that an opponent of the rule's controller controls.
    pub opponents: bool,
}

/// The first second-tag of the targeting rules, under the act tag 46.
const TARGETED_TAGS: u8 = 32;

impl TargetedBy {
    #[must_use]
    pub const fn tag(self) -> u8 {
        let origin = if !self.abilities {
            0
        } else if !self.spells {
            1
        } else {
            2
        };
        TARGETED_TAGS + origin * 2 + if self.opponents { 1 } else { 0 }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        if tag < TARGETED_TAGS || tag >= TARGETED_TAGS + 6 {
            return None;
        }
        let origin = (tag - TARGETED_TAGS) / 2;
        Some(Self {
            spells: origin != 1,
            abilities: origin != 0,
            opponents: (tag - TARGETED_TAGS) % 2 == 1,
        })
    }
}

/// Which declaration a rule about a player forbids, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PlayerCombatRule {
    /// The object that receives the rule can't attack a defending player who
    /// controls a described permanent, or that player's planeswalkers.
    AttackIfControls,
    /// It can't attack one who controls none.
    AttackUnlessControls,
    /// It can't attack unless the controller of the rule's source controls
    /// more described permanents than the defending player.
    AttackUnlessMore,
    /// It can't block unless that player controls more described permanents
    /// than the attacking player.
    BlockUnlessMore,
    /// It can't be blocked while the defending player controls a described
    /// permanent.
    BlockedIfControls,
    /// It can't be blocked while the defending player controls none.
    BlockedUnlessControls,
    /// It can't attack a player who is not the monarch.
    AttackUnlessMonarch,
    /// It can't attack a player who has no poison counter.
    AttackUnlessPoisoned,
    /// It can't attack a player whose graveyard holds fewer cards than the
    /// input of the rule states.
    AttackUnlessGraveyard,
}

impl PlayerCombatRule {
    /// Whether the rule describes permanents.
    #[must_use]
    pub const fn reads_permanents(self) -> bool {
        match self {
            Self::AttackIfControls
            | Self::AttackUnlessControls
            | Self::AttackUnlessMore
            | Self::BlockUnlessMore
            | Self::BlockedIfControls
            | Self::BlockedUnlessControls => true,
            Self::AttackUnlessMonarch
            | Self::AttackUnlessPoisoned
            | Self::AttackUnlessGraveyard => false,
        }
    }

    /// Whether the rule names a count of cards.
    #[must_use]
    pub const fn reads_number(self) -> bool {
        matches!(self, Self::AttackUnlessGraveyard)
    }

    /// The second tag of the act, after those of the described requirements.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::AttackIfControls => 3,
            Self::AttackUnlessControls => 4,
            Self::AttackUnlessMore => 5,
            Self::BlockUnlessMore => 6,
            Self::BlockedIfControls => 7,
            Self::BlockedUnlessControls => 8,
            Self::AttackUnlessMonarch => 9,
            Self::AttackUnlessPoisoned => 10,
            Self::AttackUnlessGraveyard => 11,
        }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            3 => Some(Self::AttackIfControls),
            4 => Some(Self::AttackUnlessControls),
            5 => Some(Self::AttackUnlessMore),
            6 => Some(Self::BlockUnlessMore),
            7 => Some(Self::BlockedIfControls),
            8 => Some(Self::BlockedUnlessControls),
            9 => Some(Self::AttackUnlessMonarch),
            10 => Some(Self::AttackUnlessPoisoned),
            11 => Some(Self::AttackUnlessGraveyard),
            _ => None,
        }
    }
}

/// An evasion ability that a permission can set aside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockEvasion {
    Flying,
    Shadow,
    /// Each landwalk ability (rule 702.14).
    Landwalk,
    Plainswalk,
    Islandwalk,
    Swampwalk,
    Mountainwalk,
    Forestwalk,
}

impl BlockEvasion {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Flying => 1,
            Self::Shadow => 2,
            Self::Landwalk => 3,
            Self::Plainswalk => 4,
            Self::Islandwalk => 5,
            Self::Swampwalk => 6,
            Self::Mountainwalk => 7,
            Self::Forestwalk => 8,
        }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Flying),
            2 => Some(Self::Shadow),
            3 => Some(Self::Landwalk),
            4 => Some(Self::Plainswalk),
            5 => Some(Self::Islandwalk),
            6 => Some(Self::Swampwalk),
            7 => Some(Self::Mountainwalk),
            8 => Some(Self::Forestwalk),
            _ => None,
        }
    }
}

/// A limit on activation that a rule lifts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationAllowance {
    /// A creature pays a tap or untap symbol as though it had haste (rule
    /// 302.6).
    AsThoughHaste,
    /// Loyalty abilities at any time the player could cast an instant (rule
    /// 606.3).
    InstantLoyalty,
    /// Equip abilities at any time the player could cast an instant (rule
    /// 702.6a).
    InstantEquip,
    /// Loyalty abilities of one permanent twice in a turn (rule 606.3).
    TwiceLoyalty,
    /// Each power-up ability of a permanent one more time. Each rule adds one.
    PowerUpAgain,
}

/// The first act tag of the lifted activation limits.
const ALLOWANCE_TAGS: u8 = 23;
/// The act tag of the added use of a power-up ability.
const POWER_UP_TAG: u8 = 145;

impl ActivationAllowance {
    const fn tag(self) -> u8 {
        match self {
            Self::AsThoughHaste => ALLOWANCE_TAGS,
            Self::InstantLoyalty => ALLOWANCE_TAGS + 1,
            Self::InstantEquip => ALLOWANCE_TAGS + 2,
            Self::TwiceLoyalty => ALLOWANCE_TAGS + 3,
            Self::PowerUpAgain => POWER_UP_TAG,
        }
    }

    /// Refuses every unknown tag.
    const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            23 => Some(Self::AsThoughHaste),
            24 => Some(Self::InstantLoyalty),
            25 => Some(Self::InstantEquip),
            26 => Some(Self::TwiceLoyalty),
            POWER_UP_TAG => Some(Self::PowerUpAgain),
            _ => None,
        }
    }
}

/// What a timed rule over a live set of permanents says about each of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveRule {
    /// It can't attack (rule 508.1c).
    CantAttack,
    /// It attacks if able (rule 508.1d).
    AttacksIfAble,
    /// It attacks the controller of the effect if able (rule 508.1d).
    AttacksControllerIfAble,
    /// It attacks a player other than the controller of the effect if able
    /// (rule 508.1d).
    AttacksOtherThanControllerIfAble,
    /// It blocks if able (rule 509.1c).
    BlocksIfAble,
    /// It does not untap during the untap step (rule 502.3).
    DoesNotUntap,
    /// It assigns combat damage equal to its toughness (rule 510.1a).
    AssignsDamageByToughness,
    /// It can't be blocked (rule 509.1b).
    CantBeBlocked,
    /// It can attack although it has defender (rule 702.3b).
    IgnoresDefender,
    /// It must be blocked if able (rule 509.1c).
    MustBeBlocked,
    /// Each creature able to block it does so (rule 509.1c).
    MustBeBlockedByAllAble,
    /// It blocks the attacker that the effect captured, its second capture,
    /// if able (rule 509.1c).
    BlocksCapturedIfAble,
    /// It can't be blocked by the creatures that the next statement of its
    /// contribution describes (rule 509.1b).
    CantBeBlockedByDescribed,
    /// It can't attack the controller of the effect (rule 508.1c).
    CantAttackController,
    /// It can't attack the controller of the effect or a planeswalker that
    /// player controls (rule 508.1c).
    CantAttackControllerOrPlaneswalkers,
    /// It can't attack the controller of the effect or a permanent that
    /// player controls: a planeswalker or a battle (rule 508.1c).
    CantAttackControllerOrPermanents,
    /// It attacks the player that the effect captured, its second capture,
    /// if able (rule 508.1d).
    AttacksCapturedPlayerIfAble,
    /// The player that the effect captured, its second capture, can target
    /// it as though it didn't have shroud (rule 702.18).
    ShroudIgnoredByCapturedPlayer,
    /// It assigns its combat damage as though it weren't blocked (rule
    /// 510.1c). The player does not choose.
    AssignsDamageAsUnblocked,
    /// The opponents of the controller of the effect can't target it with
    /// spells or abilities (rule 115.4).
    CantBeTargetedByOpponents,
    /// It can't attack the player that the effect captured, its second
    /// capture (rule 508.1c). That player's planeswalkers and battles stay
    /// open to it.
    CantAttackCapturedPlayer,
    /// The player that the effect captured, its second capture, can't
    /// sacrifice it (rule 101.2). Another player who controls it can.
    CantBeSacrificedByCapturedPlayer,
    /// It can't attack a permanent that the next statement of its
    /// contribution describes, such as a planeswalker of one subtype that
    /// the controller of the effect controls (rule 508.1c). Players stay
    /// open to it.
    CantAttackDescribed,
}

/// When within the duration of its effect a live rule applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveWindow {
    /// Always.
    Lasting,
    /// During the next untap step of the controller of the effect, which
    /// ends the rule.
    ControllerUntapStep,
    /// During the next untap step of the named player, the second capture of
    /// the effect, which ends the rule.
    NamedPlayerUntapStep,
    /// During the next combat phase of the named player, the second capture
    /// of the effect, which ends the rule.
    NamedPlayerCombat,
}

/// What a cost of a declaration is paid in (rules 508.1h and 509.1d).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatCostUnit {
    GenericMana,
    Life,
}

/// What one declaration of attackers or blockers costs: each part of the
/// cost list by what it is paid in. All parts are paid together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CombatCharge {
    pub generic: u32,
    pub life: u32,
}

impl CombatCharge {
    #[must_use]
    pub const fn of(unit: CombatCostUnit, amount: u32) -> Self {
        match unit {
            CombatCostUnit::GenericMana => Self {
                generic: amount,
                life: 0,
            },
            CombatCostUnit::Life => Self {
                generic: 0,
                life: amount,
            },
        }
    }

    /// The two costs together. A part beyond the domain stays at its limit,
    /// which nobody can pay.
    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        Self {
            generic: self.generic.saturating_add(other.generic),
            life: self.life.saturating_add(other.life),
        }
    }

    /// Whether there is nothing to pay.
    #[must_use]
    pub const fn is_nothing(self) -> bool {
        self.generic == 0 && self.life == 0
    }
}

/// The second tag of a tax holds its declaration and, above it, its unit.
const TAX_UNITS: u8 = 16;

impl CombatCostUnit {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::GenericMana => 0,
            Self::Life => 1,
        }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::GenericMana),
            1 => Some(Self::Life),
            _ => None,
        }
    }
}

/// The declaration that a combat tax is a cost of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatTax {
    /// Attacking anything.
    Attack,
    /// Attacking the controller of the effect.
    AttackController,
    /// Attacking the controller of the effect or a planeswalker that player
    /// controls.
    AttackControllerOrPlaneswalkers,
    /// Blocking.
    Block,
}

impl CombatTax {
    const fn tag(self) -> u8 {
        match self {
            Self::Attack => 1,
            Self::AttackController => 2,
            Self::AttackControllerOrPlaneswalkers => 3,
            Self::Block => 4,
        }
    }

    /// Refuses every unknown tag.
    const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Attack),
            2 => Some(Self::AttackController),
            3 => Some(Self::AttackControllerOrPlaneswalkers),
            4 => Some(Self::Block),
            _ => None,
        }
    }
}

/// The act tag of the combat taxes.
const TAX_TAG: u8 = 98;

/// The act tag of the live rules, below the activation prohibitions.
const LIVE_TAG: u8 = 15;
const COLORED_SPELLS_TAG: u8 = 220;
/// The number of color sets, which the five color bits make.
const COLORS: u8 = 32;
/// Set in the second tag of a live rule whose own tag is 16 or more. The low
/// four bits and this one hold the rule, and the two between them the window.
const LIVE_HIGH_RULES: u8 = 64;

const fn live_byte(rule: LiveRule, window: LiveWindow) -> u8 {
    rule.tag() / 16 * LIVE_HIGH_RULES + window.tag() * 16 + rule.tag() % 16
}

impl LiveRule {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::CantAttack => 1,
            Self::AttacksIfAble => 2,
            Self::AttacksControllerIfAble => 3,
            Self::AttacksOtherThanControllerIfAble => 4,
            Self::BlocksIfAble => 5,
            Self::DoesNotUntap => 6,
            Self::AssignsDamageByToughness => 7,
            Self::CantBeBlocked => 8,
            Self::IgnoresDefender => 9,
            Self::MustBeBlocked => 10,
            Self::MustBeBlockedByAllAble => 11,
            Self::BlocksCapturedIfAble => 12,
            Self::CantBeBlockedByDescribed => 13,
            Self::CantAttackController => 14,
            Self::CantAttackControllerOrPlaneswalkers => 15,
            Self::AttacksCapturedPlayerIfAble => 16,
            Self::ShroudIgnoredByCapturedPlayer => 17,
            Self::AssignsDamageAsUnblocked => 18,
            Self::CantAttackControllerOrPermanents => 19,
            Self::CantBeTargetedByOpponents => 28,
            Self::CantAttackCapturedPlayer => 29,
            Self::CantBeSacrificedByCapturedPlayer => 30,
            Self::CantAttackDescribed => 31,
        }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::CantAttack),
            2 => Some(Self::AttacksIfAble),
            3 => Some(Self::AttacksControllerIfAble),
            4 => Some(Self::AttacksOtherThanControllerIfAble),
            5 => Some(Self::BlocksIfAble),
            6 => Some(Self::DoesNotUntap),
            7 => Some(Self::AssignsDamageByToughness),
            8 => Some(Self::CantBeBlocked),
            9 => Some(Self::IgnoresDefender),
            10 => Some(Self::MustBeBlocked),
            11 => Some(Self::MustBeBlockedByAllAble),
            12 => Some(Self::BlocksCapturedIfAble),
            13 => Some(Self::CantBeBlockedByDescribed),
            14 => Some(Self::CantAttackController),
            15 => Some(Self::CantAttackControllerOrPlaneswalkers),
            16 => Some(Self::AttacksCapturedPlayerIfAble),
            17 => Some(Self::ShroudIgnoredByCapturedPlayer),
            18 => Some(Self::AssignsDamageAsUnblocked),
            19 => Some(Self::CantAttackControllerOrPermanents),
            28 => Some(Self::CantBeTargetedByOpponents),
            29 => Some(Self::CantAttackCapturedPlayer),
            30 => Some(Self::CantBeSacrificedByCapturedPlayer),
            31 => Some(Self::CantAttackDescribed),
            _ => None,
        }
    }
}

impl LiveWindow {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Lasting => 0,
            Self::ControllerUntapStep => 1,
            Self::NamedPlayerUntapStep => 2,
            Self::NamedPlayerCombat => 3,
        }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Lasting),
            1 => Some(Self::ControllerUntapStep),
            2 => Some(Self::NamedPlayerUntapStep),
            3 => Some(Self::NamedPlayerCombat),
            _ => None,
        }
    }
}

/// The activated abilities that a prohibition names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationClass {
    All,
    /// Each ability that is not a mana ability (rule 605.1a).
    NonMana,
    /// Loyalty abilities (rule 606.1).
    Loyalty,
    NeitherManaNorLoyalty,
    /// Cycling abilities, with typecycling (rule 702.29).
    Cycling,
    /// Abilities with the tap symbol in their costs (rule 107.5).
    TapSymbol,
}

/// The first act tag of the activation prohibitions, before the class tag.
const ACTIVATE_TAGS: u8 = 16;

impl ActivationClass {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::All => 1,
            Self::NonMana => 2,
            Self::Loyalty => 3,
            Self::NeitherManaNorLoyalty => 4,
            Self::Cycling => 5,
            Self::TapSymbol => 6,
        }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::All),
            2 => Some(Self::NonMana),
            3 => Some(Self::Loyalty),
            4 => Some(Self::NeitherManaNorLoyalty),
            5 => Some(Self::Cycling),
            6 => Some(Self::TapSymbol),
            _ => None,
        }
    }
}

impl ProhibitedPlayers {
    /// The tag in hashes and on the wire.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::EachPlayer => 1,
            Self::Controller => 2,
            Self::Opponents => 3,
            Self::EnchantedPlayer => 4,
            Self::DefendingPlayer => 24,
            Self::NotActive => 44,
        }
    }

    /// Refuses every unknown tag.
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::EachPlayer),
            2 => Some(Self::Controller),
            3 => Some(Self::Opponents),
            4 => Some(Self::EnchantedPlayer),
            24 => Some(Self::DefendingPlayer),
            44 => Some(Self::NotActive),
            _ => None,
        }
    }
}

impl ProhibitedAct {
    /// The zones that `EnterBattlefieldFrom` names, one bit each.
    pub const FROM_GRAVEYARD: u8 = 1;
    pub const FROM_LIBRARY: u8 = 2;
    pub const FROM_EXILE: u8 = 4;
    pub const FROM_HAND: u8 = 8;
    pub const FROM_ANY_ZONE: u8 = 15;

    /// Whether the rule is about the object that receives it and binds no
    /// player set.
    #[must_use]
    pub const fn is_of_recipient(self) -> bool {
        matches!(
            self,
            Self::Activate(_, None)
                | Self::Crew
                | Self::LegendRule
                | Self::DamageRemoval
                | Self::IgnoredHexproof
                | Self::DamageUnpreventable {
                    of_recipient: true,
                    ..
                }
                | Self::EvasionOfRecipient(_)
                | Self::EvasionAgainstRecipient(_)
                | Self::UntapInOtherSteps
                | Self::Change(_)
                | Self::PaysWithToughness(_)
                | Self::RequireTwoBlockers
                | Self::AttackedAtMost(_)
                | Self::DeclaredAtMost(_)
                | Self::MayExert
                | Self::DemandsAttack { .. }
                | Self::ReceiveCounters(_)
                | Self::KeepsCounters(_)
                | Self::HaveKeyword(_)
                | Self::AttachOnlyTo
        )
    }

    /// The act and the players it binds. A block prohibition binds no player
    /// set; its predicate names any controller. Zero is no player set.
    #[must_use]
    pub const fn tags(self) -> (u8, u8) {
        match self {
            Self::BlockAffected => (1, 0),
            Self::CastSpell(players) => (2, players.tag()),
            Self::GainLife(players) => (3, players.tag()),
            Self::LoseLife(players) => (88, players.tag()),
            Self::ChangeLife(players) => (89, players.tag()),
            Self::LoseGame(players) => (4, players.tag()),
            Self::WinGame(players) => (5, players.tag()),
            Self::Block => (6, 0),
            Self::CastSpellOutsideSorceryTiming(players) => (7, players.tag()),
            Self::CastSpellOutsideOwnTurn(players) => (8, players.tag()),
            Self::PlayLand(players) => (9, players.tag()),
            Self::Crew => (10, 0),
            Self::BlockByAffected => (11, 0),
            Self::DragsAttackers => (125, 0),
            Self::AttackNeedsCompanion => (240, 0),
            Self::BlockNeedsCompanion => (241, 0),
            Self::UntapStep => (12, 0),
            Self::EntersUntapped => (13, 0),
            Self::EntersUntappedUnderOpponent => (13, 1),
            Self::EntersUntappedUnderController => (13, 2),
            Self::EntersTapped => (13, 3),
            Self::EntersTappedUnderOpponent => (13, 4),
            Self::EntersTappedUnderController => (13, 5),
            Self::EntersUncastExiled => (13, 6),
            Self::CountsAsNamed => (200, 0),
            Self::CounterSpell(players) => (14, players.tag()),
            Self::Live(rule, window) => (LIVE_TAG, live_byte(rule, window)),
            Self::Tax(tax, unit) => (TAX_TAG, unit.tag() * TAX_UNITS + tax.tag()),
            Self::LegendRule => (41, 0),
            Self::DamageRemoval => (42, 0),
            Self::IgnoredHexproof => (59, 0),
            // The second tag names the evasion ability.
            Self::EvasionOfRecipient(evasion) => (43, evasion.tag()),
            Self::EvasionAgainstRecipient(evasion) => (44, evasion.tag()),
            Self::UntapInOtherSteps => (45, 0),
            Self::RequireBlockBy { each } => (46, if each { 1 } else { 2 }),
            Self::ByPlayer(rule) => (46, rule.tag()),
            Self::BeTargeted(by) => (46, by.tag()),
            Self::Change(change) => change.tags(),
            Self::PaysWithToughness(payment) => (46, payment.tag()),
            Self::RequireTwoBlockers => (46, 12),
            Self::AttackedAtMost(cap) => (46, cap.tag()),
            Self::DeclaredAtMost(cap) => (46, cap.tag()),
            Self::MayExert => (46, 13),
            Self::DemandsAttack { of_controller } => (46, if of_controller { 15 } else { 14 }),
            Self::ReplaceCount => (47, 0),
            Self::TargetedInGraveyards => (50, 0),
            Self::KeptFromColoredSpells { colors, opponents } => (
                COLORED_SPELLS_TAG,
                colors + if opponents { COLORS } else { 0 },
            ),
            Self::DamageUnpreventable {
                combat_only,
                of_recipient,
            } => (56, combat_only as u8 + 2 * of_recipient as u8),
            // No counter kind has the tag zero.
            Self::ReceiveCounters(None) => (48, 0),
            Self::ReceiveCounters(Some(kind)) => (48, kind.tag()),
            Self::KeepsCounters(kind) => (49, kind.tag()),
            Self::GetCounters(players) => (51, players.tag()),
            Self::GetPoisonCounters(players) => (52, players.tag()),
            Self::Draw(players) => (57, players.tag()),
            Self::MadeToSacrifice(players) => (99, players.tag()),
            Self::MadeToDiscard(players) => (100, players.tag()),
            Self::PayLifeForSpell(players) => (101, players.tag()),
            Self::PayLifeForAbility(players) => (102, players.tag()),
            Self::PayLifeForNonManaAbility(players) => (103, players.tag()),
            Self::SacrificeForSpell(players) => (104, players.tag()),
            Self::SacrificeForAbility(players) => (105, players.tag()),
            Self::SearchLibraries(players) => (106, players.tag()),
            Self::AttachOnlyTo => (58, 0),
            // No keyword has the tag zero.
            Self::HaveKeyword(keyword) => (55, keyword),
            Self::EnterBattlefieldFrom(zones) => (54, zones),
            Self::Activate(class, None) => (ACTIVATE_TAGS + class.tag(), 0),
            Self::Activate(class, Some(players)) => (ACTIVATE_TAGS + class.tag(), players.tag()),
            Self::LiftActivationLimit(allowance, players) => (allowance.tag(), players.tag()),
            Self::CastAnotherSpell(players) => (27, players.tag()),
            Self::SpendAsAny(scope, players) => (scope.tag(), players.tag()),
        }
    }

    #[must_use]
    pub const fn from_tags(act: u8, players: u8) -> Option<Self> {
        if act == 200 {
            return if players == 0 {
                Some(Self::CountsAsNamed)
            } else {
                None
            };
        }
        if act == 54 {
            return if players != 0 && players <= Self::FROM_ANY_ZONE {
                Some(Self::EnterBattlefieldFrom(players))
            } else {
                None
            };
        }
        if act == 55 {
            return if players != 0 {
                Some(Self::HaveKeyword(players))
            } else {
                None
            };
        }
        if act == 56 {
            return if players < 4 {
                Some(Self::DamageUnpreventable {
                    combat_only: players % 2 == 1,
                    of_recipient: players >= 2,
                })
            } else {
                None
            };
        }
        if act == 240 || act == 241 {
            return if players != 0 {
                None
            } else if act == 240 {
                Some(Self::AttackNeedsCompanion)
            } else {
                Some(Self::BlockNeedsCompanion)
            };
        }
        if act == 125 {
            return if players == 0 {
                Some(Self::DragsAttackers)
            } else {
                None
            };
        }
        if act == 1 || act == 6 || act == 10 || act == 11 || act == 12 {
            return if players != 0 {
                None
            } else if act == 1 {
                Some(Self::BlockAffected)
            } else if act == 6 {
                Some(Self::Block)
            } else if act == 11 {
                Some(Self::BlockByAffected)
            } else if act == 12 {
                Some(Self::UntapStep)
            } else {
                Some(Self::Crew)
            };
        }
        if act == 46 {
            return match players {
                1 => Some(Self::RequireBlockBy { each: true }),
                2 => Some(Self::RequireBlockBy { each: false }),
                _ => match (
                    PlayerCombatRule::from_tag(players),
                    TargetedBy::from_tag(players),
                ) {
                    (Some(rule), _) => Some(Self::ByPlayer(rule)),
                    (None, Some(by)) => Some(Self::BeTargeted(by)),
                    (None, None) if players == 12 => Some(Self::RequireTwoBlockers),
                    (None, None) if players == 13 => Some(Self::MayExert),
                    (None, None) if players == 14 || players == 15 => Some(Self::DemandsAttack {
                        of_controller: players == 15,
                    }),
                    (None, None) => match (
                        ObjectChange::from_tags(46, players),
                        ToughnessPayment::from_tag(players),
                        AttackCap::from_tag(players),
                    ) {
                        (Some(change), _, _) => Some(Self::Change(change)),
                        (None, Some(payment), _) => Some(Self::PaysWithToughness(payment)),
                        (None, None, Some(cap)) => Some(Self::AttackedAtMost(cap)),
                        (None, None, None) => match DeclarationCap::from_tag(players) {
                            Some(cap) => Some(Self::DeclaredAtMost(cap)),
                            None => None,
                        },
                    },
                },
            };
        }
        if act == 47 {
            return if players == 0 {
                Some(Self::ReplaceCount)
            } else {
                None
            };
        }
        if act == CHANGE_TAG {
            return match ObjectChange::from_tags(act, players) {
                Some(change) => Some(Self::Change(change)),
                None => None,
            };
        }
        if act == 48 || act == 49 {
            let kind = CounterKind::from_runtime_tag(players as i64);
            return match kind {
                Some(kind) if act == 48 => Some(Self::ReceiveCounters(Some(kind))),
                Some(kind) => Some(Self::KeepsCounters(kind)),
                None if act == 48 && players == 0 => Some(Self::ReceiveCounters(None)),
                None => None,
            };
        }
        if matches!(act, 41 | 42 | 45 | 50 | 58 | 59) {
            return match (act, players) {
                (58, 0) => Some(Self::AttachOnlyTo),
                (59, 0) => Some(Self::IgnoredHexproof),
                (50, 0) => Some(Self::TargetedInGraveyards),
                (41, 0) => Some(Self::LegendRule),
                (42, 0) => Some(Self::DamageRemoval),
                (45, 0) => Some(Self::UntapInOtherSteps),
                _ => None,
            };
        }
        if act == COLORED_SPELLS_TAG {
            return if !players.is_multiple_of(COLORS) && players < 2 * COLORS {
                Some(Self::KeptFromColoredSpells {
                    colors: players % COLORS,
                    opponents: players >= COLORS,
                })
            } else {
                None
            };
        }
        if act == 43 || act == 44 {
            let Some(evasion) = BlockEvasion::from_tag(players) else {
                return None;
            };
            return if act == 43 {
                Some(Self::EvasionOfRecipient(evasion))
            } else {
                Some(Self::EvasionAgainstRecipient(evasion))
            };
        }
        if act == TAX_TAG {
            return match (
                CombatTax::from_tag(players % TAX_UNITS),
                CombatCostUnit::from_tag(players / TAX_UNITS),
            ) {
                (Some(tax), Some(unit)) => Some(Self::Tax(tax, unit)),
                (None, _) | (_, None) => None,
            };
        }
        // The second tag of a live rule holds its window and its rule.
        if act == LIVE_TAG {
            return match (
                LiveRule::from_tag(players % 16 + players / LIVE_HIGH_RULES * 16),
                LiveWindow::from_tag(players % LIVE_HIGH_RULES / 16),
            ) {
                (Some(rule), Some(window)) => Some(Self::Live(rule, window)),
                (None, _) | (_, None) => None,
            };
        }
        // The second tag of an entry says whose control it binds.
        if act == 13 {
            return match players {
                0 => Some(Self::EntersUntapped),
                1 => Some(Self::EntersUntappedUnderOpponent),
                2 => Some(Self::EntersUntappedUnderController),
                3 => Some(Self::EntersTapped),
                4 => Some(Self::EntersTappedUnderOpponent),
                5 => Some(Self::EntersTappedUnderController),
                6 => Some(Self::EntersUncastExiled),
                _ => None,
            };
        }
        if act > ACTIVATE_TAGS
            && let Some(class) = ActivationClass::from_tag(act - ACTIVATE_TAGS)
        {
            if players == 0 {
                return Some(Self::Activate(class, None));
            }
            return match ProhibitedPlayers::from_tag(players) {
                Some(players) => Some(Self::Activate(class, Some(players))),
                None => None,
            };
        }
        let Some(players) = ProhibitedPlayers::from_tag(players) else {
            return None;
        };
        if let Some(allowance) = ActivationAllowance::from_tag(act) {
            return Some(Self::LiftActivationLimit(allowance, players));
        }
        if let Some(scope) = SpendScope::from_tag(act) {
            return Some(Self::SpendAsAny(scope, players));
        }
        match act {
            2 => Some(Self::CastSpell(players)),
            3 => Some(Self::GainLife(players)),
            4 => Some(Self::LoseGame(players)),
            5 => Some(Self::WinGame(players)),
            7 => Some(Self::CastSpellOutsideSorceryTiming(players)),
            8 => Some(Self::CastSpellOutsideOwnTurn(players)),
            9 => Some(Self::PlayLand(players)),
            14 => Some(Self::CounterSpell(players)),
            27 => Some(Self::CastAnotherSpell(players)),
            51 => Some(Self::GetCounters(players)),
            52 => Some(Self::GetPoisonCounters(players)),
            57 => Some(Self::Draw(players)),
            99 => Some(Self::MadeToSacrifice(players)),
            100 => Some(Self::MadeToDiscard(players)),
            101 => Some(Self::PayLifeForSpell(players)),
            102 => Some(Self::PayLifeForAbility(players)),
            103 => Some(Self::PayLifeForNonManaAbility(players)),
            104 => Some(Self::SacrificeForSpell(players)),
            105 => Some(Self::SacrificeForAbility(players)),
            106 => Some(Self::SearchLibraries(players)),
            88 => Some(Self::LoseLife(players)),
            89 => Some(Self::ChangeLife(players)),
            _ => None,
        }
    }
}

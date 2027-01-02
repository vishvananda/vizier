#[allow(
    clippy::wildcard_imports,
    reason = "this private implementation shard shares its parent module's imports"
)]
use super::*;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AbilityPrograms {
    pub condition: Option<ProgramId>,
    pub cost: Option<ProgramId>,
    pub resolution: Option<ProgramId>,
    pub replacement: Option<ProgramId>,
    pub continuous: Vec<ProgramId>,
    /// The program that happens in place of the event that a static rule of
    /// this ability replaces (rule 614.1a). Its first parameters are the
    /// roles of the event, in the order of `vizier_rules::EventRole`.
    pub event_body: Option<ProgramId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntwineDefinition {
    pub mana_cost: CostExprId,
    pub additional_costs: Vec<AdditionalCostDefinition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AwakenDefinition {
    pub mana_cost: CostExprId,
    pub amount: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleaveDefinition {
    pub mana_cost: CostExprId,
    /// The cleaved branch may have a different rendering shape.
    pub mechanic: MechanicId,
}

/// How long an ability remembers the modes it chose (rule 700.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeHistory {
    ThisTurn,
    ThisGame,
}

/// A casting fact that is fixed before targets are chosen and that selects one
/// of two announced shapes (rule 601.2b). Mode 1 is the spell without the fact
/// and mode 2 is the spell with it. The fact is derived from the election, so
/// the player does not choose these modes as such.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CastingBranch {
    /// Mode 2 pays the kicker cost of the face.
    Kicker,
    /// Mode 2 follows the gift promise.
    Gift,
    /// Mode 2 follows the teamwork election.
    Teamwork,
    /// Mode 2 follows the madness instruction, with X from that cost.
    Madness,
    /// Teamwork lets the caster choose both of two modes, and they must.
    /// The choice of the modes is the election.
    TeamworkBoth,
    /// "If this spell was kicked, choose any number instead." The modes are
    /// the printed ones. Another number than one elects the kicker.
    KickerModes,
    /// Mode 2 pays the bargain cost of the face.
    Bargain,
    /// Mode 2 pays this optional additional cost.
    AdditionalCost(EntwineDefinition),
}

/// "If you control a Wizard as you cast this spell, you may choose two
/// instead" (rule 700.2). The test is read as the modes are announced
/// (rules 601.2b and 603.3c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeCountCondition {
    pub test: ModeCountTest,
    /// The least number of modes while the test holds.
    pub minimum: u16,
    /// The greatest number of modes while the test does not hold.
    pub otherwise: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeCountTest {
    /// A condition of the chooser.
    Chooser(ProgramId),
    /// The source of the ability was kicked.
    SourceKicked,
    /// A reflexive trigger captures the number of whole payments made.
    /// The operand is the maximum number the creating instruction allowed.
    PaidTimes(u16),
    /// "Choose up to X": the greatest number of modes is this value of the
    /// source and the chooser. The test holds for every choice.
    Value { program: ProgramId, register: u16 },
}

impl ModeCountTest {
    /// The program that the test reads.
    #[must_use]
    pub const fn program(self) -> Option<ProgramId> {
        match self {
            Self::Chooser(program) | Self::Value { program, .. } => Some(program),
            Self::SourceKicked | Self::PaidTimes(_) => None,
        }
    }
}

/// Who chooses the modes (rules 700.2b and 700.2e).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ModeChooser {
    #[default]
    Controller,
    /// One legal mode is drawn as the ability is put on the stack.
    Random,
    /// An opponent of the controller chooses the one mode of a spell as it
    /// is cast.
    Opponent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeChoiceDefinition {
    pub chooser: ModeChooser,
    /// The two modes are the branches of one casting fact.
    pub branch: Option<CastingBranch>,
    /// Only a mode that this ability of this object has not chosen is legal.
    pub unchosen: Option<ModeHistory>,
    /// At casting, controlling a commander permits both of the two modes.
    pub commander_both: bool,
    /// `maximum` holds only while this condition does.
    pub maximum_condition: Option<ModeCountCondition>,
    pub allow_repetition: bool,
    /// Spree additional mana costs, in printed mode order; empty otherwise.
    pub spree_costs: Vec<CostExprId>,
    /// The weight of each mode under a budget, in printed mode order; empty
    /// otherwise. `maximum` is the budget (rule 700.2i).
    pub weights: Vec<u16>,
    /// Cleave casting forms: mode 2 removes all bracketed words and pays this cost.
    pub cleave: Option<CleaveDefinition>,
    /// Overload casting forms: mode 1 uses the printed cost and targets; mode 2
    /// pays this alternative cost and executes the targetless each program.
    /// Mode 2 pays this cost and awakens an additional target land.
    pub awaken: Option<AwakenDefinition>,
    pub overload: Option<CostExprId>,
    /// Selecting all modes instead of the ordinary cardinality pays this cost.
    pub entwine: Option<EntwineDefinition>,
    /// Additional cost paid once for each selected mode beyond the first.
    pub escalate: Option<EntwineDefinition>,
    pub minimum: u16,
    pub maximum: u16,
    pub modes: Vec<ModeDefinition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeDefinition {
    pub continuous_programs: Vec<ProgramId>,
    pub token_definitions: Vec<TokenDefId>,
    pub ordinal: u32,
    pub targets: Vec<TargetGroupDefinition>,
    pub resolution_object_choice: Option<Box<crate::ResolutionObjectChoiceDefinition>>,
    pub program: ProgramId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbilityLinkRole {
    Exiler,
    LinkedReference,
    Imprint,
    Pair,
    Custom(u16),
}

/// Role of a delayed ability that a scheduled payload arms while it resolves.
///
/// A link group holds one [`AbilityLinkRole::Pair`] payload, so a payload that
/// creates a further delayed ability names it by this role.
pub const DELAYED_FOLLOWUP_LINK_ROLE: AbilityLinkRole = AbilityLinkRole::Custom(1);

/// The triggered ability that a resolving ability creates to fire each time
/// its event occurs until the creation's duration ends (rule 603.7b).
pub const CREATED_WATCH_LINK_ROLE: AbilityLinkRole = AbilityLinkRole::Custom(2);

/// The triggered ability that a resolving ability creates to fire only the
/// next time its event occurs (rule 603.7b).
pub const CREATED_NEXT_LINK_ROLE: AbilityLinkRole = AbilityLinkRole::Custom(3);

/// The ability a resolving ability creates that has already triggered when it
/// is created: it waits to be put on the stack at once (rule 603.12).
pub const REFLEXIVE_LINK_ROLE: AbilityLinkRole = AbilityLinkRole::Custom(4);

/// The triggered ability that a spell gains from an effect which waits for it
/// (rules 702.40 and 702.85). The declaring ability names it by this role.
pub const GRANTED_SPELL_LINK_ROLE: AbilityLinkRole = AbilityLinkRole::Custom(5);

/// The triggered ability that waits for a spell which the mana of its partner
/// pays for.
pub const MANA_SPENT_LINK_ROLE: AbilityLinkRole = AbilityLinkRole::Custom(6);

/// The link of a play permission to an ability granted to the spell or
/// land, or to a trigger that observes the use of the permission.
pub const PLAY_RIDER_LINK_ROLE: AbilityLinkRole = AbilityLinkRole::Custom(7);

/// The second created watcher of an ability whose resolution creates two
/// different ones. The creating action names it by its index, one. An
/// ability has no more than these two payloads.
pub const SECOND_CREATED_WATCH_LINK_ROLE: AbilityLinkRole = AbilityLinkRole::Custom(8);

/// The same, for a second watcher that fires once.
pub const SECOND_CREATED_NEXT_LINK_ROLE: AbilityLinkRole = AbilityLinkRole::Custom(9);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AbilityLink {
    pub group: u32,
    pub role: AbilityLinkRole,
}

/// The bits of a link group that hold the place of its creator in the tree of
/// created abilities. A printed ability has none of them. The compiler counts
/// the groups of further clauses down from the highest number, which has all
/// of them, so those groups read the bits inverted.
const CREATOR_BITS: u32 = 0x7000_0000;

const fn inverted(group: u32) -> u32 {
    if group & 0x8000_0000 == 0 {
        0
    } else {
        CREATOR_BITS
    }
}

const fn place(group: u32) -> u32 {
    ((group ^ inverted(group)) & CREATOR_BITS) >> CREATOR_BITS.trailing_zeros()
}

const fn at_place(group: u32, place: u32) -> u32 {
    (group & !CREATOR_BITS) | ((place << CREATOR_BITS.trailing_zeros()) ^ inverted(group))
}

impl AbilityLinkRole {
    /// Whether an ability with this role was created by another one: as the
    /// first ability that its creator creates, or as the further one.
    const fn created(self) -> Option<bool> {
        match self {
            Self::Pair
            | CREATED_WATCH_LINK_ROLE
            | CREATED_NEXT_LINK_ROLE
            | REFLEXIVE_LINK_ROLE
            | GRANTED_SPELL_LINK_ROLE
            | MANA_SPENT_LINK_ROLE
            | PLAY_RIDER_LINK_ROLE => Some(false),
            DELAYED_FOLLOWUP_LINK_ROLE
            | SECOND_CREATED_WATCH_LINK_ROLE
            | SECOND_CREATED_NEXT_LINK_ROLE => Some(true),
            Self::Exiler | Self::LinkedReference | Self::Imprint | Self::Custom(_) => None,
        }
    }

    /// Whether this is the role of an ability that another one creates.
    #[must_use]
    pub const fn is_created(self) -> bool {
        self.created().is_some()
    }
}

impl AbilityLink {
    /// The link group of the abilities that this one creates as it resolves
    /// (rules 603.7 and 603.12). A printed ability creates in its own group.
    /// An ability that was created has a group of its own, so it can create
    /// what a printed one can. The tree has three levels at most.
    #[must_use]
    pub const fn created_group(self) -> Option<u32> {
        if matches!(self.role, AbilityLinkRole::LinkedReference) {
            return Some(self.group);
        }
        let further = match self.role.created() {
            Some(further) => further as u32,
            None => return None,
        };
        let next = 2 * place(self.group) + 1 + further;
        if next > 6 {
            return None;
        }
        Some(at_place(self.group, next))
    }

    /// The group that holds the creator of this ability when the creator was
    /// created itself, and whether the creator is the further one there.
    #[must_use]
    pub const fn created_creator(self) -> Option<(u32, bool)> {
        let place = place(self.group);
        if place == 0 {
            return None;
        }
        Some((
            at_place(self.group, (place - 1) / 2),
            place.is_multiple_of(2),
        ))
    }

    /// Whether an ability with this link creates the one that `created` links.
    #[must_use]
    pub fn creates(self, created: Self) -> bool {
        created.role.is_created() && self.created_group() == Some(created.group)
    }

    /// Whether this link belongs to the creator that `created_creator` names.
    #[must_use]
    pub const fn is_creator_at(self, further: bool) -> bool {
        matches!(self.role.created(), Some(own) if own == further)
    }
}

#[cfg(test)]
#[test]
fn a_created_ability_has_a_link_group_of_its_own() {
    let link = |group, role| AbilityLink { group, role };
    for group in [0, 7, 0x0300_0002, u32::MAX, u32::MAX - 5] {
        let printed = link(group, AbilityLinkRole::LinkedReference);
        assert_eq!(printed.created_group(), Some(group));
        assert_eq!(printed.created_creator(), None);
        let mut groups = std::collections::BTreeSet::from([group]);
        for role in [CREATED_WATCH_LINK_ROLE, SECOND_CREATED_WATCH_LINK_ROLE] {
            let child = link(group, role);
            let nested = child.created_group().expect("a second level");
            assert!(groups.insert(nested));
            let grandchild = link(nested, AbilityLinkRole::Pair);
            assert!(child.creates(grandchild) && !printed.creates(grandchild));
            let (creator, further) = grandchild.created_creator().expect("a creator");
            assert_eq!(creator, group);
            assert!(child.is_creator_at(further));
            let last = grandchild.created_group().expect("a third level");
            assert!(groups.insert(last));
            assert_eq!(link(last, AbilityLinkRole::Pair).created_group(), None);
        }
    }
    assert_eq!(link(1, AbilityLinkRole::Exiler).created_group(), None);
}

//! Typed operands for the mandatory sacrifices of one resolution step: one or
//! two domains, or one domain with a printed count for each player.
use vizier_rules::{
    ActionKind, ActionSuspension, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, Program,
    ProgramAction, ProgramKind, ProposalKind, Register, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SacrificeScope {
    /// The player passed to the action, such as a controller or a target.
    Player,
    Opponents,
    /// Each player, including the player passed to the action.
    Players,
}

impl SacrificeScope {
    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::Player => 1,
            Self::Opponents => 2,
            Self::Players => 3,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::Player),
            2 => Some(Self::Opponents),
            3 => Some(Self::Players),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SacrificeDomain {
    /// No second role; valid only after one supported domain.
    Absent,
    Creature,
    Nonland,
    Artifact,
    Land,
    ArtifactCreature,
    NonartifactCreature,
    Permanent,
}

impl SacrificeDomain {
    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::Absent => 0,
            Self::Creature => 5,
            Self::Nonland => 6,
            Self::Artifact => 1,
            Self::Land => 2,
            Self::ArtifactCreature => 3,
            Self::NonartifactCreature => 4,
            Self::Permanent => 7,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            0 => Some(Self::Absent),
            5 => Some(Self::Creature),
            6 => Some(Self::Nonland),
            1 => Some(Self::Artifact),
            2 => Some(Self::Land),
            3 => Some(Self::ArtifactCreature),
            4 => Some(Self::NonartifactCreature),
            7 => Some(Self::Permanent),
            _ => None,
        }
    }

    #[must_use]
    pub fn matches(self, has_type: impl Fn(crate::PermanentType) -> bool) -> bool {
        use crate::PermanentType::{Artifact, Creature, Land};
        match self {
            Self::Absent => false,
            Self::Creature => has_type(Creature),
            Self::Nonland => !has_type(Land),
            Self::Artifact => has_type(Artifact),
            Self::Land => has_type(Land),
            Self::ArtifactCreature => has_type(Creature) && has_type(Artifact),
            Self::NonartifactCreature => has_type(Creature) && !has_type(Artifact),
            Self::Permanent => true,
        }
    }
}

/// The distance between a scope tag and the count in one operand word.
const COUNT_SHIFT: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SacrificePair {
    pub scope: SacrificeScope,
    pub domains: [SacrificeDomain; 2],
    /// How many permanents each player sacrifices for the sole domain. Two
    /// domains take one permanent each.
    pub count: u8,
}

impl SacrificePair {
    /// The action's second operand. A count of one is the bare scope tag, so
    /// programs and hashes that name no count keep their form.
    #[must_use]
    pub const fn scope_operand(self) -> i64 {
        self.scope.tag() + ((self.count as i64 - 1) << COUNT_SHIFT)
    }

    /// Decode the action operands. Unknown tags, counts outside `1..=255` and
    /// unsupported domain pairs are refused.
    #[must_use]
    pub fn from_operands(scope: i64, first: i64, second: i64) -> Option<Self> {
        if scope < 0 {
            return None;
        }
        let pair = Self {
            scope: SacrificeScope::from_tag(scope & ((1 << COUNT_SHIFT) - 1))?,
            domains: [
                SacrificeDomain::from_tag(first)?,
                SacrificeDomain::from_tag(second)?,
            ],
            count: u8::try_from((scope >> COUNT_SHIFT).checked_add(1)?).ok()?,
        };
        pair.role_count().map(|_| pair)
    }

    /// Fail closed for new single-role encoding and malformed absent domains.
    #[must_use]
    pub fn role_count(self) -> Option<usize> {
        use SacrificeDomain::{
            Absent, Artifact, ArtifactCreature, Creature, Land, NonartifactCreature, Nonland,
            Permanent,
        };
        let roles = match self.domains {
            [Creature | Nonland | Artifact | Land | Permanent, Absent] => Some(1),
            [
                Artifact | Land | ArtifactCreature | NonartifactCreature,
                Artifact | Land | ArtifactCreature | NonartifactCreature,
            ] => Some(2),
            [
                Absent,
                Absent | Creature | Nonland | Artifact | Land | ArtifactCreature
                | NonartifactCreature | Permanent,
            ]
            | [ArtifactCreature | NonartifactCreature, Absent]
            | [
                Creature | Nonland,
                Artifact | Land | ArtifactCreature | NonartifactCreature,
            ]
            | [
                Creature | Nonland | Artifact | Land | ArtifactCreature | NonartifactCreature,
                Creature | Nonland | Permanent,
            ]
            | [
                Permanent,
                Creature | Nonland | Artifact | Land | ArtifactCreature | NonartifactCreature
                | Permanent,
            ] => None,
        };
        roles.filter(|&roles| self.count == 1 || self.count > 1 && roles == 1)
    }

    /// The settled choices each player owes: one for each domain, or the count
    /// of the sole domain.
    #[must_use]
    pub fn slot_count(self) -> Option<usize> {
        self.role_count().map(|roles| {
            if roles == 1 {
                usize::from(self.count)
            } else {
                roles
            }
        })
    }

    /// The domain that the choice in `slot` must match.
    #[must_use]
    pub fn slot_domain(self, slot: usize) -> Option<SacrificeDomain> {
        let slots = self.slot_count()?;
        let roles = self.role_count()?;
        (slot < slots).then(|| self.domains[if roles == 1 { 0 } else { slot }])
    }
}

/// The sacrifice is the first effect of the program and nothing else in it
/// suspends. A recipient then replays the program up to the choice from the
/// current position, as it does for a lone sacrifice.
#[must_use]
pub fn leads(program: &Program) -> bool {
    let leading = program.operations.iter().find(|operation| {
        !matches!(
            operation,
            Operation::ConstInt { .. }
                | Operation::ConstBool { .. }
                | Operation::AsObjectSet { .. }
                | Operation::LoadCapture { .. }
                | Operation::Query { .. }
                | Operation::ResolveRegion { .. }
                | Operation::Select { .. }
                | Operation::SelectMatching { .. }
                | Operation::ValidateTarget { .. }
                | Operation::Capture { .. }
                | Operation::AsTarget { .. }
        )
    });
    if !matches!(
        leading,
        Some(Operation::ApplyAction {
            kind: ACTION,
            continuation_slot: Some(_),
            ..
        })
    ) || program
        .required_capabilities
        .contains(&Capability::CostPayment)
    {
        return false;
    }
    let calls = vizier_rules::inspect_invocations(program);
    !calls.chooses
        && calls
            .actions
            .iter()
            .filter(|call| {
                !matches!(
                    call.kind.invocation_suspension(call.integer_inputs.len()),
                    ActionSuspension::Never
                )
            })
            .count()
            == 1
}

const PLAYER: Register = Register::new(0, ValueType::Player);
const SCOPE: Register = Register::new(1, ValueType::Int);
const FIRST: Register = Register::new(2, ValueType::Int);
const SECOND: Register = Register::new(3, ValueType::Int);
const DAMAGE: Register = Register::new(4, ValueType::Int);
const ACTION: ActionKind = ActionKind::SimultaneousSacrifice;

#[must_use]
pub fn program(pair: SacrificePair, following_damage: Option<i64>) -> Program {
    let mut required_capabilities = ACTION.contract().required_capabilities.to_vec();
    required_capabilities.push(Capability::CoreAction(ACTION));
    let mut operations = vec![
        Operation::ConstInt {
            out: SCOPE,
            value: pair.scope_operand(),
        },
        Operation::ConstInt {
            out: FIRST,
            value: pair.domains[0].tag(),
        },
        Operation::ConstInt {
            out: SECOND,
            value: pair.domains[1].tag(),
        },
        Operation::ApplyAction {
            kind: ACTION,
            inputs: vec![PLAYER, SCOPE, FIRST, SECOND],
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
    ];
    if let Some(damage) = following_damage {
        required_capabilities.push(Capability::DamageProposal);
        operations.extend([
            Operation::ConstInt {
                out: DAMAGE,
                value: damage,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![PLAYER, DAMAGE],
            },
        ]);
    }
    operations.push(Operation::Return);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![PLAYER],
        captures: Vec::new(),
        required_capabilities: required_capabilities.into_iter().collect(),
        operations,
    }
}

/// The sacrifice trigger retains its controller across resolution.
#[must_use]
pub fn trigger_program(pair: SacrificePair) -> Program {
    let mut value = program(pair, None);
    value.kind = ProgramKind::TriggerResolution;
    value.captures.push(vizier_rules::CaptureSpec {
        tag: 0,
        kind: vizier_rules::CaptureKind::ControllerAtCreation,
        value_type: ValueType::Player,
    });
    value.operations.insert(
        0,
        Operation::Capture {
            capture_tag: 0,
            value: PLAYER,
        },
    );
    value
}

#[must_use]
pub fn decode(value: &Program) -> Option<(SacrificePair, Option<i64>)> {
    if crate::crafted_attacker_program::matches(value) {
        return Some((crate::crafted_attacker_program::OPPONENT_NONLAND, None));
    }
    if value.kind == ProgramKind::TriggerResolution {
        let [
            Operation::Capture {
                capture_tag: 0,
                value: PLAYER,
            },
            rest @ ..,
        ] = value.operations.as_slice()
        else {
            return None;
        };
        if value.captures.as_slice()
            != [vizier_rules::CaptureSpec {
                tag: 0,
                kind: vizier_rules::CaptureKind::ControllerAtCreation,
                value_type: ValueType::Player,
            }]
        {
            return None;
        }
        let mut inner = value.clone();
        inner.kind = ProgramKind::Resolution;
        inner.captures.clear();
        inner.operations = rest.to_vec();
        let (pair, damage) = decode(&inner)?;
        return (damage.is_none()
            && pair.role_count() == Some(1)
            && *value == trigger_program(pair))
        .then_some((pair, damage));
    }
    let [
        Operation::ConstInt {
            out: SCOPE,
            value: scope,
        },
        Operation::ConstInt {
            out: FIRST,
            value: first,
        },
        Operation::ConstInt {
            out: SECOND,
            value: second,
        },
        _,
        tail @ ..,
    ] = value.operations.as_slice()
    else {
        return None;
    };
    let pair = SacrificePair::from_operands(*scope, *first, *second)?;
    let damage = match tail {
        [Operation::Return] => None,
        [
            Operation::ConstInt {
                out: DAMAGE,
                value: damage,
            },
            _,
            Operation::Return,
        ] if pair.scope == SacrificeScope::Player && *damage > 0 => Some(*damage),
        _ => return None,
    };
    (*value == program(pair, damage)).then_some((pair, damage))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_domain_is_explicit_and_unknown_values_stay_closed() {
        let single = SacrificePair {
            scope: SacrificeScope::Opponents,
            domains: [SacrificeDomain::Creature, SacrificeDomain::Absent],
            count: 1,
        };
        assert_eq!(single.role_count(), Some(1));
        assert_eq!(decode(&trigger_program(single)), Some((single, None)));
        let old = SacrificePair {
            scope: SacrificeScope::Opponents,
            domains: [
                SacrificeDomain::ArtifactCreature,
                SacrificeDomain::NonartifactCreature,
            ],
            count: 1,
        };
        assert_eq!(old.role_count(), Some(2));
        assert_eq!(decode(&program(old, None)), Some((old, None)));
        assert_eq!(SacrificeDomain::from_tag(8), None);
        let nonland = SacrificePair {
            scope: SacrificeScope::Opponents,
            domains: [SacrificeDomain::Nonland, SacrificeDomain::Absent],
            count: 1,
        };
        assert_eq!(nonland.role_count(), Some(1));
        assert_eq!(decode(&trigger_program(nonland)), Some((nonland, None)));
        assert!(SacrificeDomain::Nonland.matches(|kind| kind == crate::PermanentType::Creature));
        assert!(SacrificeDomain::Nonland.matches(|kind| kind == crate::PermanentType::Artifact));
        assert!(!SacrificeDomain::Nonland.matches(|kind| kind == crate::PermanentType::Land));
        assert!(!SacrificeDomain::Nonland.matches(|kind| matches!(
            kind,
            crate::PermanentType::Land | crate::PermanentType::Creature
        )));
        assert_eq!(SacrificeDomain::from_tag(-1), None);
        for scope in [SacrificeScope::Opponents, SacrificeScope::Player] {
            for domains in [
                [SacrificeDomain::Creature, SacrificeDomain::Creature],
                [SacrificeDomain::Creature, SacrificeDomain::Artifact],
                [SacrificeDomain::Land, SacrificeDomain::Creature],
            ] {
                let pair = SacrificePair {
                    scope,
                    domains,
                    count: 1,
                };
                assert_eq!(pair.role_count(), None);
            }
        }
        assert_eq!(
            SacrificePair {
                scope: SacrificeScope::Opponents,
                domains: [SacrificeDomain::Absent, SacrificeDomain::Creature],
                count: 1,
            }
            .role_count(),
            None
        );
        for scope in [SacrificeScope::Opponents, SacrificeScope::Player] {
            for first in [
                SacrificeDomain::Creature,
                SacrificeDomain::Land,
                SacrificeDomain::Artifact,
                SacrificeDomain::Nonland,
            ] {
                let pair = SacrificePair {
                    scope,
                    domains: [first, SacrificeDomain::Absent],
                    count: 1,
                };
                assert_eq!(pair.role_count(), Some(1));
                assert_eq!(decode(&program(pair, None)), Some((pair, None)));
            }
        }
        assert_eq!(SacrificeScope::from_tag(4), None);
    }

    #[test]
    fn a_count_travels_with_the_scope_and_bounds_one_domain_only() {
        let lands = SacrificePair {
            scope: SacrificeScope::Players,
            domains: [SacrificeDomain::Land, SacrificeDomain::Absent],
            count: 4,
        };
        assert_eq!(lands.scope_operand(), 3 + 3 * 256);
        assert_eq!(lands.slot_count(), Some(4));
        assert_eq!(lands.slot_domain(3), Some(SacrificeDomain::Land));
        assert_eq!(lands.slot_domain(4), None);
        assert_eq!(decode(&program(lands, None)), Some((lands, None)));
        assert_eq!(decode(&trigger_program(lands)), Some((lands, None)));
        assert!(leads(&program(lands, None)));
        assert!(leads(&trigger_program(lands)));
        let pair = SacrificePair {
            scope: SacrificeScope::Player,
            domains: [SacrificeDomain::Artifact, SacrificeDomain::Land],
            count: 2,
        };
        assert_eq!(pair.role_count(), None);
        assert_eq!(SacrificePair { count: 0, ..lands }.role_count(), None);
        assert_eq!(SacrificePair::from_operands(-1, 2, 0), None);
        assert_eq!(SacrificePair::from_operands(3 + 255 * 256, 2, 0), None);
        let mut after = program(lands, None);
        after.operations.insert(
            0,
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![PLAYER, FIRST],
            },
        );
        assert!(!leads(&after));
    }
}

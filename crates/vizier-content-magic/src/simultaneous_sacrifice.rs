//! Typed operands for two mandatory sacrifice domains in one resolution step.
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SacrificeScope {
    TargetPlayer,
    Opponents,
}

impl SacrificeScope {
    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::TargetPlayer => 1,
            Self::Opponents => 2,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::TargetPlayer),
            2 => Some(Self::Opponents),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SacrificeDomain {
    /// No second role; valid only after one supported opponent domain.
    Absent,
    Creature,
    Nonland,
    Artifact,
    Land,
    ArtifactCreature,
    NonartifactCreature,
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
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SacrificePair {
    pub scope: SacrificeScope,
    pub domains: [SacrificeDomain; 2],
}

impl SacrificePair {
    /// Fail closed for new single-role encoding and malformed absent domains.
    #[must_use]
    pub const fn role_count(self) -> Option<usize> {
        use SacrificeDomain::{
            Absent, Artifact, ArtifactCreature, Creature, Land, NonartifactCreature, Nonland,
        };
        use SacrificeScope::{Opponents, TargetPlayer};
        match (self.scope, self.domains) {
            (Opponents, [Creature | Nonland, Absent]) => Some(1),
            (
                Opponents | TargetPlayer,
                [
                    Artifact | Land | ArtifactCreature | NonartifactCreature,
                    Artifact | Land | ArtifactCreature | NonartifactCreature,
                ],
            ) => Some(2),
            (
                Opponents | TargetPlayer,
                [
                    Absent | Creature | Nonland,
                    Absent | Creature | Nonland | Artifact | Land | ArtifactCreature
                    | NonartifactCreature,
                ]
                | [
                    Artifact | Land | ArtifactCreature | NonartifactCreature,
                    Absent | Creature | Nonland,
                ],
            ) => None,
        }
    }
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
            value: pair.scope.tag(),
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

/// The opponent sacrifice trigger retains its controller across resolution.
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
    let pair = SacrificePair {
        scope: SacrificeScope::from_tag(*scope)?,
        domains: [
            SacrificeDomain::from_tag(*first)?,
            SacrificeDomain::from_tag(*second)?,
        ],
    };
    pair.role_count()?;
    let damage = match tail {
        [Operation::Return] => None,
        [
            Operation::ConstInt {
                out: DAMAGE,
                value: damage,
            },
            _,
            Operation::Return,
        ] if pair.scope == SacrificeScope::TargetPlayer && *damage > 0 => Some(*damage),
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
        };
        assert_eq!(single.role_count(), Some(1));
        assert_eq!(decode(&trigger_program(single)), Some((single, None)));
        let old = SacrificePair {
            scope: SacrificeScope::Opponents,
            domains: [
                SacrificeDomain::ArtifactCreature,
                SacrificeDomain::NonartifactCreature,
            ],
        };
        assert_eq!(old.role_count(), Some(2));
        assert_eq!(decode(&program(old, None)), Some((old, None)));
        assert_eq!(SacrificeDomain::from_tag(7), None);
        let nonland = SacrificePair {
            scope: SacrificeScope::Opponents,
            domains: [SacrificeDomain::Nonland, SacrificeDomain::Absent],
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
        for scope in [SacrificeScope::Opponents, SacrificeScope::TargetPlayer] {
            for domains in [
                [SacrificeDomain::Creature, SacrificeDomain::Creature],
                [SacrificeDomain::Creature, SacrificeDomain::Artifact],
                [SacrificeDomain::Land, SacrificeDomain::Creature],
            ] {
                assert_eq!(SacrificePair { scope, domains }.role_count(), None);
            }
        }
        assert_eq!(
            SacrificePair {
                scope: SacrificeScope::Opponents,
                domains: [SacrificeDomain::Absent, SacrificeDomain::Creature]
            }
            .role_count(),
            None
        );
        assert_eq!(
            SacrificePair {
                scope: SacrificeScope::TargetPlayer,
                domains: single.domains
            }
            .role_count(),
            None
        );
    }
}

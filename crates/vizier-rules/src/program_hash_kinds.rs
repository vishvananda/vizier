use vizier_core::CanonicalHasher;

pub(super) fn hash_mana_cost(hash: &mut CanonicalHasher, cost: &crate::ManaCostOperand) {
    use crate::ManaCostSymbol as Symbol;
    super::hash_len(hash, cost.symbols.len());
    for symbol in &cost.symbols {
        match *symbol {
            Symbol::Generic(amount) => {
                hash.tag(1);
                hash.u32(amount);
            }
            Symbol::Colored(color) => {
                hash.tag(2);
                hash.tag(color.tag());
            }
            Symbol::Hybrid(first, second) => {
                hash.tag(3);
                hash.tag(first.tag());
                hash.tag(second.tag());
            }
            Symbol::Colorless => hash.tag(4),
            Symbol::Snow => hash.tag(5),
        }
    }
    match cost.generic {
        Some(generic) => {
            hash.tag(1);
            super::hash_register(hash, generic);
        }
        None => hash.tag(0),
    }
}

pub fn hash_rule_operand<Q, A, C>(
    hash: &mut CanonicalHasher,
    operation: &crate::OperationIr<Q, A, C>,
) {
    use crate::OperationIr as Operation;
    let (tag, out, value) = match operation {
        Operation::ConstVoteDomain { out, value } => {
            hash.tag(40);
            super::hash_register(hash, *out);
            hash.value(value);
            return;
        }
        Operation::ConstEntryValueDomain { out, value } => (36, out, value.tag()),
        Operation::ConstCapturedRule { out, value } => (37, out, value.tag()),
        Operation::ConstCombatMembership { out, value } => (38, out, value.tag()),
        Operation::AsObjectSet { out, input } => {
            hash.tag(39);
            super::hash_register(hash, *out);
            super::hash_register(hash, *input);
            return;
        }
        _ => unreachable!("rule-operand hashing requires a typed metadata or collection operation"),
    };
    hash.tag(tag);
    super::hash_register(hash, *out);
    hash.tag(value);
}
use crate::{
    CapabilityIr as Capability, CaptureKind, DecisionKind, DurationKind, IterationAuthority,
    ProgramAction, ProposalKind, RegionKind, RestrictionKind, ScheduleBoundaryKind, SelectorKind,
    ValueType,
};

pub fn hash_capability<A: ProgramAction>(hash: &mut CanonicalHasher, value: Capability<A>) {
    match value {
        Capability::TargetValidation => hash.tag(1),
        Capability::DamageProposal => hash.tag(2),
        Capability::LifeChangeProposal => hash.tag(3),
        Capability::DamagePrevention => hash.tag(4),
        Capability::ControllerQuery => hash.tag(5),
        Capability::CandidateSelection => hash.tag(6),
        Capability::CostCalculation => hash.tag(7),
        Capability::CostPayment => hash.tag(8),
        Capability::PlayerDecision => hash.tag(9),
        Capability::ZoneMoveProposal => hash.tag(11),
        Capability::DrawProposal => hash.tag(12),
        Capability::CounterChangeProposal => hash.tag(13),
        Capability::CreateTokenProposal => hash.tag(14),
        Capability::OwnerQuery => hash.tag(16),
        Capability::RegionQuery => hash.tag(17),
        Capability::StateQuery => hash.tag(18),
        Capability::DiscardProposal => hash.tag(19),
        Capability::TapStateProposal => hash.tag(20),
        Capability::Subgames => hash.tag(21),
        Capability::RevealProposal => hash.tag(22),
        Capability::ChoiceRecordProposal => hash.tag(23),
        Capability::CoreAction(kind) => {
            hash.tag(15);
            hash_action_kind(hash, kind);
        }
        Capability::NativeMechanic(id) => {
            hash.tag(10);
            hash.u32(id);
        }
    }
}

pub fn hash_action_kind<A: ProgramAction>(hash: &mut CanonicalHasher, kind: A) {
    let tag = kind.tag();
    if tag < 255 {
        hash.tag(tag.to_le_bytes()[0]);
    } else {
        hash.tag(255);
        for byte in tag.to_le_bytes() {
            hash.tag(byte);
        }
    }
}

pub fn hash_contribution_kind<C: Copy + vizier_core::CanonicalEncode>(
    hash: &mut CanonicalHasher,
    kind: C,
) {
    kind.encode_canonical(hash);
}

pub fn hash_restriction_kind(hash: &mut CanonicalHasher, kind: RestrictionKind) {
    hash.tag(kind.tag());
}

pub fn hash_region_kind(hash: &mut CanonicalHasher, value: RegionKind) {
    hash.tag(match value {
        RegionKind::Library => 1,
        RegionKind::Hand => 2,
        RegionKind::Graveyard => 3,
        RegionKind::Battlefield => 4,
        RegionKind::Stack => 5,
        RegionKind::Exile => 6,
        RegionKind::Command => 7,
        RegionKind::Ante => 8,
    });
}

pub fn hash_duration_kind(hash: &mut CanonicalHasher, value: &DurationKind) {
    match value {
        DurationKind::UntilNextTurn { player } => {
            hash.tag(8);
            hash_duration_player(hash, *player);
        }
        DurationKind::DuringNextTurn { capture } => {
            hash.tag(9);
            hash.u32(u32::from(*capture));
        }
        DurationKind::UntilOccurrence(event) => {
            hash.tag(29);
            hash.tag(event.tag());
        }
        DurationKind::UntilEndOfTurn => hash.tag(1),
        DurationKind::UntilEndOfCombat => hash.tag(2),
        DurationKind::WhileSource => hash.tag(3),
        DurationKind::Permanent => hash.tag(4),
        DurationKind::WhileSourceRemainsTapped => hash.tag(5),
        DurationKind::WhileConditions(conditions) => {
            hash.tag(6);
            super::hash_len(hash, conditions.len());
            for condition in conditions {
                hash_duration_condition(hash, *condition);
            }
        }
        DurationKind::UntilNextStep { player, step } => {
            hash.tag(7);
            hash_duration_player(hash, *player);
            hash_duration_step(hash, *step);
        }
    }
}

pub fn hash_duration_condition(hash: &mut CanonicalHasher, value: crate::DurationCondition) {
    match value {
        crate::DurationCondition::ObjectIsTapped { object } => {
            hash.tag(1);
            hash_duration_object(hash, object);
        }
        crate::DurationCondition::ObjectControlledBy { object, player } => {
            hash.tag(2);
            hash_duration_object(hash, object);
            hash_duration_player(hash, player);
        }
        crate::DurationCondition::ObjectHasCounter { object, counter } => {
            hash.tag(4);
            hash_duration_object(hash, object);
            hash.tag(counter.tag());
        }
        crate::DurationCondition::ObjectInState { object, fact } => {
            hash.tag(5);
            hash_duration_object(hash, object);
            hash.tag(fact.tag());
        }
        crate::DurationCondition::CompareCharacteristics {
            left_object,
            left,
            comparison,
            right_object,
            right,
        } => {
            hash.tag(3);
            hash_duration_object(hash, left_object);
            hash.tag(match left {
                crate::DurationCharacteristic::Power => 1,
            });
            hash.tag(match comparison {
                crate::DurationComparison::LessThanOrEqual => 1,
            });
            hash_duration_object(hash, right_object);
            hash.tag(match right {
                crate::DurationCharacteristic::Power => 1,
            });
        }
    }
}

pub fn hash_duration_player(hash: &mut CanonicalHasher, value: crate::DurationPlayer) {
    hash.tag(match value {
        crate::DurationPlayer::EffectController => 1,
        crate::DurationPlayer::PermittedPlayer => 2,
    });
}

pub fn hash_duration_step(hash: &mut CanonicalHasher, value: crate::DurationStep) {
    hash.tag(value.tag());
}

fn hash_duration_object(hash: &mut CanonicalHasher, value: crate::DurationObject) {
    hash.tag(match value {
        crate::DurationObject::Source => 1,
        crate::DurationObject::Affected => 2,
    });
}

pub fn hash_schedule_boundary_kind(hash: &mut CanonicalHasher, value: ScheduleBoundaryKind) {
    hash.tag(value.tag());
}

pub fn hash_value_type(hash: &mut CanonicalHasher, value: ValueType) {
    hash.tag(match value {
        ValueType::Bool => 1,
        ValueType::Int => 2,
        ValueType::Player => 3,
        ValueType::Object => 4,
        ValueType::ObjectSet => 5,
        ValueType::Region => 6,
        ValueType::Definition => 7,
        ValueType::Ability => 8,
        ValueType::Target => 9,
        ValueType::TargetSet => 10,
        ValueType::Cost => 11,
        ValueType::Payment => 12,
        ValueType::Characteristics => 13,
        ValueType::Duration => 14,
        ValueType::EventProposal => 15,
        ValueType::EventSet => 16,
        ValueType::DecisionOptionSet => 17,
        ValueType::Visibility => 18,
        ValueType::Unit => 19,
        ValueType::PlayerSet => 20,
        ValueType::ScheduleBoundary => 21,
        ValueType::Subtype => 22,
        ValueType::DamageResult => 23,
        ValueType::EntryValueDomain => 24,
        ValueType::VoteDomain => 30,
        ValueType::CapturedRule => 25,
        ValueType::CombatMembership => 26,
        ValueType::CardName => 27,
        ValueType::Color => 28,
        ValueType::BasicLandType => 29,
        ValueType::CounterKind => 31,
    });
}

pub fn hash_capture_kind(hash: &mut CanonicalHasher, value: CaptureKind) {
    hash.tag(match value {
        CaptureKind::SourceAtCreation => 1,
        CaptureKind::ControllerAtCreation => 2,
        CaptureKind::LockedTarget => 3,
        CaptureKind::LastKnownReference => 4,
        CaptureKind::ChosenValue => 5,
        CaptureKind::LinkedAbility => 6,
    });
}

pub fn hash_selector_kind(hash: &mut CanonicalHasher, value: SelectorKind) {
    hash.tag(value.tag());
}

pub fn hash_proposal_kind(hash: &mut CanonicalHasher, value: ProposalKind) {
    hash.tag(value.tag());
}

pub fn hash_query_kind<Q: Copy + vizier_core::CanonicalEncode>(
    hash: &mut CanonicalHasher,
    value: Q,
) {
    value.encode_canonical(hash);
}

pub fn hash_decision_kind(hash: &mut CanonicalHasher, value: DecisionKind) {
    hash.tag(match value {
        DecisionKind::ChooseOne => 1,
        DecisionKind::ChooseMany => 2,
        DecisionKind::Order => 3,
        DecisionKind::Divide => 4,
        DecisionKind::NameValue => 5,
        DecisionKind::NameCard => 6,
        DecisionKind::Color => 7,
        DecisionKind::Boolean => 8,
        DecisionKind::BasicLandType => 9,
        DecisionKind::CreatureType => 10,
        DecisionKind::LandType => 11,
        DecisionKind::CounterKind => 12,
        DecisionKind::Branch => 13,
        DecisionKind::Player => 29,
        DecisionKind::PlayerAtRandom => 37,
        DecisionKind::CardType => 38,
    });
}

pub fn hash_iteration_authority(hash: &mut CanonicalHasher, value: IterationAuthority) {
    hash.tag(match value {
        IterationAuthority::FiniteCollection => 1,
        IterationAuthority::MonotonicMeasure => 2,
        IterationAuthority::PlayerShortcut => 3,
        IterationAuthority::GameLoopResolver => 4,
    });
}

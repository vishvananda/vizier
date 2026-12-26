//! Canonical typed creation with a copiable keyword exception and locked delayed move.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ScheduleBoundaryKind, ValueType,
};
/// One exception to the copiable values of a copy (707.9). Each change
/// takes its values from the token definition's field that it names, so a
/// printed combination needs no variant of its own. A definition lists its
/// changes once each, in the order of this declaration, which is the order in
/// which they apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CopyChange {
    /// The copy lacks the definition's supertypes.
    RemoveSupertypes,
    AddSupertypes,
    /// The definition's card types replace the copied ones (205.1a).
    SetCardTypes,
    AddCardTypes,
    /// The definition's subtypes replace the copied creature types (205.1a).
    SetCreatureTypes,
    /// The definition's creature types are added (205.1b).
    AddCreatureTypes,
    /// The definition's artifact types replace the copied ones (205.1a).
    SetArtifactTypes,
    SetColors,
    AddColors,
    /// The definition's power and toughness replace the copied ones.
    SetPowerToughness,
    /// The copy also has the definition's keywords and abilities.
    AddAbilities,
    /// The definition's name replaces the copied name.
    SetName,
}

impl CopyChange {
    /// The stable wire and hash tag.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::RemoveSupertypes => 1,
            Self::AddSupertypes => 2,
            Self::AddCardTypes => 3,
            Self::SetCreatureTypes => 4,
            Self::AddCreatureTypes => 5,
            Self::SetColors => 6,
            Self::AddColors => 7,
            Self::SetPowerToughness => 8,
            Self::AddAbilities => 9,
            Self::SetName => 10,
            Self::SetCardTypes => 11,
            Self::SetArtifactTypes => 41,
        }
    }

    /// Decode a tag. An unknown number names no change.
    #[must_use]
    pub fn from_tag(tag: u8) -> Option<Self> {
        [
            Self::RemoveSupertypes,
            Self::AddSupertypes,
            Self::SetCardTypes,
            Self::AddCardTypes,
            Self::SetCreatureTypes,
            Self::AddCreatureTypes,
            Self::SetArtifactTypes,
            Self::SetColors,
            Self::AddColors,
            Self::SetPowerToughness,
            Self::AddAbilities,
            Self::SetName,
        ]
        .into_iter()
        .find(|change| change.tag() == tag)
    }
}

#[must_use]
pub fn program(
    keyword: i64,
    loses_soulbond: bool,
    boundary_value: ScheduleBoundaryKind,
    kind: ProgramKind,
) -> Program {
    let source = Register::new(0, ValueType::Object);
    let definition = Register::new(1, ValueType::Definition);
    let controller = Register::new(2, ValueType::Player);
    let ability = Register::new(3, ValueType::Ability);
    let added = Register::new(4, ValueType::Int);
    let removed = Register::new(5, ValueType::Bool);
    let boundary = Register::new(6, ValueType::ScheduleBoundary);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![source, definition, controller, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::TokenCopyWithKeywordException,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: added,
                value: keyword,
            },
            Operation::ConstBool {
                out: removed,
                value: loses_soulbond,
            },
            Operation::ConstScheduleBoundary {
                out: boundary,
                value: boundary_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::TokenCopyWithKeywordException,
                inputs: vec![
                    source, definition, controller, added, removed, ability, boundary,
                ],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// One copy of the activating source, using the existing counted copy proposal.
#[must_use]
pub fn plain_source_copy() -> Program {
    use vizier_rules::ProposalKind;
    let source = Register::new(0, ValueType::Object);
    let definition = Register::new(1, ValueType::Definition);
    let controller = Register::new(2, ValueType::Player);
    let count = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, definition, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CreateTokenProposal]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateTokenCopy,
                inputs: vec![source, definition, controller, count],
            },
            Operation::Return,
        ],
    }
}

/// Keep the copy source distinct from an object selected to pay the cost.
pub const EXPLICIT_SOURCE: vizier_rules::CaptureSpec = vizier_rules::CaptureSpec {
    tag: u16::MAX - 3,
    kind: vizier_rules::CaptureKind::SourceAtCreation,
    value_type: ValueType::Object,
};

pub fn capture_source(body: &mut Program) {
    body.captures.push(EXPLICIT_SOURCE);
    body.operations.insert(
        0,
        Operation::Capture {
            capture_tag: EXPLICIT_SOURCE.tag,
            value: Register::new(0, ValueType::Object),
        },
    );
}

fn paid_discard(ability: &crate::AbilityDefinition) -> bool {
    ability.kind == crate::AbilityKind::Activated
        && ability.additional_costs == [crate::AdditionalCostDefinition::DiscardChosenCard]
}

#[must_use]
pub fn plain_for(ability: &crate::AbilityDefinition) -> Program {
    let mut body = plain_source_copy();
    if paid_discard(ability) {
        capture_source(&mut body);
    }
    body
}

/// Decode only the canonical program for the caller's source and schedule.
#[must_use]
pub fn decode_keyword(
    caller: &crate::AbilityDefinition,
    body: &Program,
    boundary: ScheduleBoundaryKind,
) -> Option<(crate::GrantedKeyword, bool)> {
    let kind = match caller.kind {
        crate::AbilityKind::Activated => ProgramKind::Resolution,
        crate::AbilityKind::Triggered => ProgramKind::TriggerResolution,
        crate::AbilityKind::Static | crate::AbilityKind::Spell => return None,
    };
    let captured = paid_discard(caller);
    let [
        Operation::ConstInt { value: tag, .. },
        Operation::ConstBool { value: removed, .. },
        ..,
    ] = body.operations.get(usize::from(captured)..)?
    else {
        return None;
    };
    let keyword = crate::GrantedKeyword::from_runtime_tag(*tag)?;
    let mut expected = program(keyword.runtime_tag(), *removed, boundary, kind);
    if captured {
        capture_source(&mut expected);
    }
    (*body == expected).then_some((keyword, *removed))
}

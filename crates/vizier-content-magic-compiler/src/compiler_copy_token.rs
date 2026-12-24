//! Lower a non-target copy with fixed base characteristics through shared effect IR.
use crate::{AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, TokenSpec};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyTokenSpec {
    pub token: TokenSpec,
    pub exception: CopyTokenException,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CopyTokenException {
    BaseStats {
        power: i64,
        toughness: i64,
    },
    /// Replace colors, add the token definition's subtypes, omit mana cost and
    /// set base power and toughness (Eternalize).
    TokenCharacteristics {
        power: i64,
        toughness: i64,
    },
    Embalm,
    Squad(crate::SquadCost<crate::ManaCostExpr>),
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::Primitive(EffectPrimitive::Copy { subject, copy })] = spec.effects.as_slice()
    else {
        return None;
    };
    if *subject != EffectRecipient::Source
        && matches!(
            copy.exception,
            CopyTokenException::Embalm | CopyTokenException::Squad(_)
        )
    {
        return None;
    }
    let (copied_power, copied_toughness, action) = match copy.exception {
        CopyTokenException::BaseStats { power, toughness } => (power, toughness, ActionKind::Copy),
        CopyTokenException::TokenCharacteristics { power, toughness } => {
            (power, toughness, ActionKind::InstantiateCopy)
        }
        CopyTokenException::Embalm => return Some(crate::compiler_embalm::program()),
        CopyTokenException::Squad(_) => return crate::compiler_squad::lower(spec),
    };
    program(
        *subject,
        action,
        copied_power,
        copied_toughness,
        spec.kind == crate::AbilityKind::Triggered,
    )
}

/// The token carries the copy's exceptions. The object and the controller
/// are bound by the program frame when the ability resolves.
pub(crate) fn program(
    subject: EffectRecipient,
    action: ActionKind,
    copied_power: i64,
    copied_toughness: i64,
    triggered: bool,
) -> Option<Program> {
    let source = Register::new(0, ValueType::Object);
    let token = Register::new(1, ValueType::Definition);
    let controller = Register::new(2, ValueType::Player);
    let power = Register::new(3, ValueType::Int);
    let toughness = Register::new(4, ValueType::Int);
    let attached = Register::new(5, ValueType::Object);
    let (copied_object, required_capabilities, mut operations) = match subject {
        EffectRecipient::Source => (
            source,
            std::collections::BTreeSet::from([
                Capability::CoreAction(action),
                Capability::CreateTokenProposal,
            ]),
            Vec::new(),
        ),
        EffectRecipient::AttachedObject => (
            attached,
            std::collections::BTreeSet::from([
                Capability::CoreAction(action),
                Capability::CreateTokenProposal,
                Capability::StateQuery,
            ]),
            vec![Operation::Query {
                out: attached,
                kind: QueryKind::AttachedObject,
                inputs: vec![source],
            }],
        ),
        _ => return None,
    };
    operations.extend([
        Operation::ConstInt {
            out: power,
            value: copied_power,
        },
        Operation::ConstInt {
            out: toughness,
            value: copied_toughness,
        },
        Operation::ApplyAction {
            kind: action,
            inputs: vec![copied_object, token, controller, power, toughness],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![source, token, controller],
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(EffectPrimitive::Copy { subject, copy }) = effect else {
        return false;
    };
    let (power, toughness, label) = match copy.exception {
        CopyTokenException::BaseStats { power, toughness } => {
            (power, toughness, &b"copy-object-base-stats-v1"[..])
        }
        CopyTokenException::TokenCharacteristics { power, toughness } => (
            power,
            toughness,
            &b"copy-object-token-characteristics-v1"[..],
        ),
        CopyTokenException::Embalm => {
            hash.bytes(b"copy-object-embalm-v1");
            crate::hash::hash_effect_recipient(hash, *subject);
            crate::hash::hash_token_spec(
                hash,
                &crate::ResolutionNumberExpression::Constant(1),
                &copy.token,
            );
            return true;
        }
        CopyTokenException::Squad(_) => return crate::compiler_squad::hash_effect(hash, effect),
    };
    hash.bytes(label);
    crate::hash::hash_effect_spec(
        hash,
        &EffectSpec::CreateToken {
            count: crate::ResolutionNumberExpression::Constant(1),
            token: copy.token.clone(),
        },
    );
    crate::hash::hash_effect_recipient(hash, *subject);
    hash.i64(power);
    hash.i64(toughness);
    true
}

pub(crate) fn creature(power: i64, toughness: i64) -> TokenSpec {
    crate::TokenSpec {
        mana_cost: None,
        name: "Copy Token".to_owned(),
        transform_into: None,
        entry_mode: crate::TokenEntryMode::Standard,
        copy_target: true,
        colors: Vec::new(),
        supertypes: Vec::new(),
        permanent_types: vec![crate::PermanentType::Creature],
        subtypes: Vec::new(),
        power,
        toughness,
        loyalty: None,
        keywords: Vec::new(),
        abilities: Vec::new(),
        abilities_as_sentence: false,
        ability_identities: std::collections::BTreeMap::default(),
        self_reference_is_creature: false,
        copy_changes: Vec::new(),
        named_card: false,
        size_at_creation: [false; 2],
    }
}

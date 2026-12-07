use std::collections::BTreeSet;
pub(super) use vizier_content_codec::program::{decode_capabilities, encode_capabilities};
use vizier_content_codec::program::{
    decode_capability, decode_program_kind as program_kind, decode_proposal_kind as proposal_kind,
    decode_value_type as value_type, encode_capability, program_kind_tag, proposal_kind_tag,
    value_type_tag,
};

use vizier_rules::{
    NativeSignature, NativeSuspension, NativeVisibility, ProgramKind, ProposalKind, QueryKind,
    Ruleset, RulesetBuilder, SemanticDescriptor, SemanticNamespace, ValueType,
};

use super::ArtifactError;
use super::codec::{Decoder, Encoder};

pub(super) fn encode(ruleset: &Ruleset) -> Result<Vec<u8>, ArtifactError> {
    let mut encoder = Encoder::default();
    encoder.u32(ruleset.version());
    encode_capabilities(&mut encoder, ruleset.capabilities())?;
    encoder.len(ruleset.semantics().len())?;
    for semantic in ruleset.semantics() {
        encoder.u8(namespace_tag(semantic.namespace));
        encoder.string(&semantic.external_id)?;
        encoder.u32(semantic.schema_version);
        encoder.hash(semantic.content_hash);
        encode_capabilities(&mut encoder, &semantic.required_capabilities)?;
    }
    encoder.len(ruleset.native_registry().iter().count())?;
    for (operation_id, signature) in ruleset.native_registry().iter() {
        encoder.u32(operation_id);
        encode_signature(&mut encoder, signature)?;
    }
    Ok(encoder.finish())
}

pub(super) fn decode(bytes: &[u8]) -> Result<Ruleset, ArtifactError> {
    let mut decoder = Decoder::new(bytes)?;
    let version = decoder.u32()?;
    let capabilities = decode_capabilities(&mut decoder)?;
    let semantics = decoder.vec(decode_semantic)?;
    let native_operations = decoder.vec(|decoder| {
        let operation_id = decoder.u32()?;
        Ok((operation_id, decode_signature(decoder)?))
    })?;
    decoder.finish()?;

    let mut builder = RulesetBuilder::new(version);
    for capability in capabilities {
        builder.provide_capability(capability);
    }
    for semantic in semantics {
        builder.register_semantic(semantic)?;
    }
    for (operation_id, signature) in native_operations {
        builder.register_native(operation_id, signature)?;
    }
    builder.freeze().map_err(Into::into)
}

fn encode_signature(
    encoder: &mut Encoder,
    signature: &NativeSignature,
) -> Result<(), ArtifactError> {
    encode_value_types(encoder, &signature.inputs)?;
    encoder.option(signature.output.as_ref(), |encoder, value| {
        encoder.u8(value_type_tag(*value));
        Ok(())
    })?;
    encode_capability(encoder, signature.capability);
    encode_capabilities(encoder, &signature.required_capabilities)?;
    encoder.u32(signature.semantic_version);
    encoder.string(&signature.provenance)?;
    encode_set(
        encoder,
        &signature.allowed_program_kinds,
        |encoder, value| {
            encoder.u8(program_kind_tag(*value));
            Ok(())
        },
    )?;
    encode_set(encoder, &signature.allowed_queries, |encoder, value| {
        encoder.u8(query_kind_tag(*value));
        Ok(())
    })?;
    encode_set(encoder, &signature.allowed_proposals, |encoder, value| {
        encoder.u8(proposal_kind_tag(*value));
        Ok(())
    })?;
    encoder.u8(match signature.visibility {
        NativeVisibility::PublicOnly => 1,
        NativeVisibility::ControllerPrivate => 2,
        NativeVisibility::RulesAuthority => 3,
    });
    encoder.u8(match signature.suspension {
        NativeSuspension::Never => 1,
        NativeSuspension::TypedContinuation => 2,
    });
    encoder.u64(signature.base_work);
    encoder.u64(signature.per_item_work);
    encoder.u16(signature.codec_version);
    Ok(())
}

fn decode_signature(decoder: &mut Decoder<'_>) -> Result<NativeSignature, ArtifactError> {
    Ok(NativeSignature {
        inputs: decode_value_types(decoder)?,
        output: decoder.option(|decoder| decode_value_type(decoder.u8()?))?,
        capability: decode_capability(decoder)?,
        required_capabilities: decode_capabilities(decoder)?,
        semantic_version: decoder.u32()?,
        provenance: decoder.string()?,
        allowed_program_kinds: decoder
            .vec(|decoder| decode_program_kind(decoder.u8()?))?
            .into_iter()
            .collect(),
        allowed_queries: decoder
            .vec(|decoder| decode_query_kind(decoder.u8()?))?
            .into_iter()
            .collect(),
        allowed_proposals: decoder
            .vec(|decoder| decode_proposal_kind(decoder.u8()?))?
            .into_iter()
            .collect(),
        visibility: match decoder.u8()? {
            1 => NativeVisibility::PublicOnly,
            2 => NativeVisibility::ControllerPrivate,
            3 => NativeVisibility::RulesAuthority,
            tag => return Err(unknown("native_visibility", tag)),
        },
        suspension: match decoder.u8()? {
            1 => NativeSuspension::Never,
            2 => NativeSuspension::TypedContinuation,
            tag => return Err(unknown("native_suspension", tag)),
        },
        base_work: decoder.u64()?,
        per_item_work: decoder.u64()?,
        codec_version: decoder.u16()?,
    })
}

fn decode_semantic(decoder: &mut Decoder<'_>) -> Result<SemanticDescriptor, ArtifactError> {
    Ok(SemanticDescriptor {
        namespace: decode_namespace(decoder.u8()?)?,
        external_id: decoder.string()?,
        schema_version: decoder.u32()?,
        content_hash: decoder.hash()?,
        required_capabilities: decode_capabilities(decoder)?,
    })
}

fn encode_value_types(encoder: &mut Encoder, values: &[ValueType]) -> Result<(), ArtifactError> {
    encoder.len(values.len())?;
    for value in values {
        encoder.u8(value_type_tag(*value));
    }
    Ok(())
}

fn decode_value_types(decoder: &mut Decoder<'_>) -> Result<Vec<ValueType>, ArtifactError> {
    decoder.vec(|decoder| decode_value_type(decoder.u8()?))
}

fn encode_set<T>(
    encoder: &mut Encoder,
    values: &BTreeSet<T>,
    mut encode: impl FnMut(&mut Encoder, &T) -> Result<(), ArtifactError>,
) -> Result<(), ArtifactError> {
    encoder.len(values.len())?;
    for value in values {
        encode(encoder, value)?;
    }
    Ok(())
}

const fn namespace_tag(value: SemanticNamespace) -> u8 {
    match value {
        SemanticNamespace::Supertype => 1,
        SemanticNamespace::CardType => 2,
        SemanticNamespace::Subtype => 3,
        SemanticNamespace::KeywordAbility => 4,
        SemanticNamespace::Mechanic => 5,
        SemanticNamespace::CardName => 6,
    }
}

fn decode_namespace(tag: u8) -> Result<SemanticNamespace, ArtifactError> {
    Ok(match tag {
        1 => SemanticNamespace::Supertype,
        2 => SemanticNamespace::CardType,
        3 => SemanticNamespace::Subtype,
        4 => SemanticNamespace::KeywordAbility,
        5 => SemanticNamespace::Mechanic,
        6 => SemanticNamespace::CardName,
        _ => return Err(unknown("semantic_namespace", tag)),
    })
}

pub(super) const fn query_kind_tag(value: QueryKind) -> u8 {
    value.tag()
}

pub(super) fn decode_query_kind(tag: u8) -> Result<QueryKind, ArtifactError> {
    QueryKind::from_tag(tag).ok_or_else(|| unknown("query_kind", tag))
}

fn unknown(kind: &'static str, tag: u8) -> ArtifactError {
    ArtifactError::UnknownTag {
        kind,
        tag: u32::from(tag),
    }
}

fn decode_program_kind(tag: u8) -> Result<ProgramKind, ArtifactError> {
    Ok(program_kind(tag)?)
}

fn decode_proposal_kind(tag: u8) -> Result<ProposalKind, ArtifactError> {
    Ok(proposal_kind(tag)?)
}

fn decode_value_type(tag: u8) -> Result<ValueType, ArtifactError> {
    Ok(value_type(tag)?)
}

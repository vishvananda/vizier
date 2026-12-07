use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;
use crate::syntax::{Statement, Token, TokenValue};

use super::{invalid_at, token_word, zone_kind};

pub(super) fn has_oracle_id(statements: &[Statement]) -> bool {
    statements.iter().any(|statement| {
        statement.head.windows(2).any(|pair| {
            matches!(token_word(pair.first()), Some("card" | "cast"))
                && token_word(pair.get(1)) == Some("oracle")
        }) || statement.children.as_deref().is_some_and(has_oracle_id)
    })
}

pub(super) fn require_oracle_ids(
    state: &proto::StateDescriptor,
    actions: &[proto::Action],
) -> Result<(), ComplianceError> {
    let named_card = state.objects.iter().any(|object| {
        matches!(
            object
                .definition
                .as_ref()
                .and_then(|definition| definition.kind.as_ref()),
            Some(proto::definition_ref::Kind::OracleName(_))
        )
    });
    let named_cast = actions.iter().any(|action| {
        let Some(proto::action::Kind::Cast(cast)) = &action.kind else {
            return false;
        };
        matches!(
            cast.source.as_ref().and_then(|source| source.kind.as_ref()),
            Some(proto::object_source_ref::Kind::Definition(
                proto::DefinitionRef {
                    kind: Some(proto::definition_ref::Kind::OracleName(_)),
                }
            ))
        )
    });
    if named_card || named_cast {
        return Err(ComplianceError::invalid(
            "compliance version 5 requires Oracle IDs for direct card references",
        ));
    }
    Ok(())
}

pub(super) fn parse_player_oracle_ref(
    tokens: &[Token],
    statement: &Statement,
) -> Result<proto::DefinitionRef, ComplianceError> {
    if tokens.len() != 2 || token_word(tokens.first()) != Some("oracle") {
        return Err(invalid_at(
            &statement.span,
            "expected oracle followed by a quoted Oracle UUID",
        ));
    }
    parse_oracle_id(tokens.get(1), statement)
}

pub(super) fn parse_oracle_id(
    token: Option<&Token>,
    statement: &Statement,
) -> Result<proto::DefinitionRef, ComplianceError> {
    let Some(TokenValue::String(id)) = token.map(|token| &token.value) else {
        return Err(invalid_at(&statement.span, "expected quoted Oracle UUID"));
    };
    if id.len() != 36
        || !id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_digit() || (b'a'..=b'f').contains(&b)
            }
        })
    {
        return Err(invalid_at(
            &statement.span,
            "Oracle ID must be a lowercase canonical UUID",
        ));
    }
    crate::oracle_identity::validate(id)?;
    Ok(proto::DefinitionRef {
        kind: Some(proto::definition_ref::Kind::OracleId(id.clone())),
    })
}

pub(super) fn parse_definition_ref(
    token: Option<&Token>,
    statement: &Statement,
) -> Result<proto::DefinitionRef, ComplianceError> {
    let kind = match token.map(|token| &token.value) {
        Some(TokenValue::String(name)) => proto::definition_ref::Kind::OracleName(name.clone()),
        Some(TokenValue::Definition(alias)) => {
            proto::definition_ref::Kind::LocalAlias(alias.clone())
        }
        _ => {
            return Err(invalid_at(
                &statement.span,
                "expected a canonical card name or @ definition",
            ));
        }
    };
    Ok(proto::DefinitionRef { kind: Some(kind) })
}

pub(super) fn parse_zone_ref(
    tokens: &[Token],
    statement: &Statement,
) -> Result<proto::ZoneRef, ComplianceError> {
    let words = tokens
        .iter()
        .filter_map(|token| token.value.text())
        .filter(|value| *value != ".")
        .collect::<Vec<_>>();
    let (player, name) = match words.as_slice() {
        [name] => (None, *name),
        [player, name] => (Some((*player).to_owned()), *name),
        _ => return Err(invalid_at(&statement.span, "invalid zone reference")),
    };
    Ok(proto::ZoneRef {
        kind: zone_kind(name, statement)?.into(),
        player,
        team: None,
        extension_key: None,
    })
}

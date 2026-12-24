use super::{
    ComplianceError, SourceSpan, Statement, Token, TokenValue, invalid_at, parse_definition_ref,
    parse_oracle_id, proto, token_alias, token_integer, token_string, token_word,
};

pub(super) struct Cursor<'a> {
    tokens: &'a [Token],
    index: usize,
    statement_span: &'a SourceSpan,
}

impl<'a> Cursor<'a> {
    pub(super) const fn new(tokens: &'a [Token], statement_span: &'a SourceSpan) -> Self {
        Self {
            tokens,
            index: 0,
            statement_span,
        }
    }

    pub(super) fn span(&self) -> &SourceSpan {
        self.tokens
            .get(self.index)
            .map_or(self.statement_span, |token| &token.span)
    }

    pub(super) fn done(&self) -> bool {
        self.index == self.tokens.len()
    }

    pub(super) fn finish(&self) -> Result<(), ComplianceError> {
        if self.done() {
            Ok(())
        } else {
            Err(invalid_at(self.span(), "unexpected trailing action input"))
        }
    }

    pub(super) fn word(&mut self) -> Result<&'a str, ComplianceError> {
        let value = token_word(self.tokens.get(self.index))
            .ok_or_else(|| invalid_at(self.span(), "expected an identifier"))?;
        self.index += 1;
        Ok(value)
    }

    pub(super) fn expect_word(&mut self, expected: &str) -> Result<(), ComplianceError> {
        let actual = self.word()?;
        if actual == expected {
            Ok(())
        } else {
            Err(invalid_at(
                self.span(),
                format!("expected {expected}, found {actual}"),
            ))
        }
    }

    pub(super) fn alias(&mut self) -> Result<&'a str, ComplianceError> {
        let value = token_alias(self.tokens.get(self.index))
            .ok_or_else(|| invalid_at(self.span(), "expected an object alias"))?;
        self.index += 1;
        Ok(value)
    }

    pub(super) fn integer(&mut self) -> Result<i64, ComplianceError> {
        let value = token_integer(self.tokens.get(self.index))
            .ok_or_else(|| invalid_at(self.span(), "expected an integer"))?;
        self.index += 1;
        Ok(value)
    }

    pub(super) fn symbol(&mut self, expected: &str) -> Result<(), ComplianceError> {
        if self.peek_symbol(expected) {
            self.index += 1;
            Ok(())
        } else {
            Err(invalid_at(self.span(), format!("expected {expected}")))
        }
    }

    pub(super) fn peek_symbol(&self, expected: &str) -> bool {
        matches!(self.tokens.get(self.index).map(|token| &token.value), Some(TokenValue::Symbol(value)) if *value == expected)
    }

    pub(super) fn peek_word(&self) -> Option<&'a str> {
        token_word(self.tokens.get(self.index))
    }

    pub(super) fn word_at(&self, offset: usize) -> Option<&'a str> {
        token_word(self.tokens.get(self.index + offset))
    }

    pub(super) fn string(&mut self) -> Result<&'a str, ComplianceError> {
        let value = token_string(self.tokens.get(self.index))
            .ok_or_else(|| invalid_at(self.span(), "expected a quoted name"))?;
        self.index += 1;
        Ok(value)
    }

    pub(super) fn object_ref(&mut self) -> Result<String, ComplianceError> {
        let alias = token_alias(self.tokens.get(self.index))
            .ok_or_else(|| invalid_at(self.span(), "expected an object alias"))?;
        self.index += 1;
        Ok(alias.to_owned())
    }

    pub(super) fn oracle_source(&mut self) -> Result<proto::ObjectSourceRef, ComplianceError> {
        self.expect_word("oracle")?;
        let statement = Statement {
            head: Vec::new(),
            children: None,
            span: self.span().clone(),
        };
        let definition = parse_oracle_id(self.tokens.get(self.index), &statement)?;
        self.index += 1;
        Ok(proto::ObjectSourceRef {
            kind: Some(proto::object_source_ref::Kind::Definition(definition)),
        })
    }

    pub(super) fn object_source(&mut self) -> Result<proto::ObjectSourceRef, ComplianceError> {
        let kind = match self.tokens.get(self.index).map(|token| &token.value) {
            Some(TokenValue::Alias(alias)) => proto::object_source_ref::Kind::Object(alias.clone()),
            Some(TokenValue::String(_) | TokenValue::Definition(_)) => {
                proto::object_source_ref::Kind::Definition(parse_definition_ref(
                    self.tokens.get(self.index),
                    &Statement {
                        head: Vec::new(),
                        children: None,
                        span: self.span().clone(),
                    },
                )?)
            }
            _ => {
                return Err(invalid_at(
                    self.span(),
                    "expected a spell object or definition",
                ));
            }
        };
        self.index += 1;
        Ok(proto::ObjectSourceRef { kind: Some(kind) })
    }

    pub(super) fn target(&mut self) -> Result<proto::TargetRef, ComplianceError> {
        let token = self
            .tokens
            .get(self.index)
            .ok_or_else(|| invalid_at(self.span(), "expected a target"))?;
        let kind = match &token.value {
            TokenValue::Alias(alias) => proto::target_ref::Kind::Object(alias.clone()),
            TokenValue::Word(player) => proto::target_ref::Kind::Player(player.clone()),
            _ => {
                return Err(invalid_at(
                    &token.span,
                    "expected a player or object target",
                ));
            }
        };
        self.index += 1;
        Ok(proto::TargetRef { kind: Some(kind) })
    }

    pub(super) fn alias_list(&mut self) -> Result<Vec<String>, ComplianceError> {
        self.symbol("[")?;
        let mut values = Vec::new();
        while !self.peek_symbol("]") {
            values.push(self.alias()?.to_owned());
            if self.peek_symbol(",") {
                self.symbol(",")?;
            } else {
                break;
            }
        }
        self.symbol("]")?;
        Ok(values)
    }

    pub(super) fn remaining(&self) -> &'a [Token] {
        &self.tokens[self.index..]
    }

    pub(super) fn consume_remaining(&mut self) {
        self.index = self.tokens.len();
    }
}

//! Lower printed power and toughness through the shared numeric representation.
use super::{CatalogError, NumberExpr};
use crate::NumberVariable;

/// Printed loyalty. A starting loyalty of X is the value that the cast
/// announced for {X} (rules 107.3 and 306.5b).
pub(super) fn parse_loyalty(value: Option<&str>) -> Result<Option<NumberExpr>, CatalogError> {
    match value {
        Some("X") => Ok(Some(NumberExpr::Variable(NumberVariable::ChosenX))),
        Some(_) | None => parse_number(value),
    }
}

pub(super) fn parse_number(value: Option<&str>) -> Result<Option<NumberExpr>, CatalogError> {
    value.map(parse_number_expression).transpose()
}

fn parse_number_expression(value: &str) -> Result<NumberExpr, CatalogError> {
    if let Some((left, right)) = value.split_once('+') {
        return Ok(NumberExpr::Add(
            Box::new(parse_number_expression(left)?),
            Box::new(parse_number_expression(right)?),
        ));
    }
    if let Some((left, right)) = value
        .char_indices()
        .skip(1)
        .find_map(|(index, character)| (character == '-').then(|| value.split_at(index)))
    {
        return Ok(NumberExpr::Subtract(
            Box::new(parse_number_expression(left)?),
            Box::new(parse_number_expression(&right[1..])?),
        ));
    }
    let mut terms = value.split('+');
    let first = parse_number_term(terms.next().ok_or(CatalogError::UnsupportedNumberExpr)?)?;
    terms.try_fold(first, |left, term| {
        Ok(NumberExpr::Add(
            Box::new(left),
            Box::new(parse_number_term(term)?),
        ))
    })
}

fn parse_number_term(value: &str) -> Result<NumberExpr, CatalogError> {
    match value {
        "*" => Ok(NumberExpr::Variable(NumberVariable::Star)),
        "" => Err(CatalogError::UnsupportedNumberExpr),
        value => value
            .parse()
            .map(NumberExpr::Constant)
            .map_err(|_| CatalogError::UnsupportedNumberExpr),
    }
}

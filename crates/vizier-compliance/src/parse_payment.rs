//! The payment actions a case can take at a payment prompt.

use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{Cursor, invalid_at};
use crate::{ComplianceError, SourceSpan};

pub(super) fn parse_payment(
    cursor: &mut Cursor<'_>,
) -> Result<proto::ChoosePaymentAction, ComplianceError> {
    let choice = match cursor.word()? {
        "assist" => proto::choose_payment_action::Choice::Assist(cursor.word()?.to_owned()),
        "contribute" => proto::choose_payment_action::Choice::Contribute(cursor.integer()?),
        "splice" => proto::choose_payment_action::Choice::Splice(proto::SplicePayment {
            source: cursor.object_ref()?,
            ability_ordinal: 0,
        }),
        "auto" => proto::choose_payment_action::Choice::AutoPay(true),
        "commit" => proto::choose_payment_action::Choice::Commit(true),
        "cancel" => proto::choose_payment_action::Choice::Cancel(true),
        "activate" => {
            let source = cursor.object_ref()?;
            if cursor.peek_word() == Some("sacrificing") {
                cursor.expect_word("sacrificing")?;
                let permanent = cursor.object_ref()?;
                let mut choices = None;
                if cursor.peek_word() == Some("producing") {
                    cursor.expect_word("producing")?;
                    choices = Some(proto::ChoiceSet {
                        choices: super::action_values::produced_kinds(cursor)?,
                        ..proto::ChoiceSet::default()
                    });
                }
                proto::choose_payment_action::Choice::ActivateSacrificing(
                    proto::SacrificingManaPayment {
                        source,
                        permanent,
                        choices,
                    },
                )
            } else {
                proto::choose_payment_action::Choice::ActivateSource(source)
            }
        }
        "activate_special" => proto::choose_payment_action::Choice::ActivateSpecial(true),
        "remove" => {
            let counter = cursor.string()?.to_owned();
            cursor.expect_word("from")?;
            proto::choose_payment_action::Choice::RemoveCounter(proto::CounterPayment {
                permanent: cursor.object_ref()?,
                counter,
            })
        }
        "spend" => {
            let span = cursor.span().clone();
            let kind = floating_kind(cursor.word()?, &span)?;
            let source = if cursor.peek_word() == Some("from") {
                cursor.expect_word("from")?;
                Some(cursor.object_ref()?)
            } else {
                None
            };
            let requirement = if cursor.peek_word() == Some("for") {
                cursor.expect_word("for")?;
                Some(
                    u32::try_from(cursor.integer()?)
                        .map_err(|_| invalid_at(cursor.span(), "invalid payment requirement"))?,
                )
            } else {
                None
            };
            proto::choose_payment_action::Choice::Spend(proto::SpendFloatingPayment {
                kind: kind as i32,
                source,
                requirement,
            })
        }
        value => {
            return Err(invalid_at(
                cursor.span(),
                format!("unsupported payment choice {value}"),
            ));
        }
    };
    Ok(proto::ChoosePaymentAction {
        choice: Some(choice),
    })
}

/// The kind of one floating mana: a color or colorless.
fn floating_kind(value: &str, span: &SourceSpan) -> Result<proto::ManaKind, ComplianceError> {
    match value {
        "white" => Ok(proto::ManaKind::White),
        "blue" => Ok(proto::ManaKind::Blue),
        "black" => Ok(proto::ManaKind::Black),
        "red" => Ok(proto::ManaKind::Red),
        "green" => Ok(proto::ManaKind::Green),
        "colorless" => Ok(proto::ManaKind::Colorless),
        _ => Err(invalid_at(
            span,
            format!("unsupported floating mana kind {value}"),
        )),
    }
}

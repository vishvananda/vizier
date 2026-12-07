use super::{proto, references, semantic_references};
use vizier_protocol::vizier::mtg::v2::{LockedCost, PaymentRecord};

#[test]
fn spell_copy_roundtrips_with_a_locked_announcement() {
    let mut value = proto::References {
        spell_is_copy: true,
        choices: Some(proto::Choices::default()),
        paid_cost: Some(proto::PaidCost {
            locked: Some(LockedCost::default()),
            payment: Some(PaymentRecord::default()),
        }),
        ..Default::default()
    };
    let decoded = semantic_references(value.clone()).unwrap();
    assert!(decoded.spell_is_copy);
    assert_eq!(references(&decoded).unwrap(), value);

    value.paid_cost = None;
    assert!(semantic_references(value).is_err());
}

pub(crate) fn paid_election_roundtrips_and_unknown_tags_refuse() {
    for tag in [0, 1, 2, u32::MAX] {
        let result = semantic_references(proto::References {
            choices: Some(proto::Choices {
                casualty_paid: tag,
                ..Default::default()
            }),
            ..Default::default()
        });
        if tag <= 1 {
            let decoded = result.unwrap();
            assert_eq!(
                decoded.choices.as_ref().unwrap().casualty_paid.is_paid(),
                tag == 1
            );
            let encoded = references(&decoded).unwrap();
            assert_eq!(semantic_references(encoded).unwrap(), decoded);
        } else {
            assert!(result.is_err(), "unknown casualty tag {tag}");
        }
    }
}

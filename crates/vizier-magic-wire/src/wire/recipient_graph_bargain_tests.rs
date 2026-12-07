use super::{proto, semantic_references};

pub(crate) fn bargain_graph_refuses_unknown_payment_tags() {
    for tag in [0, 1, 2, u32::MAX] {
        let result = semantic_references(proto::References {
            choices: Some(proto::Choices {
                bargained: tag,
                ..Default::default()
            }),
            ..Default::default()
        });
        if tag <= 1 {
            let choices = result.expect("known payment").choices.expect("choices");
            assert_eq!(choices.bargained.is_paid(), tag == 1);
        } else {
            assert!(result.is_err(), "unknown tag {tag}");
        }
    }
}

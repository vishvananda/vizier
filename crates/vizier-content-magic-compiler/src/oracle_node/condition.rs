//! Typed condition operands for node lowering.

use oracle_ir_grammar::model::ir;
/// The positive test of a selected object set.
pub(super) fn selected_nonempty(condition: &ir::Condition) -> Option<u32> {
    if let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Greater,
                value: ir::Expr::Constant(0),
            },
    } = condition
    {
        super::objects::selected_result(objects)
    } else {
        None
    }
}

use std::fmt::Write as _;

use super::{OperationIr as Operation, ProgramIr as Program};

impl<Q: std::fmt::Debug, A: std::fmt::Debug> Program<Q, A> {
    #[must_use]
    pub fn inspect(&self) -> String {
        let mut output = format!("ir={} kind={:?}\n", self.version, self.kind);
        for parameter in &self.parameters {
            let _ = writeln!(
                output,
                "param r{}:{:?}",
                parameter.index, parameter.value_type
            );
        }
        for capability in &self.required_capabilities {
            let _ = writeln!(output, "cap {capability:?}");
        }
        operations(&self.operations, 0, &mut output);
        output
    }
}

pub(super) fn operations<Q: std::fmt::Debug, A: std::fmt::Debug>(
    operations: &[Operation<Q, A>],
    depth: usize,
    output: &mut String,
) {
    for operation in operations {
        output.push_str(&"  ".repeat(depth));
        let _ = writeln!(output, "{operation:?}");
        match operation {
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                self::operations(then_operations, depth + 1, output);
                self::operations(else_operations, depth + 1, output);
            }
            Operation::ForEach { operations, .. } => {
                self::operations(operations, depth + 1, output);
            }
            _ => {}
        }
    }
}

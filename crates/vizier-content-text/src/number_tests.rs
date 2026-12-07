use crate::number::{Binary, Lowering, NumberExpr, lower};

type Expression = NumberExpr<bool, bool>;
struct Writer {
    log: Vec<&'static str>,
    subtraction: bool,
}
impl Lowering<bool, bool> for Writer {
    type Output = i64;
    type Error = &'static str;
    fn constant(&mut self, value: i64) -> Result<i64, &'static str> {
        self.log.push("constant");
        Ok(value)
    }
    fn variable(&mut self, available: &bool) -> Result<i64, &'static str> {
        self.log.push("variable");
        available.then_some(5).ok_or("variable")
    }
    fn extension(&mut self, available: &bool) -> Result<i64, &'static str> {
        self.log.push("extension");
        available.then_some(3).ok_or("extension")
    }
    fn admit_binary(&mut self, operator: Binary) -> Result<(), &'static str> {
        match operator {
            Binary::Add => {
                self.log.push("admit add");
                Ok(())
            }
            Binary::Subtract => {
                self.log.push("admit subtract");
                self.subtraction.then_some(()).ok_or("subtract")
            }
        }
    }
    fn binary(&mut self, operator: Binary, left: i64, right: i64) -> Result<i64, &'static str> {
        match operator {
            Binary::Add => {
                self.log.push("add");
                left.checked_add(right)
            }
            Binary::Subtract => {
                self.log.push("subtract");
                left.checked_sub(right)
            }
        }
        .ok_or("overflow")
    }
}

#[test]
fn number_lowering_preserves_operand_order_and_game_owned_leaves() {
    let expression = Expression::Subtract(
        Box::new(Expression::Add(
            Box::new(Expression::Constant(2)),
            Box::new(Expression::Variable(true)),
        )),
        Box::new(Expression::Extension(true)),
    );
    let mut writer = Writer {
        log: Vec::new(),
        subtraction: true,
    };
    assert_eq!(lower(&expression, &mut writer), Ok(4));
    assert_eq!(
        writer.log,
        [
            "admit subtract",
            "admit add",
            "constant",
            "variable",
            "add",
            "extension",
            "subtract"
        ]
    );
}

#[test]
fn number_lowering_refuses_operators_before_operands_and_stops_after_leaf_failure() {
    let mut writer = Writer {
        log: Vec::new(),
        subtraction: false,
    };
    let refused = Expression::Subtract(
        Box::new(Expression::Constant(1)),
        Box::new(Expression::Variable(false)),
    );
    assert_eq!(lower(&refused, &mut writer), Err("subtract"));
    assert_eq!(writer.log, ["admit subtract"]);
    writer.log.clear();
    let refused = Expression::Add(
        Box::new(Expression::Extension(false)),
        Box::new(Expression::Variable(true)),
    );
    assert_eq!(lower(&refused, &mut writer), Err("extension"));
    assert_eq!(writer.log, ["admit add", "extension"]);
    writer.log.clear();
    let refused = Expression::Add(
        Box::new(Expression::Constant(1)),
        Box::new(Expression::Variable(false)),
    );
    assert_eq!(lower(&refused, &mut writer), Err("variable"));
    assert_eq!(writer.log, ["admit add", "constant", "variable"]);
    writer.log.clear();
    let overflow = Expression::Add(
        Box::new(Expression::Constant(i64::MAX)),
        Box::new(Expression::Constant(1)),
    );
    assert_eq!(lower(&overflow, &mut writer), Err("overflow"));
    assert_eq!(writer.log, ["admit add", "constant", "constant", "add"]);
}

//! Arithmetic authoring structure over typed game-owned leaves.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NumberExpr<V, X> {
    Constant(i64),
    Variable(V),
    Extension(X),
    Add(Box<Self>, Box<Self>),
    Subtract(Box<Self>, Box<Self>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Binary {
    Add,
    Subtract,
}

/// A lowering context chooses admitted leaves, arithmetic and output storage.
/// Refusing a binary operator happens before either operand is visited. A later
/// failure may follow an emitted prefix; the caller owns discarding that draft.
pub trait Lowering<V, X> {
    type Output;
    type Error;

    /// # Errors
    /// Refuses a constant outside this context's numeric domain.
    fn constant(&mut self, value: i64) -> Result<Self::Output, Self::Error>;
    /// # Errors
    /// Refuses a variable not available in this context.
    fn variable(&mut self, value: &V) -> Result<Self::Output, Self::Error>;
    /// # Errors
    /// Refuses a game extension not available in this context.
    fn extension(&mut self, value: &X) -> Result<Self::Output, Self::Error>;
    /// # Errors
    /// Refuses an operator before any operand lowering can mutate the draft.
    fn admit_binary(&mut self, operator: Binary) -> Result<(), Self::Error>;
    /// # Errors
    /// Refuses construction of an admitted arithmetic operation.
    fn binary(
        &mut self,
        operator: Binary,
        left: Self::Output,
        right: Self::Output,
    ) -> Result<Self::Output, Self::Error>;
}

/// Lower an expression in source order, admitting each operator before walking
/// its left and right operands. This is structural traversal, not execution or
/// program verification; games retain their numeric and capability contracts.
/// # Errors
/// Propagates the first refusal without visiting later operands or operations.
pub fn lower<V, X, L: Lowering<V, X>>(
    expression: &NumberExpr<V, X>,
    lowering: &mut L,
) -> Result<L::Output, L::Error> {
    match expression {
        NumberExpr::Constant(value) => lowering.constant(*value),
        NumberExpr::Variable(value) => lowering.variable(value),
        NumberExpr::Extension(value) => lowering.extension(value),
        NumberExpr::Add(left, right) => lower_binary(Binary::Add, left, right, lowering),
        NumberExpr::Subtract(left, right) => lower_binary(Binary::Subtract, left, right, lowering),
    }
}

fn lower_binary<V, X, L: Lowering<V, X>>(
    operator: Binary,
    left: &NumberExpr<V, X>,
    right: &NumberExpr<V, X>,
    lowering: &mut L,
) -> Result<L::Output, L::Error> {
    lowering.admit_binary(operator)?;
    let left = lower(left, lowering)?;
    let right = lower(right, lowering)?;
    lowering.binary(operator, left, right)
}

/// An explicitly signed canonical decimal; the caller owns the range.
#[must_use]
pub fn signed_decimal(text: &str) -> Option<i32> {
    let (negative, digits) = if let Some(rest) = text.strip_prefix('-') {
        (true, rest)
    } else {
        (false, text.strip_prefix('+')?)
    };
    let value: i64 =
        crate::cardinal::parse_decimal(digits, crate::cardinal::DecimalSyntax::Canonical)?;
    i32::try_from(if negative { -value } else { value }).ok()
}

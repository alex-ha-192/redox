use crate::ast::Operator;
use crate::runtime::{RuntimeError, TypedValue};

pub mod arithmetic;
pub mod comparison;
pub mod list;

use arithmetic::{AddOp, DivOp, ModuloOp, MulOp, SubOp, UnaryMinusOp, UnaryPlusOp};
use comparison::{
    EqualsOp, GreaterEqualOp, GreaterThanOp, LessEqualOp, LessThanOp, NotEqualsOp,
};
use list::{AccessOp, AppendOp, LengthOp};

pub trait BinaryOperator {
    fn evaluate(
        &self,
        lhs: TypedValue,
        rhs: TypedValue,
    ) -> Result<TypedValue, RuntimeError>;
}

pub trait UnaryOperator {
    fn evaluate(&self, operand: TypedValue) -> Result<TypedValue, RuntimeError>;
}

pub fn evaluate_binary(
    operator: Operator,
    lhs: TypedValue,
    rhs: TypedValue,
) -> Result<TypedValue, RuntimeError> {
    match operator {
        Operator::Add => AddOp.evaluate(lhs, rhs),
        Operator::Sub => SubOp.evaluate(lhs, rhs),
        Operator::Mul => MulOp.evaluate(lhs, rhs),
        Operator::Div => DivOp.evaluate(lhs, rhs),
        Operator::Modulo => ModuloOp.evaluate(lhs, rhs),
        Operator::Equals => EqualsOp.evaluate(lhs, rhs),
        Operator::NotEquals => NotEqualsOp.evaluate(lhs, rhs),
        Operator::LessThan => LessThanOp.evaluate(lhs, rhs),
        Operator::LessEqual => LessEqualOp.evaluate(lhs, rhs),
        Operator::GreaterThan => GreaterThanOp.evaluate(lhs, rhs),
        Operator::GreaterEqual => GreaterEqualOp.evaluate(lhs, rhs),
        Operator::Access => AccessOp.evaluate(lhs, rhs),
        Operator::Append => AppendOp.evaluate(lhs, rhs),
        Operator::Length => Err(RuntimeError::OperatorInputTypeError {
            operator: Operator::Length,
            values: vec![lhs.1, rhs.1],
        }),
    }
}

pub fn evaluate_unary(
    operator: Operator,
    operand: TypedValue,
) -> Result<TypedValue, RuntimeError> {
    match operator {
        Operator::Add => UnaryPlusOp.evaluate(operand),
        Operator::Length => LengthOp.evaluate(operand),
        Operator::Sub => UnaryMinusOp.evaluate(operand),
        _ => Err(RuntimeError::OperatorInputTypeError {
            operator,
            values: vec![operand.1],
        }),
    }
}

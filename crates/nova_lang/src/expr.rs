//! Pure deterministic evaluator for `.nova` formula and filter expressions.

use std::{collections::BTreeMap, fmt};

use crate::ast::{BinaryOp, Expr, SlashId};

/// Typed value produced or bound when evaluating general `.nova` filter expressions.
#[derive(Clone, Debug, PartialEq)]
pub enum ExprValue {
    /// Finite floating-point number.
    Number(f64),
    /// Boolean value (`true` / `false`).
    Bool(bool),
    /// String value (`"Lost"`, `"Scenario"`).
    Str(String),
}

/// Evaluation error for an [`Expr`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EvalError {
    /// Expression referenced an unbound variable.
    UnknownVar(String),
    /// A reward query named a job absent from the compiled world.
    UnknownJob(SlashId),
    /// Expression invoked an unknown built-in function.
    UnknownFunction(String),
    /// Built-in function received the wrong number of arguments.
    WrongArity {
        /// Function name.
        name: String,
        /// Expected argument count.
        expected: usize,
        /// Actual argument count.
        got: usize,
    },
    /// Division by zero or non-finite intermediate result.
    NonFinite(String),
    /// Operation received an incompatible value type (e.g. adding strings or negating a bool).
    TypeMismatch(String),
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EvalError::UnknownVar(v) => write!(f, "unknown formula variable `{v}`"),
            EvalError::UnknownJob(id) => write!(f, "unknown job `{id}`"),
            EvalError::UnknownFunction(name) => write!(f, "unknown formula function `{name}`"),
            EvalError::WrongArity {
                name,
                expected,
                got,
            } => write!(f, "function `{name}` expects {expected} args, got {got}"),
            EvalError::NonFinite(msg) => write!(f, "non-finite formula result: {msg}"),
            EvalError::TypeMismatch(msg) => write!(f, "type mismatch in formula: {msg}"),
        }
    }
}

impl std::error::Error for EvalError {}

/// Evaluates a pure numeric `expr` against numeric variable bindings.
///
/// Comparisons evaluate to `1.0` (true) or `0.0` (false).
pub fn eval_expr(expr: &Expr, vars: &BTreeMap<&str, f64>) -> Result<f64, EvalError> {
    let typed: BTreeMap<&str, ExprValue> = vars
        .iter()
        .map(|(&k, &v)| (k, ExprValue::Number(v)))
        .collect();
    match eval_value(expr, &typed)? {
        ExprValue::Number(n) => Ok(n),
        ExprValue::Bool(b) => Ok(bool_num(b)),
        ExprValue::Str(s) => Err(EvalError::TypeMismatch(format!(
            "expected numeric result, got string `{s}`"
        ))),
    }
}

/// Evaluates a filter expression against typed variable bindings and requires a boolean result.
pub fn eval_predicate(expr: &Expr, vars: &BTreeMap<&str, ExprValue>) -> Result<bool, EvalError> {
    match eval_value(expr, vars)? {
        ExprValue::Bool(b) => Ok(b),
        other => Err(EvalError::TypeMismatch(format!(
            "expected boolean filter result, got {other:?}"
        ))),
    }
}

/// Evaluates `expr` against typed variable bindings (numbers, booleans, strings).
pub fn eval_value(expr: &Expr, vars: &BTreeMap<&str, ExprValue>) -> Result<ExprValue, EvalError> {
    match expr {
        Expr::Number(n) => finite_num(*n).map(ExprValue::Number),
        Expr::Bool(b) => Ok(ExprValue::Bool(*b)),
        Expr::Str(s) => Ok(ExprValue::Str(s.clone())),
        Expr::Var(name) => vars
            .get(name.as_str())
            .cloned()
            .ok_or_else(|| EvalError::UnknownVar(name.clone())),
        Expr::Neg(inner) => {
            let v = expect_num(eval_value(inner, vars)?, "unary `-`")?;
            finite_num(-v).map(ExprValue::Number)
        }
        Expr::Binary { lhs, op, rhs } => {
            let a = eval_value(lhs, vars)?;
            let b = eval_value(rhs, vars)?;
            match op {
                BinaryOp::Eq => eval_eq(&a, &b).map(ExprValue::Bool),
                BinaryOp::Ne => eval_eq(&a, &b).map(|eq| ExprValue::Bool(!eq)),
                BinaryOp::Add => {
                    let x = expect_num(a, "`+`")?;
                    let y = expect_num(b, "`+`")?;
                    finite_num(x + y).map(ExprValue::Number)
                }
                BinaryOp::Sub => {
                    let x = expect_num(a, "`-`")?;
                    let y = expect_num(b, "`-`")?;
                    finite_num(x - y).map(ExprValue::Number)
                }
                BinaryOp::Mul => {
                    let x = expect_num(a, "`*`")?;
                    let y = expect_num(b, "`*`")?;
                    finite_num(x * y).map(ExprValue::Number)
                }
                BinaryOp::Div => {
                    let x = expect_num(a, "`/`")?;
                    let y = expect_num(b, "`/`")?;
                    if y == 0.0 {
                        return Err(EvalError::NonFinite("division by zero".to_string()));
                    }
                    finite_num(x / y).map(ExprValue::Number)
                }
                BinaryOp::Pow => {
                    let x = expect_num(a, "`^`")?;
                    let y = expect_num(b, "`^`")?;
                    finite_num(x.powf(y)).map(ExprValue::Number)
                }
                BinaryOp::Lt => Ok(ExprValue::Bool(
                    expect_num(a, "`<`")? < expect_num(b, "`<`")?,
                )),
                BinaryOp::Le => Ok(ExprValue::Bool(
                    expect_num(a, "`<=`")? <= expect_num(b, "`<=`")?,
                )),
                BinaryOp::Gt => Ok(ExprValue::Bool(
                    expect_num(a, "`>`")? > expect_num(b, "`>`")?,
                )),
                BinaryOp::Ge => Ok(ExprValue::Bool(
                    expect_num(a, "`>=`")? >= expect_num(b, "`>=`")?,
                )),
            }
        }
        Expr::Call { name, args } => {
            let mut vals = Vec::with_capacity(args.len());
            for a in args {
                vals.push(expect_num(eval_value(a, vars)?, name)?);
            }
            let out = match name.as_str() {
                "ceil" => {
                    check_arity(name, 1, vals.len())?;
                    vals[0].ceil()
                }
                "floor" => {
                    check_arity(name, 1, vals.len())?;
                    vals[0].floor()
                }
                "round" => {
                    check_arity(name, 1, vals.len())?;
                    vals[0].round()
                }
                "abs" => {
                    check_arity(name, 1, vals.len())?;
                    vals[0].abs()
                }
                "min" => {
                    check_arity(name, 2, vals.len())?;
                    vals[0].min(vals[1])
                }
                "max" => {
                    check_arity(name, 2, vals.len())?;
                    vals[0].max(vals[1])
                }
                "clamp" => {
                    check_arity(name, 3, vals.len())?;
                    vals[0].clamp(vals[1], vals[2])
                }
                "lerp" => {
                    check_arity(name, 3, vals.len())?;
                    vals[0] + (vals[1] - vals[0]) * vals[2]
                }
                _ => return Err(EvalError::UnknownFunction(name.clone())),
            };
            finite_num(out).map(ExprValue::Number)
        }
    }
}

/// Collects every variable identifier referenced by `expr` for static validation.
pub fn collect_vars(expr: &Expr, out: &mut Vec<String>) {
    match expr {
        Expr::Number(_) | Expr::Bool(_) | Expr::Str(_) => {}
        Expr::Var(v) => out.push(v.clone()),
        Expr::Neg(inner) => collect_vars(inner, out),
        Expr::Binary { lhs, rhs, .. } => {
            collect_vars(lhs, out);
            collect_vars(rhs, out);
        }
        Expr::Call { args, .. } => {
            for a in args {
                collect_vars(a, out);
            }
        }
    }
}

fn eval_eq(a: &ExprValue, b: &ExprValue) -> Result<bool, EvalError> {
    match (a, b) {
        (ExprValue::Number(x), ExprValue::Number(y)) => Ok((x - y).abs() <= f64::EPSILON),
        (ExprValue::Bool(x), ExprValue::Bool(y)) => Ok(x == y),
        (ExprValue::Str(x), ExprValue::Str(y)) => Ok(x == y),
        _ => Err(EvalError::TypeMismatch(format!(
            "cannot compare {a:?} with {b:?}"
        ))),
    }
}

fn expect_num(val: ExprValue, ctx: &str) -> Result<f64, EvalError> {
    match val {
        ExprValue::Number(n) => finite_num(n),
        other => Err(EvalError::TypeMismatch(format!(
            "{ctx} expects a number, got {other:?}"
        ))),
    }
}

fn finite_num(v: f64) -> Result<f64, EvalError> {
    if !v.is_finite() {
        return Err(EvalError::NonFinite(format!("evaluated to {v}")));
    }
    Ok(v)
}

fn check_arity(name: &str, expected: usize, got: usize) -> Result<(), EvalError> {
    if expected != got {
        return Err(EvalError::WrongArity {
            name: name.to_string(),
            expected,
            got,
        });
    }
    Ok(())
}

fn bool_num(b: bool) -> f64 {
    if b {
        1.0
    } else {
        0.0
    }
}

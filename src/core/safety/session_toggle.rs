//! Detects function calls (`set_config('default_transaction_read_only', ...)`) that can flip
//! a read-only session back to read-write from inside what otherwise looks like an ordinary
//! read, bypassing Read-Only mode and the destructive-statement check.

use sqlparser::ast::{
    visit_expressions, Expr, FunctionArg, FunctionArgExpr, FunctionArguments, Value, Visit,
};
use std::ops::ControlFlow;

/// Function names (last path segment, lowercase) checked against every function call anywhere
/// in a statement, including nested queries.
const SESSION_TOGGLE_FUNCTIONS: &[&str] = &["set_config"];
/// The setting name `set_config` must be flipping for the call to count as a bypass.
pub(crate) const READ_ONLY_SETTING: &str = "default_transaction_read_only";
/// The function name used in [`contains_read_only_toggle`]'s reported reason.
pub(crate) const READ_ONLY_TOGGLE_FUNCTION_NAME: &str = SESSION_TOGGLE_FUNCTIONS[0];

fn first_arg_string(args: &FunctionArguments) -> Option<&str> {
    let FunctionArguments::List(list) = args else {
        return None;
    };
    let first = list.args.first()?;
    let expr = match first {
        FunctionArg::Unnamed(FunctionArgExpr::Expr(e)) => e,
        FunctionArg::Named {
            arg: FunctionArgExpr::Expr(e),
            ..
        } => e,
        _ => return None,
    };
    match expr {
        Expr::Value(v) => match &v.value {
            Value::SingleQuotedString(s) | Value::DoubleQuotedString(s) => Some(s.as_str()),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `node` (a statement, query, or any value that walks its own expressions) contains a
/// call to one of [`SESSION_TOGGLE_FUNCTIONS`] that targets [`READ_ONLY_SETTING`].
pub(crate) fn contains_read_only_toggle<V: Visit>(node: &V) -> bool {
    visit_expressions(node, |expr| {
        let Expr::Function(f) = expr else {
            return ControlFlow::Continue(());
        };
        let name = f.name.to_string().to_ascii_lowercase();
        let is_toggle_fn = SESSION_TOGGLE_FUNCTIONS
            .iter()
            .any(|known| name == *known || name.ends_with(&format!(".{known}")));
        if is_toggle_fn
            && first_arg_string(&f.args).is_some_and(|s| s.eq_ignore_ascii_case(READ_ONLY_SETTING))
        {
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    })
    .is_break()
}

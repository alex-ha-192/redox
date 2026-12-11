mod ops;

use crate::{
    ast::{
        Expression::{self, *},
        FullType,
        Type,
    },
    expr::ops::*,
    runtime::{
        FunctionAttributes,
        RuntimeError,
        SymbolTable,
        Value::{self, *},
        can_coerce_to,
        coerce_value,
        common_type,
        execute,
    },
};
use std::collections::HashMap;

pub fn get_default(ft: &FullType) -> Value {
    match ft.main {
        Type::Integer => Integer(0),
        Type::Real => Real(0.0),
        Type::Character => Character('\0'),
        Type::Text => Text("".to_string()),
        Type::Boolean => Boolean(false),
        Type::List => List(vec![]),
        Type::Nothing => Nothing,
    }
}

pub fn get_symbol_home<'a>(
    s: String,
    st_vec: &'a mut [SymbolTable],
) -> Result<Option<(String, &'a mut SymbolTable)>, RuntimeError> {
    let mut current_name = s;
    let mut idx = st_vec.len();
    let mut crossed_reference = false;
    let mut only_global = false;

    loop {
        if idx == 0 {
            return Ok(None);
        }
        idx -= 1;

        // Function scopes may see globals, but never their callers' locals.
        if only_global && idx != 0 {
            continue;
        }

        let target = match st_vec[idx].entries.get(&current_name) {
            Some(t) => t.2.clone(),
            None => {
                if st_vec[idx].is_function_root && !crossed_reference {
                    only_global = true;
                }
                continue;
            }
        };

        match target {
            Some(Identifier(id)) => {
                current_name = id;
                crossed_reference = true;
            }
            Some(_) => {
                unreachable!("Only identifier expressions are stored as references.");
            }
            None => {
                return Ok(Some((current_name, &mut st_vec[idx])));
            }
        }
    }
}

pub fn evaluate<'a>(
    expr: &Expression,
    symbol_table: &'a mut Vec<SymbolTable>,
    function_table: &mut HashMap<String, FunctionAttributes>,
    expected_type: Option<&FullType>,
) -> Result<(FullType, Value), RuntimeError> {
    match expr {
        Identifier(s) => {
            let (name, table) = match get_symbol_home(s.clone(), symbol_table)? {
                Some((name, table)) => (name, table),
                _ => {
                    return Err(RuntimeError::VarDoesNotExistError {
                        identifier: s.clone(),
                    });
                }
            };
            let e = table.entries.get(&name).unwrap(); // We've already confirmed that this exists
            Ok((e.0.clone(), e.1.clone()))
        }
        IntegerLiteral(i) => Ok((
            FullType {
                main: Type::Integer,
                subtype: None,
            },
            Integer(*i),
        )),
        RealLiteral(r) => Ok((
            FullType {
                main: Type::Real,
                subtype: None,
            },
            Real(*r),
        )),
        CharacterLiteral(c) => Ok((
            FullType {
                main: Type::Character,
                subtype: None,
            },
            Character(*c),
        )),
        TextLiteral(t) => Ok((
            FullType {
                main: Type::Text,
                subtype: None,
            },
            Text(t.clone()),
        )),
        NothingLiteral => Ok((
            FullType {
                main: Type::Nothing,
                subtype: None,
            },
            Nothing,
        )),
        BooleanLiteral(b) => Ok((
            FullType {
                main: Type::Boolean,
                subtype: None,
            },
            Boolean(*b),
        )),
        ListLiteral { contents } => {
            let expected_subtype = expected_type.and_then(|t| t.subtype.as_deref());

            // An empty literal has no elements from which to infer `T`, so it
            // can only be typed when the destination already has one.
            if contents.is_empty() {
                let subtype = expected_subtype
                    .cloned()
                    .ok_or(RuntimeError::UntypedListLiteralError)?;
                return Ok((
                    FullType::list(Some(Box::new(subtype))),
                    Value::List(vec![]),
                ));
            }

            let mut typed_values: Vec<(FullType, Value)> = Vec::with_capacity(contents.len());
            let mut element_type: Option<FullType> = None;

            for expr in contents {
                let (value_type, value) = evaluate(
                    expr,
                    symbol_table,
                    function_table,
                    expected_subtype,
                )?;

                element_type = match &element_type {
                    None => Some(value_type.clone()),
                    Some(existing) => {
                        let unified = common_type(existing, &value_type).ok_or_else(|| {
                            RuntimeError::TypeMismatchError {
                                expected_type: existing.clone(),
                                received_type: value_type.clone(),
                            }
                        })?;
                        Some(unified)
                    }
                };

                typed_values.push((value_type, value));
            }

            let element_type = element_type.unwrap();
            let values = typed_values
                .into_iter()
                .map(|(value_type, value)| coerce_value(value, &value_type, &element_type))
                .collect::<Result<Vec<_>, _>>()?;

            Ok((
                FullType::list(Some(Box::new(element_type))),
                Value::List(values),
            ))
        }
        BinaryOperation { lhs, operator, rhs } => {
            let lhs = evaluate(lhs, symbol_table, function_table, None)?;
            let rhs = evaluate(rhs, symbol_table, function_table, None)?;
            evaluate_binary(*operator, lhs, rhs)
        }
        UnaryOperation { operator, operand } => {
            let operand = evaluate(
                operand,
                symbol_table,
                function_table,
                None,
            )?;
            evaluate_unary(*operator, operand)
        }
        FunctionCall {
            function_identifier,
            arguments,
        } => {
            // Get information about function
            let function = match function_table.get(function_identifier) {
                Some(f) => f.clone(),
                None => {
                    return Err(RuntimeError::FunctionDoesNotExistError {
                        identifier: function_identifier.clone(),
                    });
                }
            };
            if arguments.len() != function.arguments.len() {
                return Err(RuntimeError::FunctionArgumentNumberError {
                    identifier: function_identifier.clone(),
                });
            }

            // Evaluate and type-check arguments. `Copyof` parameters accept
            // coercion; reference parameters require the exact type.
            let mut function_arguments: Vec<(FullType, Value)> = vec![];
            for i in 0..arguments.len() {
                let evaluated_argument = evaluate(
                    &arguments[i],
                    symbol_table,
                    function_table,
                    None,
                )?;
                let farg_type = *function.arguments[i].arg_type.clone();
                let copyof = function.arguments[i].copyof;

                let compatible = if copyof {
                    can_coerce_to(&farg_type, &evaluated_argument.0)
                } else {
                    farg_type == evaluated_argument.0
                };

                if !compatible {
                    return Err(RuntimeError::FunctionArgumentTypeError {
                        expected_type: farg_type,
                        received_type: evaluated_argument.0,
                    });
                }

                let coerced_value = if copyof {
                    coerce_value(evaluated_argument.1, &evaluated_argument.0, &farg_type)?
                } else {
                    evaluated_argument.1
                };

                function_arguments.push((farg_type, coerced_value));
            }

            // Create a new symbol table
            let mut new_symbol_table = SymbolTable {
                entries: HashMap::new(),
                is_function_root: true,
            };
            // Add each argument to the symbol table. Identifiers passed by
            // reference remember where they came from; literals and larger
            // expressions become ordinary in-scope values.
            for i in 0..function_arguments.len() {
                let reference = match function.arguments[i].copyof {
                    true => None,
                    false => match arguments[i].clone() {
                        Identifier(_) => Some(arguments[i].clone()),
                        _ => None,
                    },
                };

                new_symbol_table.entries.insert(
                    function.arguments[i].identifier.clone(),
                    (
                        function_arguments[i].0.clone(),
                        function_arguments[i].1.clone(),
                        reference,
                    ),
                );
            }

            // Push new symbol table
            symbol_table.push(new_symbol_table);
            // Run statements until a Return
            let exec_result = execute(
                &function.contents,
                symbol_table,
                function_table,
            );
            symbol_table.pop();

            match exec_result {
                Ok(_) => {
                    if function.return_type.main == Type::Nothing {
                        Ok((
                            FullType::new(Type::Nothing),
                            Value::Nothing,
                        ))
                    } else {
                        Err(RuntimeError::FunctionDidNotReturnError {
                            identifier: function_identifier.clone(),
                        })
                    }
                }
                Err(RuntimeError::ReturnValueNotError { ret_val }) => {
                    let return_type = &*function.return_type;

                    if !can_coerce_to(return_type, &ret_val.0) {
                        return Err(RuntimeError::FunctionReturnTypeError {
                            expected_type: return_type.clone(),
                            received_type: ret_val.0,
                        });
                    }

                    let coerced_value = coerce_value(ret_val.1, &ret_val.0, return_type)?;
                    Ok((return_type.clone(), coerced_value))
                }
                Err(e) => Err(e),
            }
        }
    }
}

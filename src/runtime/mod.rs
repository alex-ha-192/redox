use crate::{
    ast::{Expression, FullType, FunctionArgument, Operator, Statement, Type},
    expr::{evaluate, get_default, get_symbol_home},
};
use std::collections::{HashMap, HashSet};
use std::fmt::{Display, Formatter};

pub type TypedValue = (FullType, Value);

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Integer(i64),
    Real(f64),
    Character(char),
    Text(String),
    Boolean(bool),
    List(Vec<Value>),
    Nothing,
}

impl Value {
    pub fn full_type(&self) -> FullType {
        match self {
            Value::Integer(_) => FullType::new(Type::Integer),
            Value::Real(_) => FullType::new(Type::Real),
            Value::Character(_) => FullType::new(Type::Character),
            Value::Text(_) => FullType::new(Type::Text),
            Value::Boolean(_) => FullType::new(Type::Boolean),
            Value::Nothing => FullType::new(Type::Nothing),
            Value::List(items) => FullType::list(
                items
                    .first()
                    .map(|item| Box::new(item.full_type())),
            ),
        }
    }
}

impl Display for Value {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Integer(i) => write!(f, "{}", i),
            Value::Real(r) => write!(f, "{}", r),
            Value::Character(c) => write!(f, "'{}'", c),
            Value::Text(t) => write!(f, "{}", t),
            Value::Boolean(b) => write!(f, "{}", if *b { "True" } else { "False" }),
            Value::Nothing => write!(f, "Nothing"),
            Value::List(l) => {
                write!(f, "[")?;
                for (i, value) in l.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{}", value)?;
                }
                write!(f, "]")
            }
        }
    }
}

pub fn can_coerce_to(a: &FullType, b: &FullType) -> bool {
    if a == b {
        return true;
    }

    match (&a.main, &b.main) {
        (Type::Real, Type::Integer) => true,
        (Type::Text, Type::Character) => true,

        (Type::List, Type::List) => match (&a.subtype, &b.subtype) {
            (Some(a_subtype), Some(b_subtype)) => can_coerce_to(a_subtype, b_subtype),
            (Some(_), None) => true,
            (None, None) => true,
            (None, Some(_)) => false,
        },

        // `Text` behaves as `List<Character>`, but can also become a
        // one-item `List<Text>` when the destination element type matches.
        (Type::List, Type::Text) => a.subtype().is_some_and(|subtype| {
            subtype.is(Type::Character) || subtype.is(Type::Text)
        }),
        (Type::Text, Type::List) => b
            .subtype()
            .is_some_and(|subtype| subtype.is(Type::Character)),

        // Any scalar can act as a one-item `List<T>`.
        (Type::List, _) => a
            .subtype()
            .is_some_and(|subtype| can_coerce_to(subtype, b)),

        _ => false,
    }
}

pub fn common_type(a: &FullType, b: &FullType) -> Option<FullType> {
    if a == b {
        return Some(a.clone());
    }

    match (&a.main, &b.main) {
        (Type::Integer, Type::Real) | (Type::Real, Type::Integer) => {
            Some(FullType::new(Type::Real))
        }
        (Type::Character, Type::Text) | (Type::Text, Type::Character) => {
            Some(FullType::new(Type::Text))
        }
        (Type::List, Type::List) => match (&a.subtype, &b.subtype) {
            (Some(a_subtype), Some(b_subtype)) => common_type(a_subtype, b_subtype)
                .map(|subtype| FullType::list(Some(Box::new(subtype)))),
            (Some(a_subtype), None) => Some(FullType::list(Some(a_subtype.clone()))),
            (None, Some(b_subtype)) => Some(FullType::list(Some(b_subtype.clone()))),
            (None, None) => Some(FullType::list(None)),
        },
        _ => None,
    }
}

pub fn coerce_value(value: Value, from: &FullType, to: &FullType) -> Result<Value, RuntimeError> {
    if from == to {
        return Ok(value);
    }

    fn type_mismatch(value: Value) -> RuntimeError {
        RuntimeError::SetVarTypeError {
            original_value: value.clone(),
            new_value: value,
        }
    }

    match (&to.main, &from.main, value.clone()) {
        (Type::Real, Type::Integer, Value::Integer(i)) => Ok(Value::Real(i as f64)),

        (Type::Text, Type::Character, Value::Character(c)) => Ok(Value::Text(c.to_string())),

        (Type::List, Type::List, Value::List(values)) => {
            if values.is_empty() {
                return Ok(Value::List(vec![]));
            }

            // Untyped empty lists have already been given a type by list
            // literal evaluation; for non-empty lists, keep the declared
            // element types in sync.
            let to_subtype = match &to.subtype {
                Some(subtype) => subtype,
                None => return Err(type_mismatch(Value::List(values))),
            };
            let from_subtype = match &from.subtype {
                Some(subtype) => subtype,
                None => return Err(type_mismatch(Value::List(values))),
            };

            let coerced = values
                .into_iter()
                .map(|value| coerce_value(value, from_subtype, to_subtype))
                .collect::<Result<Vec<_>, _>>()?;

            Ok(Value::List(coerced))
        }

        // `Text` is interchangeable with `List<Character>`.
        (Type::List, Type::Text, Value::Text(text))
            if to.subtype().is_some_and(|subtype| subtype.is(Type::Character)) =>
        {
            Ok(Value::List(
                text.chars().map(Value::Character).collect(),
            ))
        }
        (Type::Text, Type::List, Value::List(items))
            if from.subtype().is_some_and(|subtype| subtype.is(Type::Character)) =>
        {
            let mut text = String::new();
            for item in &items {
                match item {
                    Value::Character(character) => text.push(*character),
                    _ => return Err(type_mismatch(Value::List(items))),
                }
            }
            Ok(Value::Text(text))
        }

        // Scalars act as one-item lists.
        (Type::List, _, value) => {
            let subtype = match &to.subtype {
                Some(subtype) => subtype,
                None => return Err(type_mismatch(value)),
            };
            let coerced = coerce_value(value.clone(), from, subtype)?;
            Ok(Value::List(vec![coerced]))
        }

        _ => Err(type_mismatch(value)),
    }
}

#[derive(Debug, PartialEq)]
pub enum RuntimeError {
    ReturnValueNotError {
        ret_val: (FullType, Value),
    },
    SetVarTypeError {
        original_value: Value,
        new_value: Value,
    },
    VarDoesNotExistError {
        identifier: String,
    },
    OperatorInputTypeError {
        operator: Operator,
        values: Vec<Value>,
    },
    RedefineExistingVarError {
        identifier: String,
    },
    ConditionalTypeError {
        condition: Expression,
    },
    RedefineFunctionError {
        identifier: String,
    },
    FunctionDoesNotExistError {
        identifier: String,
    },
    FunctionArgumentTypeError {
        expected_type: FullType,
        received_type: FullType,
    },
    FunctionArgumentNumberError {
        identifier: String,
    },
    DuplicateArgumentError {
        identifier: String,
    },
    FunctionReturnTypeError {
        expected_type: FullType,
        received_type: FullType,
    },
    FunctionDidNotReturnError {
        identifier: String,
    },
    IntegerOverflowError {
        operator: Operator,
    },
    DivisionByZeroError {
        operator: Operator,
    },
    IndexOutOfBoundsError {
        index: i64,
        length: usize,
    },
    TypeMismatchError {
        expected_type: FullType,
        received_type: FullType,
    },
    UntypedListLiteralError,
}

#[derive(Clone)]
pub struct FunctionAttributes {
    pub arguments: Vec<FunctionArgument>,
    pub return_type: Box<FullType>,
    pub contents: Vec<Statement>,
}

#[derive(Clone, Debug)]
pub struct SymbolTable {
    pub entries: HashMap<String, (FullType, Value, Option<Expression>)>,
    pub is_function_root: bool,
}

pub fn execute(
    program: &[Statement],
    symbol_table_stack: &mut Vec<SymbolTable>,
    function_table: &mut HashMap<String, FunctionAttributes>,
) -> Result<(), RuntimeError> {
    for statement in program {
        match statement {
            Statement::Create {
                identifier,
                var_type,
                value,
            } => {
                if get_symbol_home(identifier.clone(), symbol_table_stack)?.is_some() {
                    return Err(RuntimeError::RedefineExistingVarError {
                        identifier: identifier.clone(),
                    });
                }

                let new_value = match &**value {
                    Some(expr) => {
                        let (expression_type, value) = evaluate(
                            expr,
                            symbol_table_stack,
                            function_table,
                            Some(var_type),
                        )?;
                        if !can_coerce_to(var_type, &expression_type) {
                            return Err(RuntimeError::SetVarTypeError {
                                original_value: value.clone(),
                                new_value: get_default(var_type),
                            });
                        }
                        coerce_value(value, &expression_type, var_type)?
                    }
                    None => get_default(var_type),
                };

                symbol_table_stack
                    .last_mut()
                    .unwrap()
                    .entries
                    .insert(identifier.to_string(), (var_type.clone(), new_value, None));
            }
            Statement::Set { identifier, value } => {
                let existing_type = match get_symbol_home(identifier.clone(), symbol_table_stack)? {
                    Some((name, table)) => table.entries.get(&name).unwrap().0.clone(),
                    None => {
                        return Err(RuntimeError::VarDoesNotExistError {
                            identifier: identifier.clone(),
                        });
                    }
                };

                let var_new_val = evaluate(
                    value,
                    symbol_table_stack,
                    function_table,
                    Some(&existing_type),
                )?;

                if !can_coerce_to(&existing_type, &var_new_val.0) {
                    return Err(RuntimeError::SetVarTypeError {
                        original_value: get_default(&existing_type),
                        new_value: var_new_val.1,
                    });
                }
                let coerced_value = coerce_value(var_new_val.1, &var_new_val.0, &existing_type)?;

                match get_symbol_home(identifier.clone(), symbol_table_stack)? {
                    Some((name, table)) => {
                        table.entries.insert(name, (existing_type, coerced_value, None));
                    }
                    None => {
                        return Err(RuntimeError::VarDoesNotExistError {
                            identifier: identifier.clone(),
                        });
                    }
                }
            }
            Statement::Display { value } => {
                println!(
                    "{}",
                    evaluate(
                        value,
                        symbol_table_stack,
                        function_table,
                        None,
                    )?
                    .1
                );
            }
            Statement::If {
                condition,
                then_contents,
                otherwise_contents,
            } => {
                let (condition_type, condition_value) = evaluate(
                    condition,
                    symbol_table_stack,
                    function_table,
                    None,
                )?;

                match (condition_type.main, condition_value) {
                    (Type::Boolean, Value::Boolean(true)) => {
                        symbol_table_stack.push(SymbolTable {
                            entries: HashMap::new(),
                            is_function_root: false,
                        });

                        let block_result = execute(
                            then_contents,
                            symbol_table_stack,
                            function_table,
                        );
                        symbol_table_stack.pop();
                        block_result?;
                    }
                    (Type::Boolean, Value::Boolean(false)) => {
                        if let Some(otherwise) = otherwise_contents {
                            symbol_table_stack.push(SymbolTable {
                                entries: HashMap::new(),
                                is_function_root: false,
                            });

                            let block_result = execute(
                                otherwise,
                                symbol_table_stack,
                                function_table,
                            );
                            symbol_table_stack.pop();
                            block_result?;
                        }
                    }
                    _ => {
                        return Err(RuntimeError::ConditionalTypeError {
                            condition: *condition.clone(),
                        });
                    }
                }
            }
            Statement::While {
                condition,
                proceed,
                then_contents,
            } => loop {
                let (condition_type, condition_value) = evaluate(
                    condition,
                    symbol_table_stack,
                    function_table,
                    None,
                )?;

                match (condition_type.main, condition_value) {
                    (Type::Boolean, Value::Boolean(should_execute))
                        if should_execute == *proceed =>
                    {
                        symbol_table_stack.push(SymbolTable {
                            entries: HashMap::new(),
                            is_function_root: false,
                        });

                        let block_result = execute(
                            then_contents,
                            symbol_table_stack,
                            function_table,
                        );
                        symbol_table_stack.pop();
                        block_result?;
                    }
                    (Type::Boolean, Value::Boolean(_)) => {
                        break;
                    }
                    _ => {
                        return Err(RuntimeError::ConditionalTypeError {
                            condition: *condition.clone(),
                        });
                    }
                }
            },
            Statement::Function {
                name,
                arguments,
                return_type,
                contents,
            } => {
                let mut argument_names = HashSet::new();
                for argument in arguments {
                    if !argument_names.insert(argument.identifier.clone()) {
                        return Err(RuntimeError::DuplicateArgumentError {
                            identifier: name.clone(),
                        });
                    }
                }

                match function_table.insert(
                    name.clone(),
                    FunctionAttributes {
                        arguments: arguments.clone(),
                        return_type: return_type.clone(),
                        contents: contents.clone(),
                    },
                ) {
                    None => {}
                    Some(_) => {
                        return Err(RuntimeError::RedefineFunctionError {
                            identifier: name.clone(),
                        });
                    }
                }
            }
            Statement::Return { operand } => {
                let ret_val = evaluate(
                    operand,
                    symbol_table_stack,
                    function_table,
                    None,
                )?;
                return Err(RuntimeError::ReturnValueNotError { ret_val });
            }
            Statement::Run { operand } => {
                let _ = evaluate(
                    operand,
                    symbol_table_stack,
                    function_table,
                    None,
                )?;
            }
        }
    }
    Ok(())
}

use logos::{FilterResult, Logos};
use std::fmt;

use crate::lexer::LexicalError;

fn unescape(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut chars = s.chars();

    while let Some(character) = chars.next() {
        if character != '\\' {
            result.push(character);
            continue;
        }

        match chars.next() {
            Some('n') => result.push('\n'),
            Some('t') => result.push('\t'),
            Some('r') => result.push('\r'),
            Some('0') => result.push('\0'),
            Some(escape) => result.push(escape),
            None => {}
        }
    }

    result
}

fn text_value(s: &str) -> String {
    unescape(&s[1..s.len() - 1])
}

fn character_value(s: &str) -> char {
    unescape(&s[1..s.len() - 1]).chars().next().unwrap_or('\0')
}

fn real_value(s: &str) -> f64 {
    let normalized = if let Some(rest) = s.strip_prefix('.') {
        format!("0.{rest}")
    } else if let Some(rest) = s.strip_suffix('.') {
        format!("{rest}.0")
    } else {
        s.to_string()
    };

    normalized.parse().unwrap_or(0.0)
}

#[derive(Logos, Debug, PartialEq, Clone)]
#[logos(error = LexicalError)]
#[logos(skip r"[ \t\n\r\f]+")]
pub enum Token {
    // Standard syntax
    #[token("Create")]
    Create,
    #[token("Set")]
    Set,
    #[token("Display")]
    Display,
    #[token("with")]
    With,
    #[token("value")]
    Value,
    #[token("takes")]
    Takes,
    #[token("returns")]
    Returns,
    #[token("Copyof")]
    Copyof,
    #[token("to")]
    To,
    #[token("Function")]
    Function,
    #[token("Return")]
    Return,
    #[token("Run")]
    Run,

    // Operations
    #[token("+")]
    Add,
    #[token("-")]
    Subtract,
    #[token("*")]
    Multiply,
    #[token("/")]
    Divide,
    #[token("Modulo")]
    Modulo,
    #[token("Equals")]
    Equals,
    #[token("NotEquals")]
    NotEquals,
    #[token("Append")]
    Append,
    #[token("Length")]
    Length,
    #[token("<=")]
    LessEqual,
    #[token(">=")]
    GreaterEqual,

    // Types
    #[token("Integer")]
    Integer,
    #[token("Real")]
    Real,
    #[token("Character")]
    Character,
    #[token("Text")]
    Text,
    #[token("Boolean")]
    Boolean,
    #[token("List")]
    List,
    #[token("Nothing")]
    Nothing,

    // Punctuation
    #[token("(")]
    LeftParen,
    #[token(")")]
    RightParen,
    #[token("[")]
    LeftSquareBrace,
    #[token("]")]
    RightSquareBrace,
    #[token("{")]
    LeftBrace,
    #[token("}")]
    RightBrace,
    #[token(",")]
    Comma,
    #[token("<")]
    LeftAngle,
    #[token(">")]
    RightAngle,

    // Control flow
    #[token("If")]
    If,
    #[token("then")]
    Then,
    #[token("otherwise")]
    Otherwise,
    #[token("While")]
    While,
    #[token("is")]
    Is,

    // Literals
    #[regex("[0-9]+", |lex| match lex.slice().parse::<i64>() {
        Ok(value) => FilterResult::Emit(value),
        Err(_) => FilterResult::Error(LexicalError::IntegerLiteralOutOfRange),
    })]
    IntegerLiteral(i64),
    #[regex(r"([0-9]+\.[0-9]*|\.[0-9]+)", |lex| real_value(lex.slice()))]
    RealLiteral(f64), // Base 10 only
    #[regex(r"[\p{L}\p{M}_][\p{L}\p{M}0-9_]*", |lex| lex.slice().to_string())]
    Identifier(String),
    #[regex(r#""([^"\\]|\\([ntr\\'"0]))*""#, |lex| {
        text_value(lex.slice())
    })]
    TextLiteral(String),
    #[regex(r#"'([^'\\]|\\([ntr\\'"0]))'"#, |lex| {
        character_value(lex.slice())
    })]
    CharacterLiteral(char),
    #[regex(r"True|False", |lex| if lex.slice().to_string() == "True" { true } else { false })]
    BooleanLiteral(bool),
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}

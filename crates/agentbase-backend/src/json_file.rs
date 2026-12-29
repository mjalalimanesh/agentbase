//! Bounded syntax tree with source byte ranges. Replacing only the selected
//! token keeps whitespace, comments and unknown fields byte-for-byte intact.
use jsonc_parser::{
    ParseOptions, Scanner,
    ast::{Object, Value},
    parse_to_ast,
    tokens::Token,
};
use std::collections::BTreeSet;

#[derive(Debug, PartialEq, Eq)]
pub enum SyntaxError {
    Invalid,
    Ambiguous,
}

pub fn object(text: &str) -> Result<Object<'_>, SyntaxError> {
    // Bound nesting before descending recursively into untrusted JSON.
    let mut scanner = Scanner::new(text, &Default::default());
    let mut depth: usize = 0;
    while let Some(token) = scanner.scan().map_err(|_| SyntaxError::Invalid)? {
        match token {
            Token::OpenBrace | Token::OpenBracket => {
                depth += 1;
                if depth > 48 {
                    return Err(SyntaxError::Invalid);
                }
            }
            Token::CloseBrace | Token::CloseBracket => {
                depth = depth.checked_sub(1).ok_or(SyntaxError::Invalid)?;
            }
            _ => {}
        }
    }
    let options = ParseOptions {
        allow_comments: true,
        allow_trailing_commas: true,
        allow_loose_object_property_names: false,
        allow_missing_commas: false,
        allow_hexadecimal_numbers: false,
        allow_single_quoted_strings: false,
        allow_unary_plus_numbers: false,
    };
    let tree =
        parse_to_ast(text, &Default::default(), &options).map_err(|_| SyntaxError::Invalid)?;
    let Some(Value::Object(obj)) = tree.value else {
        return Err(SyntaxError::Invalid);
    };
    check_object(&obj)?;
    Ok(obj)
}

fn check_value(value: &Value<'_>) -> Result<(), SyntaxError> {
    match value {
        Value::Object(obj) => check_object(obj),
        Value::Array(items) => items.elements.iter().try_for_each(check_value),
        _ => Ok(()),
    }
}

fn check_object(obj: &Object<'_>) -> Result<(), SyntaxError> {
    let mut names = BTreeSet::new();
    for prop in &obj.properties {
        if !names.insert(prop.name.as_str()) {
            return Err(SyntaxError::Ambiguous);
        }
        check_value(&prop.value)?;
    }
    Ok(())
}

// Delete the selected value and one separating comma, retaining comments and
// whitespace around neighboring items, even if a comment contains a comma.
#[cfg(target_os = "linux")]
pub(crate) fn remove<T: jsonc_parser::common::Ranged>(
    original: &str,
    elements: &[T],
    position: usize,
    end: usize,
) -> Result<String, SyntaxError> {
    let target = &elements[position];
    let mut text = original.to_owned();
    let start = target.end();
    let end = elements
        .get(position + 1)
        .map(|v| v.start())
        .unwrap_or(end - 1);
    let mut scan = Scanner::new(&original[start..end], &Default::default());
    let mut found = false;
    while let Some(token) = scan.scan().map_err(|_| SyntaxError::Invalid)? {
        if matches!(token, Token::Comma) {
            text.remove(start + scan.token_start());
            found = true;
            break;
        }
    }
    text.replace_range(target.start()..target.end(), "");
    if !found && position > 0 {
        let start = elements[position - 1].end();
        let mut scan = Scanner::new(&original[start..target.start()], &Default::default());
        while let Some(token) = scan.scan().map_err(|_| SyntaxError::Invalid)? {
            if matches!(token, Token::Comma) {
                text.remove(start + scan.token_start());
                break;
            }
        }
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_duplicates_even_when_nested_or_escaped() {
        assert_eq!(
            object(r#"{"a":[{"x":1,"\u0078":2}]}"#),
            Err(SyntaxError::Ambiguous)
        );
        assert!(object(&"[".repeat(10000)).is_err());
        assert!(object(r#"{"a":1 "b":2}"#).is_err());
        assert!(object(r#"{"a":{"a":1},"b":false,/* comment */}"#).is_ok());
    }
}

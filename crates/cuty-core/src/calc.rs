use std::f64::consts::{E, PI, TAU};

/// Evaluates a math expression string (e.g. `25 * 4`, `(10 + 5) / 3`, `2^10`, `pi * 2`).
/// Returns `None` if the string is not a valid arithmetic expression.
///
/// When `require_operator` is true (used for implicit inline calculation without `/calc`),
/// plain numbers like `"2026"` are ignored so they don't hijack app search.
pub fn evaluate_expression(input: &str, require_operator: bool) -> Option<String> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return None;
    }

    if require_operator {
        let has_op_or_const = tokens.iter().any(|t| {
            matches!(
                t,
                Token::Plus
                    | Token::Minus
                    | Token::Star
                    | Token::Slash
                    | Token::Percent
                    | Token::Caret
                    | Token::Constant(_)
            )
        });
        if !has_op_or_const {
            return None;
        }
    }

    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
        depth: 0,
    };
    let value = parser.parse_expr()?;
    if parser.pos != tokens.len() || !value.is_finite() {
        return None;
    }

    Some(format_number(value))
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Constant(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
}

fn tokenize(input: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }

        match ch {
            '+' => {
                tokens.push(Token::Plus);
                i += 1;
            }
            '-' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            '*' | '×' => {
                tokens.push(Token::Star);
                i += 1;
            }
            '/' | '÷' => {
                tokens.push(Token::Slash);
                i += 1;
            }
            '%' => {
                tokens.push(Token::Percent);
                i += 1;
            }
            '^' => {
                tokens.push(Token::Caret);
                i += 1;
            }
            '(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            'π' => {
                tokens.push(Token::Constant(PI));
                i += 1;
            }
            'τ' => {
                tokens.push(Token::Constant(TAU));
                i += 1;
            }
            '0'..='9' | '.' => {
                let start = i;
                let mut seen_dot = false;
                while i < chars.len() {
                    match chars[i] {
                        '0'..='9' => i += 1,
                        '.' if !seen_dot => {
                            seen_dot = true;
                            i += 1;
                        }
                        _ => break,
                    }
                }
                let slice: String = chars[start..i].iter().collect();
                let num = slice.parse::<f64>().ok()?;
                tokens.push(Token::Number(num));
            }
            'a'..='z' | 'A'..='Z' => {
                let start = i;
                while i < chars.len() && chars[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let ident: String = chars[start..i].iter().collect::<String>().to_ascii_lowercase();
                match ident.as_str() {
                    "pi" => tokens.push(Token::Constant(PI)),
                    "tau" | "tao" => tokens.push(Token::Constant(TAU)),
                    "e" => tokens.push(Token::Constant(E)),
                    _ => return None,
                }
            }
            _ => return None,
        }
    }

    Some(tokens)
}

const MAX_PARSE_DEPTH: usize = 64;

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn enter(&mut self) -> Option<()> {
        if self.depth >= MAX_PARSE_DEPTH {
            return None;
        }
        self.depth += 1;
        Some(())
    }

    fn parse_expr(&mut self) -> Option<f64> {
        self.enter()?;
        let mut left = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.pos += 1;
                    left += self.parse_term()?;
                }
                Token::Minus => {
                    self.pos += 1;
                    left -= self.parse_term()?;
                }
                _ => break,
            }
        }
        self.depth -= 1;
        Some(left)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut left = self.parse_power()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Star => {
                    self.pos += 1;
                    left *= self.parse_power()?;
                }
                Token::Slash => {
                    self.pos += 1;
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    left /= rhs;
                }
                Token::Percent => {
                    self.pos += 1;
                    let rhs = self.parse_power()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    left %= rhs;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_power(&mut self) -> Option<f64> {
        self.enter()?;
        let base = self.parse_unary()?;
        let result = if matches!(self.peek(), Some(Token::Caret)) {
            self.pos += 1;
            let exp = self.parse_power()?;
            base.powf(exp)
        } else {
            base
        };
        self.depth -= 1;
        Some(result)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        self.enter()?;
        let result = match self.peek() {
            Some(Token::Plus) => {
                self.pos += 1;
                self.parse_unary()?
            }
            Some(Token::Minus) => {
                self.pos += 1;
                -self.parse_unary()?
            }
            _ => self.parse_primary()?,
        };
        self.depth -= 1;
        Some(result)
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.peek()? {
            Token::Number(n) | Token::Constant(n) => {
                let val = *n;
                self.pos += 1;
                Some(val)
            }
            Token::LParen => {
                self.pos += 1;
                let val = self.parse_expr()?;
                if !matches!(self.peek(), Some(Token::RParen)) {
                    return None;
                }
                self.pos += 1;
                Some(val)
            }
            _ => None,
        }
    }
}

fn format_number(value: f64) -> String {
    let cleaned = if value.abs() < 1e-12 { 0.0 } else { value };
    if cleaned.fract().abs() < 1e-10 && cleaned.abs() < 1e15 {
        return format!("{}", cleaned.round() as i64);
    }

    let formatted = format!("{cleaned:.8}");
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_basic_precedence_and_parentheses() {
        assert_eq!(evaluate_expression("2 + 3 * 4", true).as_deref(), Some("14"));
        assert_eq!(
            evaluate_expression("(2 + 3) * 4", true).as_deref(),
            Some("20")
        );
        assert_eq!(evaluate_expression("2^10", true).as_deref(), Some("1024"));
        assert_eq!(evaluate_expression("-5 + 12.5", true).as_deref(), Some("7.5"));
    }

    #[test]
    fn evaluates_constants_and_rejects_division_by_zero() {
        assert_eq!(
            evaluate_expression("pi", true).as_deref(),
            Some("3.14159265")
        );
        assert_eq!(evaluate_expression("10 / 0", true), None);
    }

    #[test]
    fn ignores_plain_numbers_when_operator_is_required() {
        assert_eq!(evaluate_expression("2026", true), None);
        assert_eq!(evaluate_expression("2026", false).as_deref(), Some("2026"));
    }

    #[test]
    fn rejects_excessively_nested_expressions_without_stack_overflow() {
        let deep = format!("{}1+1{}", "(".repeat(200), ")".repeat(200));
        assert_eq!(evaluate_expression(&deep, true), None);
    }
}

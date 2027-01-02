use glimmer_core::{Action, ItemIcon, Query, SearchItem, SearchProvider};

/// Built-in inline calculator provider.
///
/// Evaluates arithmetic expressions directly in the command bar when they look
/// like math, and also evaluates bare numbers/constants when invoked explicitly
/// through the `calc` plugin filter.
#[derive(Default)]
pub struct CalculatorProvider;

impl CalculatorProvider {
    pub fn new() -> Self {
        Self
    }

    /// Evaluate any valid expression, including bare numbers and constants.
    /// Used when the user is explicitly in the `calc` filter mode.
    pub fn search_explicit(&self, query: &Query) -> Vec<SearchItem> {
        let raw = query.trimmed();
        if raw.is_empty() {
            return Vec::new();
        }
        evaluate_to_item(raw, true).into_iter().collect()
    }
}

impl SearchProvider for CalculatorProvider {
    fn id(&self) -> &'static str {
        "calc"
    }

    fn search(&self, query: &Query) -> Vec<SearchItem> {
        let raw = query.trimmed();
        if raw.is_empty() {
            return Vec::new();
        }
        evaluate_to_item(raw, false).into_iter().collect()
    }
}

fn evaluate_to_item(raw: &str, allow_trivial: bool) -> Option<SearchItem> {
    let expr = raw.strip_suffix('=').map(str::trim).unwrap_or(raw);
    if expr.is_empty() {
        return None;
    }

    let (value, has_operation) = eval_expression(expr)?;
    if !allow_trivial && !has_operation {
        return None;
    }
    if !value.is_finite() {
        return None;
    }

    let formatted = format_number(value);
    Some(SearchItem {
        id: format!("calc:{expr}"),
        provider_id: "calc",
        title: formatted.clone(),
        subtitle: expr.to_string(),
        score: 2500,
        match_indices: Vec::new(),
        icon: ItemIcon::Command("cmd:calc"),
        actions: vec![Action::CopyResult(formatted)],
    })
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Number(f64),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    Bang,
    LParen,
    RParen,
    Comma,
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
            '-' | '−' => {
                tokens.push(Token::Minus);
                i += 1;
            }
            '*' | '×' => {
                if ch == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
                    tokens.push(Token::Caret);
                    i += 2;
                } else {
                    tokens.push(Token::Star);
                    i += 1;
                }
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
            '!' => {
                tokens.push(Token::Bang);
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
            ',' => {
                tokens.push(Token::Comma);
                i += 1;
            }
            'π' => {
                tokens.push(Token::Ident("pi".into()));
                i += 1;
            }
            c if c.is_ascii_digit() || c == '.' => {
                let mut num = String::new();
                let mut seen_dot = false;
                while i < chars.len() {
                    let c = chars[i];
                    if c.is_ascii_digit() {
                        num.push(c);
                        i += 1;
                    } else if c == '_' {
                        i += 1;
                    } else if c == '.' && !seen_dot {
                        seen_dot = true;
                        num.push(c);
                        i += 1;
                    } else {
                        break;
                    }
                }
                if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                    // Only consume scientific notation if followed by digits or +/- digits.
                    let exp_start = i;
                    let mut exp_i = i + 1;
                    let mut exp = String::new();
                    exp.push(chars[i]);
                    if exp_i < chars.len() && (chars[exp_i] == '+' || chars[exp_i] == '-') {
                        exp.push(chars[exp_i]);
                        exp_i += 1;
                    }
                    let digits_start = exp_i;
                    while exp_i < chars.len() && chars[exp_i].is_ascii_digit() {
                        exp.push(chars[exp_i]);
                        exp_i += 1;
                    }
                    if exp_i > digits_start {
                        num.push_str(&exp);
                        i = exp_i;
                    } else {
                        i = exp_start;
                    }
                }
                let val = num.parse::<f64>().ok()?;
                tokens.push(Token::Number(val));
            }
            c if c.is_ascii_alphabetic() => {
                let mut ident = String::new();
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    ident.push(chars[i].to_ascii_lowercase());
                    i += 1;
                }
                tokens.push(Token::Ident(ident));
            }
            _ => return None,
        }
    }

    Some(tokens)
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    has_operation: bool,
}

impl Parser {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<Token> {
        let tok = self.tokens.get(self.pos).cloned();
        if tok.is_some() {
            self.pos += 1;
        }
        tok
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut left = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                Token::Plus => {
                    self.next();
                    self.has_operation = true;
                    left += self.parse_term()?;
                }
                Token::Minus => {
                    self.next();
                    self.has_operation = true;
                    left -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut left = self.parse_unary()?;
        loop {
            match self.peek() {
                Some(Token::Star) => {
                    self.next();
                    self.has_operation = true;
                    left *= self.parse_unary()?;
                }
                Some(Token::Slash) => {
                    self.next();
                    self.has_operation = true;
                    let right = self.parse_unary()?;
                    if right == 0.0 {
                        return None;
                    }
                    left /= right;
                }
                Some(Token::Percent) => {
                    // If followed by a value starter, treat `%` as modulo;
                    // otherwise postfix percentage was already handled in `parse_postfix`.
                    let is_mod = self
                        .tokens
                        .get(self.pos + 1)
                        .is_some_and(starts_primary);
                    if !is_mod {
                        break;
                    }
                    self.next();
                    self.has_operation = true;
                    let right = self.parse_unary()?;
                    if right == 0.0 {
                        return None;
                    }
                    left %= right;
                }
                // Implicit multiplication: `2(3+4)`, `(2+3)(4+5)`, `2pi`, `3sqrt(4)`
                Some(Token::LParen) | Some(Token::Ident(_)) => {
                    self.has_operation = true;
                    left *= self.parse_power()?;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.has_operation = true;
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.next();
                self.has_operation = true;
                Some(-self.parse_unary()?)
            }
            _ => self.parse_power(),
        }
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_postfix()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            self.has_operation = true;
            let exp = self.parse_unary()?;
            Some(base.powf(exp))
        } else {
            Some(base)
        }
    }

    fn parse_postfix(&mut self) -> Option<f64> {
        let mut val = self.parse_primary()?;
        loop {
            match self.peek() {
                Some(Token::Bang) => {
                    self.next();
                    self.has_operation = true;
                    val = factorial(val)?;
                }
                Some(Token::Percent) => {
                    let is_mod = self
                        .tokens
                        .get(self.pos + 1)
                        .is_some_and(starts_primary);
                    if is_mod {
                        break;
                    }
                    self.next();
                    self.has_operation = true;
                    val /= 100.0;
                }
                _ => break,
            }
        }
        Some(val)
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.next()? {
            Token::Number(n) => Some(n),
            Token::LParen => {
                let val = self.parse_expr()?;
                match self.next() {
                    Some(Token::RParen) => Some(val),
                    _ => None,
                }
            }
            Token::Ident(name) => {
                if matches!(self.peek(), Some(Token::LParen)) {
                    self.next(); // consume '('
                    self.has_operation = true;
                    let mut args = Vec::new();
                    if !matches!(self.peek(), Some(Token::RParen)) {
                        args.push(self.parse_expr()?);
                        while matches!(self.peek(), Some(Token::Comma)) {
                            self.next();
                            args.push(self.parse_expr()?);
                        }
                    }
                    if !matches!(self.next(), Some(Token::RParen)) {
                        return None;
                    }
                    eval_function(&name, &args)
                } else {
                    match name.as_str() {
                        "pi" => Some(std::f64::consts::PI),
                        "e" => Some(std::f64::consts::E),
                        "tau" => Some(std::f64::consts::TAU),
                        _ => None,
                    }
                }
            }
            _ => None,
        }
    }
}

fn starts_primary(tok: &Token) -> bool {
    matches!(tok, Token::Number(_) | Token::LParen | Token::Ident(_))
}

fn factorial(val: f64) -> Option<f64> {
    if !val.is_finite() || val < 0.0 || val.fract() != 0.0 || val > 170.0 {
        return None;
    }
    let n = val as u64;
    let mut acc = 1.0_f64;
    for k in 2..=n {
        acc *= k as f64;
    }
    Some(acc)
}

fn eval_function(name: &str, args: &[f64]) -> Option<f64> {
    match (name, args) {
        ("sqrt", [x]) if *x >= 0.0 => Some(x.sqrt()),
        ("abs", [x]) => Some(x.abs()),
        ("sin", [x]) => Some(x.sin()),
        ("cos", [x]) => Some(x.cos()),
        ("tan", [x]) => Some(x.tan()),
        ("asin", [x]) => Some(x.asin()),
        ("acos", [x]) => Some(x.acos()),
        ("atan", [x]) => Some(x.atan()),
        ("ln", [x]) if *x > 0.0 => Some(x.ln()),
        ("log", [x]) if *x > 0.0 => Some(x.log10()),
        ("log", [x, base]) if *x > 0.0 && *base > 0.0 && *base != 1.0 => Some(x.log(*base)),
        ("log2", [x]) if *x > 0.0 => Some(x.log2()),
        ("exp", [x]) => Some(x.exp()),
        ("floor", [x]) => Some(x.floor()),
        ("ceil", [x]) => Some(x.ceil()),
        ("round", [x]) => Some(x.round()),
        ("pow", [x, y]) => Some(x.powf(*y)),
        ("min", xs) if !xs.is_empty() => xs.iter().copied().reduce(f64::min),
        ("max", xs) if !xs.is_empty() => xs.iter().copied().reduce(f64::max),
        _ => None,
    }
}

pub fn eval_expression(input: &str) -> Option<(f64, bool)> {
    let tokens = tokenize(input)?;
    if tokens.is_empty() {
        return None;
    }
    let mut parser = Parser {
        tokens,
        pos: 0,
        has_operation: false,
    };
    let value = parser.parse_expr()?;
    if parser.pos != parser.tokens.len() {
        return None;
    }
    Some((value, parser.has_operation))
}

pub fn format_number(value: f64) -> String {
    let cleaned = if value.abs() < 1e-12 {
        0.0
    } else {
        // Round to 12 significant decimal digits to suppress float noise like 0.30000000000000004.
        let s = format!("{value:.12}");
        if s.contains('.') && value.abs() < 1e15 {
            s.parse::<f64>().unwrap_or(value)
        } else {
            value
        }
    };

    if cleaned == 0.0 {
        return "0".to_string();
    }

    if cleaned.abs() >= 1e15 || (cleaned.abs() > 0.0 && cleaned.abs() < 1e-9) {
        let s = format!("{cleaned:.10e}");
        if let Some((mantissa, exp)) = s.split_once('e') {
            let trimmed = mantissa.trim_end_matches('0').trim_end_matches('.');
            return format!("{trimmed}e{exp}");
        }
        return s;
    }

    let s = format!("{cleaned:.12}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn calc_str(expr: &str) -> Option<String> {
        let (v, _) = eval_expression(expr)?;
        Some(format_number(v))
    }

    #[test]
    fn evaluates_basic_arithmetic_and_precedence() {
        assert_eq!(calc_str("2 + 2").as_deref(), Some("4"));
        assert_eq!(calc_str("2 + 3 * 4").as_deref(), Some("14"));
        assert_eq!(calc_str("(2 + 3) * 4").as_deref(), Some("20"));
        assert_eq!(calc_str("10 / 4").as_deref(), Some("2.5"));
        assert_eq!(calc_str("10 % 3").as_deref(), Some("1"));
        assert_eq!(calc_str("2 ^ 3 ^ 2").as_deref(), Some("512"));
        assert_eq!(calc_str("2 ** 10").as_deref(), Some("1024"));
    }

    #[test]
    fn suppresses_floating_point_noise() {
        assert_eq!(calc_str("0.1 + 0.2").as_deref(), Some("0.3"));
        assert_eq!(calc_str("1 - 1").as_deref(), Some("0"));
    }

    #[test]
    fn supports_implicit_mul_percent_factorial_and_functions() {
        assert_eq!(calc_str("2(3 + 4)").as_deref(), Some("14"));
        assert_eq!(calc_str("50%").as_deref(), Some("0.5"));
        assert_eq!(calc_str("200 * 15%").as_deref(), Some("30"));
        assert_eq!(calc_str("5!").as_deref(), Some("120"));
        assert_eq!(calc_str("sqrt(81)").as_deref(), Some("9"));
        assert_eq!(calc_str("log(1000)").as_deref(), Some("3"));
        assert_eq!(calc_str("log(8, 2)").as_deref(), Some("3"));
        assert_eq!(calc_str("max(2, 9, 4)").as_deref(), Some("9"));
    }

    #[test]
    fn ignores_non_expressions_in_general_search() {
        let p = CalculatorProvider::new();
        assert!(p.search(&Query::new("42", 10)).is_empty());
        assert!(p.search(&Query::new("e", 10)).is_empty());
        assert!(p.search(&Query::new("pi", 10)).is_empty());
        assert!(p.search(&Query::new("settings", 10)).is_empty());
        assert!(p.search(&Query::new("2 +", 10)).is_empty());
        assert!(p.search(&Query::new("1 / 0", 10)).is_empty());

        let res = p.search(&Query::new("12 * 12", 10));
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].title, "144");
        assert_eq!(res[0].actions, vec![Action::CopyResult("144".into())]);
    }

    #[test]
    fn evaluates_constants_in_explicit_calc_mode() {
        let p = CalculatorProvider::new();
        let res = p.search_explicit(&Query::new("pi", 10));
        assert_eq!(res.len(), 1);
        assert!(res[0].title.starts_with("3.14159"));
    }
}

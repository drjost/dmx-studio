//! The formula language of the expression device (ADR-0062): an own small
//! recursive-descent parser that compiles a text once to a tree, and an
//! evaluator that runs the tree per fixture and frame without allocating.
//!
//! The client has the same language in `client/src/lib/expression.ts`; both
//! run the table `tests/data/expression-cases.json`, so a plot shows what
//! the engine sends. The language has no loops, no assignment and no names
//! beyond a fixed list, so evaluation time is bounded by the formula length
//! and nothing can reach outside the variables (NFR-054).
//!
//! @req FR-491, FR-492, FR-493, FR-494, FR-496, FR-499, NFR-054

use std::fmt;

/// The longest formula, in characters (FR-494).
pub const MAX_LENGTH: usize = 256;
/// The deepest nesting of round brackets (FR-494).
pub const MAX_DEPTH: usize = 32;

/// Why a text is not a formula, in plain words (FR-494).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExprError(pub String);

impl fmt::Display for ExprError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The values a formula can read (FR-491).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vars {
    /// Seconds since the launch of the clip or the start of the device.
    pub t: f64,
    /// Beats since the same moment.
    pub beat: f64,
    /// Index of the fixture among the fixtures of the device.
    pub i: f64,
    /// Number of these fixtures.
    pub n: f64,
    /// The value that arrives from the device on the left, 0 to 1.
    pub value: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Var {
    T,
    Beat,
    I,
    N,
    Value,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Func {
    Sin,
    Cos,
    Abs,
    Min,
    Max,
    Floor,
    Sqrt,
    Pow,
    Clamp,
    Noise,
}

impl Func {
    fn named(name: &str) -> Option<(Func, usize)> {
        Some(match name {
            "sin" => (Func::Sin, 1),
            "cos" => (Func::Cos, 1),
            "abs" => (Func::Abs, 1),
            "min" => (Func::Min, 2),
            "max" => (Func::Max, 2),
            "floor" => (Func::Floor, 1),
            "sqrt" => (Func::Sqrt, 1),
            "pow" => (Func::Pow, 2),
            "clamp" => (Func::Clamp, 3),
            "noise" => (Func::Noise, 1),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Number(f64),
    Var(Var),
    Neg(Box<Node>),
    Binary(char, Box<Node>, Box<Node>),
    Call(Func, Vec<Node>),
}

/// A compiled formula.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    root: Node,
}

// ---- evaluation ---------------------------------------------------------

/// The smaller of two numbers; not a number if either is not (the same in
/// Rust and in the browser).
fn smaller(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else {
        b
    }
}

fn larger(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else {
        b
    }
}

/// A step noise: the same value for every argument with the same whole
/// part, from 0 up to but not including 1. A fixed hash of 32-bit words, so
/// that the browser computes the same value.
fn noise(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::NAN;
    }
    let k = x
        .floor()
        .clamp(-9_007_199_254_740_992.0, 9_007_199_254_740_992.0) as i64;
    let low = k as u32;
    let high = (k >> 32) as u32;
    let mut h = low.wrapping_mul(0x9E37_79B1) ^ high.wrapping_mul(0x85EB_CA6B) ^ 0x27D4_EB2F;
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    f64::from(h) / 4_294_967_296.0
}

fn power(a: f64, b: f64) -> f64 {
    if a.is_finite() && b.is_finite() {
        a.powf(b)
    } else {
        f64::NAN
    }
}

fn run(node: &Node, v: &Vars) -> f64 {
    match node {
        Node::Number(n) => *n,
        Node::Var(var) => match var {
            Var::T => v.t,
            Var::Beat => v.beat,
            Var::I => v.i,
            Var::N => v.n,
            Var::Value => v.value,
        },
        Node::Neg(inner) => -run(inner, v),
        Node::Binary(op, a, b) => {
            let (a, b) = (run(a, v), run(b, v));
            match op {
                '+' => a + b,
                '-' => a - b,
                '*' => a * b,
                '/' => a / b,
                '%' => a % b,
                _ => power(a, b),
            }
        }
        Node::Call(func, args) => {
            let arg = |k: usize| run(&args[k], v);
            match func {
                Func::Sin => arg(0).sin(),
                Func::Cos => arg(0).cos(),
                Func::Abs => arg(0).abs(),
                Func::Min => smaller(arg(0), arg(1)),
                Func::Max => larger(arg(0), arg(1)),
                Func::Floor => arg(0).floor(),
                Func::Sqrt => arg(0).sqrt(),
                Func::Pow => power(arg(0), arg(1)),
                Func::Clamp => smaller(larger(arg(0), arg(1)), arg(2)),
                Func::Noise => noise(arg(0)),
            }
        }
    }
}

impl Formula {
    /// The result for `vars`; it may be not a number or infinite, which the
    /// caller treats as "no number" (FR-496). Never panics, never
    /// allocates.
    pub fn eval(&self, vars: &Vars) -> f64 {
        run(&self.root, vars)
    }

    /// The result limited to 0 … 1, or `None` where the formula gives no
    /// number (FR-496).
    pub fn level(&self, vars: &Vars) -> Option<f64> {
        let result = self.eval(vars);
        result.is_finite().then(|| result.clamp(0.0, 1.0))
    }
}

// ---- parsing ------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Word(String),
    Sign(char),
    End,
}

struct Parser<'a> {
    chars: &'a [char],
    at: usize,
    token: Token,
    /// Where the current token starts.
    from: usize,
    depth: usize,
}

fn ends_early() -> ExprError {
    ExprError("The formula ends too early.".into())
}

impl<'a> Parser<'a> {
    fn new(chars: &'a [char]) -> Result<Self, ExprError> {
        let mut parser = Parser {
            chars,
            at: 0,
            token: Token::End,
            from: 0,
            depth: 0,
        };
        parser.advance()?;
        Ok(parser)
    }

    /// Reads the next token; an unknown sign is refused when it is reached,
    /// so the first problem from the left is the one named.
    fn advance(&mut self) -> Result<(), ExprError> {
        while self.at < self.chars.len() && matches!(self.chars[self.at], ' ' | '\t' | '\n' | '\r')
        {
            self.at += 1;
        }
        self.from = self.at;
        let Some(&c) = self.chars.get(self.at) else {
            self.token = Token::End;
            return Ok(());
        };
        if c.is_ascii_digit() || c == '.' {
            let mut end = self.at;
            let mut seen_dot = false;
            let mut digits = 0;
            while let Some(&d) = self.chars.get(end) {
                if d.is_ascii_digit() {
                    digits += 1;
                } else if d == '.' && !seen_dot {
                    seen_dot = true;
                } else {
                    break;
                }
                end += 1;
            }
            let text: String = self.chars[self.at..end].iter().collect();
            if digits == 0 {
                return Err(ExprError(format!("\"{text}\" is not a number.")));
            }
            self.at = end;
            let value: f64 = text
                .parse()
                .map_err(|_| ExprError(format!("\"{text}\" is not a number.")))?;
            self.token = Token::Number(value);
        } else if c.is_ascii_alphabetic() || c == '_' {
            let mut end = self.at;
            while self
                .chars
                .get(end)
                .is_some_and(|d| d.is_ascii_alphanumeric() || *d == '_')
            {
                end += 1;
            }
            self.token = Token::Word(self.chars[self.at..end].iter().collect());
            self.at = end;
        } else if "+-*/%^(),".contains(c) {
            self.token = Token::Sign(c);
            self.at += 1;
        } else {
            return Err(ExprError(format!("The sign \"{c}\" is not allowed here.")));
        }
        Ok(())
    }

    fn describe(&self) -> String {
        match &self.token {
            Token::End => String::new(),
            _ => self.chars[self.from..self.at].iter().collect(),
        }
    }

    fn unexpected(&self) -> ExprError {
        if self.token == Token::End {
            ends_early()
        } else {
            ExprError(format!("\"{}\" is not expected here.", self.describe()))
        }
    }

    fn sign(&self, c: char) -> bool {
        self.token == Token::Sign(c)
    }

    fn expr(&mut self) -> Result<Node, ExprError> {
        let mut left = self.term()?;
        while let Token::Sign(op @ ('+' | '-')) = self.token {
            self.advance()?;
            let right = self.term()?;
            left = Node::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn term(&mut self) -> Result<Node, ExprError> {
        let mut left = self.unary()?;
        while let Token::Sign(op @ ('*' | '/' | '%')) = self.token {
            self.advance()?;
            let right = self.unary()?;
            left = Node::Binary(op, Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    /// A leading sign, which binds more loosely than `^` (so -2^2 is -4).
    fn unary(&mut self) -> Result<Node, ExprError> {
        match self.token {
            Token::Sign('-') => {
                self.advance()?;
                Ok(Node::Neg(Box::new(self.unary()?)))
            }
            Token::Sign('+') => {
                self.advance()?;
                self.unary()
            }
            _ => self.power(),
        }
    }

    /// `^` groups from the right and takes a signed exponent.
    fn power(&mut self) -> Result<Node, ExprError> {
        let base = self.primary()?;
        if self.sign('^') {
            self.advance()?;
            let exponent = self.unary()?;
            return Ok(Node::Binary('^', Box::new(base), Box::new(exponent)));
        }
        Ok(base)
    }

    fn open(&mut self) -> Result<(), ExprError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(ExprError(format!(
                "The brackets are nested deeper than {MAX_DEPTH} levels."
            )));
        }
        self.advance()
    }

    fn close(&mut self) -> Result<(), ExprError> {
        if self.sign(')') {
            self.depth -= 1;
            self.advance()
        } else if self.token == Token::End {
            Err(ExprError("A closing bracket is missing.".into()))
        } else {
            Err(self.unexpected())
        }
    }

    fn primary(&mut self) -> Result<Node, ExprError> {
        match self.token.clone() {
            Token::Number(n) => {
                self.advance()?;
                Ok(Node::Number(n))
            }
            Token::Sign('(') => {
                self.open()?;
                let inner = self.expr()?;
                self.close()?;
                Ok(inner)
            }
            Token::Word(word) => {
                let function = Func::named(&word);
                let node = match word.as_str() {
                    _ if function.is_some() => None,
                    "t" => Some(Node::Var(Var::T)),
                    "beat" => Some(Node::Var(Var::Beat)),
                    "i" => Some(Node::Var(Var::I)),
                    "n" => Some(Node::Var(Var::N)),
                    "value" => Some(Node::Var(Var::Value)),
                    "PI" => Some(Node::Number(std::f64::consts::PI)),
                    "TAU" => Some(Node::Number(std::f64::consts::TAU)),
                    _ => return Err(ExprError(format!("\"{word}\" is not known here."))),
                };
                // The word is known before the next sign is read, so that
                // the first problem from the left is the one named.
                self.advance()?;
                let call = self.sign('(');
                if let Some((func, count)) = function {
                    if !call {
                        return Err(ExprError(format!(
                            "\"{word}\" needs brackets with its values."
                        )));
                    }
                    return self.call(&word, func, count);
                }
                if call {
                    return Err(ExprError(format!("\"{word}\" is not a function.")));
                }
                Ok(node.unwrap_or(Node::Number(0.0)))
            }
            _ => Err(self.unexpected()),
        }
    }

    fn call(&mut self, word: &str, func: Func, count: usize) -> Result<Node, ExprError> {
        self.open()?;
        let mut args = Vec::with_capacity(count);
        loop {
            args.push(self.expr()?);
            if self.sign(',') {
                self.advance()?;
            } else {
                break;
            }
        }
        self.close()?;
        if args.len() != count {
            let values = if count == 1 { "value" } else { "values" };
            return Err(ExprError(format!("\"{word}\" needs {count} {values}.")));
        }
        Ok(Node::Call(func, args))
    }
}

/// Compiles `text` once; the result is evaluated per fixture and frame
/// (FR-494, ADR-0062).
pub fn compile(text: &str) -> Result<Formula, ExprError> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() > MAX_LENGTH {
        return Err(ExprError(format!(
            "The formula is longer than {MAX_LENGTH} characters."
        )));
    }
    let mut parser = Parser::new(&chars)?;
    if parser.token == Token::End {
        return Err(ExprError("The formula is empty.".into()));
    }
    let root = parser.expr()?;
    if parser.token != Token::End {
        return Err(parser.unexpected());
    }
    Ok(Formula { root })
}

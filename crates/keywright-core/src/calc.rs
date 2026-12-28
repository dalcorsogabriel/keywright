//! A small calculator for the command palette: `= 12*(3+4)/2`, `2^10`,
//! `15% of 80`, `sqrt(2)`. Accepts `,` as the decimal separator too.

/// Longer than any sum typed by hand. Each open parenthesis takes some of
/// the stack: a pasted text full of them must not use it up.
const MAX_LEN: usize = 400;

/// Evaluates an expression. Returns `None` when it is not math.
pub fn eval(input: &str) -> Option<f64> {
    let text = input.trim().trim_start_matches('=').trim();
    if text.is_empty() || text.len() > MAX_LEN || !text.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    // "15% of 80" → 15/100*80
    let lowered = text.to_lowercase();
    let normalized = if let Some((a, b)) = lowered.split_once("% of ") {
        format!("({a})/100*({b})")
    } else if let Some((a, b)) = lowered.split_once("% de ") {
        format!("({a})/100*({b})")
    } else {
        lowered
    };
    let mut p = Parser {
        chars: normalized
            .replace(',', ".")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect(),
        pos: 0,
    };
    let v = p.expr()?;
    if p.pos != p.chars.len() || !v.is_finite() {
        return None;
    }
    Some(v)
}

/// Formats a result without float noise (0.1+0.2 → 0.3).
pub fn format(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let s = format!("{:.10}", v);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }
    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.term()?;
        loop {
            if self.eat('+') {
                v += self.term()?;
            } else if self.eat('-') {
                v -= self.term()?;
            } else {
                return Some(v);
            }
        }
    }
    fn term(&mut self) -> Option<f64> {
        let mut v = self.power()?;
        loop {
            if self.eat('*') || self.eat('x') || self.eat('×') {
                v *= self.power()?;
            } else if self.eat('/') || self.eat('÷') {
                v /= self.power()?;
            } else if self.eat('%') {
                // a % b is modulo when followed by an operand
                if self.peek().is_some_and(|c| c.is_ascii_digit() || c == '(') {
                    v %= self.power()?;
                } else {
                    v /= 100.0;
                }
            } else {
                return Some(v);
            }
        }
    }
    fn power(&mut self) -> Option<f64> {
        let base = self.unary()?;
        if self.eat('^') {
            let exp = self.power()?;
            return Some(base.powf(exp));
        }
        Some(base)
    }
    fn unary(&mut self) -> Option<f64> {
        if self.eat('-') {
            return Some(-self.unary()?);
        }
        if self.eat('+') {
            return self.unary();
        }
        self.atom()
    }
    fn atom(&mut self) -> Option<f64> {
        if self.eat('(') {
            let v = self.expr()?;
            return self.eat(')').then_some(v);
        }
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            self.pos += 1;
        }
        if self.pos > start {
            let name: String = self.chars[start..self.pos].iter().collect();
            return match name.as_str() {
                "pi" => Some(std::f64::consts::PI),
                "e" => Some(std::f64::consts::E),
                f => {
                    let arg = if self.eat('(') {
                        let v = self.expr()?;
                        if !self.eat(')') {
                            return None;
                        }
                        v
                    } else {
                        return None;
                    };
                    match f {
                        "sqrt" => Some(arg.sqrt()),
                        "abs" => Some(arg.abs()),
                        "round" => Some(arg.round()),
                        "floor" => Some(arg.floor()),
                        "ceil" => Some(arg.ceil()),
                        "ln" => Some(arg.ln()),
                        "log" => Some(arg.log10()),
                        "sin" => Some(arg.sin()),
                        "cos" => Some(arg.cos()),
                        "tan" => Some(arg.tan()),
                        _ => None,
                    }
                }
            };
        }
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.pos += 1;
        }
        if self.pos == start {
            return None;
        }
        let num: String = self.chars[start..self.pos].iter().collect();
        num.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pile_of_parentheses_does_not_use_up_the_stack() {
        for c in ["(", "-", "sqrt("] {
            assert_eq!(eval(&format!("{}1", c.repeat(300_000))), None);
            let _ = eval(&format!("{}1", c.repeat(80)));
        }
        assert_eq!(
            eval(&format!("{}2{}", "(".repeat(150), ")".repeat(150))),
            Some(2.0)
        );
    }

    #[test]
    fn arithmetic() {
        assert_eq!(eval("= 12*(3+4)/2"), Some(42.0));
        assert_eq!(eval("2^10"), Some(1024.0));
        assert_eq!(eval("-3 + 5"), Some(2.0));
        assert_eq!(eval("1,5 * 2"), Some(3.0));
        assert_eq!(eval("10 % 3"), Some(1.0));
        assert_eq!(eval("50%"), Some(0.5));
        assert_eq!(eval("15% of 80"), Some(12.0));
        assert_eq!(eval("sqrt(16)+abs(-1)"), Some(5.0));
    }

    #[test]
    fn not_math() {
        assert_eq!(eval("hello"), None);
        assert_eq!(eval("notepad"), None);
        assert_eq!(eval("1+"), None);
        assert_eq!(eval("(1+2"), None);
        assert_eq!(eval("1/0"), None);
    }

    #[test]
    fn formatting() {
        assert_eq!(format(0.1 + 0.2), "0.3");
        assert_eq!(format(42.0), "42");
        assert_eq!(format(1.0 / 3.0), "0.3333333333");
    }
}

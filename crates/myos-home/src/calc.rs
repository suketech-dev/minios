//! Zero-dependency Spotlight arithmetic evaluator (+, -, *, /, %, ^, parentheses).

pub(crate) fn eval_expr(input: &str) -> Option<String> {
    let s = input.trim();
    if s.is_empty() || s.len() > 128 {
        return None;
    }
    let has_op = s.bytes().any(|b| matches!(b, b'+' | b'-' | b'*' | b'/' | b'^' | b'%'));
    let has_digit = s.bytes().any(|b| b.is_ascii_digit());
    if !has_op || !has_digit {
        return None;
    }
    if !s.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'*' | b'/' | b'^' | b'%' | b'(' | b')' | b'.' | b' ')) {
        return None;
    }
    let mut p = Parser { bytes: s.as_bytes(), pos: 0 };
    let val = p.parse_add()?;
    p.skip_ws();
    if p.pos != p.bytes.len() || !val.is_finite() {
        return None;
    }
    Some(format_num(val))
}

fn format_num(v: f64) -> String {
    let clean = if v.abs() < 1e-12 { 0.0 } else { v };
    if (clean - clean.round()).abs() < 1e-9 && clean.abs() < 1e15 {
        format!("{}", clean.round() as i64)
    } else {
        let s = format!("{clean:.6}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos] == b' ' {
            self.pos += 1;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }
    fn parse_add(&mut self) -> Option<f64> {
        let mut lhs = self.parse_mul()?;
        while let Some(op @ (b'+' | b'-')) = self.peek() {
            self.pos += 1;
            let rhs = self.parse_mul()?;
            lhs = if op == b'+' { lhs + rhs } else { lhs - rhs };
        }
        Some(lhs)
    }
    fn parse_mul(&mut self) -> Option<f64> {
        let mut lhs = self.parse_pow()?;
        while let Some(op @ (b'*' | b'/' | b'%')) = self.peek() {
            self.pos += 1;
            let rhs = self.parse_pow()?;
            lhs = match op {
                b'*' => lhs * rhs,
                b'/' => if rhs == 0.0 { return None; } else { lhs / rhs },
                _ => if rhs == 0.0 { return None; } else { lhs % rhs },
            };
        }
        Some(lhs)
    }
    fn parse_pow(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if self.peek() == Some(b'^') {
            self.pos += 1;
            let exp = self.parse_pow()?;
            return Some(base.powf(exp));
        }
        Some(base)
    }
    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(b'-') => { self.pos += 1; Some(-self.parse_unary()?) }
            Some(b'+') => { self.pos += 1; self.parse_unary() }
            _ => self.parse_atom(),
        }
    }
    fn parse_atom(&mut self) -> Option<f64> {
        if self.peek() == Some(b'(') {
            self.pos += 1;
            let v = self.parse_add()?;
            if self.peek() != Some(b')') { return None; }
            self.pos += 1;
            return Some(v);
        }
        let start = self.pos;
        let mut dots = 0u8;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b.is_ascii_digit() { self.pos += 1; }
            else if b == b'.' && dots == 0 { dots = 1; self.pos += 1; }
            else { break; }
        }
        if self.pos == start { return None; }
        std::str::from_utf8(&self.bytes[start..self.pos]).ok()?.parse::<f64>().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::eval_expr;
    #[test]
    fn evaluates_expressions() {
        assert_eq!(eval_expr("24 * 365"), Some("8760".into()));
        assert_eq!(eval_expr("(250 + 180) * 1.07"), Some("460.1".into()));
        assert_eq!(eval_expr("2^10"), Some("1024".into()));
        assert_eq!(eval_expr("10 / 0"), None);
        assert_eq!(eval_expr("2026"), None);
        assert_eq!(eval_expr("firefox"), None);
    }
}

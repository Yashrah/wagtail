//! Python semantics the ports rely on: numbers that keep the int/float
//! distinction, correctly rounded true division, `int(str)` parsing, and
//! `repr` for `str` and `float`.

use std::cmp::Ordering;
use std::fmt;

use crate::py_unicode_tables::{DECIMAL_ZEROS, NONASCII_SPACE, NONPRINTABLE};

/// A Python exception: its type name and `str(e)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PyError {
    pub kind: String,
    pub message: String,
}

impl PyError {
    pub fn new(kind: &str, message: impl Into<String>) -> Self {
        Self {
            kind: kind.to_owned(),
            message: message.into(),
        }
    }

    pub fn value_error(message: impl Into<String>) -> Self {
        Self::new("ValueError", message)
    }

    pub fn type_error(message: impl Into<String>) -> Self {
        Self::new("TypeError", message)
    }

    pub fn zero_division() -> Self {
        Self::new("ZeroDivisionError", "division by zero")
    }

    /// Python ints are unbounded; this port stores them as `i64`. A value
    /// outside that range raises this instead of silently wrapping.
    pub fn int_limit() -> Self {
        Self::new(
            "PortLimitError",
            "integer outside the i64 range supported by the Rust port",
        )
    }
}

impl fmt::Display for PyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.kind, self.message)
    }
}

impl std::error::Error for PyError {}

/// A Python `int` (limited to `i64`) or `float`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Num {
    Int(i64),
    Float(f64),
}

impl Num {
    /// `float(x)`. Every `i64` converts without overflow; `as` rounds to
    /// nearest with ties to even, as CPython does.
    pub fn to_f64(self) -> f64 {
        match self {
            Num::Int(i) => i as f64,
            Num::Float(f) => f,
        }
    }

    pub fn py_add(self, other: Num) -> Result<Num, PyError> {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => a
                .checked_add(b)
                .map(Num::Int)
                .ok_or_else(PyError::int_limit),
            _ => Ok(Num::Float(self.to_f64() + other.to_f64())),
        }
    }

    pub fn py_sub(self, other: Num) -> Result<Num, PyError> {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => a
                .checked_sub(b)
                .map(Num::Int)
                .ok_or_else(PyError::int_limit),
            _ => Ok(Num::Float(self.to_f64() - other.to_f64())),
        }
    }

    pub fn py_mul(self, other: Num) -> Result<Num, PyError> {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => a
                .checked_mul(b)
                .map(Num::Int)
                .ok_or_else(PyError::int_limit),
            _ => Ok(Num::Float(self.to_f64() * other.to_f64())),
        }
    }

    /// `self / other` (true division).
    pub fn truediv(self, other: Num) -> Result<Num, PyError> {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => true_div_int(a, b).map(Num::Float),
            _ => {
                let d = other.to_f64();
                if d == 0.0 {
                    Err(PyError::zero_division())
                } else {
                    Ok(Num::Float(self.to_f64() / d))
                }
            }
        }
    }

    /// `int(math.floor(x))`.
    pub fn floor_int(self) -> Result<Num, PyError> {
        match self {
            Num::Int(i) => Ok(Num::Int(i)),
            Num::Float(f) => float_to_int(f.floor()).map(Num::Int),
        }
    }

    /// `int(math.ceil(x))`.
    pub fn ceil_int(self) -> Result<Num, PyError> {
        match self {
            Num::Int(i) => Ok(Num::Int(i)),
            Num::Float(f) => float_to_int(f.ceil()).map(Num::Int),
        }
    }

    /// `int(x)`: truncates a float toward zero.
    pub fn int(self) -> Result<Num, PyError> {
        match self {
            Num::Int(i) => Ok(Num::Int(i)),
            Num::Float(f) => float_to_int(f.trunc()).map(Num::Int),
        }
    }
}

/// Converts an integral float to `i64` the way `int()` does.
fn float_to_int(f: f64) -> Result<i64, PyError> {
    if f.is_nan() {
        return Err(PyError::value_error("cannot convert float NaN to integer"));
    }
    if f.is_infinite() {
        return Err(PyError::new(
            "OverflowError",
            "cannot convert float infinity to integer",
        ));
    }
    // -2^63 is exact; 2^63 is the first float above i64::MAX.
    if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&f) {
        Ok(f as i64)
    } else {
        Err(PyError::int_limit())
    }
}

/// Exact comparison of an int and a float, as Python does (no rounding of
/// the int). `None` when the float is NaN.
fn cmp_int_float(i: i64, f: f64) -> Option<Ordering> {
    if f.is_nan() {
        return None;
    }
    if f >= 9_223_372_036_854_775_808.0 {
        return Some(Ordering::Less);
    }
    if f < -9_223_372_036_854_775_808.0 {
        return Some(Ordering::Greater);
    }
    let t = f.trunc();
    let ti = t as i64;
    match i.cmp(&ti) {
        Ordering::Equal => 0.0f64.partial_cmp(&(f - t)),
        other => Some(other),
    }
}

pub fn py_cmp(a: Num, b: Num) -> Option<Ordering> {
    match (a, b) {
        (Num::Int(x), Num::Int(y)) => Some(x.cmp(&y)),
        (Num::Float(x), Num::Float(y)) => x.partial_cmp(&y),
        (Num::Int(x), Num::Float(y)) => cmp_int_float(x, y),
        (Num::Float(x), Num::Int(y)) => cmp_int_float(y, x).map(Ordering::reverse),
    }
}

pub fn py_lt(a: Num, b: Num) -> bool {
    py_cmp(a, b) == Some(Ordering::Less)
}

pub fn py_gt(a: Num, b: Num) -> bool {
    py_cmp(a, b) == Some(Ordering::Greater)
}

pub fn py_ge(a: Num, b: Num) -> bool {
    matches!(py_cmp(a, b), Some(Ordering::Greater | Ordering::Equal))
}

/// `min(a, b)`: keeps `a` unless `b < a`.
pub fn py_min(a: Num, b: Num) -> Num {
    if py_lt(b, a) {
        b
    } else {
        a
    }
}

/// `max(a, b)`: keeps `a` unless `b > a`.
pub fn py_max(a: Num, b: Num) -> Num {
    if py_gt(b, a) {
        b
    } else {
        a
    }
}

const TWO_POW_53: u64 = 1 << 53;

fn bit_length(n: u128) -> i32 {
    // leading_zeros is at most 128, so this fits in i32.
    128i32.saturating_sub(i32::try_from(n.leading_zeros()).unwrap_or(128))
}

/// `a / b` for Python ints: the exactly rounded quotient (ties to even).
pub fn true_div_int(a: i64, b: i64) -> Result<f64, PyError> {
    if b == 0 {
        return Err(PyError::zero_division());
    }
    let na = a.unsigned_abs();
    let nb = b.unsigned_abs();
    if na <= TWO_POW_53 && nb <= TWO_POW_53 {
        // Both convert exactly, so one IEEE division is correctly rounded.
        return Ok(a as f64 / b as f64);
    }
    let negative = (a < 0) != (b < 0);
    let na = u128::from(na);
    let nb = u128::from(nb);
    // Scale so the integer quotient has 55 or 56 bits: two or three bits
    // below the 53-bit mantissa, plus the remainder as a sticky bit.
    let k = 55i32
        .saturating_add(bit_length(nb))
        .saturating_sub(bit_length(na));
    let (n, d) = if k >= 0 {
        (na << k.unsigned_abs(), nb)
    } else {
        (na, nb << k.unsigned_abs())
    };
    let q = n.checked_div(d).ok_or_else(PyError::zero_division)?;
    let inexact = n.checked_rem(d).ok_or_else(PyError::zero_division)? != 0;
    let extra = bit_length(q).saturating_sub(53).unsigned_abs();
    let mut mant = q >> extra;
    let low = q & ((1u128 << extra).saturating_sub(1));
    let half = 1u128 << extra.saturating_sub(1);
    if low > half || (low == half && (inexact || mant & 1 == 1)) {
        mant = mant.saturating_add(1);
    }
    let exp = i32::try_from(extra).unwrap_or(0).saturating_sub(k);
    // mant <= 2^53 converts exactly and the scale is a power of two, so the
    // product is exact (the result lies well inside the normal range).
    let magnitude = (mant as f64) * 2f64.powi(exp);
    Ok(if negative { -magnitude } else { magnitude })
}

fn is_nonascii_space(c: char) -> bool {
    NONASCII_SPACE.binary_search(&u32::from(c)).is_ok()
}

/// The value of a Unicode decimal digit (`str.isdecimal()`), if `c` is one.
fn decimal_value(c: char) -> Option<u8> {
    let cp = u32::from(c);
    let idx = match DECIMAL_ZEROS.binary_search(&cp) {
        Ok(i) => i,
        Err(0) => return None,
        Err(i) => i.saturating_sub(1),
    };
    let zero = *DECIMAL_ZEROS.get(idx)?;
    let offset = cp.checked_sub(zero)?;
    if offset < 10 {
        u8::try_from(offset).ok()
    } else {
        None
    }
}

fn is_printable(c: char) -> bool {
    let cp = u32::from(c);
    let idx = match NONPRINTABLE.binary_search_by(|&(lo, _)| lo.cmp(&cp)) {
        Ok(_) => return false,
        Err(0) => return true,
        Err(i) => i.saturating_sub(1),
    };
    match NONPRINTABLE.get(idx) {
        Some(&(_, hi)) => cp > hi,
        None => true,
    }
}

/// `repr(s)` for a `str`.
pub fn str_repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len().saturating_add(2));
    out.push(quote);
    for c in s.chars() {
        let cp = u32::from(c);
        if c == quote || c == '\\' {
            out.push('\\');
            out.push(c);
        } else if c == '\t' {
            out.push_str("\\t");
        } else if c == '\n' {
            out.push_str("\\n");
        } else if c == '\r' {
            out.push_str("\\r");
        } else if cp < 0x20 || cp == 0x7f {
            out.push_str(&format!("\\x{cp:02x}"));
        } else if cp < 0x7f || is_printable(c) {
            out.push(c);
        } else if cp <= 0xff {
            out.push_str(&format!("\\x{cp:02x}"));
        } else if cp <= 0xffff {
            out.push_str(&format!("\\u{cp:04x}"));
        } else {
            out.push_str(&format!("\\U{cp:08x}"));
        }
    }
    out.push(quote);
    out
}

/// `repr(f)` for a `float`.
pub fn float_repr(f: f64) -> String {
    if f.is_nan() {
        return "nan".to_owned();
    }
    if f.is_infinite() {
        return if f > 0.0 { "inf" } else { "-inf" }.to_owned();
    }
    // `{:e}` gives the shortest round-trip digits, as Python's repr does.
    let sci = format!("{f:e}");
    let (mantissa, exp) = sci.split_once('e').unwrap_or((sci.as_str(), "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let (sign, mantissa) = match mantissa.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", mantissa),
    };
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let ndigits = i32::try_from(digits.chars().count()).unwrap_or(i32::MAX);
    let body = if (-4..16).contains(&exp) {
        if exp >= 0 {
            let int_len = exp.saturating_add(1);
            if ndigits <= int_len {
                let zeros = "0".repeat(int_len.saturating_sub(ndigits).unsigned_abs() as usize);
                format!("{digits}{zeros}.0")
            } else {
                let split = int_len.unsigned_abs() as usize;
                let (int_part, frac): (String, String) = (
                    digits.chars().take(split).collect(),
                    digits.chars().skip(split).collect(),
                );
                format!("{int_part}.{frac}")
            }
        } else {
            let zeros = "0".repeat(exp.saturating_neg().saturating_sub(1).unsigned_abs() as usize);
            format!("0.{zeros}{digits}")
        }
    } else {
        let mut chars = digits.chars();
        let first: String = chars.next().into_iter().collect();
        let rest: String = chars.collect();
        let exp_sign = if exp < 0 { '-' } else { '+' };
        let dot = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        format!("{first}{dot}e{exp_sign}{:02}", exp.unsigned_abs())
    };
    format!("{sign}{body}")
}

/// CPython's default `sys.get_int_max_str_digits()`.
const INT_MAX_STR_DIGITS: usize = 4300;

/// A parsed base-10 integer literal: its sign and ASCII digits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntLiteral {
    pub negative: bool,
    pub digits: String,
}

impl IntLiteral {
    pub fn is_zero(&self) -> bool {
        self.digits.bytes().all(|b| b == b'0')
    }

    pub fn to_i64(&self) -> Result<i64, PyError> {
        let magnitude: i128 = self
            .digits
            .trim_start_matches('0')
            .parse::<u64>()
            .map(i128::from)
            .or_else(|e| match e.kind() {
                std::num::IntErrorKind::Empty => Ok(0),
                _ => Err(PyError::int_limit()),
            })?;
        let value = if self.negative {
            magnitude.saturating_neg()
        } else {
            magnitude
        };
        i64::try_from(value).map_err(|_| PyError::int_limit())
    }

    /// `int(s) / 100`, exactly rounded. Moving the decimal point and parsing
    /// is exact for any size of int, and Rust's float parsing rounds correctly.
    pub fn div_100(&self) -> Result<f64, PyError> {
        if self.is_zero() {
            return Ok(0.0);
        }
        let sign = if self.negative { "-" } else { "" };
        let value: f64 = format!("{sign}{}e-2", self.digits)
            .parse()
            .map_err(|_| PyError::value_error("invalid digits"))?;
        if value.is_infinite() {
            Err(PyError::new(
                "OverflowError",
                "integer division result too large for a float",
            ))
        } else {
            Ok(value)
        }
    }
}

fn is_ascii_space(b: char) -> bool {
    matches!(b, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r')
}

/// `int(s)` for a `str` with the default base 10.
pub fn parse_int_literal(s: &str) -> Result<IntLiteral, PyError> {
    let invalid = || {
        let repr: String = str_repr(s).chars().take(200).collect();
        PyError::value_error(format!("invalid literal for int() with base 10: {repr}"))
    };
    // CPython first maps non-ASCII spaces to ' ' and Unicode decimal digits
    // to ASCII; any other non-ASCII character makes the literal invalid.
    let ascii: Vec<char> = s
        .chars()
        .map(|c| {
            if c.is_ascii() {
                c
            } else if is_nonascii_space(c) {
                ' '
            } else if let Some(d) = decimal_value(c) {
                char::from(b'0'.saturating_add(d))
            } else {
                '?'
            }
        })
        .collect();
    let mut it = ascii.iter().copied().peekable();
    while it.next_if(|c| is_ascii_space(*c)).is_some() {}
    let mut negative = false;
    if let Some(c) = it.next_if(|c| *c == '+' || *c == '-') {
        negative = c == '-';
    }
    let mut digits = String::new();
    loop {
        match it.next_if(char::is_ascii_digit) {
            Some(d) => digits.push(d),
            None => return Err(invalid()),
        }
        while let Some(d) = it.next_if(char::is_ascii_digit) {
            digits.push(d);
        }
        if it.next_if(|c| *c == '_').is_none() {
            break;
        }
    }
    while it.next_if(|c| is_ascii_space(*c)).is_some() {}
    // CPython's C parser stops at a NUL and checks the digit limit before
    // noticing that the string continues past it.
    let stopped_at_nul = match it.next() {
        None => false,
        Some('\0') => true,
        Some(_) => return Err(invalid()),
    };
    if digits.len() > INT_MAX_STR_DIGITS {
        return Err(PyError::value_error(format!(
            "Exceeds the limit ({INT_MAX_STR_DIGITS} digits) for integer string conversion: \
             value has {} digits; use sys.set_int_max_str_digits() to increase the limit",
            digits.len()
        )));
    }
    if stopped_at_nul {
        return Err(invalid());
    }
    Ok(IntLiteral { negative, digits })
}

/// `int(s)` stored as `i64`.
pub fn int_from_str(s: &str) -> Result<i64, PyError> {
    parse_int_literal(s)?.to_i64()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(r: Result<IntLiteral, PyError>) -> String {
        match r {
            Ok(v) => format!("ok {v:?}"),
            Err(e) => e.to_string(),
        }
    }

    // Expected values below come from CPython 3.14.0.
    #[test]
    fn int_literals() {
        assert_eq!(int_from_str(" +1_000 "), Ok(1000));
        assert_eq!(int_from_str("\u{0663}"), Ok(3));
        assert_eq!(int_from_str("\u{0661}\u{0662}"), Ok(12));
        assert_eq!(int_from_str("\u{ff11}"), Ok(1));
        assert_eq!(int_from_str("\u{1D7CE}"), Ok(0));
        assert_eq!(int_from_str("\u{85}5"), Ok(5));
        assert_eq!(int_from_str("5\u{3000}"), Ok(5));
        assert_eq!(int_from_str("\x0b5\x0c"), Ok(5));
        assert_eq!(int_from_str("0_0"), Ok(0));
        assert_eq!(int_from_str("-0"), Ok(0));
        assert_eq!(int_from_str("-9223372036854775808"), Ok(i64::MIN));
        assert_eq!(
            int_from_str("9223372036854775808"),
            Err(PyError::int_limit())
        );
        for bad in [
            "\x1c5", "1__0", "_1", "1_", "+_1", " - 1", "1\0", "", " ", "+",
        ] {
            assert_eq!(
                err(parse_int_literal(bad)),
                format!(
                    "ValueError: invalid literal for int() with base 10: {}",
                    str_repr(bad)
                ),
                "{bad:?}"
            );
        }
        assert_eq!(
            err(parse_int_literal("x\u{e9}\n\x01'")),
            "ValueError: invalid literal for int() with base 10: \"x\u{e9}\\n\\x01'\""
        );
        let long = "x".repeat(300);
        let msg = parse_int_literal(&long).unwrap_err().message;
        assert_eq!(msg.chars().count(), 240);
        assert!(msg.ends_with("xxx"));
    }

    #[test]
    fn int_digit_limit() {
        let limit = |n: usize| {
            format!(
                "ValueError: Exceeds the limit (4300 digits) for integer string conversion: \
                 value has {n} digits; use sys.set_int_max_str_digits() to increase the limit"
            )
        };
        assert_eq!(err(parse_int_literal(&"0".repeat(4301))), limit(4301));
        assert_eq!(
            err(parse_int_literal(&"\u{0661}".repeat(4301))),
            limit(4301)
        );
        assert_eq!(
            err(parse_int_literal(&format!("{}1", "1_".repeat(4300)))),
            limit(4301)
        );
        assert!(parse_int_literal(&format!("{}1", "1_".repeat(2200))).is_ok());
        let bad = format!("{}x", "0".repeat(4301));
        assert!(err(parse_int_literal(&bad)).starts_with("ValueError: invalid literal"));
        assert_eq!(
            err(parse_int_literal(&format!(" {} ", "1".repeat(4301)))),
            limit(4301)
        );
    }

    #[test]
    fn div_100() {
        let lit = |s: &str| parse_int_literal(s).unwrap();
        assert_eq!(lit("50").div_100(), Ok(0.5));
        assert_eq!(lit("-0").div_100().map(f64::to_bits), Ok(0.0f64.to_bits()));
        assert_eq!(lit("100000000000000000").div_100(), Ok(1e15));
        assert_eq!(
            lit(&"9".repeat(400)).div_100().unwrap_err().to_string(),
            "OverflowError: integer division result too large for a float"
        );
    }

    #[test]
    fn true_division() {
        assert_eq!(true_div_int(1, 3), Ok(1.0 / 3.0));
        assert_eq!(
            true_div_int(0, -5).map(f64::to_bits),
            Ok((-0.0f64).to_bits())
        );
        assert_eq!(true_div_int(1, 0), Err(PyError::zero_division()));
        // Values from CPython for operands above 2**53.
        assert_eq!(
            true_div_int(9_007_199_254_740_993, 3),
            Ok(3_002_399_751_580_331.0)
        );
        assert_eq!(true_div_int(i64::MAX, 7), Ok(1.317_624_576_693_539_3e18));
        assert_eq!(true_div_int(i64::MIN, -1), Ok(9.223_372_036_854_776e18));
        assert_eq!(true_div_int(1, i64::MAX), Ok(1.084_202_172_485_504_4e-19));
        assert_eq!(
            true_div_int(-9_007_199_254_740_995, 2),
            Ok(-4_503_599_627_370_498.0)
        );
        assert_eq!(
            true_div_int(9_007_199_254_740_993, 9_007_199_254_740_992),
            Ok(1.0)
        );
    }

    #[test]
    fn reprs() {
        let cases: [(f64, &str); 12] = [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (0.5, "0.5"),
            (1.0, "1.0"),
            (1e16, "1e+16"),
            (1e15, "1000000000000000.0"),
            (1.5e-5, "1.5e-05"),
            (0.0001, "0.0001"),
            (123.456, "123.456"),
            (1e100, "1e+100"),
            (-2.5e-300, "-2.5e-300"),
            (0.1 + 0.2, "0.30000000000000004"),
        ];
        for (f, want) in cases {
            assert_eq!(float_repr(f), want);
        }
        assert_eq!(str_repr("a'b"), "\"a'b\"");
        assert_eq!(str_repr("a\"b"), "'a\"b'");
        assert_eq!(str_repr("a'\"b"), "'a\\'\"b'");
        assert_eq!(
            str_repr("\x7f\u{a0}\u{200b}\u{e0001}\\"),
            "'\\x7f\\xa0\\u200b\\U000e0001\\\\'"
        );
    }

    #[test]
    fn exact_comparisons() {
        assert!(py_lt(
            Num::Int(9_007_199_254_740_993),
            Num::Float(9_007_199_254_740_994.0)
        ));
        assert!(py_gt(
            Num::Int(9_007_199_254_740_993),
            Num::Float(9_007_199_254_740_992.0)
        ));
        assert!(py_lt(
            Num::Int(i64::MAX),
            Num::Float(9_223_372_036_854_775_808.0)
        ));
        assert!(py_lt(Num::Int(1), Num::Float(1.5)));
        assert!(py_gt(Num::Int(-1), Num::Float(-1.5)));
        assert!(!py_ge(Num::Int(1), Num::Float(f64::NAN)));
        assert_eq!(py_min(Num::Int(1), Num::Float(1.0)), Num::Int(1));
        assert_eq!(py_max(Num::Float(1.0), Num::Int(1)), Num::Float(1.0));
    }
}

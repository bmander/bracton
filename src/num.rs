//! Exact numbers: fractions of whole numbers of any size. Small ones are kept in machine words,
//! and grow as they need to.

use num_bigint::{BigInt, Sign};
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};
use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// A fraction in lowest terms, its denominator positive.
#[derive(Clone)]
pub enum Num {
    Small(i64, i64),
    Big(Rc<BigRational>),
}

fn gcd128(mut a: i128, mut b: i128) -> i128 {
    a = a.abs();
    b = b.abs();
    while b != 0 {
        let t = a % b;
        a = b;
        b = t;
    }
    a
}

impl Num {
    pub fn int(n: i64) -> Num {
        Num::Small(n, 1)
    }

    pub fn zero() -> Num {
        Num::Small(0, 1)
    }

    pub fn ratio(n: i64, d: i64) -> Num {
        Num::from_i128(n as i128, d as i128)
    }

    fn from_i128(n: i128, d: i128) -> Num {
        assert!(d != 0, "a fraction over nothing");
        let (mut n, mut d) = if d < 0 { (-n, -d) } else { (n, d) };
        let g = gcd128(n, d);
        if g > 1 {
            n /= g;
            d /= g;
        }
        if n > i64::MIN as i128 && n <= i64::MAX as i128 && d <= i64::MAX as i128 {
            Num::Small(n as i64, d as i64)
        } else {
            Num::Big(Rc::new(BigRational::new(BigInt::from(n), BigInt::from(d))))
        }
    }

    pub fn from_big(r: BigRational) -> Num {
        // BigRational keeps itself in lowest terms with a positive denominator
        if let (Some(n), Some(d)) = (r.numer().to_i64(), r.denom().to_i64()) {
            if n != i64::MIN {
                return Num::Small(n, d);
            }
        }
        Num::Big(Rc::new(r))
    }

    pub fn from_bigint(n: BigInt) -> Num {
        Num::from_big(BigRational::from_integer(n))
    }

    pub fn big(&self) -> BigRational {
        match self {
            Num::Small(n, d) => BigRational::new_raw(BigInt::from(*n), BigInt::from(*d)),
            Num::Big(r) => (**r).clone(),
        }
    }

    pub fn numer(&self) -> BigInt {
        match self {
            Num::Small(n, _) => BigInt::from(*n),
            Num::Big(r) => r.numer().clone(),
        }
    }

    pub fn denom(&self) -> BigInt {
        match self {
            Num::Small(_, d) => BigInt::from(*d),
            Num::Big(r) => r.denom().clone(),
        }
    }

    /// Read from digits, as written: 1470, 12.50, 1/6.
    pub fn parse(text: &str) -> Option<Num> {
        if (1..=18).contains(&text.len()) && text.bytes().all(|c| c.is_ascii_digit()) {
            return Some(Num::int(text.bytes().fold(0, |n, c| n * 10 + (c - b'0') as i64)));
        }
        let text = text.trim();
        if let Some((a, b)) = text.split_once('/') {
            let a = Num::parse(a)?;
            let b = Num::parse(b)?;
            if b.is_zero() {
                return None;
            }
            return Some(a.div(&b));
        }
        let (neg, body) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let (whole, frac) = body.split_once('.').unwrap_or((body, ""));
        if whole.is_empty() && frac.is_empty() {
            return None;
        }
        let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit() || c == '_');
        if !digits(whole) || !digits(frac) {
            return None;
        }
        // eighteen digits or fewer fit in a machine word, and so does ten to the eighteenth
        let count = |s: &str| s.bytes().filter(|c| c.is_ascii_digit()).count();
        let places = count(frac);
        if (1..=18).contains(&(count(whole) + places)) {
            let n = whole.bytes().chain(frac.bytes()).filter(|c| c.is_ascii_digit())
                .fold(0i64, |n, c| n * 10 + (c - b'0') as i64);
            return Some(Num::from_i128((if neg { -n } else { n }) as i128, 10i128.pow(places as u32)));
        }
        let all: String = format!("{}{}", whole, frac).replace('_', "");
        let n = BigInt::parse_bytes(if all.is_empty() { b"0" } else { all.as_bytes() }, 10)?;
        let d = num_traits::pow(BigInt::from(10), frac.replace('_', "").len());
        let r = BigRational::new(if neg { -n } else { n }, d);
        Some(Num::from_big(r))
    }

    pub fn is_zero(&self) -> bool {
        matches!(self, Num::Small(0, _))
    }

    pub fn is_integer(&self) -> bool {
        match self {
            Num::Small(_, d) => *d == 1,
            Num::Big(r) => r.denom().is_one(),
        }
    }

    pub fn signum(&self) -> i32 {
        match self {
            Num::Small(n, _) => n.signum() as i32,
            Num::Big(r) => match r.numer().sign() {
                Sign::Minus => -1,
                Sign::NoSign => 0,
                Sign::Plus => 1,
            },
        }
    }

    pub fn add(&self, o: &Num) -> Num {
        match (self, o) {
            (Num::Small(a, b), Num::Small(c, d)) => {
                if *b == 1 && *d == 1 {
                    if let Some(s) = a.checked_add(*c) {
                        if s != i64::MIN {
                            return Num::Small(s, 1);
                        }
                    }
                }
                Num::from_i128(*a as i128 * *d as i128 + *c as i128 * *b as i128, *b as i128 * *d as i128)
            }
            _ => Num::from_big(self.big() + o.big()),
        }
    }

    pub fn neg(&self) -> Num {
        match self {
            Num::Small(a, b) => Num::Small(-a, *b),
            Num::Big(r) => Num::from_big(-(**r).clone()),
        }
    }

    pub fn sub(&self, o: &Num) -> Num {
        self.add(&o.neg())
    }

    pub fn mul(&self, o: &Num) -> Num {
        match (self, o) {
            (Num::Small(a, b), Num::Small(c, d)) => {
                Num::from_i128(*a as i128 * *c as i128, *b as i128 * *d as i128)
            }
            _ => Num::from_big(self.big() * o.big()),
        }
    }

    /// Division; the caller makes sure the divisor is not zero.
    pub fn div(&self, o: &Num) -> Num {
        match (self, o) {
            (Num::Small(a, b), Num::Small(c, d)) => {
                Num::from_i128(*a as i128 * *d as i128, *b as i128 * *c as i128)
            }
            _ => Num::from_big(self.big() / o.big()),
        }
    }

    pub fn abs(&self) -> Num {
        if self.signum() < 0 {
            self.neg()
        } else {
            self.clone()
        }
    }

    /// The greatest whole number not above it.
    pub fn floor(&self) -> BigInt {
        match self {
            Num::Small(n, d) => BigInt::from(n.div_floor(d)),
            Num::Big(r) => r.numer().div_floor(r.denom()),
        }
    }

    pub fn floor_num(&self) -> Num {
        match self {
            Num::Small(n, d) => Num::Small(n.div_floor(d), 1),
            _ => Num::from_bigint(self.floor()),
        }
    }

    /// Toward zero, as a whole number is taken of a fraction.
    pub fn trunc_i64(&self) -> Option<i64> {
        match self {
            Num::Small(n, d) => Some(n / d),
            Num::Big(r) => (r.numer() / r.denom()).to_i64(),
        }
    }

    pub fn to_i64(&self) -> Option<i64> {
        match self {
            Num::Small(n, 1) => Some(*n),
            _ => None,
        }
    }

    pub fn pow10(places: u32) -> Num {
        Num::from_bigint(num_traits::pow(BigInt::from(10), places as usize))
    }

    /// The nearest float, ties to even.
    pub fn to_f64(&self) -> f64 {
        if let Num::Small(n, d) = self {
            const LIMIT: i64 = 1 << 53;
            if n.abs() <= LIMIT && *d <= LIMIT {
                return *n as f64 / *d as f64;
            }
        }
        let n = self.numer();
        let d = self.denom();
        let neg = n.is_negative();
        let n = n.abs();
        if n.is_zero() {
            return 0.0;
        }
        // q = floor(n * 2^k / d) with 55 or more bits; then round to 53.
        let k: i64 = 55 + d.bits() as i64 - n.bits() as i64;
        let (num, den) = if k >= 0 { (n << (k as usize), d) } else { (n, d << ((-k) as usize)) };
        let (mut q, r) = num.div_rem(&den);
        let sticky = !r.is_zero();
        let mut exp = -k;
        let extra = q.bits() as i64 - 53;
        if extra > 0 {
            let mask = (BigInt::one() << (extra as usize)) - 1u32;
            let dropped = &q & &mask;
            let half = BigInt::one() << ((extra - 1) as usize);
            q >>= extra as usize;
            exp += extra;
            let round_up = match dropped.cmp(&half) {
                Ordering::Greater => true,
                Ordering::Less => false,
                Ordering::Equal => sticky || (&q & BigInt::one()).is_one(),
            };
            if round_up {
                q += 1u32;
            }
        }
        let mantissa = q.to_f64().unwrap_or(f64::INFINITY);
        let value = mantissa * (2f64).powi(exp.clamp(-1100, 1100) as i32);
        if neg {
            -value
        } else {
            value
        }
    }

    pub fn cmp_num(&self, o: &Num) -> Ordering {
        match (self, o) {
            (Num::Small(a, b), Num::Small(c, d)) => (*a as i128 * *d as i128).cmp(&(*c as i128 * *b as i128)),
            _ => self.big().cmp(&o.big()),
        }
    }
}

impl PartialEq for Num {
    fn eq(&self, o: &Num) -> bool {
        match (self, o) {
            (Num::Small(a, b), Num::Small(c, d)) => a == c && b == d,
            (Num::Big(a), Num::Big(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Num {}

impl PartialOrd for Num {
    fn partial_cmp(&self, o: &Num) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Num {
    fn cmp(&self, o: &Num) -> Ordering {
        self.cmp_num(o)
    }
}

impl Hash for Num {
    fn hash<H: Hasher>(&self, h: &mut H) {
        match self {
            Num::Small(n, d) => {
                n.hash(h);
                d.hash(h);
            }
            Num::Big(r) => {
                r.numer().hash(h);
                r.denom().hash(h);
            }
        }
    }
}

/// As a fraction is written plainly: 5, or 9/4.
impl fmt::Display for Num {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Num::Small(n, 1) => write!(f, "{}", n),
            Num::Small(n, d) => write!(f, "{}/{}", n, d),
            Num::Big(r) if r.denom().is_one() => write!(f, "{}", r.numer()),
            Num::Big(r) => write!(f, "{}/{}", r.numer(), r.denom()),
        }
    }
}

impl fmt::Debug for Num {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}", self)
    }
}

impl From<i64> for Num {
    fn from(n: i64) -> Num {
        Num::int(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic() {
        let a = Num::parse("12.50").unwrap();
        assert_eq!(a, Num::ratio(25, 2));
        assert_eq!(Num::parse("1/6").unwrap().to_string(), "1/6");
        // in a machine word or not, a number is read the same
        for (text, want) in [("0", Num::zero()), ("-0.0", Num::zero()), ("007", Num::int(7)), (".5", Num::ratio(1, 2)),
                             ("1_000.250", Num::ratio(4001, 4)), ("999999999999999999", Num::int(999999999999999999)),
                             ("-99999999999999999.9", Num::ratio(-999999999999999999, 10))] {
            assert_eq!(Num::parse(text).unwrap(), want, "{}", text);
        }
        let big = Num::parse("9999999999999999999").unwrap();
        assert!(matches!(big, Num::Big(_)));
        assert_eq!(big.sub(&Num::int(i64::MAX)), Num::parse("776627963145224192").unwrap());
        assert_eq!(Num::parse("_"), Some(Num::zero()));
        assert_eq!(Num::parse("1.2.3"), None);
        let big = Num::int(i64::MAX).mul(&Num::int(i64::MAX));
        assert!(matches!(big, Num::Big(_)));
        assert_eq!(big.div(&Num::int(i64::MAX)), Num::int(i64::MAX));
        assert_eq!(Num::ratio(-7, 2).floor_num(), Num::int(-4));
        assert_eq!(Num::ratio(1, 128).to_f64(), 0.0078125);
        let third = Num::from_big(BigRational::new(BigInt::from(1) << 200usize, BigInt::from(3) << 200usize));
        assert_eq!(third.to_f64(), 1.0 / 3.0);
        let x = Num::from_big(BigRational::new(BigInt::from(10).pow(30) + 7u32, BigInt::from(10).pow(29)));
        assert_eq!(x.to_f64(), 10.00000000000000000000000000007f64);
    }
}

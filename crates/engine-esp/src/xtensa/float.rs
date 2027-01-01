//! Numbers of 32 bits with a point, the same to the last bit natively and in
//! WebAssembly, and as QEMU has them.
//!
//! What a sum or a product really is fits a number of 64 bits, or is put in
//! one that is odd when something was left out. That is rounded once, by this
//! code, the way `FCR` says, and what was left out is told in `FSR`. What
//! comes out as no number is chosen here too: a processor and WebAssembly
//! each have their own.
//!
//! A division and a square root are a dozen instructions one after the other,
//! which begin with a guess from a table inside the chip that nobody
//! publishes. QEMU does the whole of it in `MKDADJ.S` or `MKSADJ.S`, which see
//! both operands, hands the result over in `ADDEXPM.S`, and lets the other
//! steps be. So does this: the result is the right one, and what the
//! registers hold half way is not what they hold in the chip.

/// `FSR`: something was left out.
const INEXACT: u32 = 1 << 7;
/// `FSR`: the result was too small to be whole.
const UNDERFLOW: u32 = 1 << 8;
/// `FSR`: it was too large.
const OVERFLOW: u32 = 1 << 9;
/// `FSR`: something was divided by zero.
const BY_ZERO: u32 = 1 << 10;
/// `FSR`: there is no result.
const INVALID: u32 = 1 << 11;

/// What comes out when no operand says otherwise.
const NOTHING: u32 = 0x7fc0_0000;
const SIGN: u32 = 1 << 31;
/// The bit that no number has set when it is not to be told of again.
const QUIET: u32 = 1 << 22;

/// The way a result is rounded, and what was told of the ones before.
#[derive(Debug)]
pub(super) struct Rounding<'a> {
    /// 0 to the nearest, 1 towards zero, 2 up, 3 down.
    pub(super) way: u32,
    pub(super) told: &'a mut u32,
}

const fn is_nan(bits: u32) -> bool {
    bits & !SIGN > 0x7f80_0000
}

const fn is_loud(bits: u32) -> bool {
    is_nan(bits) && bits & QUIET == 0
}

fn wide(bits: u32) -> f64 {
    f64::from(f32::from_bits(bits))
}

/// `2^power`, for a power that fits.
fn power(power: i32) -> f64 {
    f64::from_bits(u64::from((1023 + power).cast_unsigned()) << 52)
}

/// The sum of two numbers, odd when something of it was left out.
#[allow(clippy::float_cmp)]
fn sum(x: f64, y: f64) -> f64 {
    let sum = x + y;
    if !sum.is_finite() {
        return sum;
    }
    // What the sum left out is a number itself, and this is it.
    let of_y = sum - x;
    let left = (x - (sum - of_y)) + (y - of_y);
    let bits = sum.to_bits();
    if left == 0.0 || bits & 1 != 0 {
        return sum;
    }
    let is_more = (left > 0.0) == (sum > 0.0);
    f64::from_bits(if is_more { bits + 1 } else { bits - 1 })
}

impl Rounding<'_> {
    fn tell(&mut self, what: u32) {
        *self.told |= what;
    }

    /// The first of these that is no number, made quiet; or none of them is,
    /// and there is no result.
    fn no_number(&mut self, from: &[u32]) -> u32 {
        if from.iter().any(|bits| is_loud(*bits)) {
            self.tell(INVALID);
        }
        if let Some(bits) = from.iter().find(|bits| is_nan(**bits)) {
            return bits | QUIET;
        }
        self.tell(INVALID);
        NOTHING
    }

    /// What is exact, or odd where it is not, in 24 bits.
    #[allow(clippy::float_cmp)]
    fn near(&self, exact: f64) -> f32 {
        let near = exact as f32;
        let back = f64::from(near);
        match self.way {
            1 if back.abs() > exact.abs() => f32::from_bits(near.to_bits() - 1),
            2 if back < exact => near.next_up(),
            3 if back > exact => near.next_down(),
            _ => near,
        }
    }

    /// Rounds it, and tells what that left out.
    #[allow(clippy::float_cmp)]
    fn round(&mut self, exact: f64) -> u32 {
        let rounded = self.near(exact);
        if f64::from(rounded) == exact {
            return rounded.to_bits();
        }
        self.tell(INEXACT);
        if rounded.is_infinite() || exact.abs() >= power(128) {
            self.tell(OVERFLOW);
        } else if exact.abs() < power(-126)
            // Unless it is whole once it is rounded to all of its bits.
            && f64::from(self.near(exact * power(64))).abs() < power(64 - 126)
        {
            self.tell(UNDERFLOW);
        }
        rounded.to_bits()
    }

    /// Rounds a sum, whose zero has a sign of its own.
    fn round_sum(&mut self, x: f64, y: f64) -> u32 {
        let sum = sum(x, y);
        if self.way == 3 && sum == 0.0 && (x.is_sign_negative() || y.is_sign_negative()) {
            return SIGN;
        }
        self.round(sum)
    }

    pub(super) fn add(&mut self, a: u32, b: u32) -> u32 {
        let (x, y) = (wide(a), wide(b));
        if (x + y).is_nan() {
            return self.no_number(&[b, a]);
        }
        self.round_sum(x, y)
    }

    pub(super) fn sub(&mut self, a: u32, b: u32) -> u32 {
        let (x, y) = (wide(a), wide(b));
        if (x - y).is_nan() {
            return self.no_number(&[b, a]);
        }
        self.round_sum(x, -y)
    }

    pub(super) fn mul(&mut self, a: u32, b: u32) -> u32 {
        let product = wide(a) * wide(b);
        if product.is_nan() {
            return self.no_number(&[b, a]);
        }
        self.round(product)
    }

    /// `to + a * b`, or `to - a * b`, rounded once.
    pub(super) fn madd(&mut self, to: u32, a: u32, b: u32, is_less: bool) -> u32 {
        let product = wide(a) * wide(b);
        let product = if is_less { -product } else { product };
        if (product + wide(to)).is_nan() {
            if product.is_nan() && !is_nan(a) && !is_nan(b) {
                self.tell(INVALID);
            }
            return self.no_number(&[to, b, a]);
        }
        self.round_sum(wide(to), product)
    }

    /// `a / b`. What a quotient of 64 bits leaves out never hides from the
    /// rounding: with 24 bits on each side, it is whole in 24 or it is far
    /// from everything that is whole in 25.
    pub(super) fn divide(&mut self, a: u32, b: u32) -> u32 {
        let (x, y) = (wide(a), wide(b));
        let quotient = x / y;
        if quotient.is_nan() {
            return self.no_number(&[b, a]);
        }
        if y == 0.0 && x.is_finite() {
            self.tell(BY_ZERO);
        }
        self.round(quotient)
    }

    /// The square root, of which the same is true.
    pub(super) fn root(&mut self, a: u32) -> u32 {
        let root = wide(a).sqrt();
        if root.is_nan() {
            return self.no_number(&[a]);
        }
        self.round(root)
    }

    /// Tells when a number is too large once it is scaled.
    fn scaled(&mut self, value: f64) {
        if value.is_finite() && value.abs() >= power(128) {
            self.tell(OVERFLOW | INEXACT);
        }
    }

    /// The whole number that `how` makes of `a * 2^scale`, or the last there
    /// is on that side.
    #[allow(clippy::float_cmp)]
    pub(super) fn whole(&mut self, a: u32, scale: u32, how: fn(f64) -> f64) -> u32 {
        let value = wide(a) * power(scale.cast_signed());
        if value.is_nan() {
            self.tell(INVALID);
            return i32::MAX.cast_unsigned();
        }
        self.scaled(value);
        let whole = how(value);
        if whole < f64::from(i32::MIN) || whole > f64::from(i32::MAX) {
            self.tell(INVALID);
        } else if whole != value {
            self.tell(INEXACT);
        }
        // Past the last, this is the last.
        (whole as i32).cast_unsigned()
    }

    /// The same towards zero, with no sign. One under zero has no result,
    /// which is all that is told of it, and keeps its sign.
    #[allow(clippy::float_cmp)]
    pub(super) fn whole_unsigned(&mut self, a: u32, scale: u32) -> u32 {
        let value = wide(a) * power(scale.cast_signed());
        let whole = value.trunc();
        if whole < 0.0 {
            self.tell(INVALID);
            return (whole as i32).cast_unsigned();
        }
        if value.is_nan() || whole > f64::from(u32::MAX) {
            self.scaled(value);
            self.tell(INVALID);
            return u32::MAX;
        }
        if whole != value {
            self.tell(INEXACT);
        }
        (whole as i64).cast_unsigned() as u32
    }

    /// A whole number, by `2^-scale`.
    pub(super) fn point(&mut self, whole: f64, scale: u32) -> u32 {
        self.round(whole * power(-scale.cast_signed()))
    }

    /// How two numbers compare; `None` when they do not, which `is_order`
    /// tells of even when they are quiet.
    pub(super) fn compare(&mut self, a: u32, b: u32, is_order: bool) -> Option<std::cmp::Ordering> {
        let order = f32::from_bits(a).partial_cmp(&f32::from_bits(b));
        if order.is_none() && (is_order || is_loud(a) || is_loud(b)) {
            self.tell(INVALID);
        }
        order
    }
}

/// One over a number, for the program that makes it better by itself.
pub(super) fn recip(a: u32) -> u32 {
    guess(1.0 / wide(a), a)
}

/// One over the square root of a number, for the same.
pub(super) fn recip_root(a: u32) -> u32 {
    guess(1.0 / wide(a).sqrt(), a)
}

fn guess(guess: f64, a: u32) -> u32 {
    if is_nan(a) {
        a | QUIET
    } else if guess.is_nan() {
        NOTHING
    } else {
        (guess as f32).to_bits()
    }
}

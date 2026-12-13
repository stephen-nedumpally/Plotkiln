//! JavaScript number behaviour, reproduced exactly for the code ported from
//! plotly.js.
//!
//! Contains code ported from plotly.js (MIT, Copyright (c) 2021 Plotly, Inc.)
//! at commit 86000aab7b90ac1a6855ba09bbfe26551fc8c712 (v4.3.1): `lib/increment.js`
//! in [`increment`]. [`ln`] is a port of fdlibm's `e_log.c` (Copyright (C) 1993
//! by Sun Microsystems, Inc.; "Permission to use, copy, modify, and distribute
//! this software is freely granted, provided that this notice is preserved."),
//! which is what V8 uses for `Math.log`.
//!
//! What V8 (Node, Chrome) gives, and so what these functions give:
//!
//! - `Math.round` rounds half up, toward +infinity ([`js_round`]).
//! - `Number.prototype.toFixed` and `toPrecision` round the exact binary
//!   value, with ties going to the larger magnitude ([`to_fixed`],
//!   [`to_precision`]); Rust's `format!` rounds ties to even instead.
//! - `String(number)` prints the shortest round-trip digits and switches to
//!   exponent form below 1e-6 and from 1e21 ([`js_string`]).
//! - `Math.log` is fdlibm's, which is not always the same as the system
//!   `ln` ([`ln`], [`log10_js`]).
//! - `Math.pow(10, k)` is not correctly rounded for some integers `k`
//!   (`Math.pow(10, -4)` is `0.00009999999999999999`); [`pow10`] reproduces it.

/// `Math.round(x)`: the integer closest to `x`, ties toward +infinity.
/// `-0.4` gives `-0`, as in JavaScript.
pub fn js_round(x: f64) -> f64 {
    if !x.is_finite() || x == x.trunc() {
        return x;
    }
    let f = x.floor();
    let r = if x - f >= 0.5 { f + 1.0 } else { f };
    if r == 0.0 && x < 0.0 {
        -0.0
    } else {
        r
    }
}

// fdlibm constants for `ln`, as written in e_log.c (the decimal text
// rounds to the bit patterns in the comments, checked).
#[allow(clippy::excessive_precision)]
const LN2_HI: f64 = 6.931_471_803_691_238_164_90e-01; // 3fe62e42 fee00000
#[allow(clippy::excessive_precision)]
const LN2_LO: f64 = 1.908_214_929_270_587_700_02e-10; // 3dea39ef 35793c76
#[allow(clippy::excessive_precision)]
const LG1: f64 = 6.666_666_666_666_735_130e-01; // 3fe55555 55555593
#[allow(clippy::excessive_precision)]
const LG2: f64 = 3.999_999_999_940_941_908e-01; // 3fd99999 9997fa04
#[allow(clippy::excessive_precision)]
const LG3: f64 = 2.857_142_874_366_239_149e-01; // 3fd24924 94229359
#[allow(clippy::excessive_precision)]
const LG4: f64 = 2.222_219_843_214_978_396e-01; // 3fcc71c5 1d8e78af
#[allow(clippy::excessive_precision)]
const LG5: f64 = 1.818_357_216_161_805_012e-01; // 3fc74664 96cb03de
#[allow(clippy::excessive_precision)]
const LG6: f64 = 1.531_383_769_920_937_332e-01; // 3fc39a09 d078c69f
#[allow(clippy::excessive_precision)]
const LG7: f64 = 1.479_819_860_511_658_591e-01; // 3fc2f112 df3e5244

/// `Math.log(x)` as V8 computes it: fdlibm's `__ieee754_log` (Sun's
/// original `e_log.c`, which V8's `base::ieee754::log` ports).
///
/// `f64::ln` uses the platform libm, and FreeBSD's and musl's rewrites of
/// the same algorithm evaluate it in another order; both differ from V8 in
/// the last bit for some inputs (`Math.log(3)`, `Math.log(176)`).
#[allow(clippy::excessive_precision)]
pub fn ln(x: f64) -> f64 {
    const TWO54: f64 = 1.801_439_850_948_198_4e16;
    let mut x = x;
    let mut hx = (x.to_bits() >> 32) as u32 as i32;
    let lx = x.to_bits() as u32;
    let mut k: i32 = 0;
    if hx < 0x0010_0000 {
        // x < 2**-1022
        if ((hx & 0x7fff_ffff) as u32 | lx) == 0 {
            return f64::NEG_INFINITY; // log(+-0) = -inf
        }
        if hx < 0 {
            return f64::NAN; // log(-#) = NaN
        }
        // subnormal number, scale up x
        k -= 54;
        x *= TWO54;
        hx = (x.to_bits() >> 32) as u32 as i32;
    }
    if hx >= 0x7ff0_0000 {
        return x + x;
    }
    k += (hx >> 20) - 1023;
    hx &= 0x000f_ffff;
    let i = (hx + 0x95f64) & 0x10_0000;
    // normalize x or x/2
    let hi = (hx | (i ^ 0x3ff0_0000)) as u32 as u64;
    x = f64::from_bits((hi << 32) | (x.to_bits() & 0xffff_ffff));
    k += i >> 20;
    let f = x - 1.0;
    if (0x000f_ffff & (2 + hx)) < 3 {
        // -2**-20 <= f < 2**-20
        if f == 0.0 {
            if k == 0 {
                return 0.0;
            }
            let dk = k as f64;
            return dk * LN2_HI + dk * LN2_LO;
        }
        let r = f * f * (0.5 - 0.333_333_333_333_333_33 * f);
        if k == 0 {
            return f - r;
        }
        let dk = k as f64;
        return dk * LN2_HI - ((r - dk * LN2_LO) - f);
    }
    let s = f / (2.0 + f);
    let dk = k as f64;
    let z = s * s;
    let mut i = hx - 0x6147a;
    let w = z * z;
    let j = 0x6b851 - hx;
    let t1 = w * (LG2 + w * (LG4 + w * LG6));
    let t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)));
    i |= j;
    let r = t2 + t1;
    if i > 0 {
        let hfsq = 0.5 * f * f;
        if k == 0 {
            f - (hfsq - s * (hfsq + r))
        } else {
            dk * LN2_HI - ((hfsq - (s * (hfsq + r) + dk * LN2_LO)) - f)
        }
    } else if k == 0 {
        f - s * (f - r)
    } else {
        dk * LN2_HI - ((s * (f - r) - dk * LN2_LO) - f)
    }
}

/// `Math.log(x) / Math.LN10`, the base-10 logarithm as plotly.js writes it
/// (not `Math.log10`, and not `f64::log10`): `log10_js(1000.0)` is
/// `2.9999999999999996`.
pub fn log10_js(x: f64) -> f64 {
    ln(x) / std::f64::consts::LN_10
}

/// Values of `Math.pow(10, k)` in V8 that are not the double nearest to
/// `10^k`, as `(k, bits)`. Read from Node 22 (`Math.pow(10, k)` for every
/// integer `k` from -340 to 320, compared with `Number("1e" + k)`).
const POW10_V8: &[(i32, u64)] = &[
    (-307, 0x0031fa182c40c60e),
    (-306, 0x0066789e3750f790),
    (-303, 0x0105f1ca820511c4),
    (-278, 0x0636b0a8e8920000),
    (-268, 0x084a6a2b85062ab4),
    (-246, 0x0cdbf7b9d9cce00e),
    (-222, 0x11d72262f3133ed0),
    (-207, 0x14f48c22ca71a1be),
    (-166, 0x1d779657025b6234),
    (-163, 0x1e1708d0f84d3de8),
    (-148, 0x2134756ccb01abfc),
    (-145, 0x21d3faac3e3fa1f4),
    (-138, 0x2347d12a4670c122),
    (-128, 0x255bba08cf8c979c),
    (-122, 0x269a71368f0f3046),
    (-111, 0x28e33d4032c2c7f4),
    (-106, 0x29ed5b561574765c),
    (-104, 0x2a56ef5b40c2fc78),
    (-101, 0x2af665bf1d3e6a8c),
    (-88, 0x2da97683df2f268e),
    (-76, 0x3027288e1271f514),
    (-63, 0x32da53fc9631d10c),
    (-57, 0x34191bc08eac9a42),
    (-39, 0x37d5c72fb1552d84),
    (-32, 0x3949f623d5a8a732),
    (-29, 0x39e95a5efea6b348),
    (-24, 0x3af357c299a88ea8),
    (-23, 0x3b282db34012b252),
    (-21, 0x3b92e3b40a0e9b50),
    (-20, 0x3bc79ca10c924224),
    (-17, 0x3c670ef54646d496),
    (-5, 0x3ee4f8b588e368f0),
    (-4, 0x3f1a36e2eb1c432c),
    (26, 0x4554adf4b7320334),
    (29, 0x45f431e0fae6d722),
    (34, 0x46fed09bead87c04),
    (36, 0x476812f9cf7920e2),
    (39, 0x48078287f49c4a1e),
    (42, 0x48a6f578c4e0a060),
    (49, 0x4a1b5e7e08ca3a90),
    (58, 0x4bf97d4df19d6058),
    (61, 0x4c98e45e1df3b016),
    (70, 0x4e772ebad6ddc73c),
    (95, 0x53a7f85de8ad5c4e),
    (96, 0x53ddf67562d8b362),
    (111, 0x56fa9cbc59b83a3e),
    (126, 0x5a17a2ecc414a040),
    (136, 0x5c2b843422e3a84c),
    (142, 0x5d6a3de04895e46c),
    (165, 0x62315d847ad00088),
    (166, 0x6265b4e5998400aa),
    (169, 0x630532a837eae8a6),
    (187, 0x66c262dfeebbb0fa),
    (191, 0x679671b25aec1d88),
    (210, 0x6b88557f31326bbc),
    (215, 0x6c9290ba9a38c7d2),
    (218, 0x6d3221563a9b7322),
    (225, 0x6ea59ce797fb8180),
    (232, 0x7019c3bc80c85c7e),
    (242, 0x722dfe729b9ff152),
    (244, 0x72976ec98994f488),
    (260, 0x75ea03fde214caf0),
    (273, 0x789d9388b3aa30a6),
    (274, 0x78d27c35704a5e68),
    (275, 0x79071b42cc5cf602),
    (279, 0x79dc34c70a777a4c),
    (284, 0x7ae585041b2c477e),
    (290, 0x7c2485ce9e7a065e),
    (294, 0x7cf90d56b873f4c6),
];

/// `Math.pow(10, k)` as V8 computes it. Integer `k` is looked up (V8 is not
/// correctly rounded for some, e.g. `Math.pow(10, -4)`); other values fall
/// back to `f64::powf`, which plotly.js's tick code never needs.
pub fn pow10(k: f64) -> f64 {
    if k.is_nan() {
        return f64::NAN;
    }
    if k == f64::INFINITY {
        return f64::INFINITY;
    }
    if k == f64::NEG_INFINITY {
        return 0.0;
    }
    if k != k.trunc() {
        return 10f64.powf(k);
    }
    if k > 400.0 {
        return f64::INFINITY;
    }
    if k < -400.0 {
        return 0.0;
    }
    let ki = k as i32;
    if let Ok(i) = POW10_V8.binary_search_by_key(&ki, |&(e, _)| e) {
        return f64::from_bits(POW10_V8[i].1);
    }
    format!("1e{ki}").parse().unwrap_or(f64::NAN)
}

/// The exact decimal value of a positive finite double: `digits` (ASCII,
/// no leading or trailing zeros) times `10^exp10`.
fn exact_decimal(x: f64) -> (Vec<u8>, i32) {
    debug_assert!(x.is_finite() && x > 0.0);
    let bits = x.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & ((1u64 << 52) - 1);
    let (mut m, mut e) = if biased == 0 {
        (frac, -1074)
    } else {
        (frac | (1u64 << 52), biased - 1075)
    };
    while m & 1 == 0 {
        m >>= 1;
        e += 1;
    }
    // little-endian limbs in base 1e9
    const BASE: u64 = 1_000_000_000;
    let mut limbs: Vec<u32> = Vec::new();
    let mut mm = m;
    while mm > 0 {
        limbs.push((mm % BASE) as u32);
        mm /= BASE;
    }
    let mul = |limbs: &mut Vec<u32>, f: u64| {
        let mut carry = 0u64;
        for l in limbs.iter_mut() {
            let v = (*l as u64) * f + carry;
            *l = (v % BASE) as u32;
            carry = v / BASE;
        }
        while carry > 0 {
            limbs.push((carry % BASE) as u32);
            carry /= BASE;
        }
    };
    let (mut count, factor, chunk, chunk_factor) = if e >= 0 {
        (e, 2u64, 30, 1u64 << 30)
    } else {
        (-e, 5u64, 13, 1_220_703_125u64)
    };
    while count >= chunk {
        mul(&mut limbs, chunk_factor);
        count -= chunk;
    }
    if count > 0 {
        mul(&mut limbs, factor.pow(count as u32));
    }
    let mut s = String::new();
    for (i, l) in limbs.iter().rev().enumerate() {
        if i == 0 {
            s.push_str(&l.to_string());
        } else {
            s.push_str(&format!("{l:09}"));
        }
    }
    let mut digits = s.into_bytes();
    let mut exp10 = if e >= 0 { 0 } else { e };
    while digits.last() == Some(&b'0') {
        digits.pop();
        exp10 += 1;
    }
    (digits, exp10)
}

/// Rounds `digits * 10^exp10` to a multiple of `10^pos`, ties away from
/// zero (the larger `n` in the ECMAScript algorithms, since the value is
/// positive). Returns the decimal digits of the quotient (`"0"` for zero).
fn round_to_pos(digits: &[u8], exp10: i32, pos: i32) -> Vec<u8> {
    let shift = exp10 - pos;
    if shift >= 0 {
        let mut out = digits.to_vec();
        out.extend(vec![b'0'; shift as usize]);
        return out;
    }
    let keep_len = digits.len() as i64 + shift as i64;
    let (mut kept, first_dropped) = if keep_len > 0 {
        let k = keep_len as usize;
        (digits[..k].to_vec(), digits[k])
    } else if keep_len == 0 {
        (Vec::new(), digits[0])
    } else {
        (Vec::new(), b'0')
    };
    if first_dropped >= b'5' {
        // add one to the kept digits
        let mut i = kept.len();
        loop {
            if i == 0 {
                kept.insert(0, b'1');
                break;
            }
            i -= 1;
            if kept[i] == b'9' {
                kept[i] = b'0';
            } else {
                kept[i] += 1;
                break;
            }
        }
    }
    if kept.is_empty() {
        kept.push(b'0');
    }
    // strip leading zeros (keep one)
    let nz = kept
        .iter()
        .position(|&c| c != b'0')
        .unwrap_or(kept.len() - 1);
    kept.drain(..nz);
    kept
}

fn ascii(v: Vec<u8>) -> String {
    String::from_utf8(v).unwrap_or_default()
}

/// `Number.prototype.toFixed(digits)` (ECMA-262 21.1.3.3), `digits` 0..=100:
/// rounds the exact binary value, ties to the larger magnitude.
/// `to_fixed(2.5, 0)` is `"3"`, `to_fixed(1.005, 2)` is `"1.00"`.
pub fn to_fixed(x: f64, digits: u32) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.abs() >= 1e21 {
        return js_string(x);
    }
    let f = digits as i32;
    let (sign, x) = if x < 0.0 { ("-", -x) } else { ("", x) };
    let mut m = if x == 0.0 {
        vec![b'0']
    } else {
        let (d, e) = exact_decimal(x);
        round_to_pos(&d, e, -f)
    };
    if f != 0 {
        let k = m.len();
        if k <= f as usize {
            let mut z = vec![b'0'; f as usize + 1 - k];
            z.extend_from_slice(&m);
            m = z;
        }
        let split = m.len() - f as usize;
        let (a, b) = m.split_at(split);
        let mut s = ascii(a.to_vec());
        s.push('.');
        s.push_str(&ascii(b.to_vec()));
        return format!("{sign}{s}");
    }
    format!("{sign}{}", ascii(m))
}

/// `Number.prototype.toPrecision(p)` (ECMA-262 21.1.3.5), `p` 1..=100.
pub fn to_precision(x: f64, p: u32) -> String {
    if !x.is_finite() {
        return js_string(x);
    }
    let p = p as i32;
    let (sign, x) = if x < 0.0 { ("-", -x) } else { ("", x) };
    let (m, e): (Vec<u8>, i32) = if x == 0.0 {
        (vec![b'0'; p as usize], 0)
    } else {
        let (d, exp10) = exact_decimal(x);
        let e0 = d.len() as i32 - 1 + exp10;
        let mut n = round_to_pos(&d, exp10, e0 - p + 1);
        let mut e = e0;
        if n.len() as i32 > p {
            n.pop();
            e += 1;
        }
        (n, e)
    };
    let m = ascii(m);
    let body = if e < -6 || e >= p {
        let (a, b) = m.split_at(1);
        let mut s = a.to_string();
        if p != 1 {
            s.push('.');
            s.push_str(b);
        }
        let c = if e >= 0 { '+' } else { '-' };
        format!("{s}e{c}{}", e.abs())
    } else if e == p - 1 {
        m
    } else if e >= 0 {
        let (a, b) = m.split_at(e as usize + 1);
        format!("{a}.{b}")
    } else {
        format!("0.{}{}", "0".repeat((-(e + 1)) as usize), m)
    };
    format!("{sign}{body}")
}

/// The shortest digits that read back as `x` (positive, finite), and `n`
/// such that `x` is about `0.digits * 10^n`. Rust's shortest formatting
/// gives the digits; when the exact value lies halfway between two
/// shortest candidates, ECMA-262 Number::toString takes the even one, where
/// Rust may take the other.
fn shortest_digits(x: f64) -> (String, i32) {
    let sci = format!("{x:e}");
    let (mant, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let exp: i32 = exp.parse().unwrap_or(0);
    let mut digits: Vec<u8> = mant.bytes().filter(|c| *c != b'.').collect();
    let k = digits.len() as i32;
    let mut n = exp + 1;
    // Tie check: the exact value has exactly k+1 significant digits, the
    // last a 5, at the position after the shortest digits.
    let (exact, exp10) = exact_decimal(x);
    let e0 = exact.len() as i32 - 1 + exp10;
    if exact.len() as i32 == k + 1 && exact.last() == Some(&b'5') && e0 == exp {
        let lo = &exact[..k as usize];
        let lo_even = (lo[lo.len() - 1] - b'0') & 1 == 0;
        if digits.as_slice() != lo && lo_even {
            // Rust rounded up; the even candidate is the truncation
            let cand = ascii(lo.to_vec());
            let text = format!("0.{cand}e{n}");
            if parse_js(&text) == x {
                digits = lo.to_vec();
            }
        } else if digits.as_slice() == lo && !lo_even {
            // Rust truncated an odd last digit; the even one is above
            let up = round_to_pos(&exact, exp10, exp10 + 1);
            let text = format!("0.{}e{n}", ascii(up.clone()));
            if up.len() as i32 == k && parse_js(&text) == x {
                digits = up;
            }
        }
    }
    while digits.len() > 1 && digits.last() == Some(&b'0') {
        digits.pop();
    }
    if digits.is_empty() {
        digits.push(b'0');
        n = 1;
    }
    (ascii(digits), n)
}

/// `String(x)` for a number (ECMA-262 Number::toString, radix 10): the
/// shortest digits that round-trip, plain for `1e-7 < |x| < 1e21`, exponent
/// form (`1e+21`, `1.5e-7`) otherwise; `-0` prints `"0"`.
pub fn js_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x == 0.0 {
        return "0".into();
    }
    if x < 0.0 {
        return format!("-{}", js_string(-x));
    }
    if x.is_infinite() {
        return "Infinity".into();
    }
    let (digits, n) = shortest_digits(x);
    let k = digits.len() as i32;
    if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        let (a, b) = digits.split_at(n as usize);
        format!("{a}.{b}")
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let c = if e >= 0 { '+' } else { '-' };
        let (a, b) = digits.split_at(1);
        if k == 1 {
            format!("{a}e{c}{}", e.abs())
        } else {
            format!("{a}.{b}e{c}{}", e.abs())
        }
    }
}

/// `parseFloat`/unary `+` of a string that JavaScript printed: Rust's parser
/// accepts the same decimal and exponent forms and rounds the same way.
pub fn parse_js(s: &str) -> f64 {
    s.trim().parse().unwrap_or(f64::NAN)
}

/// Port of src/lib/increment.js `incrementNumeric`: `x + delta` with the
/// integer-step trick and the `toPrecision(12)` clean-up plotly.js uses to
/// keep tick values free of rounding noise.
pub fn increment(x: f64, delta: f64) -> f64 {
    // `if(!delta) return x;`
    if delta == 0.0 || delta.is_nan() {
        return x;
    }
    let scale = 1.0 / delta.abs();
    let mut new_x = if scale > 1.0 {
        (scale * x + scale * delta) / scale
    } else {
        x + delta
    };
    let len_x1 = js_string(new_x).len();
    if len_x1 > 16 {
        let len_dt = js_string(delta).len();
        let len_x0 = js_string(x).len();
        if len_x1 >= len_x0 + len_dt {
            let s = to_precision(new_x, 12);
            if !s.contains("e+") {
                new_x = parse_js(&s);
            }
        }
    }
    new_x
}

/// Port of fast-isnumeric for numbers: finite.
pub fn is_numeric(x: f64) -> bool {
    x.is_finite()
}

/// `Math.min(a, b)`: NaN wins, and `-0` is smaller than `0`.
pub fn math_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b || (a == b && a.is_sign_negative()) {
        a
    } else {
        b
    }
}

/// `Math.max(a, b)`: NaN wins, and `0` is larger than `-0`.
pub fn math_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b || (a == b && a.is_sign_positive()) {
        a
    } else {
        b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_matches_math_round() {
        // node -e 'console.log([2.5,-2.5,0.5,-0.5,0.49999999999999994,1.5,-1.5,-0.4,1e16+1].map(Math.round))'
        let cases = [
            (2.5, 3.0),
            (-2.5, -2.0),
            (0.5, 1.0),
            (-0.5, -0.0),
            (0.49999999999999994, 0.0),
            (1.5, 2.0),
            (-1.5, -1.0),
            (-0.4, -0.0),
            (4503599627370497.0, 4503599627370497.0),
        ];
        for (x, want) in cases {
            let got = js_round(x);
            assert_eq!(got.to_bits(), f64::to_bits(want), "Math.round({x})");
        }
    }

    #[test]
    fn to_fixed_matches_node() {
        // values from node -e 'console.log(x.toFixed(d))'
        let cases: &[(f64, u32, &str)] = &[
            (0.5, 0, "1"),
            (1.5, 0, "2"),
            (2.5, 0, "3"),
            (-2.5, 0, "-3"),
            (1.005, 2, "1.00"),
            (1.45, 1, "1.4"),
            (0.125, 2, "0.13"),
            (0.375, 2, "0.38"),
            (8.345, 2, "8.35"),
            (1e-7, 3, "0.000"),
            (-1e-7, 3, "-0.000"),
            (123.456, 0, "123"),
            (0.000001, 7, "0.0000010"),
            (1e21, 2, "1e+21"),
            (999999999999999900000.0, 2, "999999999999999868928.00"),
            (0.1, 20, "0.10000000000000000555"),
            (5e-324, 20, "0.00000000000000000000"),
            (1.23e-10, 12, "0.000000000123"),
            (4.35, 1, "4.3"),
            (0.0, 3, "0.000"),
            (-0.0, 1, "0.0"),
        ];
        for &(x, d, want) in cases {
            assert_eq!(to_fixed(x, d), want, "({x}).toFixed({d})");
        }
    }

    #[test]
    fn to_precision_matches_node() {
        let cases: &[(f64, u32, &str)] = &[
            (0.30000000000000004, 12, "0.300000000000"),
            (1e21, 12, "1.00000000000e+21"),
            (123456789012345.0, 12, "1.23456789012e+14"),
            (0.0000001234, 3, "1.23e-7"),
            (0.000001234, 3, "0.00000123"),
            (25.0, 1, "3e+1"),
            (2.5, 1, "3"),
            (99.99, 3, "100"),
            (0.0, 3, "0.00"),
            (-1.5, 2, "-1.5"),
            (1.0000000000005, 13, "1.000000000001"),
            (123.0, 3, "123"),
            (0.00009999999999999999, 12, "0.000100000000000"),
        ];
        for &(x, p, want) in cases {
            assert_eq!(to_precision(x, p), want, "({x}).toPrecision({p})");
        }
    }

    #[test]
    #[allow(clippy::excessive_precision)] // exact binary values on purpose
    fn js_string_matches_node() {
        let cases: &[(f64, &str)] = &[
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (-1.5, "-1.5"),
            (0.1 + 0.2, "0.30000000000000004"),
            (1e21, "1e+21"),
            (1e20, "100000000000000000000"),
            (123456789e13, "1.23456789e+21"),
            (0.000001, "0.000001"),
            (0.0000001, "1e-7"),
            (1.5e-7, "1.5e-7"),
            (0.00009999999999999999, "0.00009999999999999999"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
            (4.9999999999999995e-11, "4.9999999999999995e-11"),
            (f64::INFINITY, "Infinity"),
            (f64::NAN, "NaN"),
            // exact value halfway between two shortest candidates: the even one
            (95844.268798828125, "95844.26879882812"),
            (143222808837.890625, "143222808837.89062"),
            (31847.0001220703125, "31847.000122070312"),
        ];
        for &(x, want) in cases {
            assert_eq!(js_string(x), want, "String({x:e})");
        }
    }

    #[test]
    fn log_matches_node() {
        // node -e 'for (x of [...]) console.log(Math.log(x)/Math.LN10)'
        let cases: &[(f64, f64)] = &[
            (1000.0, 2.9999999999999996),
            (1e-3, -2.9999999999999996),
            (1e6, 5.999999999999999),
            (1e15, 14.999999999999998),
            (3.0, 0.4771212547196623),
            (176.0, 2.2455126678141495),
            (14.0, 1.1461280356782377),
            (2e-7, -6.698970004336019),
            (100.0, 2.0),
            (1e-300, -299.99999999999994),
        ];
        for &(x, want) in cases {
            assert_eq!(log10_js(x).to_bits(), want.to_bits(), "log10_js({x})");
        }
        assert_eq!(ln(0.0), f64::NEG_INFINITY);
        assert!(ln(-1.0).is_nan());
    }

    #[test]
    fn pow10_matches_node() {
        // node -e 'console.log(Math.pow(10,-4), Math.pow(10,-5), Math.pow(10,23), Math.pow(10,-11), Math.pow(10,3))'
        assert_eq!(pow10(-4.0), 0.00009999999999999999);
        assert_eq!(pow10(-5.0), 0.000009999999999999999);
        assert_eq!(pow10(23.0), 1e23);
        assert_eq!(pow10(-11.0), 1e-11);
        assert_eq!(pow10(3.0), 1000.0);
        assert_eq!(pow10(-324.0), 0.0);
        assert_eq!(pow10(309.0), f64::INFINITY);
        assert_eq!(pow10(f64::NEG_INFINITY), 0.0);
    }

    #[test]
    fn increment_matches_node() {
        // node: Lib.increment from plotly.js src/lib/increment.js
        let cases: &[(f64, f64, f64)] = &[
            (0.1, 0.2, 0.3),
            (0.6000000000000001, 0.3, 0.9000000000000001),
            (0.0, 0.1, 0.1),
            (1e12, 5e11, 1.5e12),
            (-0.0003, 0.0001, -0.0002),
            (5.0, 0.0, 5.0),
        ];
        for &(x, d, want) in cases {
            assert_eq!(increment(x, d), want, "increment({x}, {d})");
        }
    }
}

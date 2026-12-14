//! Attribute value coercion: plotly.js's `valObjectMeta` coerce functions,
//! `validate`, and the `arrayOk` branch of `coerce`.
//!
//! Contains code ported from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at commit `86000aab7b90ac1a6855ba09bbfe26551fc8c712`:
//! `src/lib/coerce.js`, `src/lib/mod.ts` (`modHalf`), `src/lib/regex.ts`
//! (`counter`), `src/components/colorscale/scales.js` (`get`,
//! `isValidScaleArray`, the named scales), and fast-isnumeric 1.1 (MIT,
//! Copyright (c) 2015 Alex Johnson) with is-string-blank.
//!
//! Conventions:
//!
//! - `Value::Null` stands for JavaScript `undefined`, both as an input and
//!   as a result. plotly.js's `nestedProperty(...).get()` already turns a
//!   user `null` into `undefined`, so JSON `null` never reaches a coerce
//!   function as `null`.
//! - Typed arrays (`{dtype, bdata}`) are decoded to plain arrays before
//!   this point, so the `isTypedArraySpec` branches are not ported.
//! - Numbers that plotly.js produces with `+v` come back as integers when
//!   they are whole and within 2^53, otherwise as floats.
//! - In an `info_array` result, `Null` marks a hole (an item that coerced
//!   to `undefined`); trailing holes are dropped, as JavaScript's array
//!   length would be.
//!
//! Regular expressions are matched by hand. Handled forms (all that occur
//! in the generated tables): `/^x([2-9]|[1-9][0-9]+)?( domain)?$/`,
//! `/^y([2-9]|[1-9][0-9]+)?( domain)?$/`,
//! `/^x([2-9]|[1-9][0-9]+)?y([2-9]|[1-9][0-9]+)?$/`,
//! `/^coloraxis([2-9]|[1-9][0-9]+)?$/`, the empty pattern `/` (matches
//! everything), and `counter(dflt)` for subplot ids. In general: `^`,
//! literal characters, `([2-9]|[1-9][0-9]+)?`, `(literal)?`, `$`.

use serde_json::{Number, Value};

use super::color;
use super::schema::{Attr, Dimensions, Items, Lit, ValType};

/// What a coerce function does with `propOut`: the value it set, or that
/// it set the default (`Err`), so that `validate` can tell the two apart as
/// plotly.js does with its `failed` sentinel.
type Coerced = Result<Value, ()>;

/// The value `propOut.get()` holds after plotly.js runs
/// `valObjectMeta[attr.valType].coerceFunction(v, propOut, dflt, attr)`.
///
/// Port of `src/lib/coerce.js` `valObjectMeta.*.coerceFunction`.
pub fn coerce_value(attr: &Attr, v: &Value, dflt: &Value) -> Value {
    match coerce_fn(attr, v, dflt) {
        Ok(out) => out,
        Err(()) => {
            if attr.val_type == ValType::ColorScale && is_falsy(dflt) {
                // colorscale/scales.js getScale: `if(!dflt) dflt = defaultScale`.
                named_scale("RdBu").unwrap_or(Value::Null)
            } else {
                dflt.clone()
            }
        }
    }
}

/// The value check of `exports.coerce` after template lookup: an array for
/// an `arrayOk` attribute is taken as is (no per-item checking), anything
/// else goes through [`coerce_value`].
///
/// Port of the `opts.arrayOk` branch of `src/lib/coerce.js` `coerce`.
pub fn coerce_leaf(attr: &Attr, v: &Value, dflt: &Value) -> Value {
    if attr.array_ok && v.is_array() {
        return v.clone();
    }
    coerce_value(attr, v, dflt)
}

/// Whether `v` is a valid value for `attr` (used by `coerce` to decide
/// whether to try the template again).
///
/// Port of `src/lib/coerce.js` `validate` and the `validateFunction`s of
/// `enumerated`, `subplotid` and `info_array`.
pub fn validate(attr: &Attr, v: &Value) -> bool {
    if attr.array_ok && v.is_array() {
        return true;
    }
    match attr.val_type {
        ValType::Enumerated => {
            let v = if attr.coerce_number {
                num_value(js_to_number(v))
            } else {
                v.clone()
            };
            for lit in attr.values {
                let k = lit_to_string(lit);
                if k.starts_with('/') && k.ends_with('/') {
                    let body = if k.len() >= 2 { &k[1..k.len() - 1] } else { "" };
                    if regex_test(body, &js_to_string(&v)).unwrap_or(false) {
                        return true;
                    }
                } else if strict_eq_lit(&v, lit) {
                    return true;
                }
            }
            false
        }
        ValType::SubplotId => {
            let dflt = attr.dflt.map(|t| serde_json::from_str::<Value>(t).ok());
            match &dflt {
                // `v === dflt` with dflt undefined.
                None => {
                    if v.is_null() {
                        return true;
                    }
                }
                Some(Some(d)) if !d.is_null() && strict_eq(v, d) => return true,
                _ => {}
            }
            let Value::String(s) = v else {
                return false;
            };
            let head = match &dflt {
                None => "undefined".to_string(),
                Some(Some(Value::Null)) => "null".to_string(),
                Some(Some(d)) => js_to_string(d),
                Some(None) => return false,
            };
            counter_test(&head, s)
        }
        ValType::InfoArray => validate_info_array(attr, v),
        _ => coerce_fn(attr, v, &Value::Null).is_ok(),
    }
}

/// The coerce functions, with "set dflt" reported as `Err`.
fn coerce_fn(attr: &Attr, v: &Value, dflt: &Value) -> Coerced {
    match attr.val_type {
        ValType::DataArray => {
            if v.is_array() {
                Ok(v.clone())
            } else {
                Err(())
            }
        }
        ValType::Enumerated => {
            let v = if attr.coerce_number {
                let n = js_to_number(v);
                if n.is_finite() {
                    num_value(n)
                } else {
                    // NaN and infinities match no JSON value.
                    return Err(());
                }
            } else {
                v.clone()
            };
            if attr.values.iter().any(|lit| strict_eq_lit(&v, lit)) {
                Ok(v)
            } else {
                Err(())
            }
        }
        ValType::Boolean => {
            let is_bool = |x: &Value| x.is_boolean();
            match v {
                Value::Bool(_) => Ok(v.clone()),
                Value::Array(a) if attr.array_ok && !a.is_empty() && a.iter().all(is_bool) => {
                    Ok(v.clone())
                }
                _ => Err(()),
            }
        }
        ValType::Number => {
            if !is_numeric(v) {
                return Err(());
            }
            let n = js_to_number(v);
            if attr.min.is_some_and(|m| n < m) || attr.max.is_some_and(|m| n > m) {
                return Err(());
            }
            Ok(num_value(n))
        }
        ValType::Integer => {
            if attr.extras.iter().any(|lit| strict_eq_lit(v, lit)) {
                return Ok(v.clone());
            }
            if !is_numeric(v) {
                return Err(());
            }
            let n = js_to_number(v);
            if n % 1.0 != 0.0 || attr.min.is_some_and(|m| n < m) || attr.max.is_some_and(|m| n > m)
            {
                return Err(());
            }
            Ok(num_value(n))
        }
        ValType::String => match v {
            Value::String(s) => {
                if attr.no_blank && s.is_empty() {
                    Err(())
                } else {
                    Ok(v.clone())
                }
            }
            Value::Number(_) if !attr.strict => {
                Ok(Value::String(js_number_to_string(js_to_number(v))))
            }
            _ => Err(()),
        },
        ValType::Color => match v {
            Value::String(s) if color::is_valid(s) => Ok(v.clone()),
            _ => Err(()),
        },
        ValType::ColorList => match v {
            Value::Array(a)
                if !a.is_empty()
                    && a.iter()
                        .all(|c| matches!(c, Value::String(s) if color::is_valid(s))) =>
            {
                Ok(v.clone())
            }
            _ => Err(()),
        },
        ValType::ColorScale => get_scale(v),
        ValType::Angle => {
            if v.as_str() == Some("auto") {
                return Ok(v.clone());
            }
            if !is_numeric(v) {
                return Err(());
            }
            Ok(num_value(mod_half(js_to_number(v), 360.0)))
        }
        ValType::SubplotId => {
            let is_id = |x: &Value| match x {
                Value::String(s) => match attr.regex {
                    Some(re) => {
                        let body = re
                            .strip_prefix('/')
                            .and_then(|r| r.strip_suffix('/'))
                            .unwrap_or(re);
                        regex_test(body, s).unwrap_or(false)
                    }
                    None => counter_test(&js_to_string(dflt), s),
                },
                _ => false,
            };
            match v {
                Value::Array(a) if attr.array_ok && !a.is_empty() && a.iter().all(is_id) => {
                    Ok(v.clone())
                }
                _ if is_id(v) => Ok(v.clone()),
                _ => Err(()),
            }
        }
        ValType::FlagList => {
            if attr.extras.iter().any(|lit| strict_eq_lit(v, lit)) {
                return Ok(v.clone());
            }
            let Value::String(s) = v else {
                return Err(());
            };
            let mut parts: Vec<&str> = Vec::new();
            for p in s.split('+') {
                if attr.flags.contains(&p) && !parts.contains(&p) {
                    parts.push(p);
                }
            }
            if parts.is_empty() {
                Err(())
            } else {
                Ok(Value::String(parts.join("+")))
            }
        }
        ValType::Any => {
            if v.is_null() {
                Err(())
            } else {
                Ok(v.clone())
            }
        }
        ValType::InfoArray => coerce_info_array(attr, v, dflt),
    }
}

/// Port of `src/lib/coerce.js` `valObjectMeta.info_array.coerceFunction`
/// (with its `coercePart`).
fn coerce_info_array(attr: &Attr, v: &Value, dflt: &Value) -> Coerced {
    let Value::Array(v) = v else {
        return Err(());
    };
    let two_d = attr.dimensions == Dimensions::Two
        || (attr.dimensions == Dimensions::OneOrTwo && v.first().is_some_and(Value::is_array));
    let empty: Vec<Value> = Vec::new();
    let dflt_arr = dflt.as_array().unwrap_or(&empty);
    // coercePart: `if (dflt === undefined) dflt = opts.dflt`.
    let part = |item: &Attr, x: &Value, d: Option<&Value>| -> Value {
        let d = match d {
            Some(d) if !d.is_null() => d.clone(),
            _ => item.dflt_value(),
        };
        coerce_value(item, x, &d)
    };
    // JavaScript arrays with holes: Null for a hole, trailing holes dropped.
    let finish = |mut out: Vec<Value>| {
        while out.last().is_some_and(Value::is_null) {
            out.pop();
        }
        out
    };
    let mut v_out: Vec<Value> = Vec::new();
    // An `any` item given as `null` is set to `null` (its coerceFunction
    // only replaces `undefined`), so it is an element, not a hole: a
    // `range` of `[2, null]` keeps its length of 2.
    let mut kept = 0;
    let mut keep_null = |i: usize, item: &Attr, present: bool| {
        if item.val_type == ValType::Any && present {
            kept = kept.max(i + 1);
        }
    };
    match attr.items {
        Items::None => return Ok(Value::Array(Vec::new())),
        Items::Each(items) if !two_d => {
            for (i, item) in items.iter().enumerate() {
                let x = v.get(i).unwrap_or(&Value::Null);
                keep_null(i, item, i < v.len());
                v_out.push(part(item, x, dflt_arr.get(i)));
            }
        }
        Items::One(item) if !two_d => {
            for (i, x) in v.iter().enumerate() {
                keep_null(i, item, true);
                v_out.push(part(item, x, dflt_arr.get(i)));
            }
        }
        // 2D: `innerItemsOnly` when items is a 1D array, one item spec
        // for every cell when it is a single object. (2D item arrays do
        // not occur in the schema and are rejected by the generator.)
        items => {
            for (i, row_in) in v.iter().enumerate() {
                let row: &[Value] = row_in.as_array().map(Vec::as_slice).unwrap_or(&[]);
                let drow = dflt_arr.get(i).and_then(Value::as_array);
                let len2 = match items {
                    Items::Each(each) => each.len(),
                    _ => row.len(),
                };
                let mut r = Vec::new();
                for j in 0..len2 {
                    let item = match items {
                        Items::Each(each) => &each[j],
                        Items::One(one) => one,
                        Items::None => unreachable!(),
                    };
                    let x = row.get(j).unwrap_or(&Value::Null);
                    r.push(part(item, x, drow.and_then(|d| d.get(j))));
                }
                v_out.push(Value::Array(finish(r)));
            }
        }
    }
    let mut out = finish(v_out.clone());
    if out.len() < kept {
        out = v_out[..kept].to_vec();
    }
    Ok(Value::Array(out))
}

/// Port of `src/lib/coerce.js` `valObjectMeta.info_array.validateFunction`.
fn validate_info_array(attr: &Attr, v: &Value) -> bool {
    let Value::Array(v) = v else {
        return false;
    };
    let two_d = attr.dimensions == Dimensions::Two;
    let n_items = match attr.items {
        Items::Each(each) => Some(each.len()),
        _ => None,
    };
    let item_at = |i: usize| -> Option<&Attr> {
        match attr.items {
            Items::Each(each) => each.get(i),
            Items::One(one) => Some(one),
            Items::None => None,
        }
    };
    if !attr.free_length && Some(v.len()) != n_items {
        return false;
    }
    for (i, x) in v.iter().enumerate() {
        if two_d {
            // 2D items arrays never occur, so a row is checked against the
            // single item spec (`items` is one object for every 2D entry).
            let Value::Array(row) = x else {
                return false;
            };
            if !attr.free_length {
                return false;
            }
            for y in row {
                match item_at(i) {
                    Some(item) if validate(item, y) => {}
                    _ => return false,
                }
            }
        } else {
            match item_at(i) {
                Some(item) if validate(item, x) => {}
                _ => return false,
            }
        }
    }
    true
}

// ---------------------------------------------------------------------------
// colorscale

/// `src/components/colorscale/scales.js` `scales`.
static SCALES: &[(&str, &[(f64, &str)])] = &[
    ("Greys", &[(0.0, "rgb(0,0,0)"), (1.0, "rgb(255,255,255)")]),
    (
        "YlGnBu",
        &[
            (0.0, "rgb(8,29,88)"),
            (0.125, "rgb(37,52,148)"),
            (0.25, "rgb(34,94,168)"),
            (0.375, "rgb(29,145,192)"),
            (0.5, "rgb(65,182,196)"),
            (0.625, "rgb(127,205,187)"),
            (0.75, "rgb(199,233,180)"),
            (0.875, "rgb(237,248,217)"),
            (1.0, "rgb(255,255,217)"),
        ],
    ),
    (
        "Greens",
        &[
            (0.0, "rgb(0,68,27)"),
            (0.125, "rgb(0,109,44)"),
            (0.25, "rgb(35,139,69)"),
            (0.375, "rgb(65,171,93)"),
            (0.5, "rgb(116,196,118)"),
            (0.625, "rgb(161,217,155)"),
            (0.75, "rgb(199,233,192)"),
            (0.875, "rgb(229,245,224)"),
            (1.0, "rgb(247,252,245)"),
        ],
    ),
    (
        "YlOrRd",
        &[
            (0.0, "rgb(128,0,38)"),
            (0.125, "rgb(189,0,38)"),
            (0.25, "rgb(227,26,28)"),
            (0.375, "rgb(252,78,42)"),
            (0.5, "rgb(253,141,60)"),
            (0.625, "rgb(254,178,76)"),
            (0.75, "rgb(254,217,118)"),
            (0.875, "rgb(255,237,160)"),
            (1.0, "rgb(255,255,204)"),
        ],
    ),
    ("Bluered", &[(0.0, "rgb(0,0,255)"), (1.0, "rgb(255,0,0)")]),
    (
        "RdBu",
        &[
            (0.0, "rgb(5,10,172)"),
            (0.35, "rgb(106,137,247)"),
            (0.5, "rgb(190,190,190)"),
            (0.6, "rgb(220,170,132)"),
            (0.7, "rgb(230,145,90)"),
            (1.0, "rgb(178,10,28)"),
        ],
    ),
    (
        "Reds",
        &[
            (0.0, "rgb(220,220,220)"),
            (0.2, "rgb(245,195,157)"),
            (0.4, "rgb(245,160,105)"),
            (1.0, "rgb(178,10,28)"),
        ],
    ),
    (
        "Blues",
        &[
            (0.0, "rgb(5,10,172)"),
            (0.35, "rgb(40,60,190)"),
            (0.5, "rgb(70,100,245)"),
            (0.6, "rgb(90,120,245)"),
            (0.7, "rgb(106,137,247)"),
            (1.0, "rgb(220,220,220)"),
        ],
    ),
    (
        "Picnic",
        &[
            (0.0, "rgb(0,0,255)"),
            (0.1, "rgb(51,153,255)"),
            (0.2, "rgb(102,204,255)"),
            (0.3, "rgb(153,204,255)"),
            (0.4, "rgb(204,204,255)"),
            (0.5, "rgb(255,255,255)"),
            (0.6, "rgb(255,204,255)"),
            (0.7, "rgb(255,153,255)"),
            (0.8, "rgb(255,102,204)"),
            (0.9, "rgb(255,102,102)"),
            (1.0, "rgb(255,0,0)"),
        ],
    ),
    (
        "Rainbow",
        &[
            (0.0, "rgb(150,0,90)"),
            (0.125, "rgb(0,0,200)"),
            (0.25, "rgb(0,25,255)"),
            (0.375, "rgb(0,152,255)"),
            (0.5, "rgb(44,255,150)"),
            (0.625, "rgb(151,255,0)"),
            (0.75, "rgb(255,234,0)"),
            (0.875, "rgb(255,111,0)"),
            (1.0, "rgb(255,0,0)"),
        ],
    ),
    (
        "Portland",
        &[
            (0.0, "rgb(12,51,131)"),
            (0.25, "rgb(10,136,186)"),
            (0.5, "rgb(242,211,56)"),
            (0.75, "rgb(242,143,56)"),
            (1.0, "rgb(217,30,30)"),
        ],
    ),
    (
        "Jet",
        &[
            (0.0, "rgb(0,0,131)"),
            (0.125, "rgb(0,60,170)"),
            (0.375, "rgb(5,255,255)"),
            (0.625, "rgb(255,255,0)"),
            (0.875, "rgb(250,0,0)"),
            (1.0, "rgb(128,0,0)"),
        ],
    ),
    (
        "Hot",
        &[
            (0.0, "rgb(0,0,0)"),
            (0.3, "rgb(230,0,0)"),
            (0.6, "rgb(255,210,0)"),
            (1.0, "rgb(255,255,255)"),
        ],
    ),
    (
        "Blackbody",
        &[
            (0.0, "rgb(0,0,0)"),
            (0.2, "rgb(230,0,0)"),
            (0.4, "rgb(230,210,0)"),
            (0.7, "rgb(255,255,255)"),
            (1.0, "rgb(160,200,255)"),
        ],
    ),
    (
        "Earth",
        &[
            (0.0, "rgb(0,0,130)"),
            (0.1, "rgb(0,180,180)"),
            (0.2, "rgb(40,210,40)"),
            (0.4, "rgb(230,230,50)"),
            (0.6, "rgb(120,70,20)"),
            (1.0, "rgb(255,255,255)"),
        ],
    ),
    (
        "Electric",
        &[
            (0.0, "rgb(0,0,0)"),
            (0.15, "rgb(30,0,100)"),
            (0.4, "rgb(120,0,100)"),
            (0.6, "rgb(160,90,0)"),
            (0.8, "rgb(230,200,0)"),
            (1.0, "rgb(255,250,220)"),
        ],
    ),
    (
        "Viridis",
        &[
            (0.0, "#440154"),
            (0.06274509803921569, "#48186a"),
            (0.12549019607843137, "#472d7b"),
            (0.18823529411764706, "#424086"),
            (0.25098039215686274, "#3b528b"),
            (0.3137254901960784, "#33638d"),
            (0.3764705882352941, "#2c728e"),
            (0.4392156862745098, "#26828e"),
            (0.5019607843137255, "#21918c"),
            (0.5647058823529412, "#1fa088"),
            (0.6274509803921569, "#28ae80"),
            (0.6901960784313725, "#3fbc73"),
            (0.7529411764705882, "#5ec962"),
            (0.8156862745098039, "#84d44b"),
            (0.8784313725490196, "#addc30"),
            (0.9411764705882353, "#d8e219"),
            (1.0, "#fde725"),
        ],
    ),
    (
        "Cividis",
        &[
            (0.0, "rgb(0,32,76)"),
            (0.058824, "rgb(0,42,102)"),
            (0.117647, "rgb(0,52,110)"),
            (0.176471, "rgb(39,63,108)"),
            (0.235294, "rgb(60,74,107)"),
            (0.294118, "rgb(76,85,107)"),
            (0.352941, "rgb(91,95,109)"),
            (0.411765, "rgb(104,106,112)"),
            (0.470588, "rgb(117,117,117)"),
            (0.529412, "rgb(131,129,120)"),
            (0.588235, "rgb(146,140,120)"),
            (0.647059, "rgb(161,152,118)"),
            (0.705882, "rgb(176,165,114)"),
            (0.764706, "rgb(192,177,109)"),
            (0.823529, "rgb(209,191,102)"),
            (0.882353, "rgb(225,204,92)"),
            (0.941176, "rgb(243,219,79)"),
            (1.0, "rgb(255,233,69)"),
        ],
    ),
];

/// A named colorscale as JSON (`[[0, "rgb(...)"], ...]`).
fn named_scale(name: &str) -> Option<Value> {
    SCALES.iter().find(|(n, _)| *n == name).map(|(_, stops)| {
        Value::Array(
            stops
                .iter()
                .map(|(p, c)| Value::Array(vec![num_value(*p), Value::String(c.to_string())]))
                .collect(),
        )
    })
}

/// Port of `src/components/colorscale/scales.js` `getScale`, with "return
/// dflt" as `Err`.
fn get_scale(v: &Value) -> Coerced {
    if is_falsy(v) {
        return Err(());
    }
    let mut scl = v.clone();
    // parseScale, at most twice (the value may be double-JSON encoded).
    for _ in 0..2 {
        if let Value::String(s) = &scl {
            scl = match named_scale(s) {
                Some(named) => named,
                None => serde_json::from_str::<Value>(s).map_err(|_| ())?,
            };
        }
    }
    if is_valid_scale_array(&scl) {
        Ok(scl)
    } else {
        Err(())
    }
}

/// Port of `src/components/colorscale/scales.js` `isValidScale`: a
/// named scale (`scales[scl] !== undefined`) or a valid scale array.
pub fn is_valid_scale(scl: &Value) -> bool {
    match scl {
        Value::String(s) if named_scale(s).is_some() => true,
        _ => is_valid_scale_array(scl),
    }
}

/// Port of `src/components/colorscale/scales.js` `isValidScaleArray`.
fn is_valid_scale_array(scl: &Value) -> bool {
    let Value::Array(a) = scl else {
        return false;
    };
    if a.len() < 2 {
        return false;
    }
    let first_num = |x: &Value| match x {
        Value::Array(e) => js_to_number(e.first().unwrap_or(&Value::Null)),
        _ => f64::NAN,
    };
    if is_falsy(&a[0]) || is_falsy(&a[a.len() - 1]) {
        return false;
    }
    if first_num(&a[0]) != 0.0 || first_num(&a[a.len() - 1]) != 1.0 {
        return false;
    }
    let mut highest = 0.0;
    for si in a {
        // A non-array entry (a number, an object, a string) fails here or
        // on its second element, which can never be a colour.
        let Value::Array(e) = si else {
            return false;
        };
        if e.len() != 2 {
            return false;
        }
        let p = js_to_number(&e[0]);
        if p < highest || !matches!(&e[1], Value::String(c) if color::is_valid(c)) {
            return false;
        }
        highest = p;
    }
    true
}

// ---------------------------------------------------------------------------
// regular expressions

#[derive(Debug)]
enum Seg {
    Lit(String),
    OptLit(String),
    OptNum,
}

const NUMBER_GROUP: &str = "([2-9]|[1-9][0-9]+)?";

/// Parses the regular-expression forms listed in the module docs.
fn compile(body: &str) -> Option<(bool, Vec<Seg>, bool)> {
    let (start, mut rest) = match body.strip_prefix('^') {
        Some(r) => (true, r),
        None => (false, body),
    };
    let end = rest.ends_with('$') && !rest.ends_with("\\$");
    if end {
        rest = &rest[..rest.len() - 1];
    }
    let lit_char = |c: char| c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_';
    let mut segs = Vec::new();
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix(NUMBER_GROUP) {
            segs.push(Seg::OptNum);
            rest = r;
        } else if let Some(r) = rest.strip_prefix('(') {
            let close = r.find(")?")?;
            let lit = &r[..close];
            if lit.is_empty() || !lit.chars().all(lit_char) {
                return None;
            }
            segs.push(Seg::OptLit(lit.to_string()));
            rest = &r[close + 2..];
        } else {
            let c = rest.chars().next()?;
            if !lit_char(c) {
                return None;
            }
            match segs.last_mut() {
                Some(Seg::Lit(s)) => s.push(c),
                _ => segs.push(Seg::Lit(c.to_string())),
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    if !start && !segs.is_empty() {
        // Unanchored patterns other than the empty one are not needed.
        return None;
    }
    Some((start, segs, end))
}

fn match_segs(segs: &[Seg], s: &[char], pos: usize, end: bool) -> bool {
    let Some((seg, rest)) = segs.split_first() else {
        return !end || pos == s.len();
    };
    match seg {
        Seg::Lit(l) => {
            let l: Vec<char> = l.chars().collect();
            s.len() >= pos + l.len()
                && s[pos..pos + l.len()] == l[..]
                && match_segs(rest, s, pos + l.len(), end)
        }
        Seg::OptLit(l) => {
            let l: Vec<char> = l.chars().collect();
            (s.len() >= pos + l.len()
                && s[pos..pos + l.len()] == l[..]
                && match_segs(rest, s, pos + l.len(), end))
                || match_segs(rest, s, pos, end)
        }
        Seg::OptNum => {
            // [2-9]
            if matches!(s.get(pos), Some('2'..='9')) && match_segs(rest, s, pos + 1, end) {
                return true;
            }
            // [1-9][0-9]+
            if matches!(s.get(pos), Some('1'..='9')) {
                let mut k = pos + 1;
                while k < s.len() && s[k].is_ascii_digit() {
                    k += 1;
                    if match_segs(rest, s, k, end) {
                        return true;
                    }
                }
            }
            match_segs(rest, s, pos, end)
        }
    }
}

/// `new RegExp(body).test(s)` for the forms listed in the module docs;
/// `None` for a pattern this port cannot match.
pub fn regex_test(body: &str, s: &str) -> Option<bool> {
    if body.is_empty() {
        return Some(true);
    }
    let (start, segs, end) = compile(body)?;
    debug_assert!(start);
    let chars: Vec<char> = s.chars().collect();
    Some(match_segs(&segs, &chars, 0, end))
}

/// `counterRegex(head).test(s)`: `head`, then nothing or an integer of 2
/// or more without a leading zero, then the end.
///
/// Port of `src/lib/regex.ts` `counter` (with its defaults; `head` is
/// never `xy` for the attributes in the tables).
pub fn counter_test(head: &str, s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    let segs = [Seg::Lit(head.to_string()), Seg::OptNum];
    if head.is_empty() {
        return match_segs(&segs[1..], &chars, 0, true);
    }
    match_segs(&segs, &chars, 0, true)
}

// ---------------------------------------------------------------------------
// JavaScript value semantics

/// JavaScript truthiness (`Null` is `undefined`).
fn is_falsy(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Number(n) => n.as_f64().map_or(true, |x| x == 0.0 || x.is_nan()),
        Value::String(s) => s.is_empty(),
        _ => false,
    }
}

/// A JSON number for a JavaScript number: an integer when whole and
/// within 2^53 (and not -0), else a float; `Null` for NaN and infinities,
/// which JSON cannot hold.
pub fn num_value(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 9007199254740992.0 && !(x == 0.0 && x.is_sign_negative()) {
        Value::Number(Number::from(x as i64))
    } else {
        Number::from_f64(x)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// `a === b` for JSON values (`Null` is `undefined`; arrays and objects
/// are never identical to another value).
pub fn strict_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::String(x), Value::String(y)) => x == y,
        _ => false,
    }
}

/// `v === lit` where `v` comes from user input (`Null` is `undefined`, so
/// it never equals a schema `null`).
fn strict_eq_lit(v: &Value, lit: &Lit) -> bool {
    match (v, lit) {
        (Value::String(a), Lit::Str(b)) => a == b,
        (Value::Number(a), Lit::Num(b)) => a.as_f64() == Some(*b),
        (Value::Bool(a), Lit::Bool(b)) => a == b,
        _ => false,
    }
}

/// `String(lit)`.
fn lit_to_string(lit: &Lit) -> String {
    match lit {
        Lit::Str(s) => s.to_string(),
        Lit::Num(n) => js_number_to_string(*n),
        Lit::Bool(b) => b.to_string(),
        Lit::Null => "null".to_string(),
    }
}

/// JavaScript `String(v)` (`Null` is `undefined`).
pub fn js_to_string(v: &Value) -> String {
    match v {
        Value::Null => "undefined".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_number_to_string(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|x| match x {
                Value::Null => String::new(),
                x => js_to_string(x),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_string(),
    }
}

/// JavaScript `+v` (`Null` is `undefined`, so NaN).
pub fn js_to_number(v: &Value) -> f64 {
    match v {
        Value::Null => f64::NAN,
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => js_string_to_number(s),
        Value::Array(_) => js_string_to_number(&js_to_string(v)),
        Value::Object(_) => f64::NAN,
    }
}

/// JavaScript white space and line terminators (what `trim` removes and
/// what `StringToNumber` skips).
pub(crate) fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}'
            | ' '
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

/// JavaScript `StringToNumber` (`+"3"`, `+" 0x1F "`, `+"1e3"`, `+""`).
pub fn js_string_to_number(s: &str) -> f64 {
    let t = s.trim_matches(is_js_space);
    if t.is_empty() {
        return 0.0;
    }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    for (prefix, radix) in [
        ("0x", 16),
        ("0X", 16),
        ("0o", 8),
        ("0O", 8),
        ("0b", 2),
        ("0B", 2),
    ] {
        if let Some(d) = t.strip_prefix(prefix) {
            if d.is_empty() || !d.chars().all(|c| c.is_digit(radix)) {
                return f64::NAN;
            }
            return d.chars().fold(0.0, |acc, c| {
                acc * radix as f64 + c.to_digit(radix).unwrap() as f64
            });
        }
    }
    // StrDecimalLiteral: [+-] (digits [. digits?] | . digits) [e [+-] digits]
    let b = t.as_bytes();
    let mut i = 0;
    if matches!(b.first(), Some(b'+') | Some(b'-')) {
        i += 1;
    }
    let d0 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let int_digits = i - d0;
    let mut frac_digits = 0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let f0 = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        frac_digits = i - f0;
    }
    if int_digits == 0 && frac_digits == 0 {
        return f64::NAN;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let e0 = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == e0 {
            return f64::NAN;
        }
    }
    if i != b.len() {
        return f64::NAN;
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

/// is-string-blank: every UTF-16 unit is one of its white space codes.
fn is_string_blank(s: &str) -> bool {
    s.encode_utf16().all(|a| {
        (9..=13).contains(&a)
            || matches!(
                a,
                32 | 133 | 160 | 5760 | 6158 | 8232 | 8233 | 8239 | 8287 | 8288 | 12288 | 65279
            )
            || (8192..=8205).contains(&a)
    })
}

/// fast-isnumeric: a finite number, or a string that converts to one and
/// is not blank.
///
/// Port of fast-isnumeric `index.js`.
pub fn is_numeric(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.as_f64().is_some_and(f64::is_finite),
        Value::String(s) => {
            let n = js_string_to_number(s);
            if n == 0.0 && is_string_blank(s) {
                return false;
            }
            n.is_finite()
        }
        _ => false,
    }
}

/// Port of `src/lib/mod.ts` `modHalf`.
fn mod_half(v: f64, d: f64) -> f64 {
    if v.abs() > d / 2.0 {
        v - js_round(v / d) * d
    } else {
        v
    }
}

/// JavaScript `Math.round`.
fn js_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let f = x.floor();
    if x - f >= 0.5 {
        f + 1.0
    } else {
        f
    }
}

/// JavaScript `Number.prototype.toString()` (ECMA-262 `Number::toString`
/// with radix 10): shortest round-trip digits, exponent form below 1e-6
/// and from 1e21.
pub fn js_number_to_string(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x == 0.0 {
        return "0".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let sign = if x < 0.0 { "-" } else { "" };
    // `{:e}` gives the shortest round-trip digits: "1.2345e3".
    let sci = format!("{:e}", x.abs());
    let (mant, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let digits: String = mant.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i64;
    let n = exp.parse::<i64>().unwrap_or(0) + 1;
    let body = if k <= n && n <= 21 {
        format!("{}{}", digits, "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{}", "0".repeat((-n) as usize), digits)
    } else {
        let e = n - 1;
        let es = if e >= 0 {
            format!("+{e}")
        } else {
            format!("-{}", -e)
        };
        if k == 1 {
            format!("{digits}e{es}")
        } else {
            format!("{}.{}e{}", &digits[..1], &digits[1..], es)
        }
    };
    format!("{sign}{body}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::schema::{lookup, table, Table};
    use serde_json::json;

    fn attr(t: Table, p: &str) -> &'static Attr {
        lookup(t, p).unwrap_or_else(|| panic!("no attribute {p}"))
    }

    fn c(t: Table, p: &str, v: Value) -> Value {
        let a = attr(t, p);
        coerce_value(a, &v, &a.dflt_value())
    }

    #[test]
    fn every_regex_in_the_tables_is_handled() {
        fn check(a: &Attr) {
            for lit in a.values {
                if let Lit::Str(s) = lit {
                    if s.starts_with('/') && s.ends_with('/') {
                        let body = if s.len() >= 2 { &s[1..s.len() - 1] } else { "" };
                        assert!(regex_test(body, "x").is_some(), "{}: {s}", a.path);
                    }
                }
            }
            if let Some(re) = a.regex {
                let body = &re[1..re.len() - 1];
                assert!(regex_test(body, "x").is_some(), "{}: {re}", a.path);
            }
            match a.items {
                Items::One(i) => check(i),
                Items::Each(e) => e.iter().for_each(check),
                Items::None => {}
            }
        }
        for t in [
            Table::Layout,
            Table::CartesianAxis,
            Table::Legend,
            Table::Scatter,
        ] {
            table(t).iter().for_each(check);
        }
    }

    #[test]
    fn tables_are_sorted_and_found() {
        for t in [
            Table::Layout,
            Table::CartesianAxis,
            Table::Legend,
            Table::Scatter,
        ] {
            let tab = table(t);
            assert!(tab.windows(2).all(|w| w[0].path < w[1].path));
            for a in tab {
                assert_eq!(lookup(t, a.path).map(|x| x.path), Some(a.path));
            }
        }
        assert!(lookup(Table::Scatter, "marker.line.width").is_some());
        assert!(lookup(Table::Layout, "title.font.size").is_some());
        assert!(lookup(Table::CartesianAxis, "shift").is_some());
        assert!(lookup(Table::Layout, "xaxis.type").is_none());
        assert_eq!(attr(Table::Layout, "width").dflt_value(), json!(700));
    }

    #[test]
    fn numbers() {
        assert_eq!(c(Table::Scatter, "opacity", json!("0.5")), json!(0.5));
        assert_eq!(c(Table::Scatter, "opacity", json!(2)), json!(1));
        assert_eq!(c(Table::Scatter, "opacity", json!(" ")), json!(1));
        assert_eq!(c(Table::Scatter, "opacity", json!("0x0")), json!(0));
        assert_eq!(c(Table::Scatter, "opacity", json!(true)), json!(1));
        assert_eq!(
            c(Table::Scatter, "marker.size", json!("Infinity")),
            json!(6)
        );
        assert_eq!(c(Table::Layout, "width", json!(5)), json!(700));
        assert_eq!(c(Table::Layout, "width", json!("800")), json!(800));
        assert!(is_numeric(&json!("1e3")));
        assert!(!is_numeric(&json!("1e")));
        assert!(!is_numeric(&json!("")));
        assert!(is_numeric(&json!(" 5 ")));
        assert!(!is_numeric(&json!([5])));
    }

    #[test]
    fn integers_and_extras() {
        let a = attr(Table::Layout, "font.weight");
        assert_eq!(coerce_value(a, &json!("bold"), &json!(400)), json!("bold"));
        assert_eq!(coerce_value(a, &json!("700"), &json!(400)), json!(700));
        assert_eq!(coerce_value(a, &json!(700.5), &json!(400)), json!(400));
        assert_eq!(coerce_value(a, &json!(5000), &json!(400)), json!(400));
    }

    #[test]
    fn strings() {
        assert_eq!(c(Table::Scatter, "name", json!(12)), json!("12"));
        assert_eq!(c(Table::Scatter, "name", json!(1e21)), json!("1e+21"));
        assert_eq!(c(Table::Scatter, "name", json!(true)), Value::Null);
        assert_eq!(c(Table::Layout, "separators", json!(0.5)), json!("0.5"));
        let strict = table(Table::Scatter).iter().find(|a| a.strict).unwrap();
        assert_eq!(coerce_value(strict, &json!(3), &json!("d")), json!("d"));
        let no_blank = table(Table::Scatter)
            .iter()
            .find(|a| a.no_blank && a.val_type == ValType::String)
            .unwrap();
        assert_eq!(coerce_value(no_blank, &json!(""), &json!("d")), json!("d"));
    }

    #[test]
    fn number_strings_match_javascript() {
        for (x, s) in [
            (1.0, "1"),
            (-0.5, "-0.5"),
            (1e21, "1e+21"),
            (1.5e21, "1.5e+21"),
            (1e20, "100000000000000000000"),
            (1e-6, "0.000001"),
            (1e-7, "1e-7"),
            (1.25e-7, "1.25e-7"),
            (123.456, "123.456"),
            (0.1 + 0.2, "0.30000000000000004"),
        ] {
            assert_eq!(js_number_to_string(x), s);
        }
    }

    #[test]
    fn enumerated_and_regex() {
        let a = attr(Table::CartesianAxis, "anchor");
        for (v, ok) in [
            ("free", true),
            ("x", true),
            ("x2", true),
            ("x1", false),
            ("x10 domain", true),
            ("y domain", true),
            ("y01", false),
            ("xy", false),
        ] {
            assert_eq!(validate(a, &json!(v)), ok, "{v}");
        }
        // coerce compares with indexOf, so regex values only match
        // themselves.
        assert_eq!(coerce_value(a, &json!("x2"), &Value::Null), Value::Null);
        assert_eq!(coerce_value(a, &json!("free"), &Value::Null), json!("free"));
        let ar = attr(Table::CartesianAxis, "autorange");
        assert_eq!(coerce_value(ar, &json!(false), &json!(true)), json!(false));
        assert_eq!(coerce_value(ar, &json!("false"), &json!(true)), json!(true));
        let fp = attr(Table::Scatter, "fillpattern.shape");
        assert!(validate(fp, &json!("anything")));
        assert_eq!(
            regex_test("^x([2-9]|[1-9][0-9]+)?y([2-9]|[1-9][0-9]+)?$", "x2y10"),
            Some(true)
        );
        assert_eq!(
            regex_test("^x([2-9]|[1-9][0-9]+)?y([2-9]|[1-9][0-9]+)?$", "x1y"),
            Some(false)
        );
        assert_eq!(regex_test("a.*", "a"), None);
    }

    #[test]
    fn subplot_ids() {
        assert_eq!(c(Table::Scatter, "xaxis", json!("x3")), json!("x3"));
        assert_eq!(c(Table::Scatter, "xaxis", json!("y3")), json!("x"));
        assert_eq!(c(Table::Scatter, "xaxis", json!("x1")), json!("x"));
        assert_eq!(
            c(Table::Scatter, "legend", json!("legend2")),
            json!("legend2")
        );
        let ca = attr(Table::Scatter, "marker.coloraxis");
        assert_eq!(
            coerce_value(ca, &json!("coloraxis2"), &Value::Null),
            json!("coloraxis2")
        );
        assert_eq!(coerce_value(ca, &json!("x"), &Value::Null), Value::Null);
        assert!(validate(attr(Table::Scatter, "xaxis"), &json!("x")));
        assert!(!validate(attr(Table::Scatter, "xaxis"), &json!(3)));
    }

    #[test]
    fn flaglists() {
        assert_eq!(
            c(Table::Scatter, "mode", json!("markers+lines+markers+foo")),
            json!("markers+lines")
        );
        assert_eq!(c(Table::Scatter, "mode", json!("none")), json!("none"));
        assert_eq!(c(Table::Scatter, "mode", json!("foo")), Value::Null);
        let am = attr(Table::CartesianAxis, "automargin");
        assert_eq!(coerce_value(am, &json!(true), &json!(false)), json!(true));
        assert_eq!(
            coerce_value(am, &json!("left+top"), &json!(false)),
            json!("left+top")
        );
    }

    #[test]
    fn angles() {
        let a = table(Table::CartesianAxis)
            .iter()
            .find(|a| a.path == "tickangle")
            .unwrap();
        assert_eq!(
            coerce_value(a, &json!("auto"), &json!("auto")),
            json!("auto")
        );
        assert_eq!(coerce_value(a, &json!(270), &json!("auto")), json!(-90));
        assert_eq!(coerce_value(a, &json!(-540), &json!("auto")), json!(-180));
        assert_eq!(coerce_value(a, &json!(180), &json!("auto")), json!(180));
        assert_eq!(coerce_value(a, &json!("x"), &json!("auto")), json!("auto"));
    }

    #[test]
    fn colors_and_scales() {
        assert_eq!(
            c(Table::Layout, "paper_bgcolor", json!("RED")),
            json!("RED")
        );
        assert_eq!(
            c(Table::Layout, "paper_bgcolor", json!("nope")),
            json!("#fff")
        );
        assert_eq!(
            c(Table::Layout, "paper_bgcolor", json!("fff")),
            json!("#fff")
        );
        assert_eq!(
            c(Table::Layout, "colorway", json!(["red", "#00f"])),
            json!(["red", "#00f"])
        );
        assert_eq!(
            c(Table::Layout, "colorway", json!(["red", "nope"])),
            attr(Table::Layout, "colorway").dflt_value()
        );
        let cs = attr(Table::Scatter, "marker.colorscale");
        let viridis = coerce_value(cs, &json!("Viridis"), &Value::Null);
        assert_eq!(viridis[0], json!([0, "#440154"]));
        let rdbu = coerce_value(cs, &json!("nope"), &Value::Null);
        assert_eq!(rdbu, named_scale("RdBu").unwrap());
        let custom = json!([[0, "red"], ["0.5", "blue"], [1, "green"]]);
        assert_eq!(coerce_value(cs, &custom, &Value::Null), custom);
        assert_eq!(
            coerce_value(cs, &json!("[[0,\"red\"],[1,\"blue\"]]"), &Value::Null),
            json!([[0, "red"], [1, "blue"]])
        );
        assert!(!validate(cs, &json!([[0, "red"], [0.5, "blue"]])));
    }

    #[test]
    fn booleans_any_and_arrays() {
        assert_eq!(c(Table::Scatter, "showlegend", json!(1)), json!(true));
        assert_eq!(c(Table::Scatter, "x", json!([1, 2])), json!([1, 2]));
        assert_eq!(c(Table::Scatter, "x", json!(1)), Value::Null);
        assert_eq!(c(Table::Scatter, "x0", Value::Null), json!(0));
        assert_eq!(c(Table::Scatter, "x0", json!("a")), json!("a"));
        let size = attr(Table::Scatter, "marker.size");
        assert_eq!(
            coerce_leaf(size, &json!([1, "x"]), &json!(6)),
            json!([1, "x"])
        );
        assert_eq!(coerce_value(size, &json!([1, 2]), &json!(6)), json!(6));
        assert!(validate(size, &json!([1, 2])));
    }

    #[test]
    fn info_arrays() {
        let range = attr(Table::CartesianAxis, "range");
        assert_eq!(
            coerce_value(range, &json!([0, "a", 5]), &Value::Null),
            json!([0, "a"])
        );
        assert_eq!(
            coerce_value(range, &json!([null, 5]), &Value::Null),
            json!([null, 5])
        );
        assert_eq!(coerce_value(range, &json!([1]), &Value::Null), json!([1]));
        assert_eq!(coerce_value(range, &json!(3), &Value::Null), Value::Null);
        assert!(validate(range, &json!([1, 2])));
        assert!(!validate(range, &json!([1, 2, 3])));
        let domain = attr(Table::CartesianAxis, "domain");
        assert_eq!(
            coerce_value(domain, &json!([0.2, 2]), &domain.dflt_value()),
            json!([0.2, 1])
        );
        assert_eq!(
            coerce_value(domain, &json!(["x", 0.5]), &Value::Null),
            json!([null, 0.5])
        );
        assert!(!validate(domain, &json!([0, 2])));
        let ata = attr(Table::CartesianAxis, "autotickangles");
        assert_eq!(
            coerce_value(ata, &json!([45, 270, "q"]), &ata.dflt_value()),
            json!([45, -90, 90])
        );
        let subplots = attr(Table::Layout, "grid.subplots");
        assert_eq!(
            coerce_value(subplots, &json!([["xy", "x2y2"], "q"]), &Value::Null),
            json!([[], []])
        );
        assert!(validate(subplots, &json!([["x2y2", ""]])));
        assert!(!validate(subplots, &json!([["x1y"]])));
    }
}

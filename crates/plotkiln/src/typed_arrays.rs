//! Decodes plotly.js typed-array specs in figure JSON.
//!
//! Plotly (plotly.py 6 and later, and plotly.js's own `b64` image tests)
//! may encode numeric arrays as `{"dtype": "f8", "bdata": "<base64>",
//! "shape": "rows, cols"}`. plotly.js decodes them itself, but in QuickJS
//! that path fails (an out-of-bounds typed-array write that browsers
//! tolerate throws there), and decoding in Rust is faster anyway. So every
//! such object is replaced by a plain JSON array before the figure reaches
//! JavaScript. Objects whose keys merely look similar are left alone.

use base64::Engine;
use serde_json::{Map, Number, Value};

/// Replaces every typed-array spec in `v`, in place. Returns how many were
/// decoded. A malformed spec (bad base64, unknown dtype, length that does not
/// match the shape) is left unchanged, so plotly.js reports it as it would.
pub fn decode_in_place(v: &mut Value) -> usize {
    match v {
        Value::Object(map) => {
            if let Some(decoded) = decode_spec(map) {
                *v = decoded;
                return 1;
            }
            map.values_mut().map(decode_in_place).sum()
        }
        Value::Array(items) => items.iter_mut().map(decode_in_place).sum(),
        _ => 0,
    }
}

/// Most dimensions accepted in a `shape`.
pub const MAX_DIMS: usize = 4;

fn decode_spec(map: &Map<String, Value>) -> Option<Value> {
    let dtype = map.get("dtype")?.as_str()?;
    let bdata = map.get("bdata")?.as_str()?;
    if map
        .keys()
        .any(|k| k != "dtype" && k != "bdata" && k != "shape")
    {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(bdata.trim())
        .ok()?;
    let flat = decode_values(dtype, &bytes)?;
    let shape = match map.get("shape") {
        None => vec![flat.len()],
        Some(Value::String(s)) => s
            .split(',')
            .map(|p| p.trim().parse::<usize>().ok())
            .collect::<Option<Vec<_>>>()?,
        Some(Value::Number(n)) => vec![n.as_u64()? as usize],
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| x.as_u64().map(|n| n as usize))
            .collect::<Option<Vec<_>>>()?,
        _ => return None,
    };
    // plotly.js uses at most 2 dimensions (3 for RGB images); deeper shapes
    // would only build deeply nested JSON that later recursion overflows on.
    if shape.is_empty() || shape.len() > MAX_DIMS {
        return None;
    }
    let total = shape
        .iter()
        .try_fold(1usize, |acc, &d| acc.checked_mul(d))?;
    if total != flat.len() {
        return None;
    }
    Some(reshape(&flat, &shape))
}

fn reshape(flat: &[Value], shape: &[usize]) -> Value {
    if shape.len() == 1 {
        return Value::Array(flat.to_vec());
    }
    let inner: usize = shape[1..].iter().product();
    Value::Array(
        (0..shape[0])
            .map(|i| reshape(&flat[i * inner..(i + 1) * inner], &shape[1..]))
            .collect(),
    )
}

fn float(x: f64) -> Value {
    // NaN and infinities have no JSON form; plotly.js treats null as a gap
    Number::from_f64(x)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

fn decode_values(dtype: &str, b: &[u8]) -> Option<Vec<Value>> {
    macro_rules! chunks {
        ($n:expr, $f:expr) => {{
            if b.len() % $n != 0 {
                return None;
            }
            b.chunks_exact($n).map($f).collect()
        }};
    }
    let v: Vec<Value> = match dtype {
        "f8" | "float64" => chunks!(8, |c| float(f64::from_le_bytes(c.try_into().unwrap()))),
        "f4" | "float32" => chunks!(4, |c| float(
            f32::from_le_bytes(c.try_into().unwrap()) as f64
        )),
        "i4" | "int32" => chunks!(4, |c| Value::from(i32::from_le_bytes(
            c.try_into().unwrap()
        ))),
        "u4" | "uint32" => chunks!(4, |c| Value::from(u32::from_le_bytes(
            c.try_into().unwrap()
        ))),
        "i2" | "int16" => chunks!(2, |c| Value::from(i16::from_le_bytes(
            c.try_into().unwrap()
        ))),
        "u2" | "uint16" => chunks!(2, |c| Value::from(u16::from_le_bytes(
            c.try_into().unwrap()
        ))),
        "i1" | "int8" => b.iter().map(|x| Value::from(*x as i8)).collect(),
        "u1" | "uint8" | "u1c" | "uint8c" => b.iter().map(|x| Value::from(*x)).collect(),
        _ => return None,
    };
    Some(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn b64(bytes: &[u8]) -> String {
        base64::engine::general_purpose::STANDARD.encode(bytes)
    }

    #[test]
    fn decodes_float64() {
        let mut bytes = Vec::new();
        for x in [1.5f64, -2.0, 3.25] {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        let mut v = json!({"data": [{"y": {"dtype": "f8", "bdata": b64(&bytes)}}]});
        assert_eq!(decode_in_place(&mut v), 1);
        assert_eq!(v["data"][0]["y"], json!([1.5, -2.0, 3.25]));
    }

    #[test]
    fn decodes_2d_shape() {
        let bytes: Vec<u8> = vec![1, 2, 3, 4, 5, 6];
        let mut v = json!({"z": {"dtype": "u1", "bdata": b64(&bytes), "shape": "2, 3"}});
        decode_in_place(&mut v);
        assert_eq!(v["z"], json!([[1, 2, 3], [4, 5, 6]]));
    }

    #[test]
    fn nan_becomes_null() {
        let mut v = json!({"dtype": "f4", "bdata": b64(&f32::NAN.to_le_bytes())});
        decode_in_place(&mut v);
        assert_eq!(v, json!([null]));
    }

    #[test]
    fn leaves_malformed_alone() {
        let orig = json!({"dtype": "f8", "bdata": b64(&[1, 2, 3])});
        let mut v = orig.clone();
        assert_eq!(decode_in_place(&mut v), 0);
        assert_eq!(v, orig);
        let orig = json!({"dtype": "f8", "bdata": "AAAAAAAA8D8=", "extra": 1});
        let mut v = orig.clone();
        assert_eq!(decode_in_place(&mut v), 0);
        assert_eq!(v, orig);
    }

    #[test]
    fn rejects_overflowing_and_deep_shapes() {
        for shape in [
            "2, 9223372036854775808",
            "9223372036854775808, 2",
            "1,1,1,1,1,1",
        ] {
            let mut v = serde_json::json!({"y": {"dtype": "u1", "bdata": "", "shape": shape}});
            let before = v.clone();
            assert_eq!(decode_in_place(&mut v), 0, "{shape}");
            assert_eq!(v, before);
        }
    }
}

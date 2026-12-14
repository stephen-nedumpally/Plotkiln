#!/usr/bin/env python3
"""Generate crates/plotkiln/src/native/schema.rs from plotly.js's plot-schema.json.

Standard library only. Usage:

    python3 tools/gen_schema.py [SCHEMA_JSON] [--check]

SCHEMA_JSON defaults to the pinned plotly.js checkout's test/plot-schema.json
(the schema that `npm run schema` writes from the source at the pinned
commit; dist/plot-schema.json is the one from the last release build and
differs from the source). With --check nothing is written: the script exits
1 when the file on disk differs from what it would write.

Tables written (attribute paths are dotted, e.g. `marker.line.width`):

- Layout:         layout.layoutAttributes, without subplot containers
                  (`_isSubplotObj`: xaxis, yaxis, legend, scene, ...),
                  component arrays (annotations, shapes, ...) and `template`
- CartesianAxis:  layout.layoutAttributes.xaxis, plus the two yaxis-only
                  leaves (autoshift, shift); x and y agree on every shared leaf
- Legend:         layout.layoutAttributes.legend
- Scatter:        traces.scatter.attributes
- Bar:            traces.bar.attributes (phase 3, D7)
- BarLayout:      traces.bar.layoutAttributes (barmode, bargap, ...)
- Histogram:      traces.histogram.attributes (phase 4, D1)
- ColorAxis:      layout.layoutAttributes.coloraxis, with its colorbar
                  (phase 4, D4)
- Box:            traces.box.attributes (phase 4, D2)
- BoxLayout:      traces.box.layoutAttributes (boxmode, boxgap, boxgroupgap)

Component arrays inside a table (rangebreaks, tickformatstops, ...) are
skipped. Output is deterministic: tables sorted by path, numbers and strings
written the same way on every run.
"""

import hashlib
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "crates", "plotkiln", "src", "native", "schema.rs")
DEFAULT_SCHEMA = "/home/claude/plotly/plotly.js/test/plot-schema.json"
PLOTLY_COMMIT = "86000aab7b90ac1a6855ba09bbfe26551fc8c712"

VALTYPES = {
    "data_array": "DataArray",
    "enumerated": "Enumerated",
    "boolean": "Boolean",
    "number": "Number",
    "integer": "Integer",
    "string": "String",
    "color": "Color",
    "colorlist": "ColorList",
    "colorscale": "ColorScale",
    "angle": "Angle",
    "subplotid": "SubplotId",
    "flaglist": "FlagList",
    "any": "Any",
    "info_array": "InfoArray",
}

# Keys of a leaf that the generator understands. Anything else stops it, so a
# new schema option cannot be dropped silently.
LEAF_KEYS = {
    "valType", "dflt", "values", "min", "max", "arrayOk", "noBlank", "strict",
    "coerceNumber", "flags", "extras", "items", "freeLength", "dimensions",
    "regex",
}
IGNORED_LEAF_KEYS = {
    "description", "editType", "impliedEdits", "anim", "_noTemplating",
    "role", "otherOpts", "requiredOpts",
}


class GenError(Exception):
    pass


def rust_str(s):
    out = ['"']
    for ch in s:
        o = ord(ch)
        if ch == "\\":
            out.append("\\\\")
        elif ch == '"':
            out.append('\\"')
        elif ch == "\n":
            out.append("\\n")
        elif ch == "\t":
            out.append("\\t")
        elif ch == "\r":
            out.append("\\r")
        elif 0x20 <= o < 0x7F:
            out.append(ch)
        else:
            out.append("\\u{%x}" % o)
    out.append('"')
    return "".join(out)


def rust_f64(x):
    if isinstance(x, bool) or not isinstance(x, (int, float)):
        raise GenError("not a number: %r" % (x,))
    f = float(x)
    if f != f or f in (float("inf"), float("-inf")):
        raise GenError("non-finite number %r" % (x,))
    r = repr(f)
    if "e" not in r and "." not in r:
        r += ".0"
    return r


def json_text(v):
    return json.dumps(v, sort_keys=True, separators=(",", ":"), ensure_ascii=True)


def rust_lit(v):
    if v is None:
        return "Lit::Null"
    if isinstance(v, bool):
        return "Lit::Bool(%s)" % ("true" if v else "false")
    if isinstance(v, (int, float)):
        return "Lit::Num(%s)" % rust_f64(v)
    if isinstance(v, str):
        return "Lit::Str(%s)" % rust_str(v)
    raise GenError("unsupported literal %r" % (v,))


def opt_f64(v):
    return "None" if v is None else "Some(%s)" % rust_f64(v)


def bool_lit(v):
    return "true" if v else "false"


def leaf(path, spec):
    """Rust struct literal for one attribute, on one line."""
    for k in spec:
        if k not in LEAF_KEYS and k not in IGNORED_LEAF_KEYS:
            raise GenError("%s: unknown key %r" % (path, k))
    vt = spec["valType"]
    if vt not in VALTYPES:
        raise GenError("%s: unknown valType %r" % (path, vt))
    for flagkey in ("arrayOk", "noBlank", "strict", "coerceNumber", "freeLength"):
        if flagkey in spec and not isinstance(spec[flagkey], bool):
            raise GenError("%s: %s is not a boolean" % (path, flagkey))
    dflt = "Some(%s)" % rust_str(json_text(spec["dflt"])) if "dflt" in spec else "None"
    values = spec.get("values") or []
    flags = spec.get("flags") or []
    extras = spec.get("extras") or []
    for f in flags:
        if not isinstance(f, str):
            raise GenError("%s: non-string flag %r" % (path, f))

    items = "Items::None"
    if "items" in spec:
        it = spec["items"]
        if isinstance(it, dict):
            items = "Items::One(&%s)" % leaf(path + "[]", it)
        elif isinstance(it, list):
            parts = []
            for i, sub in enumerate(it):
                if not isinstance(sub, dict):
                    raise GenError("%s: 2D items arrays are not supported" % path)
                parts.append(leaf("%s[%d]" % (path, i), sub))
            items = "Items::Each(&[%s])" % ", ".join(parts)
        else:
            raise GenError("%s: bad items" % path)

    dims = spec.get("dimensions")
    if dims is None:
        dimensions = "Dimensions::One"
    elif dims == 2 and not isinstance(dims, bool):
        dimensions = "Dimensions::Two"
    elif dims == "1-2":
        dimensions = "Dimensions::OneOrTwo"
    else:
        raise GenError("%s: unsupported dimensions %r" % (path, dims))

    regex = spec.get("regex")
    if regex is not None and not isinstance(regex, str):
        raise GenError("%s: regex is not a string" % path)

    fields = [
        "path: %s" % rust_str(path),
        "val_type: ValType::%s" % VALTYPES[vt],
        "dflt: %s" % dflt,
        "values: &[%s]" % ", ".join(rust_lit(v) for v in values),
        "min: %s" % opt_f64(spec.get("min")),
        "max: %s" % opt_f64(spec.get("max")),
        "array_ok: %s" % bool_lit(spec.get("arrayOk")),
        "no_blank: %s" % bool_lit(spec.get("noBlank")),
        "strict: %s" % bool_lit(spec.get("strict")),
        "coerce_number: %s" % bool_lit(spec.get("coerceNumber")),
        "flags: &[%s]" % ", ".join(rust_str(f) for f in flags),
        "extras: &[%s]" % ", ".join(rust_lit(v) for v in extras),
        "items: %s" % items,
        "free_length: %s" % bool_lit(spec.get("freeLength")),
        "dimensions: %s" % dimensions,
        "regex: %s" % ("None" if regex is None else "Some(%s)" % rust_str(regex)),
    ]
    return "Attr { %s }" % ", ".join(fields)


def is_leaf(v):
    return isinstance(v, dict) and "valType" in v


def is_component_array(v):
    return isinstance(v, dict) and "valType" not in v and v.get("role") == "object" and "items" in v


def flatten(obj, prefix, out):
    for key in sorted(obj):
        val = obj[key]
        if key.startswith("_") or not isinstance(val, dict):
            continue
        path = prefix + key
        if is_leaf(val):
            out[path] = val
        elif is_component_array(val):
            continue
        else:
            flatten(val, path + ".", out)
    return out


def build_tables(schema):
    la = schema["layout"]["layoutAttributes"]

    layout = {}
    for key in sorted(la):
        val = la[key]
        if key.startswith("_") or not isinstance(val, dict) or key == "template":
            continue
        if is_leaf(val):
            layout[key] = val
        elif is_component_array(val) or val.get("_isSubplotObj"):
            continue
        else:
            flatten(val, key + ".", layout)

    axis = flatten(la["xaxis"], "", {})
    yaxis = flatten(la["yaxis"], "", {})
    for path, spec in yaxis.items():
        if path in axis:
            if json_text(axis[path]) != json_text(spec):
                # Descriptions may differ; compare without them.
                a = {k: v for k, v in axis[path].items() if k != "description"}
                b = {k: v for k, v in spec.items() if k != "description"}
                if json_text(a) != json_text(b):
                    raise GenError("xaxis and yaxis differ at %s" % path)
        else:
            axis[path] = spec

    legend = flatten(la["legend"], "", {})
    scatter = flatten(schema["traces"]["scatter"]["attributes"], "", {})
    bar = flatten(schema["traces"]["bar"]["attributes"], "", {})
    bar_layout = flatten(schema["traces"]["bar"]["layoutAttributes"], "", {})
    histogram = flatten(schema["traces"]["histogram"]["attributes"], "", {})
    coloraxis = flatten(la["coloraxis"], "", {})
    box = flatten(schema["traces"]["box"]["attributes"], "", {})
    box_layout = flatten(schema["traces"]["box"]["layoutAttributes"], "", {})
    return [
        ("LAYOUT", "Layout", layout),
        ("CARTESIAN_AXIS", "CartesianAxis", axis),
        ("LEGEND", "Legend", legend),
        ("SCATTER", "Scatter", scatter),
        ("BAR", "Bar", bar),
        ("BAR_LAYOUT", "BarLayout", bar_layout),
        ("HISTOGRAM", "Histogram", histogram),
        ("COLOR_AXIS", "ColorAxis", coloraxis),
        ("BOX", "Box", box),
        ("BOX_LAYOUT", "BoxLayout", box_layout),
    ]


PRELUDE = r'''//! Static attribute metadata for the native renderer: `valType`, `dflt`,
//! enumerated values, bounds and the other coercion options of every
//! attribute the native defaults pass may read.
//!
//! GENERATED by `tools/gen_schema.py`. DO NOT EDIT; rerun the script.
//!
//! Source: plotly.js `{source}`
//! Schema sha256: `{sha}`
//! plotly.js commit: `{commit}`
//!
//! Contains data derived from plotly.js (MIT License, Copyright (c) 2021
//! Plotly, Inc.) at that commit.
//!
//! Tables: `layout` leaves outside subplot containers and component arrays
//! ({n_layout}), the cartesian axis (x plus the y-only leaves, {n_axis}),
//! `layout.legend` ({n_legend}), `traces.scatter.attributes` ({n_scatter}),
//! `traces.bar.attributes` ({n_bar}), `traces.bar.layoutAttributes`
//! ({n_bar_layout}), `traces.histogram.attributes` ({n_histogram}),
//! `layout.coloraxis` ({n_color_axis}), `traces.box.attributes` ({n_box}) and
//! `traces.box.layoutAttributes` ({n_box_layout}).
//! Nested objects are flattened to dotted paths (`marker.line.width`).
#![cfg_attr(rustfmt, rustfmt::skip)]

/// plotly.js commit the tables were generated from.
pub const PLOTLY_COMMIT: &str = "{commit}";

/// sha256 of the `plot-schema.json` the tables were generated from.
pub const SCHEMA_SHA256: &str = "{sha}";

/// Which attribute table to look in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Table {{
    /// `layout` top-level leaves and non-subplot objects (font, title,
    /// margin, hoverlabel, ...).
    Layout,
    /// A cartesian axis (`layout.xaxis`, `layout.yaxis`, ...).
    CartesianAxis,
    /// `layout.legend`.
    Legend,
    /// A scatter trace.
    Scatter,
    /// A bar trace.
    Bar,
    /// The layout attributes of the bar module (`barmode`, `bargap`, ...).
    BarLayout,
    /// A histogram trace.
    Histogram,
    /// A colour axis (`layout.coloraxis`, `layout.coloraxis2`, ...), with
    /// its `colorbar`.
    ColorAxis,
    /// A box trace.
    Box,
    /// The layout attributes of the box module (`boxmode`, `boxgap`, ...).
    BoxLayout,
}}

/// The `valType` of an attribute (plotly.js `lib/coerce.js` `valObjectMeta`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValType {{
    /// `data_array`
    DataArray,
    /// `enumerated`
    Enumerated,
    /// `boolean`
    Boolean,
    /// `number`
    Number,
    /// `integer`
    Integer,
    /// `string`
    String,
    /// `color`
    Color,
    /// `colorlist`
    ColorList,
    /// `colorscale`
    ColorScale,
    /// `angle`
    Angle,
    /// `subplotid`
    SubplotId,
    /// `flaglist`
    FlagList,
    /// `any`
    Any,
    /// `info_array`
    InfoArray,
}}

/// A JSON scalar from the schema (an enumerated value or a flaglist extra).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lit {{
    /// A string. Enumerated values of the form `/.../` are regular
    /// expressions for `validate` (see `coerce.rs`).
    Str(&'static str),
    /// A number.
    Num(f64),
    /// A boolean.
    Bool(bool),
    /// `null`.
    Null,
}}

impl Lit {{
    /// The literal as a JSON value.
    pub fn to_value(&self) -> serde_json::Value {{
        match *self {{
            Lit::Str(s) => serde_json::Value::String(s.to_string()),
            Lit::Num(n) => serde_json::Number::from_f64(n)
                .map(serde_json::Value::Number)
                .unwrap_or(serde_json::Value::Null),
            Lit::Bool(b) => serde_json::Value::Bool(b),
            Lit::Null => serde_json::Value::Null,
        }}
    }}
}}

/// `items` of an `info_array`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Items {{
    /// Not an `info_array`.
    None,
    /// One item spec for every element (`freeLength` arrays).
    One(&'static Attr),
    /// One item spec per position.
    Each(&'static [Attr]),
}}

/// `dimensions` of an `info_array`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dimensions {{
    /// Unset: a 1D array.
    One,
    /// `dimensions: 2`.
    Two,
    /// `dimensions: '1-2'`.
    OneOrTwo,
}}

/// Metadata of one attribute, as in plotly.js's attribute definitions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Attr {{
    /// Dotted path inside its table (`title.font.size`); `range[0]` or
    /// `autotickangles[]` for `info_array` items.
    pub path: &'static str,
    /// `valType`.
    pub val_type: ValType,
    /// `dflt` as compact JSON text, when the schema has one.
    pub dflt: Option<&'static str>,
    /// `values` (enumerated; also present on a few strings).
    pub values: &'static [Lit],
    /// `min`.
    pub min: Option<f64>,
    /// `max`.
    pub max: Option<f64>,
    /// `arrayOk`.
    pub array_ok: bool,
    /// `noBlank` (strings).
    pub no_blank: bool,
    /// `strict` (strings).
    pub strict: bool,
    /// `coerceNumber` (enumerated).
    pub coerce_number: bool,
    /// `flags` (flaglist).
    pub flags: &'static [&'static str],
    /// `extras` (flaglist, integer).
    pub extras: &'static [Lit],
    /// `items` (info_array).
    pub items: Items,
    /// `freeLength` (info_array).
    pub free_length: bool,
    /// `dimensions` (info_array).
    pub dimensions: Dimensions,
    /// `regex` (subplotid), as the schema writes the RegExp (`/^...$/`).
    pub regex: Option<&'static str>,
}}

impl Attr {{
    /// `dflt` as a JSON value; `Null` when the schema has none (plotly.js's
    /// `undefined`) or when it is `null`.
    pub fn dflt_value(&self) -> serde_json::Value {{
        match self.dflt {{
            Some(text) => serde_json::from_str(text).unwrap_or(serde_json::Value::Null),
            None => serde_json::Value::Null,
        }}
    }}
}}

/// All attributes of a table, sorted by path.
pub fn table(table: Table) -> &'static [Attr] {{
    match table {{
        Table::Layout => LAYOUT,
        Table::CartesianAxis => CARTESIAN_AXIS,
        Table::Legend => LEGEND,
        Table::Scatter => SCATTER,
        Table::Bar => BAR,
        Table::BarLayout => BAR_LAYOUT,
        Table::Histogram => HISTOGRAM,
        Table::ColorAxis => COLOR_AXIS,
        Table::Box => BOX,
        Table::BoxLayout => BOX_LAYOUT,
    }}
}}

/// The attribute at `path` (dotted, e.g. `marker.line.width`) in `table`.
pub fn lookup(table: Table, path: &str) -> Option<&'static Attr> {{
    let t = self::table(table);
    t.binary_search_by(|a| a.path.cmp(path))
        .ok()
        .map(|i| &t[i])
}}
'''


def render(schema_bytes, source):
    schema = json.loads(schema_bytes.decode("utf-8"))
    sha = hashlib.sha256(schema_bytes).hexdigest()
    tables = build_tables(schema)
    sizes = {name: len(t) for _, name, t in tables}
    out = [
        PRELUDE.format(
            source=source,
            sha=sha,
            commit=PLOTLY_COMMIT,
            n_layout=sizes["Layout"],
            n_axis=sizes["CartesianAxis"],
            n_legend=sizes["Legend"],
            n_scatter=sizes["Scatter"],
            n_bar=sizes["Bar"],
            n_bar_layout=sizes["BarLayout"],
            n_histogram=sizes["Histogram"],
            n_color_axis=sizes["ColorAxis"],
            n_box=sizes["Box"],
            n_box_layout=sizes["BoxLayout"],
        )
    ]
    for const, name, t in tables:
        paths = sorted(t, key=lambda p: p.encode("utf-8"))
        out.append("\n/// `%s` table, sorted by path (%d attributes).\n" % (name, len(paths)))
        out.append("static %s: &[Attr] = &[\n" % const)
        for p in paths:
            out.append("    %s,\n" % leaf(p, t[p]))
        out.append("];\n")
    return "".join(out), sizes, sha


def main(argv):
    check = "--check" in argv
    args = [a for a in argv if a != "--check"]
    if any(a.startswith("-") for a in args) or len(args) > 1:
        sys.stderr.write(__doc__)
        return 2
    path = args[0] if args else DEFAULT_SCHEMA
    with open(path, "rb") as f:
        data = f.read()
    parts = os.path.normpath(os.path.abspath(path)).split(os.sep)
    source = "/".join(parts[-2:])
    try:
        text, sizes, sha = render(data, source)
    except GenError as e:
        sys.stderr.write("gen_schema: %s\n" % e)
        return 2
    if check:
        try:
            with open(OUT, "r", encoding="utf-8") as f:
                current = f.read()
        except FileNotFoundError:
            current = None
        if current != text:
            sys.stderr.write("gen_schema: %s is stale; run python3 tools/gen_schema.py\n" % OUT)
            return 1
        print("gen_schema: up to date (sha256 %s)" % sha)
        return 0
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    print("gen_schema: wrote %s (%s; sha256 %s)" % (
        os.path.relpath(OUT, ROOT),
        ", ".join("%s %d" % kv for kv in sizes.items()),
        sha,
    ))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

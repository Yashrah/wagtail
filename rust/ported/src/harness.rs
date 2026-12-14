//! JSON-lines entry points, so the same inputs can run through Python
//! (`rust/reference/fill_operation_oracle.py`) and Rust (`fill_operation`).
//!
//! Each input line is `{"args": [...], "kwargs": {...}}`; each output line is
//! `{"result": ...}` or `{"error": {"type": ..., "message": ...}}`. Values use
//! the typed form of `rust/reference/image_operations.json`.

use serde_json::{json, Map, Value};

use crate::image_operations::{
    FillOperation, Image, ImageTransform, RecordedOperation, RecordingTransform,
};
use crate::py::{float_repr, Num, PyError};

/// Typed JSON for a Python number: `{"type": "int", ...}` or `{"type": "float", ..., "repr": ...}`.
pub fn typed_num(n: Num) -> Value {
    match n {
        Num::Int(i) => json!({"type": "int", "value": i}),
        Num::Float(f) => {
            let value = serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number);
            json!({"type": "float", "value": value, "repr": float_repr(f)})
        }
    }
}

/// A plain JSON number for an int, the typed form for a float.
fn plain_or_typed(n: Num) -> Value {
    match n {
        Num::Int(i) => json!(i),
        Num::Float(_) => typed_num(n),
    }
}

fn harness_error(message: impl Into<String>) -> PyError {
    PyError::new("HarnessError", message)
}

/// A JSON number (or `null`) as a Python value.
pub fn num_from_json(v: &Value) -> Result<Option<Num>, PyError> {
    match v {
        Value::Null => Ok(None),
        Value::Bool(b) => Ok(Some(Num::Int(i64::from(*b)))),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(Some(Num::Int(i)))
            } else if n.is_u64() {
                Err(PyError::int_limit())
            } else {
                n.as_f64()
                    .map(|f| Some(Num::Float(f)))
                    .ok_or_else(|| harness_error("unsupported number"))
            }
        }
        _ => Err(harness_error(format!("expected a number or null, got {v}"))),
    }
}

const IMAGE_FIELDS: [&str; 6] = [
    "width",
    "height",
    "focal_point_x",
    "focal_point_y",
    "focal_point_width",
    "focal_point_height",
];

/// The checks `StubImage(**image)` makes in the Python oracle.
fn check_image_kwargs(obj: &Map<String, Value>) -> Result<(), PyError> {
    if let Some(key) = obj.keys().find(|k| !IMAGE_FIELDS.contains(&k.as_str())) {
        return Err(PyError::type_error(format!(
            "StubImage.__init__() got an unexpected keyword argument '{key}'"
        )));
    }
    match (obj.contains_key("width"), obj.contains_key("height")) {
        (true, true) => Ok(()),
        (false, false) => Err(PyError::type_error(
            "StubImage.__init__() missing 2 required positional arguments: 'width' and 'height'",
        )),
        (false, true) => Err(PyError::type_error(
            "StubImage.__init__() missing 1 required positional argument: 'width'",
        )),
        (true, false) => Err(PyError::type_error(
            "StubImage.__init__() missing 1 required positional argument: 'height'",
        )),
    }
}

/// An image size; `None` fails `_check_size`'s `int(size[i])` as in Python.
fn required_num(value: Option<Num>) -> Result<Num, PyError> {
    value.ok_or_else(|| {
        PyError::type_error(
            "int() argument must be a string, a bytes-like object or a real number, not 'NoneType'",
        )
    })
}

fn optional_num(obj: &Map<String, Value>, key: &str) -> Result<Option<Num>, PyError> {
    obj.get(key).map_or(Ok(None), num_from_json)
}

fn strings(values: &[Value]) -> Result<Vec<String>, PyError> {
    values
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| harness_error(format!("filter spec parts must be strings, got {v}")))
        })
        .collect()
}

/// `FillOperation(method, *args)`; `args` is `[method, *args]`. Returns the
/// instance attributes other than `args`.
pub fn construct(args: &[Value], kwargs: &Map<String, Value>) -> Result<Value, PyError> {
    let mut parts = strings(args)?;
    // Bind keywords the way Python binds them to `Operation.__init__(self, method, *args)`.
    for (key, value) in kwargs {
        if key != "method" {
            return Err(PyError::type_error(format!(
                "Operation.__init__() got an unexpected keyword argument '{key}'"
            )));
        }
        if !parts.is_empty() {
            return Err(PyError::type_error(
                "Operation.__init__() got multiple values for argument 'method'",
            ));
        }
        parts = strings(std::slice::from_ref(value))?;
    }
    let Some((method, rest)) = parts.split_first() else {
        return Err(PyError::type_error(
            "Operation.__init__() missing 1 required positional argument: 'method'",
        ));
    };
    let op = FillOperation::new(method, rest)?;
    Ok(json!({
        "method": {"type": "str", "value": op.method},
        "width": typed_num(Num::Int(op.width)),
        "height": typed_num(Num::Int(op.height)),
        "crop_closeness": typed_num(op.crop_closeness),
    }))
}

/// `FillOperation(*spec.split("-")).run(transform, image)`.
///
/// `args` is `[spec, image]`, where `image` holds `width`, `height` and the
/// optional `focal_point_*` fields. With `kwargs` `{"transform": "image"}` it
/// runs on `ImageTransform` (`image_is_svg` optional) and returns its size,
/// scale and offset; by default it records the crop and resize calls, like
/// `DummyImageTransform` in the Python tests.
pub fn run(args: &[Value], kwargs: &Map<String, Value>) -> Result<Value, PyError> {
    let [spec, image] = args else {
        return Err(harness_error("run takes [spec, image]"));
    };
    let spec = spec
        .as_str()
        .ok_or_else(|| harness_error("spec must be a string"))?;
    let image = image
        .as_object()
        .ok_or_else(|| harness_error("image must be an object"))?;
    check_image_kwargs(image)?;
    let width = optional_num(image, "width")?;
    let height = optional_num(image, "height")?;
    let fields = Image {
        focal_point_x: optional_num(image, "focal_point_x")?,
        focal_point_y: optional_num(image, "focal_point_y")?,
        focal_point_width: optional_num(image, "focal_point_width")?,
        focal_point_height: optional_num(image, "focal_point_height")?,
    };
    let parts: Vec<String> = spec.split('-').map(str::to_owned).collect();
    let (method, rest) = parts
        .split_first()
        .ok_or_else(|| harness_error("empty spec"))?;

    let image_transform = kwargs.get("transform").and_then(Value::as_str) == Some("image");
    let op = FillOperation::new(method, rest)?;
    let size = (required_num(width)?, required_num(height)?);
    if !image_transform {
        let result = op.run(RecordingTransform::new(size)?, &fields)?;
        let operations: Vec<Value> = result
            .operations
            .iter()
            .map(|op| match op {
                RecordedOperation::Crop(r) => {
                    json!([
                        "crop",
                        r.iter().copied().map(plain_or_typed).collect::<Vec<_>>()
                    ])
                }
                RecordedOperation::Resize((w, h)) => {
                    json!(["resize", [plain_or_typed(*w), plain_or_typed(*h)]])
                }
            })
            .collect();
        Ok(json!({
            "operations": operations,
            "final_size": [plain_or_typed(result.size.0), plain_or_typed(result.size.1)],
        }))
    } else {
        let svg = kwargs
            .get("image_is_svg")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let result = op.run(ImageTransform::new(size, svg)?, &fields)?;
        let pair = |p: (Num, Num)| json!([typed_num(p.0), typed_num(p.1)]);
        Ok(json!({
            "size": pair(result.size),
            "scale": pair(result.scale),
            "offset": pair(result.offset),
        }))
    }
}

/// Runs one input line through `function` (`construct` or `run`) and returns
/// the output line.
pub fn handle_line(function: &str, line: &str) -> String {
    let outcome = (|| {
        let input: Value =
            serde_json::from_str(line).map_err(|e| harness_error(format!("invalid JSON: {e}")))?;
        let empty_args = Vec::new();
        let empty_kwargs = Map::new();
        let args = match input.get("args") {
            None => &empty_args,
            Some(v) => v
                .as_array()
                .ok_or_else(|| harness_error("args must be a list"))?,
        };
        let kwargs = match input.get("kwargs") {
            None => &empty_kwargs,
            Some(v) => v
                .as_object()
                .ok_or_else(|| harness_error("kwargs must be an object"))?,
        };
        match function {
            "construct" => construct(args, kwargs),
            "run" => run(args, kwargs),
            other => Err(harness_error(format!("unknown function {other:?}"))),
        }
    })();
    let out = match outcome {
        Ok(result) => json!({"result": result}),
        Err(e) => json!({"error": {"type": e.kind, "message": e.message}}),
    };
    out.to_string()
}

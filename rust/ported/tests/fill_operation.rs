//! Parity tests for `FillOperation`: the Python tests in
//! `wagtail/images/tests/test_image_operations.py` (TestFillOperation), the
//! recorded outputs in `rust/reference/image_operations.json`, and outputs of
//! `rust/reference/fill_operation_oracle.py` for the real `ImageTransform`.

#![allow(clippy::indexing_slicing)]

use ported::harness::handle_line;
use ported::image_operations::{FillOperation, Image, RecordedOperation, RecordingTransform};
use ported::py::Num;
use serde_json::{json, Value};

const REFERENCE: &str = include_str!("../../reference/image_operations.json");

fn op(spec: &str) -> Result<FillOperation, ported::py::PyError> {
    let parts: Vec<String> = spec.split('-').map(str::to_owned).collect();
    let (method, rest) = parts.split_first().expect("spec has a method");
    FillOperation::new(method, rest)
}

fn int(i: i64) -> Num {
    Num::Int(i)
}

#[test]
fn filter_spec_tests() {
    let cases: [(&str, i64, i64, f64); 7] = [
        ("fill-800x600", 800, 600, 0.0),
        ("hello-800x600", 800, 600, 0.0),
        ("fill-800x600-c0", 800, 600, 0.0),
        ("fill-800x600-c100", 800, 600, 1.0),
        ("fill-800x600-c50", 800, 600, 0.5),
        ("fill-800x600-c1000", 800, 600, 1.0),
        ("fill-800000x100", 800_000, 100, 0.0),
    ];
    for (spec, width, height, crop_closeness) in cases {
        let o = op(spec).unwrap_or_else(|e| panic!("{spec}: {e}"));
        assert_eq!(o.width, width, "{spec}");
        assert_eq!(o.height, height, "{spec}");
        assert_eq!(o.crop_closeness.to_f64(), crop_closeness, "{spec}");
    }
}

#[test]
fn filter_spec_error_tests() {
    for spec in [
        "fill",
        "fill-800",
        "fill-abc",
        "fill-800xabc",
        "fill-800x600-",
        "fill-800x600x10",
        "fill-800x600-d100",
    ] {
        let e = op(spec).expect_err(spec);
        assert_eq!(e.kind, "InvalidFilterSpecError", "{spec}");
    }
}

fn image(fp: Option<(i64, i64, i64, i64)>) -> Image {
    match fp {
        None => Image::default(),
        Some((x, y, w, h)) => Image {
            focal_point_x: Some(int(x)),
            focal_point_y: Some(int(y)),
            focal_point_width: Some(int(w)),
            focal_point_height: Some(int(h)),
        },
    }
}

fn crop(l: i64, t: i64, r: i64, b: i64) -> RecordedOperation {
    RecordedOperation::Crop([int(l), int(t), int(r), int(b)])
}

fn resize(w: i64, h: i64) -> RecordedOperation {
    RecordedOperation::Resize((int(w), int(h)))
}

#[test]
fn run_tests() {
    type Case = (
        &'static str,
        (i64, i64),
        Option<(i64, i64, i64, i64)>,
        Vec<RecordedOperation>,
    );
    let cases: Vec<Case> = vec![
        // Basic usage
        (
            "fill-800x600",
            (1000, 1000),
            None,
            vec![crop(0, 125, 1000, 875), resize(800, 600)],
        ),
        // Basic usage with an oddly-sized original image (#968)
        (
            "fill-200x200",
            (539, 720),
            None,
            vec![crop(0, 90, 539, 630), resize(200, 200)],
        ),
        // Closeness shouldn't have any effect when used without a focal point
        (
            "fill-800x600-c100",
            (1000, 1000),
            None,
            vec![crop(0, 125, 1000, 875), resize(800, 600)],
        ),
        // Should always crop towards focal point. Even if no closeness is set
        (
            "fill-80x60",
            (1000, 1000),
            Some((1000, 500, 0, 0)),
            vec![crop(0, 125, 1000, 875), resize(80, 60)],
        ),
        // Should crop as close as possible without upscaling
        (
            "fill-80x60-c100",
            (1000, 1000),
            Some((1000, 500, 0, 0)),
            vec![crop(920, 470, 1000, 530)],
        ),
        // Ditto with a wide image
        (
            "fill-100x60-c100",
            (2000, 1000),
            Some((2000, 500, 0, 0)),
            vec![crop(1900, 470, 2000, 530)],
        ),
        // Make sure that the crop box never enters the focal point
        (
            "fill-50x50-c100",
            (2000, 1000),
            Some((1000, 500, 100, 20)),
            vec![crop(950, 450, 1050, 550), resize(50, 50)],
        ),
        // Test that the image is never upscaled
        (
            "fill-1000x800",
            (100, 100),
            None,
            vec![crop(0, 10, 100, 90)],
        ),
        // Test that the crop closeness gets capped to prevent upscaling
        (
            "fill-1000x800-c100",
            (1500, 1000),
            Some((750, 500, 0, 0)),
            vec![crop(250, 100, 1250, 900)],
        ),
        // ZeroDivisionError when focal point size, image size and filter size match (#797)
        (
            "fill-1500x1500-c100",
            (1500, 1500),
            Some((750, 750, 1500, 1500)),
            vec![crop(0, 0, 1500, 1500)],
        ),
        // Single pixel images
        ("fill-100x100", (1, 1), None, vec![crop(0, 0, 1, 1)]),
        ("fill-100x150", (1, 1), None, vec![crop(0, 0, 1, 1)]),
        ("fill-150x100", (1, 1), None, vec![crop(0, 0, 1, 1)]),
    ];
    for (spec, (w, h), fp, expected) in cases {
        let transform = RecordingTransform::new((int(w), int(h))).unwrap();
        let result = op(spec).unwrap().run(transform, &image(fp)).unwrap();
        assert_eq!(result.operations, expected, "{spec}");
    }
}

#[test]
fn vary_fields() {
    assert_eq!(
        FillOperation::VARY_FIELDS,
        [
            "focal_point_width",
            "focal_point_height",
            "focal_point_x",
            "focal_point_y"
        ]
    );
}

fn reference_cases(section: &str) -> Vec<Value> {
    let reference: Value = serde_json::from_str(REFERENCE).unwrap();
    reference[section]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["operation"] == "FillOperation")
        .cloned()
        .collect()
}

fn line(function: &str, input: &Value) -> Value {
    serde_json::from_str(&handle_line(function, &input.to_string())).unwrap()
}

#[test]
fn reference_construct_cases() {
    let cases = reference_cases("construct");
    assert_eq!(cases.len(), 14);
    for case in cases {
        let spec = case["spec"].as_str().unwrap();
        let args: Vec<&str> = spec.split('-').collect();
        let out = line("construct", &json!({"args": args}));
        match case.get("error") {
            Some(err) => assert_eq!(out["error"], *err, "{spec}"),
            None => assert_eq!(out["result"], case["attrs"], "{spec}"),
        }
    }
}

#[test]
fn reference_run_cases() {
    let cases = reference_cases("run");
    assert_eq!(cases.len(), 13);
    for case in cases {
        let spec = &case["spec"];
        let out = line("run", &json!({"args": [spec, case["image"]]}));
        match case.get("error") {
            Some(err) => assert_eq!(out["error"], *err, "{spec}"),
            None => {
                assert_eq!(out["result"]["operations"], case["operations"], "{spec}");
                assert_eq!(out["result"]["final_size"], case["final_size"], "{spec}");
            }
        }
    }
}

/// Outputs of `fill_operation_oracle.py` (CPython 3.14.0) for the same inputs.
#[test]
fn oracle_cases() {
    let int = |i: i64| json!({"type": "int", "value": i});
    let float = |f: f64, r: &str| json!({"type": "float", "value": f, "repr": r});
    let cases = [
        (
            json!({"args": ["fill-800x600", {"width": 1000, "height": 1000}], "kwargs": {"transform": "image"}}),
            json!({"result": {"size": [int(800), int(600)], "scale": [float(0.8, "0.8"), float(0.8, "0.8")],
                   "offset": [float(0.0, "0.0"), float(-125.0, "-125.0")]}}),
        ),
        (
            json!({"args": ["fill-50x50-c100", {"width": 2000, "height": 1000, "focal_point_x": 1000,
                   "focal_point_y": 500, "focal_point_width": 100, "focal_point_height": 20}],
                   "kwargs": {"transform": "image"}}),
            json!({"result": {"size": [int(50), int(50)], "scale": [float(0.5, "0.5"), float(0.5, "0.5")],
                   "offset": [float(-950.0, "-950.0"), float(-450.0, "-450.0")]}}),
        ),
        (
            json!({"args": ["fill-200x200", {"width": 539.5, "height": 720.25}],
                   "kwargs": {"transform": "image", "image_is_svg": true}}),
            json!({"result": {"size": [int(200), int(200)],
                   "scale": [float(0.370_370_370_370_370_35, "0.37037037037037035"),
                             float(0.370_370_370_370_370_35, "0.37037037037037035")],
                   "offset": [float(0.0, "0.0"), float(-90.0, "-90.0")]}}),
        ),
        (
            json!({"args": ["fill-200x200", {"width": 539.5, "height": 720}], "kwargs": {"transform": "image"}}),
            json!({"error": {"type": "TypeError", "message": "Image size must be a 2-tuple of integers"}}),
        ),
        (
            json!({"args": ["fill-800x0", {"width": 10, "height": 10}]}),
            json!({"error": {"type": "ZeroDivisionError", "message": "division by zero"}}),
        ),
        (
            json!({"args": ["fill-0x10", {"width": 10, "height": 10}]}),
            json!({"error": {"type": "ZeroDivisionError", "message": "division by zero"}}),
        ),
    ];
    for (input, expected) in cases {
        assert_eq!(line("run", &input), expected, "{input}");
    }
}

#[test]
fn construct_edge_cases() {
    let cases = [
        (
            json!(["fill"]),
            json!({"error": {"type": "InvalidFilterSpecError",
            "message": "construct() missing 1 required positional argument: 'size'"}}),
        ),
        (
            json!(["fill", "1x2", "c"]),
            json!({"error": {"type": "InvalidFilterSpecError",
            "message": "invalid literal for int() with base 10: ''"}}),
        ),
        (
            json!(["fill", "1x2", "c-50"]),
            json!({"result": {"method": {"type": "str", "value": "fill"},
            "width": {"type": "int", "value": 1}, "height": {"type": "int", "value": 2},
            "crop_closeness": {"type": "float", "value": -0.5, "repr": "-0.5"}}}),
        ),
        (
            json!(["fill", "1x2", "c99999999999999999999999"]),
            json!({"result": {"method": {"type": "str", "value": "fill"},
            "width": {"type": "int", "value": 1}, "height": {"type": "int", "value": 2},
            "crop_closeness": {"type": "int", "value": 1}}}),
        ),
        (
            json!(["fill", "1x2", format!("c{}", "9".repeat(400))]),
            json!({"error": {"type": "OverflowError",
            "message": "integer division result too large for a float"}}),
        ),
        (
            json!(["fill", " 12 x\u{0663}", "c50", "c1_0"]),
            json!({"result": {"method": {"type": "str", "value": "fill"},
            "width": {"type": "int", "value": 12}, "height": {"type": "int", "value": 3},
            "crop_closeness": {"type": "float", "value": 0.1, "repr": "0.1"}}}),
        ),
    ];
    for (args, expected) in cases {
        assert_eq!(
            line("construct", &json!({"args": args})),
            expected,
            "{args}"
        );
    }
}

/// Cases from the parity review, checked against CPython 3.14.0.
#[test]
fn review_cases() {
    let limit =
        "Exceeds the limit (4300 digits) for integer string conversion: value has 4301 digits; \
                 use sys.set_int_max_str_digits() to increase the limit";
    let ones = "1".repeat(4301);
    for args in [
        json!(["fill", "1x2", format!("c{ones}\u{0}")]),
        json!(["fill", "1x2", format!("c{ones} \u{0}")]),
        json!(["fill", format!("{ones}\u{0}x2")]),
    ] {
        let out = line("construct", &json!({"args": args}));
        assert_eq!(out["error"]["message"], limit);
        assert_eq!(out["error"]["type"], "InvalidFilterSpecError");
    }
    let out = line("construct", &json!({"args": ["fill", "1x2", "c5\u{0}"]}));
    assert_eq!(
        out["error"]["message"],
        "invalid literal for int() with base 10: '5\\x00'"
    );

    let out = line(
        "construct",
        &json!({"args": [], "kwargs": {"method": "fill"}}),
    );
    assert_eq!(
        out["error"]["message"],
        "construct() missing 1 required positional argument: 'size'"
    );
    let out = line(
        "construct",
        &json!({"args": ["fill"], "kwargs": {"method": "x"}}),
    );
    assert_eq!(
        out["error"]["message"],
        "Operation.__init__() got multiple values for argument 'method'"
    );

    let out = line(
        "run",
        &json!({"args": ["fill-10x10", {"width": true, "height": 1}]}),
    );
    assert_eq!(out["result"]["operations"], json!([["crop", [0, 0, 1, 1]]]));
    let out = line(
        "run",
        &json!({"args": ["fill-10x8", {"width": 10, "height": 10, "extra": 1}]}),
    );
    assert_eq!(
        out["error"]["message"],
        "StubImage.__init__() got an unexpected keyword argument 'extra'"
    );
    let out = line("run", &json!({"args": ["fill-10x8", {"height": 10}]}));
    assert_eq!(
        out["error"]["message"],
        "StubImage.__init__() missing 1 required positional argument: 'width'"
    );
    let out = line(
        "run",
        &json!({"args": ["fill-10x8", {"width": 10, "height": 10}], "kwargs": {"transform": "other"}}),
    );
    assert_eq!(
        out["result"]["operations"],
        json!([["crop", [0, 1, 10, 9]]])
    );
}

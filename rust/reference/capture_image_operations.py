"""Record what wagtail/images/image_operations.py returns and raises.

Run from the workspace root with Django installed:
    python rust/reference/capture_image_operations.py repo > rust/reference/image_operations.json

Inputs come from the existing tests (test_image_operations.py, test_transform.py),
read from the source with ast so the test module itself is never imported.
"""

import ast
import json
import sys
from pathlib import Path

repo = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(repo))

import django  # noqa: E402
from django.conf import settings  # noqa: E402

settings.configure(SECRET_KEY="reference-capture")
django.setup()

from wagtail.images import image_operations as ops  # noqa: E402
from wagtail.images.rect import Rect, Vector  # noqa: E402

TESTS = repo / "wagtail/images/tests/test_image_operations.py"
ALL_OPERATIONS = {
    "fill": ops.FillOperation,
    "min": ops.MinMaxOperation,
    "max": ops.MinMaxOperation,
    "width": ops.WidthHeightOperation,
    "height": ops.WidthHeightOperation,
    "scale": ops.ScaleOperation,
    "original": ops.DoNothingOperation,
    "format": ops.FormatOperation,
    "jpegquality": ops.JPEGQualityOperation,
    "avifquality": ops.AvifQualityOperation,
    "webpquality": ops.WebPQualityOperation,
    "bgcolor": ops.BackgroundColorOperation,
}


def value(v):
    """JSON form that keeps the Python type, so int 0 and float 0.0 stay distinct."""
    if isinstance(v, bool):
        return {"type": "bool", "value": v}
    if isinstance(v, int):
        return {"type": "int", "value": v}
    if isinstance(v, float):
        return {"type": "float", "value": v, "repr": repr(v)}
    if isinstance(v, str):
        return {"type": "str", "value": v}
    if isinstance(v, (tuple, list)):
        return {"type": type(v).__name__, "value": [value(x) for x in v]}
    if v is None:
        return {"type": "None"}
    return {"type": type(v).__name__, "repr": repr(v)}


def error(e):
    return {"type": type(e).__name__, "message": str(e)}


class RecordingTransform:
    """Same recorder as DummyImageTransform in test_image_operations.py."""

    def __init__(self, size):
        self._check_size(size)
        self.size = size
        self.operations = []

    def clone(self):
        clone = RecordingTransform(self.size)
        clone.operations = self.operations.copy()
        return clone

    def resize(self, size):
        self._check_size(size)
        clone = self.clone()
        clone.operations.append(("resize", size))
        clone.size = size
        return clone

    def crop(self, rect):
        self._check_size(tuple(rect.size))
        clone = self.clone()
        clone.operations.append(("crop", tuple(rect)))
        clone.size = tuple(rect.size)
        return clone

    @staticmethod
    def _check_size(size):
        if (
            not isinstance(size, tuple)
            or len(size) != 2
            or int(size[0]) != size[0]
            or int(size[1]) != size[1]
        ):
            raise TypeError("Image size must be a 2-tuple of integers")
        if size[0] < 1 or size[1] < 1:
            raise ValueError("Image width and height must both be 1 or greater")


class StubImage:
    """The fields of wagtail.images.models.Image that the operations read."""

    def __init__(self, width, height, focal_point_x=None, focal_point_y=None,
                 focal_point_width=None, focal_point_height=None):
        self.width = width
        self.height = height
        self.focal_point_x = focal_point_x
        self.focal_point_y = focal_point_y
        self.focal_point_width = focal_point_width
        self.focal_point_height = focal_point_height

    def get_focal_point(self):
        if (
            self.focal_point_x is not None
            and self.focal_point_y is not None
            and self.focal_point_width is not None
            and self.focal_point_height is not None
        ):
            return Rect.from_point(self.focal_point_x, self.focal_point_y,
                                   self.focal_point_width, self.focal_point_height)


def build(spec, cls=None):
    method, *args = spec.split("-")
    cls = cls or ALL_OPERATIONS[method]
    return cls(method, *args)


def construct_case(spec, cls, expected_attrs=None):
    case = {"spec": spec, "operation": cls.__name__}
    try:
        op = build(spec, cls)
    except Exception as e:  # noqa: BLE001
        case["error"] = error(e)
        return case
    attrs = {k: v for k, v in vars(op).items() if k != "args"}
    case["attrs"] = {k: value(v) for k, v in attrs.items()}
    if expected_attrs is not None:
        case["matches_test"] = all(getattr(op, k) == v for k, v in expected_attrs.items())
    return case


def run_case(spec, cls, image_kwargs, expected=None):
    case = {"spec": spec, "operation": cls.__name__, "image": image_kwargs}
    image = StubImage(**image_kwargs)
    try:
        result = build(spec, cls).run(RecordingTransform((image.width, image.height)), image)
        case["operations"] = [[name, list(args)] for name, args in result.operations]
        case["final_size"] = list(result.size)
        if expected is not None:
            case["matches_test"] = result.operations == expected
    except Exception as e:  # noqa: BLE001
        case["error"] = error(e)
    return case


def test_tables():
    """Read filter_spec_tests, filter_spec_error_tests and run_tests per test class."""
    tree = ast.parse(TESTS.read_text())
    tables = []
    for node in tree.body:
        if not isinstance(node, ast.ClassDef):
            continue
        fields = {}
        for stmt in node.body:
            if isinstance(stmt, ast.Assign) and isinstance(stmt.targets[0], ast.Name):
                fields[stmt.targets[0].id] = stmt.value
        op_node = fields.get("operation_class")
        if not isinstance(op_node, ast.Attribute):
            continue
        cls = getattr(ops, op_node.attr)
        # run_tests contains int(1000 * 0.830322), so evaluate with only int available
        data = {
            k: eval(compile(ast.Expression(fields[k]), str(TESTS), "eval"),
                    {"__builtins__": {}, "int": int})
            for k in ("filter_spec_tests", "filter_spec_error_tests", "run_tests", "norun_tests")
            if k in fields
        }
        tables.append((node.name, cls, data))
    return tables


def transform_cases():
    out = []

    def vec(v):
        return [value(v.x), value(v.y)]

    def chain(name, size, steps, vector):
        t = ops.ImageTransform(size)
        for kind, arg in steps:
            t = t.resize(arg) if kind == "resize" else t.crop(Rect(*arg))
        fwd = t.transform_vector(Vector(*vector))
        back = t.untransform_vector(fwd)
        out.append({
            "name": name, "size": list(size), "steps": [[k, list(a)] for k, a in steps],
            "vector": list(vector), "transformed": vec(fwd), "untransformed": vec(back),
            "final_size": [value(x) for x in t.size], "scale": [value(x) for x in t.scale],
            "offset": [value(x) for x in t.offset], "rect": [value(x) for x in t.get_rect()],
        })

    chain("test_resize", (640, 480), [("resize", (320, 240))], (100, 200))
    chain("test_crop", (640, 480), [("crop", (200, 100, 300, 200))], (250, 150))
    chain("test_resize_then_crop", (640, 480),
          [("resize", (320, 240)), ("crop", (200, 100, 300, 200))], (500, 300))
    chain("test_crop_then_resize", (640, 480),
          [("crop", (200, 100, 300, 200)), ("resize", (50, 50))], (250, 150))
    return out


def check_size_cases():
    out = []
    sizes = [(1.5, 1.5), (1.5, 1), (1, 1.5), (1, 1), (0, 1), (1, 0), [1, 1], (1, 1, 1)]
    for size in sizes:
        for allow in (True, False):
            case = {"size": value(size), "allow_floating_point": allow}
            try:
                ops.ImageTransform._check_size(size, allow_floating_point=allow)
                case["ok"] = True
            except Exception as e:  # noqa: BLE001
                case["error"] = error(e)
            out.append(case)
    return out


def filter_cases():
    """Filter operations: construct from the spec, then run against an env dict."""
    specs = [
        "original", "original-x",
        "jpegquality-40", "jpegquality-100", "jpegquality-101", "jpegquality-abc", "jpegquality",
        "avifquality-40", "avifquality-101", "avifquality-abc", "avifquality",
        "webpquality-40", "webpquality-101", "webpquality-abc", "webpquality",
        "format-avif", "format-avif-lossless", "format-jpeg", "format-png", "format-gif",
        "format-webp", "format-webp-lossless", "format-ico", "format-heic",
        "format-heic-lossless", "format-foo", "format",
        "bgcolor-fff", "bgcolor-000fff", "bgcolor-foo", "bgcolor-1234",
    ]
    out = []
    for spec in specs:
        method = spec.split("-")[0]
        case = construct_case(spec, ALL_OPERATIONS[method])
        if "error" not in case and method in ("jpegquality", "avifquality", "webpquality", "format"):
            env = {}
            build(spec).run(None, None, env)
            case["env"] = {k: value(v) for k, v in env.items()}
        out.append(case)
    return out


def main():
    result = {"source": "wagtail/images/image_operations.py", "construct": [], "run": []}
    for class_name, cls, data in test_tables():
        for spec, expected in data.get("filter_spec_tests", []):
            c = construct_case(spec, cls, expected)
            c["test_class"] = class_name
            result["construct"].append(c)
        for spec in data.get("filter_spec_error_tests", []):
            c = construct_case(spec, cls)
            c["test_class"] = class_name
            result["construct"].append(c)
        for spec, image_kwargs, expected in data.get("run_tests", []):
            c = run_case(spec, cls, image_kwargs, expected)
            c["test_class"] = class_name
            result["run"].append(c)
        for spec, image_kwargs in data.get("norun_tests", []):
            c = run_case(spec, cls, image_kwargs)
            c["test_class"] = class_name
            result["run"].append(c)
    result["filters"] = filter_cases()
    result["image_transform"] = transform_cases()
    result["check_size"] = check_size_cases()
    json.dump(result, sys.stdout, indent=2, sort_keys=False)
    sys.stdout.write("\n")


main()

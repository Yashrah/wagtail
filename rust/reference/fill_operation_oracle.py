"""Python side of the `fill_operation` JSON-lines entry point.

Runs the same inputs as `cargo run --bin fill_operation -- construct|run`
through wagtail's FillOperation and prints the same output format.

    python rust/reference/fill_operation_oracle.py repo construct < in.jsonl
"""

import json
import sys
from pathlib import Path

repo = Path(sys.argv[1]).resolve()
function = sys.argv[2]
sys.path.insert(0, str(repo))

import django  # noqa: E402
from django.conf import settings  # noqa: E402

settings.configure(SECRET_KEY="reference-oracle")
django.setup()

from wagtail.images.image_operations import FillOperation, ImageTransform  # noqa: E402
from wagtail.images.rect import Rect  # noqa: E402


def value(v):
    if isinstance(v, bool):
        return {"type": "bool", "value": v}
    if isinstance(v, int):
        return {"type": "int", "value": v}
    if isinstance(v, float):
        return {"type": "float", "value": v if v == v and abs(v) != float("inf") else None,
                "repr": repr(v)}
    if isinstance(v, str):
        return {"type": "str", "value": v}
    return {"type": type(v).__name__, "repr": repr(v)}


def plain_or_typed(v):
    return v if isinstance(v, int) and not isinstance(v, bool) else value(v)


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
    """The fields of wagtail.images.models.Image that FillOperation.run reads."""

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


def construct(args, kwargs):
    op = FillOperation(*args, **kwargs)
    return {
        "method": value(op.method),
        "width": value(op.width),
        "height": value(op.height),
        "crop_closeness": value(op.crop_closeness),
    }


def run(args, kwargs):
    spec, image_kwargs = args
    image = StubImage(**image_kwargs)
    op = FillOperation(*spec.split("-"))
    size = (image.width, image.height)
    if kwargs.get("transform", "recording") == "image":
        t = op.run(ImageTransform(size, kwargs.get("image_is_svg", False)), image)
        return {
            "size": [value(x) for x in t.size],
            "scale": [value(x) for x in t.scale],
            "offset": [value(x) for x in t.offset],
        }
    t = op.run(RecordingTransform(size), image)
    return {
        "operations": [[name, [plain_or_typed(x) for x in a]] for name, a in t.operations],
        "final_size": [plain_or_typed(x) for x in t.size],
    }


for line in sys.stdin:
    if not line.strip():
        continue
    data = json.loads(line)
    try:
        out = {"result": {"construct": construct, "run": run}[function](
            data.get("args", []), data.get("kwargs", {}))}
    except Exception as e:  # noqa: BLE001
        out = {"error": {"type": type(e).__name__, "message": str(e)}}
    sys.stdout.write(json.dumps(out) + "\n")

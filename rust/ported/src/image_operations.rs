//! Port of `FillOperation` from `wagtail/images/image_operations.py`, with
//! the parts of `Operation` and `ImageTransform` it relies on.

use std::cmp::Ordering;

use crate::py::{parse_int_literal, py_cmp, py_ge, py_gt, py_lt, py_max, py_min, Num, PyError};
use crate::rect::Rect;

/// `InvalidFilterSpecError(e)`: keeps the message of the wrapped error.
fn invalid_filter_spec(e: &PyError) -> PyError {
    PyError::new("InvalidFilterSpecError", e.message.clone())
}

/// What `FillOperation.run` needs from a transform. `ImageTransform` is the
/// real one; `RecordingTransform` mirrors the test double.
pub trait Transform: Sized {
    fn size(&self) -> (Num, Num);
    fn crop(&self, rect: &Rect) -> Result<Self, PyError>;
    fn resize(&self, size: (Num, Num)) -> Result<Self, PyError>;
}

/// The `wagtail.images.models.Image` fields that `FillOperation.run` reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Image {
    pub focal_point_x: Option<Num>,
    pub focal_point_y: Option<Num>,
    pub focal_point_width: Option<Num>,
    pub focal_point_height: Option<Num>,
}

impl Image {
    /// `AbstractImage.get_focal_point`.
    pub fn get_focal_point(&self) -> Result<Option<Rect>, PyError> {
        match (
            self.focal_point_x,
            self.focal_point_y,
            self.focal_point_width,
            self.focal_point_height,
        ) {
            (Some(x), Some(y), Some(w), Some(h)) => Rect::from_point(x, y, w, h).map(Some),
            _ => Ok(None),
        }
    }
}

/// `ImageTransform`, limited to what `FillOperation.run` calls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageTransform {
    pub image_is_svg: bool,
    pub size: (Num, Num),
    pub scale: (Num, Num),
    pub offset: (Num, Num),
}

impl ImageTransform {
    pub fn new(size: (Num, Num), image_is_svg: bool) -> Result<Self, PyError> {
        check_size_exact(size, image_is_svg)?;
        Ok(Self {
            image_is_svg,
            size,
            scale: (Num::Float(1.0), Num::Float(1.0)),
            offset: (Num::Float(0.0), Num::Float(0.0)),
        })
    }

    /// `ImageTransform._check_size`. The 2-tuple check has no Rust
    /// counterpart: the size type is always a pair.
    pub fn check_size(size: (Num, Num), allow_floating_point: bool) -> Result<(), PyError> {
        check_size_exact(size, allow_floating_point)
    }
}

/// `int(x) != x`, compared by value as Python does (`Num`'s derived
/// `PartialEq` would call `Int(1)` and `Float(1.0)` different).
fn int_differs(x: Num) -> Result<bool, PyError> {
    let truncated = x.int()?;
    Ok(py_cmp(truncated, x) != Some(Ordering::Equal))
}

impl Transform for ImageTransform {
    fn size(&self) -> (Num, Num) {
        self.size
    }

    fn resize(&self, size: (Num, Num)) -> Result<Self, PyError> {
        check_size_exact(size, self.image_is_svg)?;
        let mut clone = *self;
        clone.scale = (
            clone.scale.0.py_mul(size.0)?.truediv(self.size.0)?,
            clone.scale.1.py_mul(size.1)?.truediv(self.size.1)?,
        );
        clone.size = size;
        Ok(clone)
    }

    fn crop(&self, rect: &Rect) -> Result<Self, PyError> {
        let rect_size = rect.size()?;
        check_size_exact(rect_size, self.image_is_svg)?;
        let mut clone = *self;
        clone.offset = (
            clone.offset.0.py_sub(rect.left.truediv(self.scale.0)?)?,
            clone.offset.1.py_sub(rect.top.truediv(self.scale.1)?)?,
        );
        clone.size = rect_size;
        Ok(clone)
    }
}

/// `ImageTransform._check_size` with Python's int/float equality.
fn check_size_exact(size: (Num, Num), allow_floating_point: bool) -> Result<(), PyError> {
    if !allow_floating_point && (int_differs(size.0)? || int_differs(size.1)?) {
        return Err(PyError::type_error(
            "Image size must be a 2-tuple of integers",
        ));
    }
    if py_lt(size.0, Num::Int(1)) || py_lt(size.1, Num::Int(1)) {
        return Err(PyError::value_error(
            "Image width and height must both be 1 or greater",
        ));
    }
    Ok(())
}

/// One recorded call on a `RecordingTransform`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RecordedOperation {
    Crop([Num; 4]),
    Resize((Num, Num)),
}

/// Mirrors `DummyImageTransform` in `wagtail/images/tests/test_image_operations.py`:
/// records each crop and resize instead of transforming anything.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordingTransform {
    pub size: (Num, Num),
    pub operations: Vec<RecordedOperation>,
}

impl RecordingTransform {
    pub fn new(size: (Num, Num)) -> Result<Self, PyError> {
        Self::check_size(size)?;
        Ok(Self {
            size,
            operations: Vec::new(),
        })
    }

    fn check_size(size: (Num, Num)) -> Result<(), PyError> {
        check_size_exact(size, false)
    }
}

impl Transform for RecordingTransform {
    fn size(&self) -> (Num, Num) {
        self.size
    }

    fn resize(&self, size: (Num, Num)) -> Result<Self, PyError> {
        Self::check_size(size)?;
        let mut clone = self.clone();
        clone.operations.push(RecordedOperation::Resize(size));
        clone.size = size;
        Ok(clone)
    }

    fn crop(&self, rect: &Rect) -> Result<Self, PyError> {
        let rect_size = rect.size()?;
        Self::check_size(rect_size)?;
        let mut clone = self.clone();
        clone
            .operations
            .push(RecordedOperation::Crop(rect.as_tuple()));
        clone.size = rect_size;
        Ok(clone)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FillOperation {
    pub method: String,
    pub args: Vec<String>,
    pub width: i64,
    pub height: i64,
    /// A float after `construct`, or the int `1` when clamped.
    pub crop_closeness: Num,
}

impl FillOperation {
    pub const VARY_FIELDS: [&'static str; 4] = [
        "focal_point_width",
        "focal_point_height",
        "focal_point_x",
        "focal_point_y",
    ];

    /// `FillOperation(method, *args)`, including `Operation.__init__`'s
    /// argument check and its wrapping of `ValueError`.
    pub fn new(method: &str, args: &[String]) -> Result<Self, PyError> {
        let Some((size, extra)) = args.split_first() else {
            return Err(invalid_filter_spec(&PyError::type_error(
                "construct() missing 1 required positional argument: 'size'",
            )));
        };
        let (width, height, crop_closeness) = Self::construct(size, extra).map_err(|e| {
            if e.kind == "ValueError" {
                invalid_filter_spec(&e)
            } else {
                e
            }
        })?;
        Ok(Self {
            method: method.to_owned(),
            args: args.to_vec(),
            width,
            height,
            crop_closeness,
        })
    }

    fn construct(size: &str, extra: &[String]) -> Result<(i64, i64, Num), PyError> {
        let parts: Vec<&str> = size.split('x').collect();
        let (width_str, height_str) = match parts.as_slice() {
            [w, h] => (*w, *h),
            [_] => {
                return Err(PyError::value_error(
                    "not enough values to unpack (expected 2, got 1)",
                ))
            }
            _ => {
                return Err(PyError::value_error(format!(
                    "too many values to unpack (expected 2, got {})",
                    parts.len()
                )))
            }
        };
        // Python's ints are unbounded, so the i64 range check waits until
        // every error Python itself can raise here has had its chance.
        let width = parse_int_literal(width_str)?;
        let height = parse_int_literal(height_str)?;

        // Crop closeness, as a percentage
        let mut crop_closeness_percent = None;
        for extra_part in extra {
            match extra_part.strip_prefix('c') {
                Some(rest) => crop_closeness_percent = Some(parse_int_literal(rest)?),
                None => {
                    return Err(PyError::value_error(format!(
                        "Unrecognised filter spec part: {extra_part}"
                    )))
                }
            }
        }

        // Divide it by 100 (as it's a percentage)
        let mut crop_closeness = Num::Float(match crop_closeness_percent {
            Some(lit) => lit.div_100()?,
            None => 0.0,
        });

        // Clamp it
        if py_gt(crop_closeness, Num::Int(1)) {
            crop_closeness = Num::Int(1);
        }

        Ok((width.to_i64()?, height.to_i64()?, crop_closeness))
    }

    pub fn run<T: Transform>(&self, transform: T, image: &Image) -> Result<T, PyError> {
        let (image_width, image_height) = transform.size();
        let focal_point = image.get_focal_point()?;
        let self_width = Num::Int(self.width);
        let self_height = Num::Int(self.height);
        let one = Num::Int(1);
        let zero = Num::Int(0);

        // Get crop aspect ratio
        let crop_aspect_ratio = self_width.truediv(self_height)?;

        // Get crop max
        let crop_max_scale = py_min(image_width, image_height.py_mul(crop_aspect_ratio)?);
        let crop_max_width = crop_max_scale;
        let crop_max_height = crop_max_scale.truediv(crop_aspect_ratio)?;

        // Initialise crop width and height to max
        let mut crop_width = crop_max_width;
        let mut crop_height = crop_max_height;

        // Use crop closeness to zoom in
        if let Some(fp) = &focal_point {
            // Get crop min
            let crop_min_scale = py_max(fp.width()?, fp.height()?.py_mul(crop_aspect_ratio)?);
            let crop_min_width = crop_min_scale;
            let crop_min_height = crop_min_scale.truediv(crop_aspect_ratio)?;

            // Sometimes, the focal point may be bigger than the image...
            if !py_ge(crop_min_scale, crop_max_scale) {
                // Calculate max crop closeness to prevent upscaling
                let by_width = one.py_sub(
                    self_width
                        .py_sub(crop_min_width)?
                        .truediv(crop_max_width.py_sub(crop_min_width)?)?,
                )?;
                let by_height = one.py_sub(
                    self_height
                        .py_sub(crop_min_height)?
                        .truediv(crop_max_height.py_sub(crop_min_height)?)?,
                )?;
                let max_crop_closeness = py_max(by_width, by_height);

                // Apply max crop closeness
                let crop_closeness = py_min(self.crop_closeness, max_crop_closeness);

                if py_ge(one, crop_closeness) && py_ge(crop_closeness, zero) {
                    // Get crop width and height
                    crop_width = crop_max_width.py_add(
                        crop_min_width
                            .py_sub(crop_max_width)?
                            .py_mul(crop_closeness)?,
                    )?;
                    crop_height = crop_max_height.py_add(
                        crop_min_height
                            .py_sub(crop_max_height)?
                            .py_mul(crop_closeness)?,
                    )?;
                }
            }
        }

        // Find focal point UV
        let (fp_x, fp_y) = match &focal_point {
            Some(fp) => fp.centroid()?,
            // Fall back to positioning in the centre
            None => (
                image_width.truediv(Num::Int(2))?,
                image_height.truediv(Num::Int(2))?,
            ),
        };

        let fp_u = fp_x.truediv(image_width)?;
        let fp_v = fp_y.truediv(image_height)?;

        // Position crop box based on focal point UV
        let half = Num::Float(0.5);
        let crop_x = fp_x.py_sub(fp_u.py_sub(half)?.py_mul(crop_width)?)?;
        let crop_y = fp_y.py_sub(fp_v.py_sub(half)?.py_mul(crop_height)?)?;

        // Convert crop box into rect
        let mut rect = Rect::from_point(crop_x, crop_y, crop_width, crop_height)?;

        // Make sure the entire focal point is in the crop box
        if let Some(fp) = &focal_point {
            rect = rect.move_to_cover(fp)?;
        }

        // Don't allow the crop box to go over the image boundary
        rect = rect.move_to_clamp(&Rect::new(zero, zero, image_width, image_height))?;

        // Crop!
        let mut transform = transform.crop(&rect.round()?)?;

        // Get scale for resizing
        // The scale should be the same for both the horizontal and
        // vertical axes
        let (aftercrop_width, _aftercrop_height) = transform.size();
        let scale = self_width.truediv(aftercrop_width)?;

        // Only resize if the image is too big
        if py_lt(scale, Num::Float(1.0)) {
            // Resize!
            transform = transform.resize((self_width, self_height))?;
        }

        Ok(transform)
    }
}

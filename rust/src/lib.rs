//! Port of the crop geometry Wagtail runs for one "fill" rendition.
//!
//! Source: wagtail/images/rect.py and wagtail/images/image_operations.py at
//! commit 87cb0baa5a3305c18046a4c92c75f18f91b3f139. Each function keeps the
//! name and the order of floating point operations of the Python it ports,
//! so results are the same IEEE doubles. Python ints are held as f64; every
//! value in range is exactly representable.

#[derive(Debug, PartialEq)]
pub enum Error {
    /// Python raises ValueError or TypeError from ImageTransform._check_size.
    InvalidSize,
    /// Python raises ZeroDivisionError.
    ZeroDivision,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vector {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Rect {
    pub fn new(left: f64, top: f64, right: f64, bottom: f64) -> Rect {
        Rect { left, top, right, bottom }
    }

    /// Rect.from_point(cls, x, y, width, height)
    pub fn from_point(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect::new(x - width / 2.0, y - height / 2.0, x + width / 2.0, y + height / 2.0)
    }

    pub fn size(&self) -> Vector {
        Vector { x: self.right - self.left, y: self.bottom - self.top }
    }

    pub fn width(&self) -> f64 {
        self.size().x
    }

    pub fn height(&self) -> f64 {
        self.size().y
    }

    pub fn centroid(&self) -> Vector {
        Vector { x: (self.left + self.right) / 2.0, y: (self.top + self.bottom) / 2.0 }
    }

    /// Rect.round(self): left and top round down, right and bottom round up.
    pub fn round(&self) -> Rect {
        Rect::new(self.left.floor(), self.top.floor(), self.right.ceil(), self.bottom.ceil())
    }

    /// Rect.move_to_clamp(self, other)
    pub fn move_to_clamp(&self, other: &Rect) -> Rect {
        let mut clone = *self;
        if clone.left < other.left {
            clone.right -= clone.left - other.left;
            clone.left = other.left;
        }
        if clone.top < other.top {
            clone.bottom -= clone.top - other.top;
            clone.top = other.top;
        }
        if clone.right > other.right {
            clone.left -= clone.right - other.right;
            clone.right = other.right;
        }
        if clone.bottom > other.bottom {
            clone.top -= clone.bottom - other.bottom;
            clone.bottom = other.bottom;
        }
        clone
    }

    /// Rect.move_to_cover(self, other)
    pub fn move_to_cover(&self, other: &Rect) -> Rect {
        let mut clone = *self;
        if clone.left > other.left {
            clone.right -= clone.left - other.left;
            clone.left = other.left;
        }
        if clone.top > other.top {
            clone.bottom -= clone.top - other.top;
            clone.top = other.top;
        }
        if clone.right < other.right {
            clone.left += other.right - clone.right;
            clone.right = other.right;
        }
        if clone.bottom < other.bottom {
            clone.top += other.bottom - clone.bottom;
            clone.bottom = other.bottom;
        }
        clone
    }

    /// Rect.transform(self, transform)
    pub fn transform(&self, transform: &ImageTransform) -> Rect {
        let tl = transform.transform_vector(Vector { x: self.left, y: self.top });
        let tr = transform.transform_vector(Vector { x: self.right, y: self.top });
        let bl = transform.transform_vector(Vector { x: self.left, y: self.bottom });
        let br = transform.transform_vector(Vector { x: self.right, y: self.bottom });
        Rect::new(
            py_min(&[tl.x, tr.x, bl.x, br.x]),
            py_min(&[tl.y, tr.y, bl.y, br.y]),
            py_max(&[tl.x, tr.x, bl.x, br.x]),
            py_max(&[tl.y, tr.y, bl.y, br.y]),
        )
    }
}

/// Python's min(): the first of the smallest values.
fn py_min(values: &[f64]) -> f64 {
    let mut best = values[0];
    for &value in &values[1..] {
        if value < best {
            best = value;
        }
    }
    best
}

/// Python's max(): the first of the largest values.
fn py_max(values: &[f64]) -> f64 {
    let mut best = values[0];
    for &value in &values[1..] {
        if value > best {
            best = value;
        }
    }
    best
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageTransform {
    pub size: (f64, f64),
    pub scale: (f64, f64),
    pub offset: (f64, f64),
}

impl ImageTransform {
    /// ImageTransform.__init__(self, size, image_is_svg=False), with
    /// image_is_svg False: sizes must be whole numbers of 1 or more.
    pub fn new(size: (f64, f64)) -> Result<ImageTransform, Error> {
        check_size(size)?;
        Ok(ImageTransform { size, scale: (1.0, 1.0), offset: (0.0, 0.0) })
    }

    /// ImageTransform.resize(self, size)
    pub fn resize(&self, size: (f64, f64)) -> Result<ImageTransform, Error> {
        check_size(size)?;
        let mut clone = *self;
        clone.scale = (
            clone.scale.0 * size.0 / self.size.0,
            clone.scale.1 * size.1 / self.size.1,
        );
        clone.size = size;
        Ok(clone)
    }

    /// ImageTransform.crop(self, rect)
    pub fn crop(&self, rect: &Rect) -> Result<ImageTransform, Error> {
        let size = rect.size();
        check_size((size.x, size.y))?;
        let mut clone = *self;
        clone.offset = (
            clone.offset.0 - rect.left / self.scale.0,
            clone.offset.1 - rect.top / self.scale.1,
        );
        clone.size = (size.x, size.y);
        Ok(clone)
    }

    /// ImageTransform.transform_vector(self, vector)
    pub fn transform_vector(&self, vector: Vector) -> Vector {
        Vector {
            x: (vector.x + self.offset.0) * self.scale.0,
            y: (vector.y + self.offset.1) * self.scale.1,
        }
    }

    /// ImageTransform.get_rect(self)
    pub fn get_rect(&self) -> Rect {
        Rect::new(
            -self.offset.0,
            -self.offset.1,
            -self.offset.0 + self.size.0 / self.scale.0,
            -self.offset.1 + self.size.1 / self.scale.1,
        )
    }
}

/// ImageTransform._check_size(size, allow_floating_point=False)
fn check_size(size: (f64, f64)) -> Result<(), Error> {
    if !size.0.is_finite() || !size.1.is_finite() {
        return Err(Error::InvalidSize);
    }
    if size.0.trunc() != size.0 || size.1.trunc() != size.1 {
        return Err(Error::InvalidSize);
    }
    if size.0 < 1.0 || size.1 < 1.0 {
        return Err(Error::InvalidSize);
    }
    Ok(())
}

fn div(a: f64, b: f64) -> Result<f64, Error> {
    if b == 0.0 {
        Err(Error::ZeroDivision)
    } else {
        Ok(a / b)
    }
}

/// FillOperation after construct("WxH", "cN"): crop_closeness is N / 100
/// clamped to at most 1, or 0 when the spec has no "cN" part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FillOperation {
    pub width: f64,
    pub height: f64,
    pub crop_closeness: f64,
}

impl FillOperation {
    pub fn new(width: f64, height: f64, closeness_percent: Option<f64>) -> FillOperation {
        let mut crop_closeness = closeness_percent.unwrap_or(0.0) / 100.0;
        if crop_closeness > 1.0 {
            crop_closeness = 1.0;
        }
        FillOperation { width, height, crop_closeness }
    }

    /// FillOperation.run(self, transform, image). `focal_point` is what
    /// image.get_focal_point() returns.
    pub fn run(
        &self,
        transform: &ImageTransform,
        focal_point: Option<&Rect>,
    ) -> Result<ImageTransform, Error> {
        let (image_width, image_height) = transform.size;

        let crop_aspect_ratio = div(self.width, self.height)?;

        let scaled_height = image_height * crop_aspect_ratio;
        let crop_max_scale = if scaled_height < image_width { scaled_height } else { image_width };
        let crop_max_width = crop_max_scale;
        let crop_max_height = div(crop_max_scale, crop_aspect_ratio)?;

        let mut crop_width = crop_max_width;
        let mut crop_height = crop_max_height;

        if let Some(focal_point) = focal_point {
            let scaled_focal_height = focal_point.height() * crop_aspect_ratio;
            let crop_min_scale = if scaled_focal_height > focal_point.width() {
                scaled_focal_height
            } else {
                focal_point.width()
            };
            let crop_min_width = crop_min_scale;
            let crop_min_height = div(crop_min_scale, crop_aspect_ratio)?;

            if !(crop_min_scale >= crop_max_scale) {
                let by_width = 1.0
                    - div(self.width - crop_min_width, crop_max_width - crop_min_width)?;
                let by_height = 1.0
                    - div(self.height - crop_min_height, crop_max_height - crop_min_height)?;
                let max_crop_closeness = if by_height > by_width { by_height } else { by_width };
                let crop_closeness = if max_crop_closeness < self.crop_closeness {
                    max_crop_closeness
                } else {
                    self.crop_closeness
                };
                if 1.0 >= crop_closeness && crop_closeness >= 0.0 {
                    crop_width = crop_max_width + (crop_min_width - crop_max_width) * crop_closeness;
                    crop_height =
                        crop_max_height + (crop_min_height - crop_max_height) * crop_closeness;
                }
            }
        }

        let (fp_x, fp_y) = match focal_point {
            Some(focal_point) => {
                let centroid = focal_point.centroid();
                (centroid.x, centroid.y)
            }
            None => (image_width / 2.0, image_height / 2.0),
        };

        let fp_u = fp_x / image_width;
        let fp_v = fp_y / image_height;

        let crop_x = fp_x - (fp_u - 0.5) * crop_width;
        let crop_y = fp_y - (fp_v - 0.5) * crop_height;
        let mut rect = Rect::from_point(crop_x, crop_y, crop_width, crop_height);

        if let Some(focal_point) = focal_point {
            rect = rect.move_to_cover(focal_point);
        }

        rect = rect.move_to_clamp(&Rect::new(0.0, 0.0, image_width, image_height));
        let mut transform = transform.crop(&rect.round())?;

        let (aftercrop_width, _aftercrop_height) = transform.size;
        let scale = div(self.width, aftercrop_width)?;
        if scale < 1.0 {
            transform = transform.resize((self.width, self.height))?;
        }
        Ok(transform)
    }
}

/// One case: image size, optional focal point (x, y, width, height), target.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub id: u64,
    pub image: (f64, f64),
    pub focal: Option<(f64, f64, f64, f64)>,
    pub operation: FillOperation,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rendition {
    pub transform: ImageTransform,
    pub crop: Rect,
    pub focal: Option<Rect>,
}

/// The unit of work bench.py times: the crop geometry of one fill rendition.
pub fn fill_geometry(case: &Case) -> Result<Rendition, Error> {
    // AbstractImage.get_focal_point
    let focal_point = case.focal.map(|(x, y, w, h)| Rect::from_point(x, y, w, h));
    let transform = ImageTransform::new(case.image)?;
    let transform = case.operation.run(&transform, focal_point.as_ref())?;
    let crop = transform.get_rect().round();
    let focal = focal_point.map(|rect| rect.transform(&transform));
    Ok(Rendition { transform, crop, focal })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(
        image: (f64, f64),
        focal: Option<(f64, f64, f64, f64)>,
        target: (f64, f64),
        closeness: Option<f64>,
    ) -> Rendition {
        fill_geometry(&Case {
            id: 0,
            image,
            focal,
            operation: FillOperation::new(target.0, target.1, closeness),
        })
        .unwrap()
    }

    // Cases from TestFillOperation.run_tests in Wagtail's test_image_operations.py.
    #[test]
    fn fill_800x600_crops_then_resizes() {
        let r = run((1000.0, 1000.0), None, (800.0, 600.0), None);
        assert_eq!(r.crop, Rect::new(0.0, 125.0, 1000.0, 875.0));
        assert_eq!(r.transform.size, (800.0, 600.0));
    }

    #[test]
    fn fill_200x200_on_a_portrait_image() {
        let r = run((539.0, 720.0), None, (200.0, 200.0), None);
        assert_eq!(r.crop, Rect::new(0.0, 90.0, 539.0, 630.0));
        assert_eq!(r.transform.size, (200.0, 200.0));
    }

    #[test]
    fn fill_80x60_c100_crops_close_to_the_focal_point() {
        let focal = Some((1000.0, 500.0, 0.0, 0.0));
        let r = run((1000.0, 1000.0), focal, (80.0, 60.0), Some(100.0));
        assert_eq!(r.crop, Rect::new(920.0, 470.0, 1000.0, 530.0));
        assert_eq!(r.transform.size, (80.0, 60.0));
    }

    #[test]
    fn fill_50x50_c100_keeps_the_whole_focal_area() {
        let focal = Some((1000.0, 500.0, 100.0, 20.0));
        let r = run((2000.0, 1000.0), focal, (50.0, 50.0), Some(100.0));
        assert_eq!(r.crop, Rect::new(950.0, 450.0, 1050.0, 550.0));
        assert_eq!(r.transform.size, (50.0, 50.0));
    }

    #[test]
    fn fill_larger_than_the_image_does_not_upscale() {
        let r = run((100.0, 100.0), None, (1000.0, 800.0), None);
        assert_eq!(r.crop, Rect::new(0.0, 10.0, 100.0, 90.0));
        assert_eq!(r.transform.size, (100.0, 80.0));
    }

    #[test]
    fn single_pixel_image() {
        let r = run((1.0, 1.0), None, (100.0, 150.0), None);
        assert_eq!(r.crop, Rect::new(0.0, 0.0, 1.0, 1.0));
    }

    #[test]
    fn zero_size_is_rejected() {
        assert_eq!(ImageTransform::new((0.0, 10.0)), Err(Error::InvalidSize));
    }
}

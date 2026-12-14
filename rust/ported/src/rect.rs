//! Port of the parts of `wagtail/images/rect.py` that `FillOperation` uses.

use crate::py::{py_gt, py_lt, Num, PyError};

/// `Rect(left, top, right, bottom)`. Coordinates keep their Python type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub left: Num,
    pub top: Num,
    pub right: Num,
    pub bottom: Num,
}

const TWO: Num = Num::Int(2);

impl Rect {
    pub fn new(left: Num, top: Num, right: Num, bottom: Num) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// `Rect.size` (getter): `(right - left, bottom - top)`.
    pub fn size(&self) -> Result<(Num, Num), PyError> {
        Ok((self.right.py_sub(self.left)?, self.bottom.py_sub(self.top)?))
    }

    pub fn width(&self) -> Result<Num, PyError> {
        Ok(self.size()?.0)
    }

    pub fn height(&self) -> Result<Num, PyError> {
        Ok(self.size()?.1)
    }

    /// `Rect.centroid` (getter).
    pub fn centroid(&self) -> Result<(Num, Num), PyError> {
        Ok((
            self.left.py_add(self.right)?.truediv(TWO)?,
            self.top.py_add(self.bottom)?.truediv(TWO)?,
        ))
    }

    /// `tuple(rect)`.
    pub fn as_tuple(&self) -> [Num; 4] {
        [self.left, self.top, self.right, self.bottom]
    }

    /// Rounds left and top down and right and bottom up, to ints.
    pub fn round(&self) -> Result<Rect, PyError> {
        Ok(Rect {
            left: self.left.floor_int()?,
            top: self.top.floor_int()?,
            right: self.right.ceil_int()?,
            bottom: self.bottom.ceil_int()?,
        })
    }

    /// Moves this rect so it is completely covered by `other`.
    pub fn move_to_clamp(&self, other: &Rect) -> Result<Rect, PyError> {
        let mut clone = *self;

        if py_lt(clone.left, other.left) {
            clone.right = clone.right.py_sub(clone.left.py_sub(other.left)?)?;
            clone.left = other.left;
        }

        if py_lt(clone.top, other.top) {
            clone.bottom = clone.bottom.py_sub(clone.top.py_sub(other.top)?)?;
            clone.top = other.top;
        }

        if py_gt(clone.right, other.right) {
            clone.left = clone.left.py_sub(clone.right.py_sub(other.right)?)?;
            clone.right = other.right;
        }

        if py_gt(clone.bottom, other.bottom) {
            clone.top = clone.top.py_sub(clone.bottom.py_sub(other.bottom)?)?;
            clone.bottom = other.bottom;
        }

        Ok(clone)
    }

    /// Moves this rect so it completely covers `other`.
    pub fn move_to_cover(&self, other: &Rect) -> Result<Rect, PyError> {
        let mut clone = *self;

        if py_gt(clone.left, other.left) {
            clone.right = clone.right.py_sub(clone.left.py_sub(other.left)?)?;
            clone.left = other.left;
        }

        if py_gt(clone.top, other.top) {
            clone.bottom = clone.bottom.py_sub(clone.top.py_sub(other.top)?)?;
            clone.top = other.top;
        }

        if py_lt(clone.right, other.right) {
            clone.left = clone.left.py_add(other.right.py_sub(clone.right)?)?;
            clone.right = other.right;
        }

        if py_lt(clone.bottom, other.bottom) {
            clone.top = clone.top.py_add(other.bottom.py_sub(clone.bottom)?)?;
            clone.bottom = other.bottom;
        }

        Ok(clone)
    }

    /// `Rect.from_point(x, y, width, height)`.
    pub fn from_point(x: Num, y: Num, width: Num, height: Num) -> Result<Rect, PyError> {
        let half_w = width.truediv(TWO)?;
        let half_h = height.truediv(TWO)?;
        Ok(Rect {
            left: x.py_sub(half_w)?,
            top: y.py_sub(half_h)?,
            right: x.py_add(half_w)?,
            bottom: y.py_add(half_h)?,
        })
    }
}

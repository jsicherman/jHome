use embedded_graphics::Drawable;
use embedded_graphics::pixelcolor::Rgb888;
use embedded_graphics::prelude::{Dimensions, DrawTarget, Point};
use esp_hal::time::Duration;

use crate::drawing::core::Origin;
use crate::drawing::core::drawable::SceneObject;

#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum FlushError {
    NotAttached,
    CurrentLimitExceeded,
    RenderFailed,
}

pub trait LightCanvas: Dimensions + DrawTarget<Color = Rgb888> {
    type Hardware;
    const N: usize;
    const WIDTH: u32;
    const HEIGHT: u32;
    const ORIGIN: Origin;

    /// Creates a new [Canvas] with all LEDs turned off. The manager does
    /// not start controlling the hardware until an adapter is provided by
    /// calling [Canvas::attach].
    fn new() -> Self;
    /// Flush the current canvas data to the hardware with the specified brightness.
    fn flush(&mut self, brightness: u8) -> Result<(), FlushError>;
    /// Check if the hardware is attached to the canvas.
    fn is_attached(&self) -> bool;
    /// Attach the hardware to the canvas.
    fn attach(&mut self, to: Self::Hardware);
    /// Detach the hardware from the canvas.
    fn detach(&mut self, channel_idx: usize);

    /// Estimates the current draw in mA at the given brightness level.
    fn estimate_current(&self, brightness: u8) -> u32;

    /// Sets the color of the LED at the specified index.
    fn set_index(&mut self, index: usize, color: Rgb888);

    /// Sets the color of the LED at the specified (x, y) position.
    fn set_position(&mut self, x: i32, y: i32, color: Rgb888) {
        let index = self.position_to_index(x, y);
        self.set_index(index, color);
    }

    /// Converts an (x, y) position to a linear LED index, taking into account
    /// the canvas origin.
    fn position_to_index(&self, x: i32, y: i32) -> usize {
        let wx = x.rem_euclid(Self::WIDTH as i32) as u32;
        let wy = y.rem_euclid(Self::HEIGHT as i32) as u32;

        let (final_x, final_y) = Self::ORIGIN.transform(wx, wy, Self::WIDTH, Self::HEIGHT);

        (final_y * Self::WIDTH + final_x) as usize
    }
}

pub struct StatefulCanvas<
    const WIDTH: u32,
    const HEIGHT: u32,
    const STACK_SIZE: usize,
    T: LightCanvas,
> {
    inner: T,
    stack: [Option<SceneObject>; STACK_SIZE],
    reserved: [bool; STACK_SIZE],
}

impl<const WIDTH: u32, const HEIGHT: u32, const STACK_SIZE: usize, T: LightCanvas> Default
    for StatefulCanvas<WIDTH, HEIGHT, STACK_SIZE, T>
{
    fn default() -> Self {
        Self::new()
    }
}

impl<const WIDTH: u32, const HEIGHT: u32, const STACK_SIZE: usize, T: LightCanvas>
    StatefulCanvas<WIDTH, HEIGHT, STACK_SIZE, T>
{
    /// Create a new stateful canvas with the specified inner canvas type.
    pub fn new() -> Self {
        Self {
            inner: T::new(),
            stack: core::array::from_fn(|_| None),
            reserved: [false; STACK_SIZE],
        }
    }

    /// Reserve a slot in the object stack. Reserved slots will not be
    /// used by `draw_tracked` and can only be used via `draw_reserved`.
    pub fn reserve(&mut self, index: usize) {
        if index < STACK_SIZE {
            self.reserved[index] = true;
        }
    }

    /// Get a reference to the inner canvas.
    pub fn inner(&self) -> &T {
        &self.inner
    }

    /// Get a mutable reference to the inner canvas.
    pub fn inner_mut(&mut self) -> &mut T {
        &mut self.inner
    }

    /// Get a reference to a tracked object by its index.
    pub fn object(&self, obj: usize) -> Option<&SceneObject> {
        if obj < STACK_SIZE {
            self.stack[obj].as_ref()
        } else {
            None
        }
    }

    /// Get a mutable reference to a tracked object by its index.
    pub fn object_mut(&mut self, obj: usize) -> Option<&mut SceneObject> {
        if obj < STACK_SIZE {
            self.stack[obj].as_mut()
        } else {
            None
        }
    }

    fn _hit(&self, point: Point) -> Option<usize> {
        for i in (0..STACK_SIZE).rev() {
            if let Some(obj) = &self.stack[i]
                && obj.bounding_box().contains(point)
            {
                return Some(i);
            }
        }
        None
    }

    /// Check if any tracked object is hit at the given point.
    pub fn hit(&mut self, point: Point) -> Option<(&mut SceneObject, usize)> {
        if let Some(hit) = self._hit(point) {
            Some((self.stack[hit].as_mut().unwrap(), hit))
        } else {
            None
        }
    }

    /// Draws the given object and tracks it, returning its index in the stack. In future
    /// calls, you can manipulate this object using the returned index. It will also be
    /// restored after the canvas is cleared.
    pub fn draw_tracked<O: Into<SceneObject>>(
        &mut self,
        obj: O,
    ) -> Option<(&mut SceneObject, usize)> {
        for (index, slot) in self.stack.iter_mut().enumerate() {
            if slot.is_none() && !self.reserved[index] {
                *slot = Some(obj.into());
                return Some((slot.as_mut().unwrap(), index));
            }
        }

        None
    }

    /// Draws the given object into a reserved slot at the specified index.
    /// Returns a mutable reference to the drawn object and its index.
    pub fn draw_reserved<O: Into<SceneObject>>(
        &mut self,
        obj: O,
        index: usize,
    ) -> Option<(&mut SceneObject, usize)> {
        let slot = &mut self.stack[index];

        *slot = Some(obj.into());
        Some((slot.as_mut().unwrap(), index))
    }

    /// Draw an object, but do not track it. The object will be drawn this one time only,
    /// and will not be restored after the canvas is cleared.
    pub fn draw<O: Into<SceneObject>>(&mut self, obj: O) -> Result<(), <T as DrawTarget>::Error> {
        obj.into().draw(self.inner_mut())
    }

    /// Remove an object from tracking. The object will no longer be restored after the
    /// canvas is cleared.
    pub fn untrack(&mut self, obj: usize) {
        if obj < STACK_SIZE {
            self.stack[obj] = None;
            self.reserved[obj] = false;
        }
    }

    /// Update all animated objects by the given delta time.
    pub fn update(&mut self, dt: Duration) {
        for obj in self.stack.iter_mut() {
            if let Some(SceneObject::AnimatedObject(object)) = obj {
                object.tick::<WIDTH, HEIGHT>(dt);

                if object.finish() {
                    *obj = None;
                }
            }
        }
    }

    /// Render the current scene to the LED matrix with the specified brightness.
    /// Returns `true` if the render was successful, or `false` if the estimated
    /// current draw exceeds safe limits.
    pub fn render(&mut self, brightness: u8) -> Result<(), FlushError> {
        if self.inner.clear(Rgb888::default()).is_err() {
            return Err(FlushError::NotAttached);
        }

        for obj in self.stack.iter().flatten() {
            let _ = obj.draw(&mut self.inner);
        }
        self.inner.flush(brightness)
    }

    /// Move a tracked object by the specified delta in x and y directions.
    pub fn move_object_by(&mut self, obj: usize, dx: i32, dy: i32) {
        if let Some(scene_object) = &mut self.stack[obj] {
            scene_object.move_by::<WIDTH, HEIGHT>(dx, dy);
        }
    }

    /// Move a tracked object to the specified position.
    pub fn move_object_to(&mut self, obj: usize, new_position: Point) {
        if let Some(scene_object) = &mut self.stack[obj] {
            scene_object.set_position::<WIDTH, HEIGHT>(new_position);
        }
    }

    /// Move all tracked objects by the specified delta in x and y directions.
    pub fn move_all_by(&mut self, dx: i32, dy: i32) {
        for scene_object in self.stack.iter_mut().flatten() {
            scene_object.move_by::<WIDTH, HEIGHT>(dx, dy);
        }
    }
}

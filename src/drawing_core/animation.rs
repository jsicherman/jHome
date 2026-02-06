use embedded_graphics::{
    pixelcolor::Rgb888,
    prelude::{Point, RgbColor as _},
};
use esp_hal::time::{Duration, Instant};

use crate::drawing_core::drawable::SceneObject;

/// An animated scene object that can perform various animations over time.
#[derive(Clone)]
pub struct AnimatedSceneObject {
    pub(crate) animation: Animation,
    pub(crate) duration: Duration,
    pub(crate) start_time: Instant,
    pub(crate) on_complete: alloc::sync::Arc<dyn Fn() -> bool + Send + Sync>,
    pub(crate) object: SceneObject,
}

/// An animation that can be applied to a scene object.
#[derive(Clone)]
pub enum Animation {
    Blink {
        on_duration: Duration,
        off_duration: Duration,
    },
    Tween {
        from_x: i32,
        to_x: i32,
        from_y: i32,
        to_y: i32,
    },
    Interpolate {
        from: Rgb888,
        to: Rgb888,
    },
    Delay,
    Tick {
        #[allow(clippy::type_complexity)]
        update: alloc::sync::Arc<dyn Fn(&mut SceneObject, Duration) + Send + Sync>,
    },
}

impl Animation {
    /// Move between two positions over time.
    pub fn tween(current_position: Point, future_position: Point) -> Self {
        Self::Tween {
            from_x: current_position.x,
            to_x: future_position.x,
            from_y: current_position.y,
            to_y: future_position.y,
        }
    }

    /// Linear color interpolation between two colors over time.
    pub fn interpolate(from: Rgb888, to: Rgb888) -> Self {
        Self::Interpolate { from, to }
    }

    /// Blink the object on and off.
    pub fn blink(on_duration: Duration, off_duration: Duration) -> Self {
        Self::Blink {
            on_duration,
            off_duration,
        }
    }
}

impl AnimatedSceneObject {
    /// Create a new animated scene object with the specified animation
    /// and duration. Upon completion, the provided callback will be executed.
    /// The callback should return `true` if the object should be removed
    /// from the scene, or `false` if it should be kept.
    pub fn new<F: Fn() -> bool + Send + Sync + 'static>(
        object: SceneObject,
        animation: Animation,
        duration: Duration,
        on_complete: F,
    ) -> Self {
        Self {
            animation,
            duration,
            start_time: Instant::now(),
            object,
            on_complete: alloc::sync::Arc::new(on_complete),
        }
    }

    /// Check if this animation is completed, and if so, run the completion callback. This
    /// animation is only complete if all nested animations are also complete.
    pub fn finish(&self) -> bool {
        if self.is_completed() {
            match &self.object {
                SceneObject::Text(_)
                | SceneObject::Rectangle(_)
                | SceneObject::Circle(_)
                | SceneObject::Sprite(_) => {}
                SceneObject::CompoundObject(object) => {
                    if let SceneObject::AnimatedObject(inner) = &object.front {
                        inner.finish();
                    }

                    if let Some(back) = &object.back
                        && let SceneObject::AnimatedObject(inner) = back.as_ref()
                    {
                        inner.finish();
                    }
                }
                SceneObject::AnimatedObject(object) => {
                    object.finish();
                }
            }

            (self.on_complete)()
        } else {
            false
        }
    }

    /// Check if the animation and all nested animations are completed.
    pub fn is_completed(&self) -> bool {
        let outer_done = self.start_time.elapsed() >= self.duration;

        let inner_done = match &self.object {
            SceneObject::AnimatedObject(inner) => inner.is_completed(),
            SceneObject::CompoundObject(compound) => {
                let front_done = match &compound.front {
                    SceneObject::AnimatedObject(inner) => inner.is_completed(),
                    _ => true,
                };

                let back_done = match &compound.back {
                    Some(back) => match back.as_ref() {
                        SceneObject::AnimatedObject(inner) => inner.is_completed(),
                        _ => true,
                    },
                    None => true,
                };

                front_done && back_done
            }
            _ => true,
        };

        outer_done && inner_done
    }

    /// Update the animation state. This actually computes the time elapsed
    /// since the start of the animation and calculates the new state accordingly.
    /// However, the provided time delta is also passed through, which is the time
    /// since the last canvas render tick.
    pub fn tick<const WIDTH: u32, const HEIGHT: u32>(&mut self, delta: Duration) {
        let elapsed = self.start_time.elapsed();

        // tick inner objects if needed
        match &mut self.object {
            SceneObject::Text(_)
            | SceneObject::Rectangle(_)
            | SceneObject::Circle(_)
            | SceneObject::Sprite(_) => {}
            SceneObject::CompoundObject(object) => {
                if let SceneObject::AnimatedObject(inner) = &mut object.front {
                    inner.tick::<WIDTH, HEIGHT>(delta);
                }

                if let Some(back) = &mut object.back
                    && let SceneObject::AnimatedObject(inner) = back.as_mut()
                {
                    inner.tick::<WIDTH, HEIGHT>(delta);
                }
            }
            SceneObject::AnimatedObject(object) => {
                object.tick::<WIDTH, HEIGHT>(delta);
            }
        }

        // FIXME: remove this animation layer?
        if elapsed >= self.duration {
            return;
        }

        match &self.animation {
            Animation::Delay => {}
            Animation::Tick { update } => {
                update(&mut self.object, delta);
            }
            Animation::Blink {
                on_duration,
                off_duration,
            } => {
                let cycle_duration = *on_duration + *off_duration;
                let cycle_position = elapsed.as_micros() % cycle_duration.as_micros();
                if cycle_position < on_duration.as_micros() {
                    self.object.set_visible(true);
                } else {
                    self.object.set_visible(false);
                }
            }
            Animation::Tween {
                from_x,
                to_x,
                from_y,
                to_y,
            } => {
                let progress = elapsed.as_micros() as f32 / self.duration.as_micros() as f32;

                let new_x = (*from_x as f32 + (to_x - from_x) as f32 * progress) as i32;
                let new_y = (*from_y as f32 + (to_y - from_y) as f32 * progress) as i32;

                self.object
                    .set_position::<WIDTH, HEIGHT>(Point::new(new_x, new_y));
            }
            Animation::Interpolate { from, to } => {
                let progress = elapsed.as_micros() as f32 / self.duration.as_micros() as f32;

                let r =
                    (from.r() as f32 + (to.r().saturating_sub(from.r())) as f32 * progress) as u8;
                let g =
                    (from.g() as f32 + (to.g().saturating_sub(from.g())) as f32 * progress) as u8;
                let b =
                    (from.b() as f32 + (to.b().saturating_sub(from.b())) as f32 * progress) as u8;

                let color = Rgb888::new(r, g, b);

                self.object.set_color(color);
            }
        }
    }
}

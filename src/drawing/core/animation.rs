use embedded_graphics::{
    pixelcolor::Rgb888,
    prelude::{Point, RgbColor as _},
};
use esp_hal::time::{Duration, Instant};

use crate::drawing::core::drawable::SceneObject;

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
        from: Point,
        to: Point,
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

pub struct AnimationBuilder {
    animation: Animation,
    duration: Duration,
}

impl AnimationBuilder {
    pub fn tween(from: Point, to: Point) -> Self {
        Self {
            animation: Animation::tween(from, to),
            duration: Duration::from_secs(1),
        }
    }

    pub fn blink(on_duration: Duration, off_duration: Duration) -> Self {
        Self {
            animation: Animation::blink(on_duration, off_duration),
            duration: Duration::from_secs(60),
        }
    }

    pub fn fade(from: Rgb888, to: Rgb888) -> Self {
        Self {
            animation: Animation::interpolate(from, to),
            duration: Duration::from_secs(1),
        }
    }

    pub fn duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }

    pub fn build<F: Fn() -> bool + Send + Sync + 'static>(
        self,
        object: SceneObject,
        on_complete: F,
    ) -> AnimatedSceneObject {
        AnimatedSceneObject::new(object, self.animation, self.duration, on_complete)
    }
}

impl Animation {
    /// Move between two positions over time.
    pub fn tween(current_position: Point, future_position: Point) -> Self {
        Self::Tween {
            from: current_position,
            to: future_position,
        }
    }

    /// Linear color interpolation between two colors over time.
    pub fn interpolate(from: Rgb888, to: Rgb888) -> Self {
        Self::Interpolate { from, to }
    }

    pub fn fade_in(to_color: Rgb888) -> Self {
        Self::Interpolate {
            from: Rgb888::BLACK,
            to: to_color,
        }
    }

    pub fn fade_out(from_color: Rgb888) -> Self {
        Self::Interpolate {
            from: from_color,
            to: Rgb888::BLACK,
        }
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
        if !self.is_completed() {
            return false;
        }

        self.finish_nested();
        (self.on_complete)()
    }

    fn finish_nested(&self) {
        match &self.object {
            SceneObject::AnimatedObject(inner) => {
                inner.finish();
            }
            SceneObject::CompoundObject(compound) => {
                if let SceneObject::AnimatedObject(inner) = &compound.front {
                    inner.finish();
                }

                if let Some(back) = &compound.back
                    && let SceneObject::AnimatedObject(inner) = back.as_ref()
                {
                    inner.finish();
                }
            }
            _ => {}
        }
    }

    /// Check if the animation and all nested animations are completed.
    pub fn is_completed(&self) -> bool {
        let outer_done = self.start_time.elapsed() >= self.duration;
        let inner_done = self.are_nested_completed();

        outer_done && inner_done
    }

    fn are_nested_completed(&self) -> bool {
        match &self.object {
            SceneObject::AnimatedObject(inner) => inner.is_completed(),
            SceneObject::CompoundObject(compound) => {
                let front_done = matches!(&compound.front,
                    SceneObject::AnimatedObject(inner) if !inner.is_completed()
                );

                let back_done = compound
                    .back
                    .as_ref()
                    .map(|back| {
                        matches!(back.as_ref(),
                            SceneObject::AnimatedObject(inner) if !inner.is_completed()
                        )
                    })
                    .unwrap_or(true);

                !front_done && back_done
            }
            _ => true,
        }
    }

    /// Update the animation state. This actually computes the time elapsed
    /// since the start of the animation and calculates the new state accordingly.
    /// However, the provided time delta is also passed through, which is the time
    /// since the last canvas render tick.
    pub fn tick<const WIDTH: u32, const HEIGHT: u32>(&mut self, delta: Duration) {
        let elapsed = self.start_time.elapsed();

        self.tick_nested::<WIDTH, HEIGHT>(delta);

        if elapsed >= self.duration {
            return;
        }

        self.update_animation::<WIDTH, HEIGHT>(elapsed);
    }

    /// Tick nested animated objects
    fn tick_nested<const WIDTH: u32, const HEIGHT: u32>(&mut self, delta: Duration) {
        match &mut self.object {
            SceneObject::AnimatedObject(inner) => {
                inner.tick::<WIDTH, HEIGHT>(delta);
            }
            SceneObject::CompoundObject(compound) => {
                if let SceneObject::AnimatedObject(inner) = &mut compound.front {
                    inner.tick::<WIDTH, HEIGHT>(delta);
                }

                if let Some(back) = &mut compound.back
                    && let SceneObject::AnimatedObject(inner) = back.as_mut()
                {
                    inner.tick::<WIDTH, HEIGHT>(delta);
                }
            }
            _ => {}
        }
    }

    fn update_animation<const WIDTH: u32, const HEIGHT: u32>(&mut self, elapsed: Duration) {
        match &self.animation {
            Animation::Delay => { /* no-op */ }

            Animation::Tick { update } => {
                update(&mut self.object, elapsed);
            }

            Animation::Blink {
                on_duration,
                off_duration,
            } => {
                let visible = self.calculate_blink_state(*on_duration, *off_duration, elapsed);
                self.object.set_visible(visible);
            }

            Animation::Tween { from, to } => {
                let progress = self.calculate_progress(elapsed);
                let position = self.interpolate_point(*from, *to, progress);
                self.object.set_position::<WIDTH, HEIGHT>(position);
            }

            Animation::Interpolate { from, to } => {
                let progress = self.calculate_progress(elapsed);
                let color = self.interpolate_color(*from, *to, progress);
                self.object.set_color(color);
            }
        }
    }

    fn calculate_progress(&self, elapsed: Duration) -> f32 {
        (elapsed.as_micros() as f32 / self.duration.as_micros() as f32).min(1.0)
    }

    fn calculate_blink_state(
        &self,
        on_duration: Duration,
        off_duration: Duration,
        elapsed: Duration,
    ) -> bool {
        let cycle_duration = on_duration + off_duration;
        let cycle_position = elapsed.as_micros() % cycle_duration.as_micros();
        cycle_position < on_duration.as_micros()
    }

    fn interpolate_point(&self, from: Point, to: Point, progress: f32) -> Point {
        let x = from.x + ((to.x - from.x) as f32 * progress) as i32;
        let y = from.y + ((to.y - from.y) as f32 * progress) as i32;
        Point::new(x, y)
    }

    fn interpolate_color(&self, from: Rgb888, to: Rgb888, progress: f32) -> Rgb888 {
        let r = self.lerp(from.r(), to.r(), progress);
        let g = self.lerp(from.g(), to.g(), progress);
        let b = self.lerp(from.b(), to.b(), progress);
        Rgb888::new(r, g, b)
    }

    fn lerp(&self, from: u8, to: u8, progress: f32) -> u8 {
        let from_f = from as f32;
        let to_f = to as f32;
        (from_f + (to_f - from_f) * progress) as u8
    }
}

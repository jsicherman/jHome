use esp_hal::time::Instant;

use crate::events::touch::{Direction, TouchAction, TouchEvent, TouchPoint};

#[derive(Debug, Clone, Copy)]
pub enum Gesture {
    Tap(TouchPoint),
    LongPress(TouchPoint),
    Swipe(Direction),
}

pub struct GestureHandler<
    const MIN_SWIPE_DISTANCE: i32 = 50,
    const LONG_PRESS_TIMEOUT_MS: u64 = 800,
> {
    start_point: Option<(TouchPoint, Instant)>,
}

impl<const MIN_SWIPE_DISTANCE: i32, const LONG_PRESS_TIMEOUT_MS: u64> Default
    for GestureHandler<MIN_SWIPE_DISTANCE, LONG_PRESS_TIMEOUT_MS>
{
    fn default() -> Self {
        Self::new()
    }
}

impl<const MIN_SWIPE_DISTANCE: i32, const LONG_PRESS_TIMEOUT_MS: u64>
    GestureHandler<MIN_SWIPE_DISTANCE, LONG_PRESS_TIMEOUT_MS>
{
    pub fn new() -> Self {
        Self { start_point: None }
    }

    /// Process a touch event and return a gesture if one is detected.
    pub fn process(&mut self, event: TouchEvent) -> Option<Gesture> {
        match event.action() {
            TouchAction::Down => {
                self.start_point = Some((event.point(), Instant::now()));
                None
            }
            TouchAction::Up => {
                if let Some((start_pt, start_time)) = self.start_point.take() {
                    let duration = start_time.elapsed().as_millis();
                    let dx = event.point().x() as i32 - start_pt.x() as i32;
                    let dy = event.point().y() as i32 - start_pt.y() as i32;

                    if dx.abs() > MIN_SWIPE_DISTANCE || dy.abs() > MIN_SWIPE_DISTANCE {
                        if dx.abs() > dy.abs() {
                            return Some(if dx > 0 {
                                Gesture::Swipe(Direction::Right)
                            } else {
                                Gesture::Swipe(Direction::Left)
                            });
                        } else {
                            return Some(if dy > 0 {
                                Gesture::Swipe(Direction::Down)
                            } else {
                                Gesture::Swipe(Direction::Up)
                            });
                        }
                    }

                    if duration > LONG_PRESS_TIMEOUT_MS {
                        Some(Gesture::LongPress(event.point()))
                    } else {
                        Some(Gesture::Tap(event.point()))
                    }
                } else {
                    None
                }
            }
            TouchAction::Move => None,
        }
    }
}

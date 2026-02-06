use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Sender;
use embedded_graphics::prelude::Point;
use esp_hal::gpio::{Input, InputConfig, InputPin, Pull};
use esp_hal::peripherals;
use esp_hal::time::Instant;
use esp_hal::{
    Async,
    gpio::interconnect::PeripheralOutput,
    i2c::master::{Config, I2c},
};

#[derive(Debug, Clone, Copy)]
pub enum Gesture {
    Tap(TouchPoint),
    LongPress(TouchPoint),
    SwipeLeft,
    SwipeRight,
    SwipeUp,
    SwipeDown,
}

#[derive(Debug, Clone, Copy)]
pub struct TouchPoint {
    id: u8,
    x: u16,
    y: u16,
}

impl TouchPoint {
    pub const fn id(&self) -> u8 {
        self.id
    }
    pub const fn x(&self) -> u16 {
        self.x
    }
    pub const fn y(&self) -> u16 {
        self.y
    }
    pub const fn position(&self) -> Point {
        Point::new(self.x as i32, self.y as i32)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TouchEvent {
    point: TouchPoint,
    action: TouchAction,
}

impl TouchEvent {
    pub const fn point(&self) -> TouchPoint {
        self.point
    }
    pub const fn action(&self) -> TouchAction {
        self.action
    }
    pub const fn position(&self) -> Point {
        self.point.position()
    }
}

#[derive(Debug, Clone, Copy)]
pub enum TouchAction {
    Down,
    Move,
    Up,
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
                                Gesture::SwipeRight
                            } else {
                                Gesture::SwipeLeft
                            });
                        } else {
                            return Some(if dy > 0 {
                                Gesture::SwipeDown
                            } else {
                                Gesture::SwipeUp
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

pub struct TouchHandler<'a, const MAX_TOUCH: usize = 5> {
    i2c: I2c<'a, Async>,
    interrupt: Input<'a>,
    last_finger_state: u8,
    sender: Option<Sender<'static, CriticalSectionRawMutex, TouchEvent, 10>>,
}

impl<'a, const MAX_TOUCH: usize> TouchHandler<'a, MAX_TOUCH> {
    pub fn new(
        i2c: peripherals::I2C0<'a>,
        sda: impl PeripheralOutput<'a>,
        scl: impl PeripheralOutput<'a>,
        interrupt: impl InputPin + 'a,
    ) -> Self {
        let i2c = I2c::new(i2c, Config::default())
            .unwrap()
            .with_sda(sda)
            .with_scl(scl)
            .into_async();

        let interrupt = Input::new(interrupt, InputConfig::default().with_pull(Pull::Up));

        Self {
            i2c,
            interrupt,
            last_finger_state: 0,
            sender: None,
        }
    }

    pub fn connect(&mut self, sender: Sender<'static, CriticalSectionRawMutex, TouchEvent, 10>) {
        self.sender = Some(sender);
    }

    pub async fn run(mut self) -> ! {
        loop {
            self.interrupt.wait_for_low().await;

            let mut data = [0u8; 31];
            match self.i2c.read_async(0x41, &mut data).await {
                Ok(_) => {
                    if data[0] == 0x10 {
                        self.parse_touches(&data);
                    }
                }
                Err(_) => {
                    // No touch occurring or wrong address
                }
            }
        }
    }

    fn parse_touches(&mut self, data: &[u8; 31]) {
        let mut current_frame_state = 0u8;

        for i in 0..MAX_TOUCH {
            let offset = 2 + (i * 6);
            let status = data[offset];
            let is_down = (status & 0x01) != 0;
            let finger_id = (status >> 1) & 0x0F;

            if is_down {
                current_frame_state |= 1 << finger_id;

                let x = ((data[offset + 1] as u16) << 8) | data[offset + 2] as u16;
                let y = ((data[offset + 3] as u16) << 8) | data[offset + 4] as u16;

                let was_down = (self.last_finger_state & (1 << finger_id)) != 0;
                let action = if was_down {
                    TouchAction::Move
                } else {
                    TouchAction::Down
                };

                if let Some(sender) = &self.sender {
                    let _ = sender.try_send(TouchEvent {
                        point: TouchPoint {
                            id: finger_id,
                            x,
                            y,
                        },
                        action,
                    });
                }
            }
        }

        for finger_id in 0..MAX_TOUCH as u8 {
            let was_down = (self.last_finger_state & (1 << finger_id)) != 0;
            let is_now_up = (current_frame_state & (1 << finger_id)) == 0;

            if was_down
                && is_now_up
                && let Some(sender) = &self.sender
            {
                let _ = sender.try_send(TouchEvent {
                    point: TouchPoint {
                        id: finger_id,
                        x: 0,
                        y: 0,
                    },
                    action: TouchAction::Up,
                });
            }
        }

        self.last_finger_state = current_frame_state;
    }
}

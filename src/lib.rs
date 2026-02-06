#![no_std]
extern crate alloc;

use chrono::{DateTime, Timelike};
use embassy_executor::Spawner;
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    channel::{Channel, Receiver, Sender},
};
use embassy_time::Ticker;
use embedded_graphics::{
    pixelcolor::Rgb888,
    prelude::{DrawTarget, Point, RgbColor},
};
use embedded_io::Write;
use esp_hal::{
    peripherals,
    time::{Duration, Instant},
};

use crate::{
    drawing_core::{
        animation::Animation,
        canvas::{LightCanvas, StatefulCanvas},
        drawable::{FixedWidthText, Sprite, SpriteType},
    },
    radio::{
        RadioController,
        exchange::{ClientboundAction, HostboundAction, RadioClientbound, RadioHostbound},
    },
    touch::{GestureHandler, TouchEvent, TouchHandler},
};

#[cfg(feature = "smartled")]
pub mod drawing_smartled;
#[cfg(feature = "smartled")]
pub use drawing_smartled as drawing;
#[cfg(feature = "hub75")]
pub mod drawing_hub75;
#[cfg(feature = "hub75")]
pub use drawing_hub75 as drawing;

pub mod drawing_core;
pub mod radio;
pub mod touch;

static TOUCH_CHANNEL: Channel<CriticalSectionRawMutex, TouchEvent, 10> = Channel::new();
static RADIO_CHANNEL: Channel<CriticalSectionRawMutex, RadioClientbound, 10> = Channel::new();

const BLUETOOTH_ICON: usize = 0;
const TIME_TEXT: usize = 1;

#[embassy_executor::task]
async fn bluetooth_task(controller: RadioController<'static>) {
    controller.run_bluetooth().await;
}

#[embassy_executor::task]
async fn wifi_task(controller: RadioController<'static>) {
    controller.run_wifi().await;
}

#[embassy_executor::task]
async fn touch_task(handler: TouchHandler<'static>) {
    handler.run().await;
}

#[derive(Default)]
pub struct BoardState {
    is_bluetooth_pairing: bool,
    is_responding_to_touches: bool,
}

/// The brains behind the home controller board, managing the canvas,
/// radio communications, and touch input.
pub struct BoardOrchestrator<
    T: LightCanvas + DrawTarget<Color = Rgb888>,
    // The width of the board in pixels.
    const BOARD_WIDTH: u32,
    // The height of the board in pixels.
    const BOARD_HEIGHT: u32,
    // How many objects to track on the canvas.
    const CANVAS_STACK_SIZE: usize = 8,
    // The refresh rate of the board in Hz.
    const REFRESH_RATE: u64 = 60,
> {
    state: BoardState,
    canvas: StatefulCanvas<BOARD_WIDTH, BOARD_HEIGHT, CANVAS_STACK_SIZE, T>,
    radio_sender: Sender<'static, CriticalSectionRawMutex, RadioHostbound, 10>,
    radio_receiver: Receiver<'static, CriticalSectionRawMutex, RadioClientbound, 10>,
    touch_receiver: Option<Receiver<'static, CriticalSectionRawMutex, TouchEvent, 10>>,
}

impl<
    T: LightCanvas + DrawTarget<Color = Rgb888>,
    const BOARD_WIDTH: u32,
    const BOARD_HEIGHT: u32,
    const CANVAS_STACK_SIZE: usize,
    const REFRESH_RATE: u64,
> BoardOrchestrator<T, BOARD_WIDTH, BOARD_HEIGHT, CANVAS_STACK_SIZE, REFRESH_RATE>
{
    /// Create a new board orchestrator with the specified components.
    pub fn new(
        wifi: Option<peripherals::WIFI<'static>>,
        bluetooth: Option<peripherals::BT<'static>>,
        mut touch_handler: Option<TouchHandler<'static>>,
        spawner: &Spawner,
    ) -> Self {
        let mut radio_controller = RadioController::new(wifi, bluetooth);

        let touch_receiver = if let Some(handler) = &mut touch_handler {
            let touch_sender = TOUCH_CHANNEL.sender();
            let touch_receiver = TOUCH_CHANNEL.receiver();
            handler.connect(touch_sender);
            Some(touch_receiver)
        } else {
            None
        };

        let radio_sender = RADIO_CHANNEL.sender();
        let radio_receiver = RADIO_CHANNEL.receiver();
        radio_controller.connect(radio_sender);

        let radio_sender = radio::exchange::RADIO_CHANNEL.sender();

        Self::spawn_tasks(spawner, radio_controller, touch_handler);

        Self {
            state: BoardState::default(),
            canvas: StatefulCanvas::<BOARD_WIDTH, BOARD_HEIGHT, CANVAS_STACK_SIZE, T>::default(),
            touch_receiver,
            radio_receiver,
            radio_sender,
        }
    }

    fn spawn_tasks(
        spawner: &Spawner,
        radio_controller: RadioController<'static>,
        touch_handler: Option<TouchHandler<'static>>,
    ) {
        if radio_controller.has_wifi() {
            spawner.spawn(wifi_task(radio_controller)).unwrap();
        } else {
            spawner.spawn(bluetooth_task(radio_controller)).unwrap();
        }

        if let Some(handler) = touch_handler {
            spawner.spawn(touch_task(handler)).unwrap();
        }
    }

    /// Run setup tasks.
    pub fn init(&mut self) {
        self.canvas_mut().reserve(BLUETOOTH_ICON);
        self.canvas_mut().reserve(TIME_TEXT);
    }

    pub const fn canvas(&self) -> &StatefulCanvas<BOARD_WIDTH, BOARD_HEIGHT, CANVAS_STACK_SIZE, T> {
        &self.canvas
    }
    pub const fn canvas_mut(
        &mut self,
    ) -> &mut StatefulCanvas<BOARD_WIDTH, BOARD_HEIGHT, CANVAS_STACK_SIZE, T> {
        &mut self.canvas
    }

    /// The main loop of the board orchestrator. This handles updating
    /// the canvas, processing radio messages, and handling touch input.
    pub async fn run(&mut self) -> ! {
        let mut ticker = Ticker::every(embassy_time::Duration::from_hz(REFRESH_RATE));
        let mut gesture_handler = GestureHandler::<50, 800>::new();
        let mut last_update = Instant::now();

        loop {
            self.update_canvas(last_update.elapsed());
            self.handle_radio();
            self.handle_touches(&mut gesture_handler);

            last_update = Instant::now();
            ticker.next().await;
        }
    }

    fn update_canvas(&mut self, elapsed: Duration) {
        if !self.canvas().inner().is_attached() {
            return;
        }

        self.canvas.update(elapsed);
        let _ = self.canvas.render(50);
    }

    fn handle_radio(&mut self) {
        const TZ_OFFSET: i64 = -8 * 3600; // UTC-8
        while let Ok(event) = self.radio_receiver.try_receive() {
            log::info!("[orchestrator] received {event:?}");

            match event.action() {
                ClientboundAction::ReceivedTime { timestamp } => {
                    let epoch_time = Instant::now().duration_since_epoch();
                    let time = DateTime::from_timestamp(
                        (timestamp + epoch_time.as_secs()) as i64 + TZ_OFFSET,
                        0,
                    )
                    .unwrap();

                    let hour = time.hour();
                    let minute = time.minute();

                    let mut buffer = [0u8; 6];
                    write!(&mut buffer[..], "{hour:02}:{minute:02}").unwrap();

                    let time_text = FixedWidthText::new(
                        str::from_utf8(&buffer).unwrap(),
                        Rgb888::WHITE,
                        Point::new(4, 6),
                    );

                    let (time_obj, _) = self
                        .canvas_mut()
                        .draw_reserved(time_text, TIME_TEXT)
                        .unwrap();
                    time_obj.animate(
                        Animation::Tick {
                            update: alloc::sync::Arc::new(move |obj, _delta| {
                                let epoch_time = Instant::now().duration_since_epoch();
                                let time = DateTime::from_timestamp(
                                    (timestamp + epoch_time.as_secs()) as i64 + TZ_OFFSET,
                                    0,
                                )
                                .unwrap();

                                let (pm, hour) = time.hour12();
                                let minute = time.minute();

                                let mut buffer = [0u8; 10];

                                write!(
                                    &mut buffer[..],
                                    "{hour:02}:{minute:02} {}",
                                    if pm { "PM" } else { "AM" }
                                )
                                .unwrap();

                                obj.set_text(str::from_utf8(&buffer).unwrap());
                            }),
                        },
                        Duration::from_hours(1000000),
                        || false,
                    );
                }
                ClientboundAction::WifiConnected => {
                    let _ = self
                        .radio_sender
                        .try_send(RadioHostbound::new(HostboundAction::GetTime));
                }
                ClientboundAction::BluetoothEnabled => {
                    let (bluetooth_icon, _) = self
                        .canvas_mut()
                        .draw_reserved(
                            Sprite::new(
                                SpriteType::Bluetooth,
                                Point::new(BOARD_WIDTH as i32 - 7, 2),
                                Rgb888::new(0, 122, 255),
                            ),
                            BLUETOOTH_ICON,
                        )
                        .unwrap();
                    bluetooth_icon.animate(
                        Animation::Blink {
                            on_duration: Duration::from_secs(2),
                            off_duration: Duration::from_millis(900),
                        },
                        Duration::from_hours(1000000),
                        || false,
                    );
                }
                ClientboundAction::BluetoothConnected => {
                    self.canvas_mut()
                        .object_mut(BLUETOOTH_ICON)
                        .unwrap()
                        .remove_animation();
                    self.state.is_bluetooth_pairing = false;
                }
                ClientboundAction::BluetoothDisconnected => {
                    self.canvas_mut()
                        .object_mut(BLUETOOTH_ICON)
                        .unwrap()
                        .animate(
                            Animation::Blink {
                                on_duration: Duration::from_secs(2),
                                off_duration: Duration::from_millis(900),
                            },
                            Duration::from_hours(1000000),
                            || false,
                        );
                    self.state.is_bluetooth_pairing = true;
                }
                ClientboundAction::WifiEnabled => {}
                ClientboundAction::WifiDisabled => {}
                ClientboundAction::WifiDisconnected => {}
            }
        }
    }

    fn handle_touches<const N: i32, const M: u64>(
        &mut self,
        gesture_handler: &mut GestureHandler<N, M>,
    ) {
        let Some(touch_receiver) = &mut self.touch_receiver else {
            return;
        };

        while let Ok(event) = touch_receiver.try_receive() {
            if !self.state.is_responding_to_touches {
                continue;
            }

            if let Some(_gesture) = gesture_handler.process(event) {
                // TODO: Handle gesture
            }
        }
    }
}

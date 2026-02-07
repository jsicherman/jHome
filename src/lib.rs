#![no_std]
extern crate alloc;

use embassy_executor::{SpawnError, Spawner};
use embassy_time::Ticker;
use embedded_graphics::{pixelcolor::Rgb888, prelude::DrawTarget};
use esp_hal::{peripherals, time::Instant};
use static_cell::StaticCell;

use crate::{
    drawing::{
        UiManager,
        core::canvas::{LightCanvas, StatefulCanvas},
    },
    events::{
        EventBus, SystemEvent, SystemRequest,
        radio::{RadioEvent, RadioRequest, WifiStatus},
        touch::TouchEvent,
    },
    radio::{RadioController, RadioError, RadioMode},
    state::BoardState,
    storage::{FlashCredentialStorage, StorageError, wifi::WifiCredentials},
    time::TimeManager,
    touch::{TouchHandler, gestures::GestureHandler},
};

pub mod drawing;
pub mod events;
pub mod radio;
pub mod storage;
pub mod touch;

mod state;
mod time;

static EVENT_BUS: StaticCell<EventBus<10, 10>> = StaticCell::new();

#[derive(Debug)]
#[non_exhaustive]
pub enum BoardError {
    Radio(RadioError),
    Storage(StorageError),
    Task(SpawnError),
}

impl From<RadioError> for BoardError {
    fn from(value: RadioError) -> Self {
        Self::Radio(value)
    }
}
impl From<StorageError> for BoardError {
    fn from(value: StorageError) -> Self {
        Self::Storage(value)
    }
}
impl From<SpawnError> for BoardError {
    fn from(value: SpawnError) -> Self {
        Self::Task(value)
    }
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
    event_bus: &'static EventBus<10, 10>,
    time_manager: TimeManager,
    ui_manager: UiManager<BOARD_WIDTH, BOARD_HEIGHT, CANVAS_STACK_SIZE, T>,
}

// Initialization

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
        name: &'static str,
        wifi: peripherals::WIFI<'static>,
        bluetooth: peripherals::BT<'static>,
        touch_handler: Option<TouchHandler>,
        spawner: &Spawner,
    ) -> Result<Self, BoardError> {
        let radio_controller =
            RadioController::new::<FlashCredentialStorage<WifiCredentials>>(name, wifi, bluetooth)?;

        let event_bus = EVENT_BUS.init(EventBus::new());

        let mode = Self::run_tasks(spawner, event_bus, radio_controller, touch_handler)?;

        Ok(Self {
            state: BoardState::new(mode),
            event_bus,
            time_manager: TimeManager::new(-8 * 3600), // UTC-8
            ui_manager: UiManager::new(StatefulCanvas::<
                BOARD_WIDTH,
                BOARD_HEIGHT,
                CANVAS_STACK_SIZE,
                T,
            >::default()),
        })
    }

    pub fn attach(&mut self, canvas: T::Hardware) {
        self.ui_manager.canvas.inner_mut().attach(canvas);
    }

    fn run_tasks(
        spawner: &Spawner,
        event_bus: &'static EventBus<10, 10>,
        radio_controller: RadioController,
        touch_handler: Option<TouchHandler>,
    ) -> Result<RadioMode, SpawnError> {
        if let Some(touch_controller) = touch_handler {
            touch_controller.run(spawner, event_bus.inbound().sender())?;
        }

        radio_controller.run(
            spawner,
            event_bus.inbound().sender(),
            event_bus.net_outbound().receiver(),
        )
    }
}

// Main loop

impl<
    T: LightCanvas + DrawTarget<Color = Rgb888>,
    const BOARD_WIDTH: u32,
    const BOARD_HEIGHT: u32,
    const CANVAS_STACK_SIZE: usize,
    const REFRESH_RATE: u64,
> BoardOrchestrator<T, BOARD_WIDTH, BOARD_HEIGHT, CANVAS_STACK_SIZE, REFRESH_RATE>
{
    pub async fn run(&mut self) -> ! {
        let mut ticker = Ticker::every(embassy_time::Duration::from_hz(REFRESH_RATE));
        let mut gesture_handler = GestureHandler::<50, 800>::new();
        let mut last_update = Instant::now();

        loop {
            let delta = last_update.elapsed();

            self.process_events(&mut gesture_handler);

            self.ui_manager.update(self.time_manager, delta);
            let _ = self.ui_manager.canvas.render(50);

            last_update = Instant::now();
            ticker.next().await;
        }
    }
}

// Event management

impl<
    T: LightCanvas + DrawTarget<Color = Rgb888>,
    const BOARD_WIDTH: u32,
    const BOARD_HEIGHT: u32,
    const CANVAS_STACK_SIZE: usize,
    const REFRESH_RATE: u64,
> BoardOrchestrator<T, BOARD_WIDTH, BOARD_HEIGHT, CANVAS_STACK_SIZE, REFRESH_RATE>
{
    fn process_events(&mut self, gesture_handler: &mut GestureHandler<50, 800>) {
        while let Ok(event) = self.event_bus.inbound().try_receive() {
            match event {
                SystemEvent::Radio(radio_event) => {
                    self.handle_radio_event(radio_event);
                }
                SystemEvent::Touch(touch_event) => {
                    self.handle_touch_event(touch_event, gesture_handler);
                }
            }
        }
    }

    fn handle_touch_event(
        &mut self,
        touch_event: TouchEvent,
        gesture_handler: &mut GestureHandler<50, 800>,
    ) {
        if let Some(_gesture) = gesture_handler.process(touch_event) {
            todo!()
        }
    }

    fn handle_radio_event(&mut self, radio_event: RadioEvent) {
        match radio_event {
            RadioEvent::WifiStateChanged(wifi_status) => {
                self.state.radio_state.set_wifi_status(wifi_status);

                if wifi_status == WifiStatus::Connected {
                    // Wi-Fi connected, update the system time
                    let _ = self
                        .event_bus
                        .net_outbound()
                        .sender()
                        .try_send(SystemRequest::Radio(RadioRequest::GetTime));
                }
            }
            RadioEvent::BluetoothStateChanged(bluetooth_status) => {
                self.state
                    .radio_state
                    .set_bluetooth_status(bluetooth_status);
                self.ui_manager.update_bluetooth_icon(bluetooth_status);
            }
            RadioEvent::TimeReceived(timestamp) => {
                self.time_manager.update_from_ntp(timestamp);
                self.ui_manager.update_time(self.time_manager);
            }
        }
    }
}

use embassy_executor::{SpawnError, Spawner};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Sender;
use esp_hal::gpio::{Input, InputConfig, InputPin, Pull};
use esp_hal::peripherals;
use esp_hal::{
    Async,
    gpio::interconnect::PeripheralOutput,
    i2c::master::{Config, I2c},
};

use crate::events::SystemEvent;
use crate::events::touch::{TouchAction, TouchEvent, TouchPoint};

pub mod gestures;

const MAX_TOUCH: usize = 5;

pub struct TouchHandler {
    i2c: I2c<'static, Async>,
    interrupt: Input<'static>,
    last_finger_state: u8,
}

impl TouchHandler {
    pub fn new(
        i2c: peripherals::I2C0<'static>,
        sda: impl PeripheralOutput<'static>,
        scl: impl PeripheralOutput<'static>,
        interrupt: impl InputPin + 'static,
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
        }
    }

    pub fn run(
        self,
        spawner: &Spawner,
        sender: Sender<'static, CriticalSectionRawMutex, SystemEvent, 10>,
    ) -> Result<(), SpawnError> {
        log::info!("[touch] starting touch task");

        spawner.spawn(run(self, sender))
    }

    fn parse_touches(
        &mut self,
        data: &[u8; 31],
        sender: &Sender<'static, CriticalSectionRawMutex, SystemEvent, 10>,
    ) {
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

                let _ = sender.try_send(SystemEvent::Touch(TouchEvent::new(
                    TouchPoint::new(finger_id, x, y),
                    action,
                )));
            }
        }

        for finger_id in 0..MAX_TOUCH as u8 {
            let was_down = (self.last_finger_state & (1 << finger_id)) != 0;
            let is_now_up = (current_frame_state & (1 << finger_id)) == 0;

            if was_down && is_now_up {
                let _ = sender.try_send(SystemEvent::Touch(TouchEvent::new(
                    TouchPoint::new(finger_id, 0, 0),
                    TouchAction::Up,
                )));
            }
        }

        self.last_finger_state = current_frame_state;
    }
}

#[embassy_executor::task]
async fn run(
    mut handler: TouchHandler,
    sender: Sender<'static, CriticalSectionRawMutex, SystemEvent, 10>,
) {
    loop {
        handler.interrupt.wait_for_low().await;

        let mut data = [0u8; 31];
        match handler.i2c.read_async(0x41, &mut data).await {
            Ok(_) => {
                if data[0] == 0x10 {
                    handler.parse_touches(&data, &sender);
                }
            }
            Err(_) => {
                // No touch occurring or wrong address
            }
        }
    }
}

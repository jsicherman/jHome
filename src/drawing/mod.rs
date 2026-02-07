pub mod core;
pub mod hub75;
pub mod ui;

use embedded_graphics::{
    pixelcolor::Rgb888,
    prelude::{DrawTarget, Point, RgbColor},
};
use esp_hal::time::Duration;

use crate::{
    drawing::{
        core::{
            animation::Animation,
            canvas::{LightCanvas, StatefulCanvas},
            sprites::{Sprite, SpriteType},
        },
        ui::components::icon_tray::IconTray,
    },
    events::radio::BluetoothStatus,
    time::TimeManager,
};

const BLUETOOTH_ICON: usize = 0;
const TIME_TEXT: usize = 1;
const TRAY: usize = 2;

pub struct UiManager<
    const BOARD_WIDTH: u32,
    const BOARD_HEIGHT: u32,
    const CANVAS_STACK_SIZE: usize,
    T: LightCanvas + DrawTarget<Color = Rgb888>,
> {
    pub(crate) canvas: StatefulCanvas<BOARD_WIDTH, BOARD_HEIGHT, CANVAS_STACK_SIZE, T>,
}

impl<
    const BOARD_WIDTH: u32,
    const BOARD_HEIGHT: u32,
    const CANVAS_STACK_SIZE: usize,
    T: LightCanvas + DrawTarget<Color = Rgb888>,
> UiManager<BOARD_WIDTH, BOARD_HEIGHT, CANVAS_STACK_SIZE, T>
{
    pub fn new(
        mut canvas: StatefulCanvas<BOARD_WIDTH, BOARD_HEIGHT, CANVAS_STACK_SIZE, T>,
    ) -> Self {
        canvas.reserve(BLUETOOTH_ICON);
        canvas.reserve(TIME_TEXT);
        canvas.reserve(TRAY);

        let mut tray = IconTray::<6>::horizontal(Point::new(5, 13), 3);
        tray.add_icon(Sprite::new(SpriteType::House, Point::zero(), Rgb888::WHITE));
        tray.add_icon(Sprite::new(
            SpriteType::LightbulbOff,
            Point::zero(),
            Rgb888::WHITE,
        ));
        tray.add_icon(Sprite::new(SpriteType::Music, Point::zero(), Rgb888::WHITE));
        tray.add_icon(Sprite::new(
            SpriteType::AlarmClock,
            Point::zero(),
            Rgb888::WHITE,
        ));

        canvas.draw_tracked(tray).unwrap();

        Self { canvas }
    }

    pub fn update_bluetooth_icon(&mut self, status: BluetoothStatus) {
        match status {
            BluetoothStatus::Enabled => {
                let (icon, _) = self
                    .canvas
                    .draw_reserved(
                        Sprite::new(
                            SpriteType::Bluetooth,
                            Point::new(BOARD_WIDTH as i32 - 7, 2),
                            Rgb888::new(0, 122, 255),
                        ),
                        BLUETOOTH_ICON,
                    )
                    .unwrap();

                Self::bluetooth_pairing(icon);
            }
            BluetoothStatus::Connected => {
                if let Some(icon) = self.canvas.object_mut(BLUETOOTH_ICON) {
                    icon.remove_animation();
                }
            }
            BluetoothStatus::Disconnected | BluetoothStatus::Pairing => {
                if let Some(icon) = self.canvas.object_mut(BLUETOOTH_ICON) {
                    Self::bluetooth_pairing(icon);
                }
            }
            BluetoothStatus::Disabled => {
                self.canvas.untrack(BLUETOOTH_ICON);
            }
        }
    }

    fn bluetooth_pairing(icon: &mut crate::drawing::core::drawable::SceneObject) {
        icon.animate(
            Animation::Blink {
                on_duration: Duration::from_secs(2),
                off_duration: Duration::from_millis(900),
            },
            Duration::from_hours(1000000),
            || false,
        );
    }

    pub fn update(&mut self, time_manager: TimeManager, delta: Duration) {
        if !self.canvas.inner().is_attached() {
            return;
        }

        self.canvas.update(delta);

        if time_manager.needs_update() {
            self.update_time(time_manager);
        }
    }

    pub fn update_time(&mut self, time_manager: TimeManager) {
        let (time_obj, _) = self.canvas.draw_reserved("", TIME_TEXT).unwrap();
        time_obj.set_position::<BOARD_WIDTH, BOARD_HEIGHT>(Point::new(2, 6));

        time_obj.animate(
            Animation::Tick {
                update: alloc::sync::Arc::new(move |obj, _delta| {
                    let mut buffer = [0u8; 10];
                    if let Some(time_str) = time_manager.format_current_time(&mut buffer) {
                        obj.set_text(time_str);
                    }
                }),
            },
            Duration::from_hours(1_000_000),
            || false,
        );
    }
}

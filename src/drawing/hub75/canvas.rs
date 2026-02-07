use embedded_graphics::{
    Pixel,
    pixelcolor::Rgb888,
    prelude::{Dimensions, DrawTarget, Point, Size},
    primitives::Rectangle,
};
use esp_hal::Async;
use esp_hub75::{Hub75, framebuffer::plain::DmaFrameBuffer};
use static_cell::StaticCell;

use crate::drawing::core::{
    Origin,
    canvas::{FlushError, LightCanvas},
};

/// An LED manager for `N` 24-bit color LEDs that can be controlled via `C` RMT channels.
///
/// The LED manager supports arbitrary 2D shapes and provides methods for drawing shapes,
/// text, and images onto the LED matrix.
pub struct Canvas<
    const N: usize,
    const WIDTH: usize,
    const HEIGHT: usize,
    const BITS: u8,
    const NROWS: usize,
    const FRAME_COUNT: usize,
    const ORIGIN: u8,
> {
    hardware: Option<Hub75<'static, Async>>,
    current_limit: u32,
    // FIXME: this ignores the config
    data: &'static mut DmaFrameBuffer<32, 128, 16, 4, 15>,
}

impl<
    const N: usize,
    const WIDTH: usize,
    const HEIGHT: usize,
    const BITS: u8,
    const NROWS: usize,
    const FRAME_COUNT: usize,
    const ORIGIN: u8,
> LightCanvas for Canvas<N, WIDTH, HEIGHT, BITS, NROWS, FRAME_COUNT, ORIGIN>
{
    type Hardware = Hub75<'static, Async>;
    const N: usize = N;
    const WIDTH: u32 = { WIDTH as u32 };
    const HEIGHT: u32 = { HEIGHT as u32 };
    const ORIGIN: Origin = Origin::from_u8(ORIGIN);

    /// Creates a new [Canvas] with all LEDs turned off. The manager does
    /// not start controlling the hardware until an adapter is provided by
    /// calling [Canvas::attach].
    fn new() -> Self {
        if (WIDTH * HEIGHT) != N {
            panic!("Shape does not match the number of LEDs");
        }

        log::info!(
            "[canvas] initializing {WIDTH}x{HEIGHT} 1/{NROWS} canvas \
            with origin={:?}, {BITS} bits per color and {FRAME_COUNT} frames",
            Self::ORIGIN
        );

        static FRAMEBUFFER: StaticCell<DmaFrameBuffer<32, 128, 16, 4, 15>> = StaticCell::new();

        Self {
            hardware: None,
            current_limit: 2000,
            data: FRAMEBUFFER.init_with(DmaFrameBuffer::new),
        }
    }

    /// Flushes the current LED data to the hardware with the specified brightness.
    /// This will automatically distribute the data across all attached RMT channels.
    ///
    /// Returns `true` if the flush was successful, or `false` if the estimated current
    /// draw exceeds safe limits.
    fn flush(&mut self, bright: u8) -> Result<(), FlushError> {
        if self.estimate_current(bright) > self.current_limit {
            return Err(FlushError::CurrentLimitExceeded);
        }

        let Some(hardware) = self.hardware.take() else {
            return Err(FlushError::NotAttached);
        };

        let xfer = match hardware.render(&self.data) {
            Err((_, hardware)) => {
                self.hardware = Some(hardware);
                return Err(FlushError::RenderFailed);
            }
            Ok(xfer) => xfer,
        };

        let (result, new_hub75) = xfer.wait();
        self.hardware = Some(new_hub75);

        result.map_err(|_| FlushError::RenderFailed)
    }

    fn set_index(&mut self, _index: usize, _color: Rgb888) {
        unimplemented!()
    }

    fn set_position(&mut self, x: i32, y: i32, color: Rgb888) {
        self.data.set_pixel(Point::new(x, y), color);
    }

    fn is_attached(&self) -> bool {
        self.hardware.is_some()
    }

    fn attach(&mut self, to: Self::Hardware) {
        self.hardware = Some(to);
    }
    fn detach(&mut self, _channel_idx: usize) {
        self.hardware = None;
    }

    fn estimate_current(&self, _brightness: u8) -> u32 {
        // TODO
        0
    }
}

impl<
    const N: usize,
    const WIDTH: usize,
    const HEIGHT: usize,
    const BITS: u8,
    const NROWS: usize,
    const FRAME_COUNT: usize,
    const ORIGIN: u8,
> Dimensions for Canvas<N, WIDTH, HEIGHT, BITS, NROWS, FRAME_COUNT, ORIGIN>
{
    fn bounding_box(&self) -> Rectangle {
        Rectangle::new(
            Origin::from(ORIGIN).to_point(),
            Size::new(WIDTH as u32, HEIGHT as u32),
        )
    }
}

impl<
    const N: usize,
    const WIDTH: usize,
    const HEIGHT: usize,
    const BITS: u8,
    const NROWS: usize,
    const FRAME_COUNT: usize,
    const ORIGIN: u8,
> DrawTarget for Canvas<N, WIDTH, HEIGHT, BITS, NROWS, FRAME_COUNT, ORIGIN>
{
    type Color = Rgb888;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(coord, color) in pixels {
            self.set_position(coord.x, coord.y, color);
        }

        Ok(())
    }
}

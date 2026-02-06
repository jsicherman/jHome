extern crate alloc;
use alloc::boxed::Box;

use embedded_graphics::{
    Drawable, Pixel,
    mono_font::MonoTextStyle,
    pixelcolor::Rgb888,
    prelude::{Dimensions, DrawTarget, Point, RgbColor, Size},
    primitives::Rectangle,
    text::Text,
};
use esp_hal::{
    Blocking,
    gpio::interconnect::PeripheralOutput,
    rmt::{PulseCode, TxChannelCreator},
};
use esp_hal_smartled::SmartLedsAdapter;
use smart_leds::{RGB8, SmartLedsWrite, brightness};

use crate::drawing_core::{Origin, canvas::LightCanvas};

/// An LED manager for `N` 24-bit color LEDs that can be controlled via `C` RMT channels.
///
/// The LED manager supports arbitrary 2D shapes and provides methods for drawing shapes,
/// text, and images onto the LED matrix.
pub struct Canvas<
    'a,
    const CHANNELS: usize,
    const N: usize,
    const WIDTH: u32,
    const HEIGHT: u32,
    const ORIGIN: u8,
    const BUFFER_SIZE: usize,
> {
    current_limit: u32,
    data: [Rgb888; N],
    adapters: [Option<SmartLedsAdapter<'a, BUFFER_SIZE>>; CHANNELS],
}

impl<
    const CHANNELS: usize,
    const N: usize,
    const WIDTH: u32,
    const HEIGHT: u32,
    const ORIGIN: u8,
    const BUFFER_SIZE: usize,
> LightCanvas for Canvas<'_, CHANNELS, N, WIDTH, HEIGHT, ORIGIN, BUFFER_SIZE>
{
    type Hardware = (PeripheralOutput<'a>, TxChannelCreator<'a, Blocking>);
    const N: usize = N;
    const WIDTH: u32 = WIDTH;
    const HEIGHT: u32 = HEIGHT;
    const ORIGIN: Origin = Origin::from_u8(ORIGIN);

    fn new() -> Self {
        if (WIDTH * HEIGHT) as usize != N {
            panic!("Shape does not match the number of LEDs");
        }

        assert_eq!(
            BUFFER_SIZE,
            N * 24 + 1,
            "BUFFER_SIZE is incorrect. Expected {}",
            N * 24 + 1
        );

        Self {
            current_limit: 2000,
            data: [Rgb888::default(); N],
            adapters: core::array::from_fn(|_| None),
        }
    }

    fn flush(&mut self, bright: u8) -> Result<(), FlushError> {
        let num_adapters = self.adapters.iter().filter(|x| x.is_some()).count();

        if num_adapters == 0 {
            return Err(FlushError::NotAttached);
        }

        if self.estimate_current(bright) > self.current_limit {
            return Err(FlushError::CurrentLimitExceeded);
        }

        for (idx, (chunk, adapter)) in self
            .data
            .chunks(N / num_adapters)
            .zip(self.adapters.iter_mut())
            .enumerate()
        {
            let Some(adapter) = adapter else {
                unreachable!();
            };

            log::info!("Flushing chunk {idx} to hardware");
            adapter
                .write(brightness(
                    chunk.iter().map(|rgb| RGB8::new(rgb.r(), rgb.g(), rgb.b())),
                    bright,
                ))
                .unwrap();
        }

        Ok(())
    }

    fn set_index(&mut self, index: usize, color: Rgb888) {
        if index < Self::N {
            self.data[index] = color;
        } else {
            panic!("LED index out of bounds");
        }
    }

    fn is_attached(&self) -> bool {
        self.adapters.iter().any(Option::is_some)
    }

    /// Attaches the LED manager to the specified RMT channel and GPIO pin.
    fn attach(&mut self, to: Self::Hardware) {
        let Some(idx) = self.adapters.iter().position(Option::is_none) else {
            panic!("LED manager is already attached to all available channels");
        };

        let adapter = SmartLedsAdapter::new(
            to.0,
            to.1,
            Box::leak(Box::new([PulseCode::default(); BUFFER_SIZE])),
        );
        self.adapters[idx] = Some(adapter);
    }

    fn detach(&mut self, channel_idx: usize) {
        if channel_idx >= CHANNELS {
            panic!("Channel index out of bounds");
        }

        self.adapters[channel_idx] = None;
    }

    /// Estimates the total current draw in milliamps based on LED colors.
    fn estimate_current(&self, brightness: u8) -> u32 {
        let mut total_raw_sum = 0;
        let led_count = self.data.len() as u32;

        for led in &self.data {
            total_raw_sum += led.r() as u32 + led.g() as u32 + led.b() as u32;
        }

        let lighting_current = (total_raw_sum * 60) / 765;

        let scaled_lighting_current = (lighting_current * brightness as u32) / 255;

        scaled_lighting_current + led_count
    }
}

impl<
    const CHANNELS: usize,
    const N: usize,
    const WIDTH: u32,
    const HEIGHT: u32,
    const ORIGIN: u8,
    const BUFFER_SIZE: usize,
> Dimensions for Canvas<'_, CHANNELS, N, WIDTH, HEIGHT, ORIGIN, BUFFER_SIZE>
{
    fn bounding_box(&self) -> Rectangle {
        Rectangle::new(Origin::from(ORIGIN).to_point(), Size::new(WIDTH, HEIGHT))
    }
}

impl<
    'a,
    const CHANNELS: usize,
    const N: usize,
    const WIDTH: u32,
    const HEIGHT: u32,
    const ORIGIN: u8,
    const BUFFER_SIZE: usize,
> DrawTarget for Canvas<'a, CHANNELS, N, WIDTH, HEIGHT, ORIGIN, BUFFER_SIZE>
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

impl<
    'a,
    const CHANNELS: usize,
    const N: usize,
    const WIDTH: u32,
    const HEIGHT: u32,
    const ORIGIN: u8,
    const BUFFER_SIZE: usize,
> Canvas<'a, CHANNELS, N, WIDTH, HEIGHT, ORIGIN, BUFFER_SIZE>
where
    [(); Self::WIDTH as usize]:,
    [(); Self::HEIGHT as usize]:,
{
    /// Draw a `stroke` width border around the LED matrix with the specified color.
    pub fn draw_border(&mut self, color: Rgb888, stroke: u8) {
        for x in 0..(WIDTH as i32) {
            for s in (-(stroke as i32))..(stroke as i32) {
                self.set_position(x, s, color);
            }
        }
        for y in 0..(HEIGHT as i32) {
            for s in (-(stroke as i32))..(stroke as i32) {
                self.set_position(s, y, color);
            }
        }
    }

    /// Draws text onto the LED matrix at the specified position with the given style.
    pub fn draw_text(&mut self, text: &str, style: MonoTextStyle<'_, Rgb888>, position: Point) {
        Text::new(text, position, style).draw(self).unwrap();
    }

    /// Draws a drawable object onto the LED matrix.
    pub fn draw<D: Drawable<Color = Rgb888>>(&mut self, data: D) {
        data.draw(self).unwrap();
    }

    /// Draws an image onto the LED matrix at the specified offset.
    pub fn draw_image<T: AsRef<[Rgb888]>>(
        &mut self,
        image_data: T,
        image_shape: Rectangle,
        origin: Point,
    ) {
        let pixels = image_data.as_ref();

        for y in 0..image_shape.size.height {
            for x in 0..image_shape.size.width {
                let img_x = x as i32 + origin.x;
                let img_y = y as i32 + origin.y;

                let pixel_index = (y * image_shape.size.width + x) as usize;
                let color = pixels[pixel_index];
                self.set_position(img_x, img_y, color);
            }
        }
    }

    /// Scrolls the LED matrix by the specified delta in x and y directions.
    /// If `wrap` is true, pixels that move off one edge will reappear on the
    /// opposite edge. Otherwise, they will be cleared.
    pub fn scroll(&mut self, dx: i32, dy: i32, wrap: bool) {
        let old_data = self.data;
        self.clear(Rgb888::default()).unwrap();

        for y in 0..(HEIGHT as i32) {
            for x in 0..(WIDTH as i32) {
                let old_pixel = old_data[self.position_to_index(x, y)];
                if old_pixel == Rgb888::default() {
                    continue;
                }

                let mut new_x = x + dx;
                let mut new_y = y + dy;

                if wrap {
                    new_x = new_x.rem_euclid(WIDTH as i32);
                    new_y = new_y.rem_euclid(HEIGHT as i32);
                    self.set_position(new_x, new_y, old_pixel);
                } else if (0..(WIDTH as i32)).contains(&new_x)
                    && (0..(HEIGHT as i32)).contains(&new_y)
                {
                    self.set_position(new_x, new_y, old_pixel);
                }
            }
        }
    }
}

impl<
    'a,
    const CHANNELS: usize,
    const N: usize,
    const WIDTH: u32,
    const HEIGHT: u32,
    const ORIGIN: u8,
    const BUFFER_SIZE: usize,
> Default for Canvas<'a, CHANNELS, N, WIDTH, HEIGHT, ORIGIN, BUFFER_SIZE>
{
    fn default() -> Self {
        Self::new()
    }
}

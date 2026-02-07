use embedded_graphics::{
    pixelcolor::Rgb888,
    prelude::{DrawTarget, Point},
    primitives::Rectangle,
};
use esp_hal::time::Duration;

pub mod components;

pub trait UiComponent {
    fn update(&mut self, dt: Duration);
    fn draw<D: DrawTarget<Color = Rgb888>>(&self, target: &mut D) -> Result<(), D::Error>;
    fn bounds(&self) -> Rectangle;
    fn set_position(&mut self, position: Point);
    fn set_visible(&mut self, visible: bool);
    fn is_visible(&self) -> bool;
    fn set_color(&mut self, color: Rgb888);
}

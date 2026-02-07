use embedded_graphics::{
    Drawable,
    pixelcolor::Rgb888,
    prelude::{DrawTarget, Point, Primitive, Size},
    primitives::{Circle, Line, PrimitiveStyle, Rectangle},
};

/// A sprite that can be drawn onto the canvas.
#[derive(Clone, Copy)]
pub struct Sprite {
    pub(crate) position: Point,
    pub(crate) color: Rgb888,
    pub(crate) r#type: SpriteType,
}

/// The type of sprite to draw.
#[derive(Clone, Copy)]
pub enum SpriteType {
    Bluetooth,
    LightbulbOn,
    LightbulbOff,
    House,
    AlarmClock,
    Music,
}

impl Sprite {
    pub fn new(r#type: SpriteType, position: Point, color: Rgb888) -> Self {
        Self {
            position,
            color,
            r#type,
        }
    }

    pub fn position(&self) -> Point {
        self.position
    }

    pub fn draw<D: DrawTarget<Color = Rgb888>>(&self, display: &mut D) -> Result<(), D::Error> {
        match self.r#type {
            SpriteType::Bluetooth => self.draw_bluetooth(display),
            SpriteType::LightbulbOn => self.draw_lightbulb_on(display),
            SpriteType::LightbulbOff => self.draw_lightbulb_off(display),
            SpriteType::House => self.draw_house(display),
            SpriteType::AlarmClock => self.draw_alarm_clock(display),
            SpriteType::Music => self.draw_music(display),
        }
    }

    fn draw_bluetooth<D: DrawTarget<Color = Rgb888>>(
        &self,
        display: &mut D,
    ) -> Result<(), D::Error> {
        // Center vertical line
        Line::new(
            Point::new(self.position.x + 2, self.position.y),
            Point::new(self.position.x + 2, self.position.y + 7),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Top right diagonal
        Line::new(
            Point::new(self.position.x + 2, self.position.y),
            Point::new(self.position.x + 4, self.position.y + 2),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Top left diagonal (crosses center)
        Line::new(
            Point::new(self.position.x, self.position.y + 2),
            Point::new(self.position.x + 4, self.position.y + 5),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Bottom right diagonal
        Line::new(
            Point::new(self.position.x + 2, self.position.y + 7),
            Point::new(self.position.x + 4, self.position.y + 5),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Bottom left diagonal (crosses center)
        Line::new(
            Point::new(self.position.x, self.position.y + 5),
            Point::new(self.position.x + 4, self.position.y + 2),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        Ok(())
    }

    fn draw_lightbulb_on<D: DrawTarget<Color = Rgb888>>(
        &self,
        display: &mut D,
    ) -> Result<(), D::Error> {
        // Bulb circle (filled)
        Circle::new(Point::new(self.position.x + 1, self.position.y), 3)
            .into_styled(PrimitiveStyle::with_fill(self.color))
            .draw(display)?;

        // Base/socket
        Rectangle::new(
            Point::new(self.position.x + 1, self.position.y + 3),
            Size::new(3, 2),
        )
        .into_styled(PrimitiveStyle::with_fill(self.color))
        .draw(display)?;

        // Bottom cap
        Line::new(
            Point::new(self.position.x + 1, self.position.y + 5),
            Point::new(self.position.x + 3, self.position.y + 5),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Light rays
        // Left ray
        Line::new(
            Point::new(self.position.x - 1, self.position.y + 1),
            Point::new(self.position.x, self.position.y + 1),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Right ray
        Line::new(
            Point::new(self.position.x + 5, self.position.y + 1),
            Point::new(self.position.x + 6, self.position.y + 1),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Top ray
        Line::new(
            Point::new(self.position.x + 2, self.position.y - 1),
            Point::new(self.position.x + 2, self.position.y),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        Ok(())
    }

    fn draw_lightbulb_off<D: DrawTarget<Color = Rgb888>>(
        &self,
        display: &mut D,
    ) -> Result<(), D::Error> {
        // Bulb circle (outline only)
        Circle::new(Point::new(self.position.x + 1, self.position.y), 3)
            .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
            .draw(display)?;

        // Base/socket
        Rectangle::new(
            Point::new(self.position.x + 1, self.position.y + 3),
            Size::new(3, 2),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Bottom cap
        Line::new(
            Point::new(self.position.x + 1, self.position.y + 5),
            Point::new(self.position.x + 3, self.position.y + 5),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        Ok(())
    }

    fn draw_house<D: DrawTarget<Color = Rgb888>>(&self, display: &mut D) -> Result<(), D::Error> {
        // Roof (triangle)
        Line::new(
            Point::new(self.position.x + 2, self.position.y),
            Point::new(self.position.x, self.position.y + 2),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        Line::new(
            Point::new(self.position.x + 2, self.position.y),
            Point::new(self.position.x + 4, self.position.y + 2),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        Line::new(
            Point::new(self.position.x, self.position.y + 2),
            Point::new(self.position.x + 4, self.position.y + 2),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // House body
        Rectangle::new(
            Point::new(self.position.x, self.position.y + 2),
            Size::new(5, 4),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Door
        Rectangle::new(
            Point::new(self.position.x + 1, self.position.y + 4),
            Size::new(2, 2),
        )
        .into_styled(PrimitiveStyle::with_fill(self.color))
        .draw(display)?;

        Ok(())
    }

    fn draw_alarm_clock<D: DrawTarget<Color = Rgb888>>(
        &self,
        display: &mut D,
    ) -> Result<(), D::Error> {
        // Clock circle
        Circle::new(Point::new(self.position.x + 1, self.position.y + 1), 3)
            .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
            .draw(display)?;

        // Clock center dot
        display.fill_solid(
            &Rectangle::new(
                Point::new(self.position.x + 2, self.position.y + 2),
                Size::new(1, 1),
            ),
            self.color,
        )?;

        // Hour hand (pointing to 10 o'clock)
        Line::new(
            Point::new(self.position.x + 2, self.position.y + 2),
            Point::new(self.position.x + 1, self.position.y + 2),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Minute hand (pointing to 12)
        Line::new(
            Point::new(self.position.x + 2, self.position.y + 2),
            Point::new(self.position.x + 2, self.position.y + 1),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Left bell
        Line::new(
            Point::new(self.position.x, self.position.y),
            Point::new(self.position.x + 1, self.position.y + 1),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Right bell
        Line::new(
            Point::new(self.position.x + 4, self.position.y),
            Point::new(self.position.x + 3, self.position.y + 1),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Feet
        display.fill_solid(
            &Rectangle::new(
                Point::new(self.position.x + 1, self.position.y + 5),
                Size::new(1, 1),
            ),
            self.color,
        )?;
        display.fill_solid(
            &Rectangle::new(
                Point::new(self.position.x + 3, self.position.y + 5),
                Size::new(1, 1),
            ),
            self.color,
        )?;

        Ok(())
    }

    fn draw_music<D: DrawTarget<Color = Rgb888>>(&self, display: &mut D) -> Result<(), D::Error> {
        // Note stem
        Line::new(
            Point::new(self.position.x + 3, self.position.y),
            Point::new(self.position.x + 3, self.position.y + 5),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        // Note head (filled circle)
        Circle::new(Point::new(self.position.x + 1, self.position.y + 4), 2)
            .into_styled(PrimitiveStyle::with_fill(self.color))
            .draw(display)?;

        // Eighth note flag (curved)
        Line::new(
            Point::new(self.position.x + 3, self.position.y),
            Point::new(self.position.x + 4, self.position.y + 1),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        Line::new(
            Point::new(self.position.x + 4, self.position.y + 1),
            Point::new(self.position.x + 4, self.position.y + 2),
        )
        .into_styled(PrimitiveStyle::with_stroke(self.color, 1))
        .draw(display)?;

        Ok(())
    }

    pub fn bounding_box(&self) -> Rectangle {
        match self.r#type {
            SpriteType::Bluetooth => Rectangle::new(self.position, Size::new(5, 8)),
            SpriteType::LightbulbOn => Rectangle::new(
                Point::new(self.position.x - 1, self.position.y - 1),
                Size::new(8, 7),
            ),
            SpriteType::LightbulbOff => Rectangle::new(self.position, Size::new(5, 6)),
            SpriteType::House => Rectangle::new(self.position, Size::new(5, 6)),
            SpriteType::AlarmClock => Rectangle::new(self.position, Size::new(5, 6)),
            SpriteType::Music => Rectangle::new(self.position, Size::new(5, 7)),
        }
    }
}

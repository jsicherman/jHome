extern crate alloc;
use alloc::boxed::Box;

use embedded_graphics::{
    Drawable,
    mono_font::{MonoFont, MonoTextStyle, ascii::FONT_4X6},
    pixelcolor::Rgb888,
    prelude::{Dimensions, DrawTarget, Point, Primitive, RgbColor, Size},
    primitives::{Circle, Line, PrimitiveStyle, Rectangle, Styled},
    text::Text,
};
use esp_hal::time::{Duration, Instant};

use crate::drawing_core::animation::{AnimatedSceneObject, Animation};

/// A scene object which is composed of two or more other scene objects.
#[derive(Clone)]
pub struct CompoundSceneObject {
    pub(crate) front: SceneObject,
    pub(crate) back: Option<Box<SceneObject>>,
}

impl From<SceneObject> for CompoundSceneObject {
    fn from(obj: SceneObject) -> Self {
        Self::new(obj, None)
    }
}

impl CompoundSceneObject {
    pub fn new(front: SceneObject, back: Option<SceneObject>) -> Self {
        Self {
            front,
            back: back.map(Box::new),
        }
    }

    pub fn move_by<const WIDTH: u32, const HEIGHT: u32>(&mut self, dx: i32, dy: i32) {
        self.front.move_by::<WIDTH, HEIGHT>(dx, dy);
        if let Some(back) = &mut self.back {
            back.move_by::<WIDTH, HEIGHT>(dx, dy);
        }
    }
}

/// A drawable object with an associated state.
#[derive(Clone)]
pub struct StatefulObject<T: Clone> {
    object: T,
    visible: bool,
}

const FIXED_TEXT_LENGTH: usize = 32;

/// Text that can be drawn onto the canvas. Cannot exceed 32 characters.
#[derive(Clone)]
pub struct FixedWidthText {
    text: [u8; FIXED_TEXT_LENGTH],
    color: Rgb888,
    font: &'static MonoFont<'static>,
    position: Point,
}

impl FixedWidthText {
    pub fn new(text: &str, color: Rgb888, position: Point) -> Self {
        if text.len() > FIXED_TEXT_LENGTH {
            panic!("FixedWidthText cannot exceed {FIXED_TEXT_LENGTH} characters");
        }
        let mut fixed_text = [0u8; FIXED_TEXT_LENGTH];
        let bytes = text.as_bytes();
        let len = bytes.len().min(FIXED_TEXT_LENGTH);
        fixed_text[..len].copy_from_slice(&bytes[..len]);
        Self {
            text: fixed_text,
            color,
            position,
            font: &FONT_4X6,
        }
    }

    pub fn as_text<'a>(&'a self) -> Text<'a, MonoTextStyle<'a, Rgb888>> {
        self.into()
    }
}

impl From<&str> for FixedWidthText {
    fn from(s: &str) -> Self {
        Self::new(s, Rgb888::WHITE, Point::new(0, 0))
    }
}

impl<'a> From<&'a FixedWidthText> for Text<'a, MonoTextStyle<'a, Rgb888>> {
    fn from(val: &'a FixedWidthText) -> Self {
        let nul_range_end = val
            .text
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(val.text.len());

        let s = str::from_utf8(&val.text[..nul_range_end]).unwrap_or_default();
        let text_style = MonoTextStyle::new(val.font, val.color);
        Text::new(s, val.position, text_style)
    }
}

/// A sprite that can be drawn onto the canvas.
#[derive(Clone, Copy)]
pub struct Sprite {
    position: Point,
    color: Rgb888,
    r#type: SpriteType,
}

/// The type of sprite to draw.
#[derive(Clone, Copy)]
pub enum SpriteType {
    Bluetooth,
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
            SpriteType::Bluetooth => {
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
            }
        }

        Ok(())
    }

    pub fn bounding_box(&self) -> Rectangle {
        match self.r#type {
            SpriteType::Bluetooth => Rectangle::new(self.position, Size::new(8, 8)),
        }
    }
}

/// A scene object is an object that has known drawing behavior.
#[derive(Clone)]
pub enum SceneObject {
    Text(StatefulObject<FixedWidthText>),
    Sprite(StatefulObject<Sprite>),
    Rectangle(StatefulObject<Styled<Rectangle, PrimitiveStyle<Rgb888>>>),
    Circle(StatefulObject<Styled<Circle, PrimitiveStyle<Rgb888>>>),
    CompoundObject(Box<CompoundSceneObject>),
    AnimatedObject(Box<AnimatedSceneObject>),
}

impl From<&str> for SceneObject {
    fn from(s: &str) -> Self {
        SceneObject::Text(StatefulObject {
            object: FixedWidthText::from(s),
            visible: true,
        })
    }
}

impl From<Sprite> for SceneObject {
    fn from(sprite: Sprite) -> Self {
        SceneObject::Sprite(StatefulObject {
            object: sprite,
            visible: true,
        })
    }
}

impl From<FixedWidthText> for SceneObject {
    fn from(text: FixedWidthText) -> Self {
        SceneObject::Text(StatefulObject {
            object: text,
            visible: true,
        })
    }
}

impl SceneObject {
    /// Get the position of this scene object. For rectangles and circles, this is the
    /// top-left corner. For compound objects, this is the position of the front object.
    pub fn position(&self) -> Point {
        match self {
            Self::Text(text) => text.object.position,
            Self::Rectangle(rect) => rect.object.primitive.top_left,
            Self::Circle(circle) => circle.object.primitive.top_left,
            Self::CompoundObject(compound) => compound.front.position(),
            Self::AnimatedObject(object) => object.object.position(),
            Self::Sprite(sprite) => sprite.object.position(),
        }
    }

    /// Remove any animation from this object, leaving only the current state.
    pub fn remove_animation(&mut self) {
        let Self::AnimatedObject(inner) = self else {
            return;
        };

        inner.start_time = Instant::now();
        inner.tick::<{ u32::MAX }, { u32::MAX }>(Duration::ZERO);
        *self = inner.object.clone();
    }

    /// Add an animation to this object which lasts for the given duration. On completion,
    /// the provided callback will be called. If it returns `true`, the object will be
    /// removed from the scene. Otherwise, it will remain.
    pub fn animate<F: Fn() -> bool + Send + Sync + 'static>(
        &mut self,
        animation: Animation,
        duration: Duration,
        on_complete: F,
    ) -> &mut Self {
        *self = SceneObject::AnimatedObject(Box::new(AnimatedSceneObject::new(
            self.clone(),
            animation,
            duration,
            on_complete,
        )));

        self
    }

    /// Set whether this object is visible.
    pub fn set_visible(&mut self, visible: bool) -> &mut Self {
        match self {
            Self::Text(text) => {
                text.visible = visible;
            }
            Self::Sprite(sprite) => {
                sprite.visible = visible;
            }
            Self::Rectangle(rect) => {
                rect.visible = visible;
            }
            Self::Circle(circle) => {
                circle.visible = visible;
            }
            Self::CompoundObject(compound) => {
                compound.front.set_visible(visible);
                if let Some(back) = &mut compound.back {
                    back.set_visible(visible);
                }
            }
            Self::AnimatedObject(object) => {
                object.object.set_visible(visible);
            }
        }

        self
    }

    /// Set the text of this object. No-op if the object is not text.
    pub fn set_text(&mut self, text: &str) -> &mut Self {
        if let SceneObject::Text(t) = self {
            let mut fixed_text = [0u8; FIXED_TEXT_LENGTH];
            let bytes = text.as_bytes();
            let len = bytes.len().min(FIXED_TEXT_LENGTH);
            fixed_text[..len].copy_from_slice(&bytes[..len]);
            t.object.text = fixed_text;
        }

        self
    }

    /// Set the color of this object. This will update both stroke and fill colors,
    /// if present. For compound objects, this will set the color of all nested objects.
    pub fn set_color(&mut self, color: Rgb888) -> &mut Self {
        match self {
            SceneObject::AnimatedObject(object) => {
                object.object.set_color(color);
            }
            SceneObject::CompoundObject(object) => {
                object.front.set_color(color);
                if let Some(back) = &mut object.back {
                    back.set_color(color);
                }
            }
            SceneObject::Text(text) => {
                text.object.color = color;
            }
            SceneObject::Sprite(sprite) => {
                sprite.object.color = color;
            }
            SceneObject::Rectangle(rect) => {
                if let Some(fill) = &mut rect.object.style.fill_color {
                    *fill = color;
                }
                if let Some(stroke) = &mut rect.object.style.stroke_color {
                    *stroke = color;
                }
            }
            SceneObject::Circle(circle) => {
                if let Some(fill) = &mut circle.object.style.fill_color {
                    *fill = color;
                }
                if let Some(stroke) = &mut circle.object.style.stroke_color {
                    *stroke = color;
                }
            }
        }

        self
    }

    pub fn bounding_box(&self) -> Rectangle {
        match self {
            Self::Text(t) => t.object.as_text().bounding_box(),
            Self::Sprite(sprite) => sprite.object.bounding_box(),
            Self::Rectangle(r) => r.object.bounding_box(),
            Self::Circle(c) => c.object.bounding_box(),
            Self::CompoundObject(co) => {
                let b1 = co.front.bounding_box();
                if let Some(back_obj) = &co.back {
                    let b2 = back_obj.bounding_box();

                    let min_x = b1.top_left.x.min(b2.top_left.x);
                    let min_y = b1.top_left.y.min(b2.top_left.y);

                    let max_x = (b1.top_left.x + b1.size.width as i32)
                        .max(b2.top_left.x + b2.size.width as i32);
                    let max_y = (b1.top_left.y + b1.size.height as i32)
                        .max(b2.top_left.y + b2.size.height as i32);

                    Rectangle {
                        top_left: Point::new(min_x, min_y),
                        size: Size::new((max_x - min_x) as u32, (max_y - min_y) as u32),
                    }
                } else {
                    b1
                }
            }
            Self::AnimatedObject(object) => object.object.bounding_box(),
        }
    }

    pub fn set_position<const WIDTH: u32, const HEIGHT: u32>(&mut self, new_position: Point) {
        let current_position = self.position();
        let dx = new_position.x - current_position.x;
        let dy = new_position.y - current_position.y;
        self.move_by::<WIDTH, HEIGHT>(dx, dy);
    }

    pub fn move_by<const WIDTH: u32, const HEIGHT: u32>(&mut self, dx: i32, dy: i32) {
        let mut position = self.position();
        position.x += dx;
        position.y += dy;

        position.x = position.x.rem_euclid(WIDTH as i32);
        position.y = position.y.rem_euclid(HEIGHT as i32);

        match self {
            Self::Text(text) => {
                text.object.position = position;
            }
            Self::Sprite(sprite) => {
                sprite.object.position = position;
            }
            Self::Rectangle(rect) => {
                rect.object.primitive.top_left = position;
            }
            Self::Circle(circle) => {
                circle.object.primitive.top_left = position;
            }
            Self::CompoundObject(compound) => {
                compound.move_by::<WIDTH, HEIGHT>(dx, dy);
            }
            Self::AnimatedObject(object) => {
                object.object.move_by::<WIDTH, HEIGHT>(dx, dy);
            }
        }
    }
}

impl Drawable for SceneObject {
    type Color = Rgb888;
    type Output = ();

    fn draw<D>(&self, display: &mut D) -> Result<Self::Output, D::Error>
    where
        D: DrawTarget<Color = Self::Color>,
    {
        match self {
            Self::Text(text) => {
                if text.visible {
                    text.object.as_text().draw(display)?;
                }
                Ok(())
            }
            Self::Sprite(sprite) => {
                if sprite.visible {
                    sprite.object.draw(display)?;
                }
                Ok(())
            }
            Self::Rectangle(rect) => {
                if rect.visible {
                    rect.object.draw(display)?;
                }
                Ok(())
            }
            Self::Circle(circle) => {
                if circle.visible {
                    circle.object.draw(display)?;
                }
                Ok(())
            }
            Self::CompoundObject(compound) => {
                compound.front.draw(display)?;
                if let Some(back) = &compound.back {
                    back.draw(display)?;
                }
                Ok(())
            }
            Self::AnimatedObject(object) => object.object.draw(display),
        }
    }
}

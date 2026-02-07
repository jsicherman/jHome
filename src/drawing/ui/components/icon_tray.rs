use embedded_graphics::{
    pixelcolor::Rgb888,
    prelude::{DrawTarget, Point, Size},
    primitives::Rectangle,
};
use esp_hal::time::Duration;

use crate::drawing::{core::sprites::Sprite, ui::UiComponent};

#[derive(Clone)]
pub struct IconTray<const N: usize> {
    icons: [Option<Sprite>; N],
    visible: bool,
    position: Point,
    spacing: u32,
    direction: Direction,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Direction {
    Horizontal,
    Vertical,
}

impl<const N: usize> IconTray<N> {
    pub fn new(position: Point, spacing: u32, direction: Direction) -> Self {
        Self {
            icons: [None; N],
            visible: true,
            position,
            spacing,
            direction,
        }
    }

    pub fn horizontal(position: Point, spacing: u32) -> Self {
        Self::new(position, spacing, Direction::Horizontal)
    }

    pub fn vertical(position: Point, spacing: u32) -> Self {
        Self::new(position, spacing, Direction::Vertical)
    }

    pub fn set_icon(&mut self, index: usize, icon: Option<Sprite>) {
        if index >= self.icons.len() {
            return;
        }

        self.icons[index] = icon.map(|mut sprite| {
            sprite.position = self.calculate_position(index);
            sprite
        });
    }

    pub fn add_icon(&mut self, icon: Sprite) -> Option<usize> {
        let index = self.icons.iter().position(|slot| slot.is_none())?;
        self.set_icon(index, Some(icon));
        Some(index)
    }

    pub fn remove_icon(&mut self, index: usize) {
        self.set_icon(index, None);
    }

    pub fn clear(&mut self) {
        self.icons = [None; N];
    }

    pub fn get_icon(&self, index: usize) -> Option<&Sprite> {
        self.icons.get(index).and_then(|opt| opt.as_ref())
    }

    pub fn get_icon_mut(&mut self, index: usize) -> Option<&mut Sprite> {
        self.icons.get_mut(index).and_then(|opt| opt.as_mut())
    }

    pub fn icon_count(&self) -> usize {
        self.icons.iter().filter(|icon| icon.is_some()).count()
    }

    pub fn is_full(&self) -> bool {
        self.icons.iter().all(|icon| icon.is_some())
    }

    pub fn is_empty(&self) -> bool {
        self.icons.iter().all(|icon| icon.is_none())
    }

    fn calculate_position(&self, index: usize) -> Point {
        let offset = self.calculate_offset(index);

        match self.direction {
            Direction::Horizontal => Point::new(self.position.x + offset, self.position.y),
            Direction::Vertical => Point::new(self.position.x, self.position.y + offset),
        }
    }

    fn calculate_offset(&self, index: usize) -> i32 {
        let mut offset = 0i32;

        for i in 0..index {
            if let Some(prev_sprite) = &self.icons[i] {
                let size = match self.direction {
                    Direction::Horizontal => prev_sprite.bounding_box().size.width,
                    Direction::Vertical => prev_sprite.bounding_box().size.height,
                };
                offset += size as i32 + self.spacing as i32;
            }
        }

        offset
    }

    pub fn reflow(&mut self) {
        let icons_copy = self.icons;
        for (index, icon) in icons_copy.iter().enumerate() {
            if let Some(sprite) = icon {
                self.set_icon(index, Some(*sprite));
            }
        }
    }

    pub fn position(&self) -> Point {
        self.position
    }

    pub fn set_spacing(&mut self, spacing: u32) {
        self.spacing = spacing;
        self.reflow();
    }

    pub fn hits(&self, point: Point) -> Option<usize> {
        self.icons
            .iter()
            .enumerate()
            .find(|(_, icon)| {
                icon.as_ref()
                    .map(|sprite| sprite.bounding_box().contains(point))
                    .unwrap_or(false)
            })
            .map(|(index, _)| index)
    }
}

impl<const N: usize> UiComponent for IconTray<N> {
    fn update(&mut self, _dt: Duration) {
        // Could be used for icon animations in the future
    }

    fn draw<D: DrawTarget<Color = Rgb888>>(&self, target: &mut D) -> Result<(), D::Error> {
        if !self.visible {
            return Ok(());
        }

        for icon in self.icons.iter().flatten() {
            icon.draw(target)?;
        }

        Ok(())
    }

    fn bounds(&self) -> Rectangle {
        if self.is_empty() {
            return Rectangle::new(self.position, Size::zero());
        }

        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;

        for icon in self.icons.iter().flatten() {
            let bounds = icon.bounding_box();
            min_x = min_x.min(bounds.top_left.x);
            min_y = min_y.min(bounds.top_left.y);

            if let Some(bottom_right) = bounds.bottom_right() {
                max_x = max_x.max(bottom_right.x);
                max_y = max_y.max(bottom_right.y);
            }
        }

        Rectangle::with_corners(Point::new(min_x, min_y), Point::new(max_x, max_y))
    }

    fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    fn is_visible(&self) -> bool {
        self.visible
    }

    fn set_position(&mut self, position: Point) {
        self.position = position;
        self.reflow();
    }

    fn set_color(&mut self, color: Rgb888) {
        for icon in self.icons.iter_mut().flatten() {
            icon.color = color;
        }
    }
}

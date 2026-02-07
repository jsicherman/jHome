use embedded_graphics::prelude::Point;

#[derive(Debug, Clone, Copy)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub struct TouchPoint {
    id: u8,
    x: u16,
    y: u16,
}

impl TouchPoint {
    pub fn new(id: u8, x: u16, y: u16) -> Self {
        Self { id, x, y }
    }
    pub const fn id(&self) -> u8 {
        self.id
    }
    pub const fn x(&self) -> u16 {
        self.x
    }
    pub const fn y(&self) -> u16 {
        self.y
    }
    pub const fn position(&self) -> Point {
        Point::new(self.x as i32, self.y as i32)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TouchEvent {
    point: TouchPoint,
    action: TouchAction,
}

impl TouchEvent {
    pub fn new(point: TouchPoint, action: TouchAction) -> Self {
        Self { point, action }
    }
    pub const fn point(&self) -> TouchPoint {
        self.point
    }
    pub const fn action(&self) -> TouchAction {
        self.action
    }
    pub const fn position(&self) -> Point {
        self.point.position()
    }
}

#[derive(Debug, Clone, Copy)]
pub enum TouchAction {
    Down,
    Move,
    Up,
}

use embedded_graphics::prelude::Point;

pub mod animation;
pub mod canvas;
pub mod drawable;
pub mod sprites;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
#[repr(u8)]
pub enum Origin {
    TopLeft = 0,
    TopRight = 1,
    BottomLeft = 2,
    BottomRight = 3,
}

impl From<u8> for Origin {
    fn from(value: u8) -> Self {
        Self::from_u8(value)
    }
}

impl Origin {
    pub const fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::TopLeft,
            1 => Self::TopRight,
            2 => Self::BottomLeft,
            3 => Self::BottomRight,
            _ => panic!("Invalid origin"),
        }
    }

    pub const fn to_point(self) -> Point {
        match self {
            Self::TopLeft => Point::new(0, 0),
            Self::TopRight => Point::new(-1, 0),
            Self::BottomLeft => Point::new(0, -1),
            Self::BottomRight => Point::new(-1, -1),
        }
    }

    pub const fn transform(&self, x: u32, y: u32, width: u32, height: u32) -> (u32, u32) {
        match self {
            Self::TopLeft => (x, y),
            Self::TopRight => (width - 1 - x, y),
            Self::BottomLeft => (x, height - 1 - y),
            Self::BottomRight => (width - 1 - x, height - 1 - y),
        }
    }
}

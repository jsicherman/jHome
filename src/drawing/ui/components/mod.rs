use crate::drawing::ui::components::icon_tray::IconTray;
use crate::drawing::{core::drawable::SceneObject, ui::UiComponent};
use embedded_graphics::{
    pixelcolor::Rgb888,
    prelude::{DrawTarget, Point},
    primitives::Rectangle,
};
use esp_hal::time::Duration;

pub mod icon_tray;

macro_rules! delegate_ui_component {
    ($enum_name:ident { $($variant:ident($type:ty)),* $(,)? }) => {
        impl UiComponent for $enum_name {
            fn update(&mut self, dt: Duration) {
                match self {
                    $(Self::$variant(inner) => inner.update(dt),)*
                }
            }

            fn draw<D: DrawTarget<Color = Rgb888>>(&self, target: &mut D) -> Result<(), D::Error> {
                match self {
                    $(Self::$variant(inner) => inner.draw(target)?,)*
                }
                Ok(())
            }

            fn bounds(&self) -> Rectangle {
                match self {
                    $(Self::$variant(inner) => inner.bounds(),)*
                }
            }

            fn set_position(&mut self, position: Point) {
                match self {
                    $(Self::$variant(inner) => inner.set_position(position),)*
                }
            }

            fn set_visible(&mut self, visible: bool) {
                match self {
                    $(Self::$variant(inner) => inner.set_visible(visible),)*
                }
            }

            fn set_color(&mut self, color: Rgb888) {
                match self {
                    $(Self::$variant(inner) => inner.set_color(color),)*
                }
            }

            fn is_visible(&self) -> bool {
                match self {
                    $(Self::$variant(inner) => inner.is_visible(),)*
                }
            }
        }

        $(
            impl From<$type> for $enum_name {
                fn from(val: $type) -> Self {
                    $enum_name::$variant(val)
                }
            }

            impl From<$type> for SceneObject {
                fn from(val: $type) -> Self {
                    let component: $enum_name = val.into();
                    SceneObject::UiComponent(component)
                }
            }
        )*
    };
}

#[derive(Clone)]
pub enum UiComponentType {
    IconTray(IconTray<6>),
}

delegate_ui_component!(UiComponentType {
    IconTray(IconTray<6>),
});

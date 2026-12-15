//! The taskbar's window menu, opened from a caption by the compositor.

use super::{action_icon, terminate_identifiers, window_menu_rows};
use crate::catcher::{self, Reach};
use crate::theme::bar_at_top;
use crate::ui::{MenuLine, popup_menu_sized};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use serde_json::{Value, json};
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq)]
struct Request {
    window: String,
    output: String,
    point: (f32, f32),
    tiled: bool,
    can_float: bool,
    can_move: bool,
    can_maximize: bool,
    can_restore: bool,
}

impl Request {
    fn parse(value: &Value) -> Option<Self> {
        let name = |key| value[key].as_str().filter(|name| !name.is_empty());
        let coordinate = |key| {
            let point = value[key].as_f64()? as f32;
            point.is_finite().then_some(point)
        };
        Some(Self {
            window: name("window")?.to_owned(),
            output: name("output")?.to_owned(),
            point: (coordinate("x")?, coordinate("y")?),
            tiled: value["tiled"] == true,
            can_float: value["canFloat"] == true,
            can_move: value["canMove"] == true,
            can_maximize: value["canMaximize"] == true,
            can_restore: value["canRestore"] == true,
        })
    }

    fn lines(&self) -> Vec<MenuLine> {
        let item = |label, action, icon| {
            let window = self.window.clone();
            MenuLine::item(label, move || send(&window, action))
                .icon_with_fallback(icon, action_icon("window"))
        };
        let mut lines = vec![
            item("Restore", "restore", "window-restore").enabled(self.can_restore),
            item("Minimize", "minimize", "window-minimize"),
            item("Maximize", "maximize", "window-maximize").enabled(self.can_maximize),
            MenuLine::separator(),
            item("Move left", "left", "go-previous").enabled(self.can_move),
            item("Move right", "right", "go-next").enabled(self.can_move),
        ];
        if self.can_float {
            let label = if self.tiled { "Float" } else { "Tile" };
            lines.push(item(label, "float", "window-restore"));
        }
        let close = self.window.clone();
        let terminate = self.window.clone();
        window_menu_rows(
            lines,
            true,
            false,
            move || send(&close, "close"),
            move || terminate_identifiers(vec![terminate.clone()]),
        )
    }
}

fn send(window: &str, action: &str) {
    crate::compositor::send(
        "windowMenuAction",
        json!({ "window": window, "action": action }),
    );
}

fn request() -> &'static SharedSignal<Option<Request>> {
    static REQUEST: OnceLock<SharedSignal<Option<Request>>> = OnceLock::new();
    REQUEST.get_or_init(|| shared_signal(None))
}

/// Updates the menu from the compositor's socket thread.
pub(crate) fn title_menu_event(payload: Option<&Value>) {
    request().set(payload.and_then(Request::parse));
}

fn close() {
    request().set(None);
}

pub(super) fn open(output: &Output) {
    let name = output.name.clone();
    let removing = name.clone();
    let current = memo(move || {
        request().with(|request| request.as_ref().filter(|menu| menu.output == name).cloned())
    });
    on_cleanup(move || {
        if untrack(|| request().with(|menu| menu.as_ref().is_some_and(|m| m.output == removing))) {
            close();
        }
    });
    let layer = open_layer(
        LayerOptions::new()
            .layer(Layer::Overlay)
            .anchor(Anchor::ALL)
            .exclusive(Exclusive::None)
            .keyboard(Keyboard::None)
            .input_region(InputRegion::Empty)
            .output(output)
            .namespace("no_blur"),
        {
            let output = output.clone();
            move || view(output, current)
        },
    );
    effect(move || {
        let open = current.with(Option::is_some);
        layer.set_input_region(if open {
            InputRegion::Full
        } else {
            InputRegion::Empty
        });
        layer.set_keyboard(if open {
            Keyboard::Exclusive
        } else {
            Keyboard::None
        });
    });
    // Clicks on the bar or on another output also dismiss the menu.
    catcher::claim(move |_| current.with(Option::is_some), Reach::Screen, close);
}

fn menu_origin(point: f32, size: f32, limit: f32) -> f32 {
    let origin = if point + size > limit && point >= size {
        point - size
    } else {
        point
    };
    origin.clamp(0.0, (limit - size).max(0.0))
}

fn view(output: Output, current: Memo<Option<Request>>) -> Div {
    let work = signal((0.0_f32, 0.0_f32));
    let size = signal((0.0_f32, 0.0_f32));
    let at = signal(None::<RectI>);
    effect(move || {
        let Some((x, y)) = current.with(|menu| menu.as_ref().map(|menu| menu.point)) else {
            size.set_if_changed((0.0, 0.0));
            at.set_if_changed(None);
            return;
        };
        let (width, height) = work.get();
        if width <= 0.0 || height <= 0.0 {
            at.set_if_changed(None);
            return;
        }
        let above = if bar_at_top() {
            let screen = output
                .current()
                .map_or(output.logical_size, |o| o.logical_size);
            (screen.height as f32 - height).max(0.0)
        } else {
            0.0
        };
        let (menu_width, menu_height) = size.get();
        let scale = window_scale().as_f32();
        let x = (menu_origin(x, menu_width, width) * scale).round() as i32;
        let y = (menu_origin(y - above, menu_height, height) * scale).round() as i32;
        at.set_if_changed(Some(RectI::new(x, y - 1, 1, 1)));
    });
    let root = node_ref();
    div()
        .size_full()
        .relative()
        .on_resized(move |w, h| work.set_if_changed((w, h)))
        .focusable()
        .node_ref(root)
        .on_key_down(move |event| {
            if event.key == Key::Named(NamedKey::Escape) {
                close();
                event.prevent_default();
            }
        })
        .child(
            div()
                .absolute()
                .inset(0.0)
                .on_pointer_down(move |_| close())
                .on_aux_click(move |_| close()),
        )
        .child(popup_menu_sized(
            move || current.with(Option::is_some) && at.with(Option::is_some),
            close,
            MenuOptions::new().at(at).kind(PopupKind::Bubble),
            move || current.with(|menu| menu.as_ref().map(Request::lines).unwrap_or_default()),
            move |w, h| {
                size.set_if_changed((w, h));
                root.focus();
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_uses_output_coordinates_and_requires_a_window() {
        let value = json!({
            "window": "window-1", "output": "DP-1", "x": 20.25, "y": 45.0, "canMove": true
        });
        let request = Request::parse(&value).unwrap();
        assert_eq!(request.point, (20.25, 45.0));
        assert!(request.can_move);
        assert!(Request::parse(&json!({"output": "DP-1", "x": 0, "y": 0})).is_none());
    }

    #[test]
    fn the_menu_flips_and_stays_inside_the_work_area() {
        assert_eq!(menu_origin(800.0, 220.0, 900.0), 580.0);
        assert_eq!(menu_origin(-40.0, 220.0, 900.0), 0.0);
        assert_eq!(menu_origin(60.0, 220.0, 180.0), 0.0);
    }
}

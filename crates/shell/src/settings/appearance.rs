use super::{Settings, change, settings};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Look {
    Aero,
    #[default]
    Modus,
    I3,
}

impl Look {
    pub fn label(self) -> &'static str {
        match self {
            Self::Aero => "Aero",
            Self::Modus => "Modus",
            Self::I3 => "i3",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Aero => "aero",
            Self::Modus => "modus",
            Self::I3 => "i3",
        }
    }

    pub(super) fn parse(value: &Value) -> Option<Self> {
        [Self::Aero, Self::Modus, Self::I3]
            .into_iter()
            .find(|look| value == look.key())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Frames,
    Bar,
    Start,
    Launcher,
    Controls,
    Applications,
}

const PARTS: [(&str, Part); 6] = [
    ("frames", Part::Frames),
    ("bar", Part::Bar),
    ("start", Part::Start),
    ("launcher", Part::Launcher),
    ("controls", Part::Controls),
    ("applications", Part::Applications),
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Choices([Option<Look>; PARTS.len()]);

impl Choices {
    fn set(&mut self, part: Part, look: Option<Look>) {
        self.0[part as usize] = look;
    }

    pub(super) fn from_json(value: &Value) -> Self {
        let mut choices = Self::default();
        for (key, part) in PARTS {
            choices.set(part, Look::parse(&value[key]));
        }
        choices
    }

    pub(super) fn to_json(self) -> Value {
        Value::Object(
            PARTS
                .into_iter()
                .filter_map(|(key, part)| {
                    self.0[part as usize].map(|look| (key.to_owned(), Value::from(look.key())))
                })
                .collect(),
        )
    }
}

impl Settings {
    fn look(&self, part: Part) -> Look {
        if let Some(look) = self.choices.0[part as usize] {
            return look;
        }
        match part {
            Part::Frames | Part::Bar if self.tiling => Look::I3,
            _ => self.theme,
        }
    }
}

pub fn preset() -> Look {
    settings().with(|s| s.theme)
}

pub fn set_preset(look: Look) {
    change(|s| {
        s.theme = look;
        s.choices = Choices::default();
    });
}

pub fn choice(part: Part) -> Option<Look> {
    settings().with(|s| s.choices.0[part as usize])
}

pub fn set_choice(part: Part, look: Option<Look>) {
    change(|s| s.choices.set(part, look));
}

pub fn resolved(part: Part) -> Look {
    settings().with(|s| s.look(part))
}

pub fn reset_choices() {
    change(|s| s.choices = Choices::default());
}

pub fn set_modus_accent(value: &str) {
    let accent = super::TilingColors::parse_color(value).unwrap_or_default();
    change(|s| s.modus_accent = accent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mode_defaults_do_not_replace_explicit_styles() {
        let mut s = Settings::from_json(&json!({
            "theme": "aero", "tiling": true,
            "appearance": {"frames": "modus", "launcher": "i3", "bar": "unknown"}
        }));
        assert_eq!(s.look(Part::Frames), Look::Modus);
        assert_eq!(s.look(Part::Bar), Look::I3);
        assert_eq!(s.look(Part::Start), Look::Aero);
        s.tiling = false;
        let restored = Settings::from_json(&s.to_json());
        assert_eq!(restored.look(Part::Bar), Look::Aero);
        assert_eq!(restored.look(Part::Launcher), Look::I3);
        assert_eq!(restored.look(Part::Frames), Look::Modus);
    }

    #[test]
    fn i3_works_without_tiling() {
        let s = Settings::from_json(&json!({"theme":"i3"}));
        assert!(!s.tiling);
        for (_, part) in PARTS {
            assert_eq!(s.look(part), Look::I3);
        }
    }
}

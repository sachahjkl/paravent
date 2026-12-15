use serde_json::{Value, json};

pub const SPEED_MIN: f32 = 0.25;
pub const SPEED_MAX: f32 = 3.0;
pub const SPEED_STEP: f32 = 0.25;

pub fn speed(value: f64) -> f64 {
    if !value.is_finite() {
        return 1.0;
    }
    let step = f64::from(SPEED_STEP);
    ((value.clamp(f64::from(SPEED_MIN), f64::from(SPEED_MAX)) / step).round()) * step
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Off,
    Quick,
    Classic,
    Glide,
    Custom,
}

impl Preset {
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::Quick,
        Self::Classic,
        Self::Glide,
        Self::Custom,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Quick => "Quick",
            Self::Classic => "Classic",
            Self::Glide => "Glide",
            Self::Custom => "Custom",
        }
    }

    fn transition(self, event: Event) -> Transition {
        let classic = Transition {
            duration: match event {
                Event::Open | Event::Close => 110.0,
                Event::Minimize | Event::Restore => 130.0,
                Event::Rearrange | Event::Workspace => 160.0,
            },
            opacity: 0.0,
            scale: 1.0,
            translate_x: 0.0,
            translate_y: match event {
                Event::Open | Event::Close => 0.1,
                Event::Minimize | Event::Restore => 0.25,
                Event::Rearrange | Event::Workspace => 0.0,
            },
            origin_x: 0.5,
            origin_y: 0.5,
            curve: if event.exits() {
                [0.4, 0.0, 1.0, 1.0]
            } else {
                [0.0, 0.0, 0.6, 1.0]
            },
        };
        match self {
            Self::Off => Transition {
                duration: 0.0,
                ..classic
            },
            Self::Quick => Transition {
                duration: 95.0,
                translate_y: 0.0,
                ..classic
            },
            Self::Classic => classic,
            Self::Glide | Self::Custom => Transition {
                duration: 230.0,
                scale: 0.96,
                translate_x: -0.1,
                translate_y: 0.0,
                curve: [0.22, 0.3, 0.36, 1.0],
                ..classic
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Open,
    Close,
    Minimize,
    Restore,
    Rearrange,
    Workspace,
}

impl Event {
    pub const ALL: [Self; 6] = [
        Self::Open,
        Self::Close,
        Self::Minimize,
        Self::Restore,
        Self::Rearrange,
        Self::Workspace,
    ];

    const fn key(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Close => "close",
            Self::Minimize => "minimize",
            Self::Restore => "restore",
            Self::Rearrange => "rearrange",
            Self::Workspace => "workspace",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Close => "Close",
            Self::Minimize => "Minimise",
            Self::Restore => "Restore",
            Self::Rearrange => "Rearrange",
            Self::Workspace => "Change workspace",
        }
    }

    pub const fn exits(self) -> bool {
        matches!(self, Self::Close | Self::Minimize)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    pub duration: f32,
    pub opacity: f32,
    pub scale: f32,
    pub translate_x: f32,
    pub translate_y: f32,
    pub origin_x: f32,
    pub origin_y: f32,
    pub curve: [f32; 4],
}

impl Transition {
    pub fn duration_at(self, speed: f64) -> u64 {
        if speed == 0.0 {
            return 0;
        }
        (f64::from(self.duration) / speed).round() as u64
    }

    fn to_json(self, duration: u64) -> Value {
        json!({
            "durationMs": duration, "opacity": self.opacity, "scale": self.scale,
            "translateX": self.translate_x, "translateY": self.translate_y,
            "originX": self.origin_x, "originY": self.origin_y, "curve": self.curve,
        })
    }

    fn from_json(v: &Value, mut fallback: Self) -> Self {
        let number = |value: &Value, min, max| {
            value
                .as_f64()
                .filter(|x| x.is_finite())
                .map(|x| x.clamp(min, max) as f32)
        };
        let field = |key, min, max, default| number(&v[key], min, max).unwrap_or(default);
        fallback.duration = field("durationMs", 0.0, 1000.0, fallback.duration);
        fallback.opacity = field("opacity", 0.0, 1.0, fallback.opacity);
        fallback.scale = field("scale", 0.1, 2.0, fallback.scale);
        fallback.translate_x = field("translateX", -1.0, 1.0, fallback.translate_x);
        fallback.translate_y = field("translateY", -1.0, 1.0, fallback.translate_y);
        fallback.origin_x = field("originX", 0.0, 1.0, fallback.origin_x);
        fallback.origin_y = field("originY", 0.0, 1.0, fallback.origin_y);
        if let Some(curve) = v["curve"].as_array() {
            for (index, (point, value)) in fallback.curve.iter_mut().zip(curve).enumerate() {
                let (min, max) = if index % 2 == 0 {
                    (0.0, 1.0)
                } else {
                    (-1.0, 2.0)
                };
                *point = number(value, min, max).unwrap_or(*point);
            }
        }
        fallback
    }

    pub fn progress(self, time: f32) -> f32 {
        if time <= 0.0 || time >= 1.0 {
            return time.clamp(0.0, 1.0);
        }
        let coordinate = |t: f32, a, b| {
            let u = 1.0 - t;
            3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
        };
        let [x1, y1, x2, y2] = self.curve;
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..16 {
            let t = (low + high) * 0.5;
            if coordinate(t, x1, x2) < time {
                low = t;
            } else {
                high = t;
            }
        }
        coordinate((low + high) * 0.5, y1, y2)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub preset: Preset,
    pub speed: f64,
    custom: Option<[Transition; Event::ALL.len()]>,
}

impl Profile {
    pub const fn new(preset: Preset) -> Self {
        Self {
            preset,
            speed: 1.0,
            custom: None,
        }
    }

    pub fn select(&mut self, preset: Preset) {
        if preset == Preset::Custom && self.custom.is_none() {
            let seed = if self.preset == Preset::Off {
                Preset::Glide
            } else {
                self.preset
            };
            self.custom = Some(Event::ALL.map(|event| seed.transition(event)));
        }
        self.preset = preset;
    }

    pub fn transition(&self, event: Event) -> Transition {
        if self.preset == Preset::Custom
            && let Some(custom) = &self.custom
        {
            return custom[event as usize];
        }
        self.preset.transition(event)
    }

    pub fn set_transition(&mut self, event: Event, update: impl FnOnce(&mut Transition)) {
        self.select(Preset::Custom);
        if let Some(custom) = &mut self.custom {
            update(&mut custom[event as usize]);
        }
    }

    pub fn reset_event(&mut self, event: Event, default: Preset) {
        self.set_transition(event, |transition| *transition = default.transition(event));
    }

    pub fn effective_speed(&self, enabled: bool) -> f64 {
        if enabled && self.preset != Preset::Off {
            self.speed
        } else {
            0.0
        }
    }

    pub fn resolved_json(&self, enabled: bool) -> Value {
        let speed = self.effective_speed(enabled);
        let mut profile = json!({ "classic": self.preset == Preset::Classic, "speed": speed });
        for event in Event::ALL {
            let transition = self.transition(event);
            profile[event.key()] = transition.to_json(transition.duration_at(speed));
        }
        profile
    }

    pub fn from_json(v: &Value, default: Preset) -> Self {
        let preset = Preset::ALL
            .into_iter()
            .find(|preset| v["preset"] == preset.label())
            .unwrap_or(default);
        let custom = v["custom"].is_object().then(|| {
            Event::ALL.map(|event| {
                Transition::from_json(&v["custom"][event.key()], Preset::Glide.transition(event))
            })
        });
        Self {
            preset,
            speed: v["speed"]
                .as_f64()
                .filter(|x| x.is_finite())
                .map_or(1.0, speed),
            custom,
        }
    }

    pub fn to_json(&self) -> Value {
        let mut profile = json!({ "preset": self.preset.label() });
        if let Some(custom) = self.custom {
            profile["custom"] = Value::Object(
                Event::ALL
                    .into_iter()
                    .zip(custom)
                    .map(|(event, transition)| {
                        (
                            event.key().into(),
                            transition.to_json(transition.duration.round() as u64),
                        )
                    })
                    .collect(),
            );
        }
        profile
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_speed_and_system_animation_preference() {
        let mut desktop = Profile::new(Preset::Classic);
        desktop.speed = 2.0;
        assert_eq!(desktop.resolved_json(true)["open"]["durationMs"], 55);
        assert_eq!(desktop.resolved_json(true)["minimize"]["durationMs"], 65);
        assert_eq!(desktop.resolved_json(false)["open"]["durationMs"], 0);
        assert_eq!(desktop.resolved_json(true)["open"]["durationMs"], 55);
        let tiling = Profile::new(Preset::Off);
        assert_eq!(tiling.resolved_json(true)["speed"].as_f64(), Some(0.0));
        assert_eq!(tiling.resolved_json(true)["workspace"]["durationMs"], 0);
    }

    #[test]
    fn keeps_custom_events_when_changing_presets_and_reloading() {
        let mut profile = Profile::new(Preset::Quick);
        profile.set_transition(Event::Open, |open| open.duration = 321.0);
        assert_eq!(profile.transition(Event::Close).duration, 95.0);
        profile.select(Preset::Off);
        assert_eq!(profile.transition(Event::Open).duration, 0.0);
        let mut profile = Profile::from_json(&profile.to_json(), Preset::Off);
        profile.select(Preset::Custom);
        assert_eq!(profile.transition(Event::Open).duration, 321.0);
        profile.reset_event(Event::Open, Preset::Classic);
        assert_eq!(profile.transition(Event::Open).duration, 110.0);
        assert_eq!(profile.transition(Event::Close).duration, 95.0);
    }

    #[test]
    fn constrains_curve_time_and_ignores_invalid_numbers() {
        let profile = Profile::from_json(
            &json!({
                "preset": "Custom", "speed": -3,
                "custom": { "open": { "curve": [-1, -0.5, 3, 1.5], "opacity": "NaN" } }
            }),
            Preset::Classic,
        );
        let open = profile.transition(Event::Open);
        assert_eq!(profile.speed, 0.25);
        assert_eq!(open.opacity, 0.0);
        assert_eq!(open.curve, [0.0, -0.5, 1.0, 1.5]);
        assert_eq!(open.progress(0.0), 0.0);
        assert!((open.progress(0.5) - 0.5).abs() < 0.001);
        assert_eq!(open.progress(1.0), 1.0);
    }
}

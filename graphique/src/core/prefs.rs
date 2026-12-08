use serde_json::{json, Map, Value};

use super::i18n::Lang;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Look {
    #[default]
    Pixel,

    Sharp,
}

impl Look {
    pub fn code(self) -> &'static str {
        match self {
            Look::Pixel => "pixel",
            Look::Sharp => "sharp",
        }
    }

    pub fn from_code(code: &str) -> Option<Look> {
        match code {
            "pixel" => Some(Look::Pixel),
            "sharp" => Some(Look::Sharp),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub look: Look,

    pub pixel: i32,

    pub ui_scale: u8,
    pub lang: Lang,
}

impl Default for Preferences {
    fn default() -> Self {
        Preferences {
            look: Look::Pixel,
            pixel: 2,
            ui_scale: 1,
            lang: Lang::Fr,
        }
    }
}

pub const FILE_NAME: &str = "preferences.json";

impl Preferences {
    pub fn to_json(&self) -> String {
        let v = json!({
            "look": self.look.code(),
            "pixel": self.pixel,
            "ui_scale": self.ui_scale,
            "lang": self.lang.code(),
        });
        let mut s = serde_json::to_string_pretty(&v).unwrap_or_default();
        s.push('\n');
        s
    }

    pub fn from_json(text: &str) -> Preferences {
        let mut p = Preferences::default();
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(text) else {
            return p;
        };
        p.update(&map);
        p
    }

    fn update(&mut self, map: &Map<String, Value>) {
        if let Some(l) = map
            .get("look")
            .and_then(Value::as_str)
            .and_then(Look::from_code)
        {
            self.look = l;
        }
        if let Some(n) = map.get("pixel").and_then(Value::as_i64) {
            if (1..=4).contains(&n) {
                self.pixel = n as i32;
            }
        }
        if let Some(n) = map.get("ui_scale").and_then(Value::as_i64) {
            if (1..=2).contains(&n) {
                self.ui_scale = n as u8;
            }
        }
        if let Some(l) = map
            .get("lang")
            .and_then(Value::as_str)
            .and_then(Lang::from_code)
        {
            self.lang = l;
        }
    }
}

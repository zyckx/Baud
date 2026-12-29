use crate::platform;
use gpui::{App, Global};
use serial_core::Format;
use serial_io::Settings;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub settings: Settings,
    pub dark: bool,
    pub monitor: Format,
    pub show_time: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            dark: false,
            monitor: Format::Utf8,
            show_time: true,
        }
    }
}

impl Global for Preferences {}

pub fn load<T: serde::de::DeserializeOwned>(key: &str) -> Result<Option<T>, String> {
    platform::load_local(key)?
        .map(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
        .transpose()
}
pub fn save(key: &str, value: &impl serde::Serialize) -> Result<(), String> {
    let json = serde_json::to_string(value).map_err(|e| e.to_string())?;
    platform::save_local(key, &json)
}
impl Preferences {
    pub fn update(cx: &mut App, change: impl FnOnce(&mut Self)) -> Result<(), String> {
        let prefs = cx.global_mut::<Self>();
        change(prefs);
        save("preferences", prefs)
    }
}

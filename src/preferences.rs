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
    pub motion: bool,
    pub log_font: u8,
    pub sizes: bool,
    pub wrap: bool,
    #[cfg(not(target_family = "wasm"))]
    pub auto_updates: bool,
    #[cfg(not(target_family = "wasm"))]
    pub auto_download: bool,
    #[cfg(not(target_family = "wasm"))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped_update: Option<String>,
    #[cfg(not(target_family = "wasm"))]
    pub last_update_check: i64,
    #[cfg(not(target_family = "wasm"))]
    pub bars: std::collections::BTreeMap<String, Vec<ToolSlot>>,
    #[cfg(not(target_family = "wasm"))]
    #[serde(skip)]
    pub pin_limit: usize,
}

#[cfg(not(target_family = "wasm"))]
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ToolSlot {
    pub id: String,
    pub enabled: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            dark: false,
            monitor: Format::Utf8,
            show_time: true,
            motion: true,
            log_font: 15,
            sizes: false,
            wrap: true,
            #[cfg(not(target_family = "wasm"))]
            auto_updates: false,
            #[cfg(not(target_family = "wasm"))]
            auto_download: false,
            #[cfg(not(target_family = "wasm"))]
            skipped_update: None,
            #[cfg(not(target_family = "wasm"))]
            last_update_check: 0,
            #[cfg(not(target_family = "wasm"))]
            bars: ["terminal", "wave", "flash"]
                .into_iter()
                .map(|page| (page.into(), Self::default_bar(page)))
                .collect(),
            #[cfg(not(target_family = "wasm"))]
            pin_limit: usize::MAX,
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
    #[cfg(not(target_family = "wasm"))]
    pub fn default_bar(page: &str) -> Vec<ToolSlot> {
        let tools: &[&str] = match page {
            "terminal" => &[
                "find",
                "logPause",
                "look",
                "exportLog",
                "clear",
                "drawerToggle",
                "helpKeys",
            ],
            "wave" => &["look", "holdWave", "csv", "helpKeys"],
            _ => &["look", "fvDownload", "fvClear", "helpKeys"],
        };
        tools
            .iter()
            .map(|&id| ToolSlot {
                id: id.into(),
                enabled: matches!(id, "find" | "logPause" | "look"),
            })
            .collect()
    }

    #[cfg(not(target_family = "wasm"))]
    pub fn pinned(&self, page: &str, id: &str) -> bool {
        self.bars[page]
            .iter()
            .filter(|slot| slot.enabled)
            .take(self.pin_limit)
            .any(|slot| slot.id == id)
    }

    pub fn update(cx: &mut App, change: impl FnOnce(&mut Self)) -> Result<(), String> {
        let prefs = cx.global_mut::<Self>();
        change(prefs);
        save("preferences", prefs)
    }
}

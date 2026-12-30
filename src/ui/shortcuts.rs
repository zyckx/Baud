use gpui::{App, KeyBinding};
#[cfg(not(target_family = "wasm"))]
gpui::actions!(baud, [OpenPort, DisconnectPort]);

gpui::actions!(
    baud,
    [
        FindLog,
        CopyVisible,
        ToggleComposer,
        SendOrStop,
        SavePreset,
        PickCommand,
        CloseCommandFilter,
        CloseLogFilter
    ]
);

pub fn init(cx: &mut App) {
    let workspace = Some("SerialWorkspace || (SerialWorkspace > Input)");
    #[cfg(not(target_family = "wasm"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-o", OpenPort, workspace),
        KeyBinding::new("ctrl-shift-d", DisconnectPort, workspace),
    ]);
    let preset = Some("PresetEditor || (PresetEditor > Input)");
    let filter = Some("CommandFilter > Input");
    let log = Some("SerialWorkspace || (LogFilter > Input)");
    let bindings = |[find, copy, fold, enter]: [&'static str; 4]| {
        [
            KeyBinding::new(find, FindLog, workspace),
            KeyBinding::new(copy, CopyVisible, workspace),
            KeyBinding::new(fold, ToggleComposer, workspace),
            KeyBinding::new(enter, SendOrStop, workspace),
            KeyBinding::new(enter, SavePreset, preset),
            KeyBinding::new(enter, PickCommand, filter),
        ]
    };
    cx.bind_keys(bindings([
        "ctrl-f",
        "ctrl-shift-c",
        "ctrl-shift-m",
        "ctrl-enter",
    ]));
    if cx.platform_info().is_mac() {
        #[cfg(not(target_family = "wasm"))]
        cx.bind_keys([
            KeyBinding::new("cmd-o", OpenPort, workspace),
            KeyBinding::new("cmd-shift-d", DisconnectPort, workspace),
        ]);
        cx.bind_keys(bindings([
            "cmd-f",
            "cmd-shift-c",
            "cmd-shift-m",
            "cmd-enter",
        ]));
    }
    cx.bind_keys([
        KeyBinding::new("escape", CloseLogFilter, log),
        KeyBinding::new("escape", CloseCommandFilter, filter),
        KeyBinding::new("enter", PickCommand, filter),
    ]);
}

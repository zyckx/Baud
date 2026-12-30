pub use IconName::{
    ArrowDownLeft as DOWN, ArrowDownToLine as FOLLOW, ArrowUpRight as UP, Check as CHECK,
    ChevronDown as CHEVRON, ChevronUp as CHEVRON_UP, Copy as COPY, Download as DOWNLOAD,
    FileUp as FILE, ListOrdered as LIST, Moon as MOON, Pause as PAUSE, Pencil as EDIT,
    Play as PLAY, Plus as PLUS, RotateCcw as RESET, Search as SEARCH, Send as SEND,
    SlidersHorizontal as SLIDERS, SquareStop as STOP, SquareTerminal as TERMINAL, Sun as SUN,
    Trash as TRASH, X, Zap as BOLT,
};
#[cfg(target_family = "wasm")]
pub use IconName::{
    Clock as CLOCK, Github as CODE, Plug as CABLE, Repeat2 as REPEAT, RotateCcwClock as HISTORY,
    Unplug as UNPLUG,
};
use gpui::{Styled, px, rgb};
pub use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable};

// Both backends load the same local SVG set, including icons used inside Kit widgets.
gpui_kit::assets::icon_assets!(pub Assets, [
    ArrowDownLeft, ArrowDownToLine, ArrowUpRight, Check, ChevronDown, ChevronUp,
    ChevronRight, ChevronLeft, ChevronsUpDown, Clock, Copy, Download, FileUp, Github,
    ListOrdered, Moon, Pause, Pencil, Play, Plug, Plus, RefreshCw, Repeat2, RotateCcw,
    RotateCcwClock, Search, Send, SlidersHorizontal, SquareStop, SquareTerminal, Sun, Trash,
    Unplug, Zap, X, Close, CircleX, CircleAlert, CircleCheck, Info, LoaderCircle, Ellipsis,
    FolderOpen, Save, ArrowDown, ArrowUp, Minus, CirclePlay, Bookmark, Radio, Usb, Cable,
    FileDown, FileText, CircleDot, FlaskConical, Settings2, ArrowRight, ArrowLeft, ListFilter,
    Clipboard, Clock3, PanelLeftOpen, PanelLeftClose, ArrowDownRight, GripVertical, ScrollText, ChartSpline,
    WindowClose, WindowMinimize, WindowRestore, WindowMaximize, PanelRightClose, PanelRightOpen,
    Maximize2, Minimize2, Binary, TextWrap, CornerDownLeft, SendHorizontal, Settings, Keyboard,
    Cpu, FileCode, Terminal, HardDrive, ArrowUpToLine, Activity
]);

pub fn icon(name: IconName, size: f32, color: u32) -> Icon {
    Icon::new(name).with_size(px(size)).text_color(rgb(color))
}

#[cfg(not(target_family = "wasm"))]
pub use IconName::RefreshCw as REFRESH;
pub use IconName::{
    Activity as SIGNAL, ArrowDownLeft as DOWN, ArrowDownToLine as FOLLOW, ArrowUpRight as UP,
    Check as CHECK, ChevronDown as CHEVRON, ChevronUp as CHEVRON_UP, Clock as CLOCK, Copy as COPY,
    Download as DOWNLOAD, FileUp as FILE, Github as CODE, ListOrdered as LIST, Moon as MOON,
    Pause as PAUSE, Pencil as EDIT, Play as PLAY, Plug as CABLE, Plus as PLUS, Repeat2 as REPEAT,
    RotateCcw as RESET, RotateCcwClock as HISTORY, Search as SEARCH, Send as SEND,
    SlidersHorizontal as SLIDERS, SquareStop as STOP, SquareTerminal as TERMINAL, Sun as SUN,
    Trash as TRASH, Unplug as UNPLUG, X, Zap as BOLT,
};
use gpui::{Styled, px, rgb};
pub use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable};

// Both backends load the same local SVG set, including icons used inside Kit widgets.
gpui_kit::assets::icon_assets!(pub Assets, [
    Activity, ArrowDownLeft, ArrowDownToLine, ArrowUpRight, Check, ChevronDown, ChevronUp,
    ChevronRight, ChevronLeft, ChevronsUpDown, Clock, Copy, Download, FileUp, Github,
    ListOrdered, Moon, Pause, Pencil, Play, Plug, Plus, RefreshCw, Repeat2, RotateCcw,
    RotateCcwClock, Search, Send, SlidersHorizontal, SquareStop, SquareTerminal, Sun, Trash,
    Unplug, Zap, X, Close, CircleX, CircleAlert, CircleCheck, Info, LoaderCircle, Ellipsis,
    FolderOpen, Save, ArrowDown, ArrowUp, Minus, CirclePlay, Bookmark, Radio, Usb, Cable,
    FileDown, FileText, CircleDot, FlaskConical, Settings2, ArrowRight, ArrowLeft, ListFilter,
    Clipboard, Clock3, PanelLeftOpen, PanelLeftClose, ArrowDownRight, GripVertical, ScrollText, ChartSpline
]);

pub fn icon(name: IconName, size: f32, color: u32) -> Icon {
    Icon::new(name).with_size(px(size)).text_color(rgb(color))
}

//! Icon assets: the gpui-component default set plus the few extra Lucide
//! icons Keywright uses (ISC license, see docs/LICENSING.md).

use std::borrow::Cow;

use gpui_kit::assets::__private::*;
use gpui_kit::{AssetSource, Result, SharedString};

pub struct Assets;

const EXTRA: &[(&str, &[u8])] = &[
    Volume2,
    VolumeX,
    Clipboard,
    Keyboard,
    AppWindow,
    TextCursorInput,
    Pin,
    PinOff,
    Trash,
    FolderSearch,
    Circle,
    Square,
    Command,
    LayoutGrid,
    Type,
    Image,
    Mic,
    MicOff,
    Power,
    Coffee,
    Zap,
    Sparkles,
    Monitor,
    Magnet,
    House,
    Layers,
    WandSparkles,
    FileText,
    Calculator,
    BookOpen,
    Shield,
    Info,
    Timer,
    ArrowLeftRight,
    MousePointerClick,
    RotateCcw,
    Download,
    Upload,
    Play,
    SquarePen,
    EyeOff,
    Rocket,
    Plus,
    Pencil,
    Pause,
    Save,
    Hand,
    Move,
    TriangleAlert,
    CircleCheck,
    Keyboard,
    Scissors,
    Languages,
    Repeat,
    Gauge,
    Wrench,
    Headphones,
    Mouse,
    Logs,
    SlidersHorizontal,
    Speaker,
    ListPlus,
    Network,
    Globe,
    Wifi,
    EthernetPort,
    Terminal,
    Eraser,
    Recycle,
    RefreshCw,
    MonitorOff,
    BrushCleaning,
    Server,
    ClipboardPaste,
    Route,
    Activity,
    Radar,
    Stethoscope,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Maximize,
    Search,
    Copy,
    Eye,
    ExternalLink,
    Sun,
    Moon,
    Close,
    FolderOpen,
];

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, b)) = EXTRA.iter().find(|(p, _)| *p == path) {
            return Ok(Some(Cow::Borrowed(b)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut v = gpui_kit::assets::Assets.list(path)?;
        v.extend(
            EXTRA
                .iter()
                .filter(|(p, _)| p.starts_with(path))
                .map(|(p, _)| SharedString::from(*p)),
        );
        Ok(v)
    }
}

/// Extra icon names usable with `Icon::new(..)` / `Button::icon(..)`.
pub use gpui_kit::assets::IconName as Lucide;

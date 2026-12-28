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
    KeyRound,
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of the icons used in a folder of sources.
    fn named(dir: &std::path::Path, out: &mut std::collections::BTreeSet<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let path = e.unwrap().path();
            if path.is_dir() {
                named(&path, out);
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let text = text.replace("IconName::", "Lucide::");
            for part in text.split("Lucide::").skip(1) {
                let name: String = part.chars().take_while(|c| c.is_alphanumeric()).collect();
                if name.starts_with(|c: char| c.is_uppercase()) {
                    out.insert(name);
                }
            }
        }
    }

    /// `Volume2` is the file `volume-2`, `VolumeX` is `volume-x`.
    fn file(name: &str) -> String {
        let mut out = String::new();
        let mut before = '-';
        for c in name.chars() {
            let starts = c.is_uppercase() || (c.is_ascii_digit() && !before.is_ascii_digit());
            if starts && before != '-' {
                out.push('-');
            }
            before = c;
            out.extend(c.to_lowercase());
        }
        format!("icons/{out}.svg")
    }

    #[test]
    fn every_icon_the_app_names_is_in_the_program() {
        let mut names = Default::default();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        named(&src, &mut names);
        assert!(names.len() > 60);
        // An icon that is not there shows as an empty space.
        let missing: Vec<_> = names
            .iter()
            .filter(|n| !matches!(Assets.load(&file(n)), Ok(Some(_))))
            .collect();
        assert!(missing.is_empty(), "{missing:?}");
    }
}

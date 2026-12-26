//! Small drawings for the panel beside the settings: what the row under the
//! pointer does, shown with a few shapes in the colours of the look.

use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::assets::Lucide;
use super::settings::Page;
use super::theme::{self, Look, hex};
use super::widgets;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pic {
    Move,
    Through,
    Maximize,
    Mouse,
    Fade,
    Ghost,
    OnTop,
    Full,
    Snap,
    Magnet,
    Zones,
    List,
    Paste,
    Popup,
    Picture,
    Files,
    Format,
    Secret,
    Mixer,
    Call,
    Search,
    Shelf,
    Keyboard,
    Tap,
    Sheet,
    Arrows,
    Accent,
    Ring,
    Language,
    Explain,
    Tray,
    Notice,
    Macro,
    Snippet,
    Battery,
    Path,
    Icon(Lucide),
}

/// Rows with a drawing of their own, by their name in both languages.
const ROWS: &[(&str, &str, Pic)] = &[
    (
        "Move and resize with the mouse",
        "Mover e redimensionar com o mouse",
        Pic::Move,
    ),
    ("Modifier key", "Tecla modificadora", Pic::Tap),
    (
        "Let plain Alt+click through",
        "Deixar Alt+clique normal passar",
        Pic::Through,
    ),
    (
        "Double-click to maximize",
        "Clique duplo para maximizar",
        Pic::Maximize,
    ),
    ("Middle button", "Botão do meio", Pic::Mouse),
    ("Mouse wheel", "Roda do mouse", Pic::Mouse),
    ("Transparency step", "Passo de transparência", Pic::Fade),
    (
        "Ghost window opacity",
        "Opacidade da janela fantasma",
        Pic::Ghost,
    ),
    (
        "Highlight always-on-top windows",
        "Destacar janelas sempre visíveis",
        Pic::OnTop,
    ),
    (
        "Leave full-screen apps alone",
        "Não mexer em apps em tela cheia",
        Pic::Full,
    ),
    (
        "Snap at screen edges",
        "Encaixar nas bordas da tela",
        Pic::Snap,
    ),
    ("Snap distance", "Distância do encaixe", Pic::Snap),
    (
        "Magnetic screen edges",
        "Bordas da tela magnéticas",
        Pic::Magnet,
    ),
    (
        "Stick to other windows",
        "Grudar em outras janelas",
        Pic::Magnet,
    ),
    ("Magnet strength", "Força do ímã", Pic::Magnet),
    ("Zones", "Zonas", Pic::Zones),
    ("Gap between zones", "Espaço entre zonas", Pic::Zones),
    ("Paste when picked", "Colar ao escolher", Pic::Paste),
    (
        "Where the history opens",
        "Onde o histórico abre",
        Pic::Popup,
    ),
    ("Images and screenshots", "Imagens e prints", Pic::Picture),
    (
        "Search the text in images",
        "Buscar o texto das imagens",
        Pic::Picture,
    ),
    ("Largest image", "Maior imagem", Pic::Picture),
    ("Copied files", "Arquivos copiados", Pic::Files),
    ("Keep formatting", "Manter formatação", Pic::Format),
    (
        "Skip passwords and card numbers",
        "Ignorar senhas e números de cartão",
        Pic::Secret,
    ),
    (
        "Lower other sounds during calls",
        "Abaixar outros sons em chamadas",
        Pic::Call,
    ),
    (
        "Volume of other sounds in a call",
        "Volume dos outros sons na chamada",
        Pic::Call,
    ),
    ("Where the mixer opens", "Onde o mixer abre", Pic::Popup),
    ("Use the shelf", "Usar a prateleira", Pic::Shelf),
    (
        "Keep it above other windows",
        "Manter acima das outras janelas",
        Pic::OnTop,
    ),
    ("When tapped alone", "Quando tocada sozinha", Pic::Tap),
    ("Hold time", "Tempo de segurar", Pic::Tap),
    ("Arrows on the letters", "Setas nas letras", Pic::Arrows),
    (
        "Show the shortcut sheet",
        "Mostrar a lista de atalhos",
        Pic::Sheet,
    ),
    (
        "Accents with Hyper + Alt",
        "Acentos com Hyper + Alt",
        Pic::Accent,
    ),
    ("Open by holding", "Abrir segurando", Pic::Ring),
    (
        "Time to hold the button",
        "Tempo segurando o botão",
        Pic::Ring,
    ),
    ("Language", "Idioma", Pic::Language),
    ("Show explanations", "Mostrar explicações", Pic::Explain),
    ("Start with Windows", "Iniciar com o Windows", Pic::Tray),
    ("Pause Keywright", "Pausar o Keywright", Pic::Tray),
    ("On-screen feedback", "Avisos na tela", Pic::Notice),
    (
        "Windows program",
        "Programa do Windows",
        Pic::Icon(Lucide::Download),
    ),
    (
        "Tell me when settings reload",
        "Avisar quando recarregar",
        Pic::Icon(Lucide::RefreshCw),
    ),
    (
        "Stop ping and route when minimized",
        "Parar ping e rota ao minimizar",
        Pic::Path,
    ),
    (
        "Keep awake turns off",
        "Manter acordado desliga",
        Pic::Icon(Lucide::Coffee),
    ),
    (
        "Count which commands run",
        "Contar quais comandos rodam",
        Pic::Icon(Lucide::Gauge),
    ),
    (
        "Use a keys.toml file",
        "Usar um arquivo keys.toml",
        Pic::Icon(Lucide::FileText),
    ),
];

fn page_pic(page: Page) -> Pic {
    match page {
        Page::Shortcuts | Page::Keyboard => Pic::Keyboard,
        Page::Windows => Pic::Move,
        Page::Clipboard => Pic::List,
        Page::Snippets => Pic::Snippet,
        Page::Macros => Pic::Macro,
        Page::Audio => Pic::Mixer,
        Page::Search => Pic::Search,
        Page::System => Pic::Battery,
        Page::General => Pic::Tray,
        _ => Pic::Popup,
    }
}

fn pic_of(title: &str, page: Page) -> Pic {
    ROWS.iter()
        .find(|(en, pt, _)| *en == title || *pt == title)
        .map_or_else(|| page_pic(page), |r| r.2)
}

const W: f32 = 208.;
const H: f32 = 122.;

/// Something at a place of the drawing.
fn at(x: f32, y: f32, w: f32, h: f32) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(w))
        .h(px(h))
        .rounded(px(4.))
}

struct Pen<'a> {
    l: &'a Look,
}

impl Pen<'_> {
    fn text(&self, share: f32) -> Hsla {
        hex(self.l.c.text).opacity(share)
    }

    /// The part that matters.
    fn main(&self, x: f32, y: f32, w: f32, h: f32) -> Div {
        at(x, y, w, h).bg(self.l.gradient())
    }

    /// The rest of the scene.
    fn rest(&self, x: f32, y: f32, w: f32, h: f32) -> Div {
        at(x, y, w, h)
            .bg(self.text(0.10))
            .border_1()
            .border_color(self.text(0.18))
    }

    /// Where something was, or will be.
    fn shape(&self, x: f32, y: f32, w: f32, h: f32) -> Div {
        at(x, y, w, h)
            .border_1()
            .border_dashed()
            .border_color(self.l.accent().opacity(0.8))
    }

    /// A line of text.
    fn line(&self, x: f32, y: f32, w: f32) -> Div {
        at(x, y, w, 5.).rounded(px(3.)).bg(self.text(0.28))
    }

    fn icon(&self, x: f32, y: f32, size: f32, icon: Lucide, color: Hsla) -> Div {
        at(x, y, size, size).child(Icon::new(icon).with_size(px(size)).text_color(color))
    }

    fn pointer(&self, x: f32, y: f32) -> Div {
        self.icon(x, y, 20., Lucide::MousePointerClick, hex(self.l.c.text))
    }

    fn key(&self, x: f32, y: f32, w: f32, label: &str, on: bool) -> Div {
        let d = at(x, y, w, 26.)
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .child(label.to_string());
        if on {
            d.bg(self.l.gradient()).text_color(hex(self.l.c.on_accent))
        } else {
            d.bg(self.text(0.10))
                .border_1()
                .border_color(self.text(0.18))
                .text_color(self.text(0.75))
        }
    }

    fn word(&self, x: f32, y: f32, w: f32, text: &str) -> Div {
        at(x, y, w, 24.)
            .flex()
            .items_center()
            .justify_center()
            .text_sm()
            .child(text.to_string())
    }
}

/// The drawing of a command.
pub fn of_action(action: &str) -> Pic {
    use keywright_core::actions::{self, Group};
    let (id, _) = actions::split(action);
    match id {
        "launch" | "app.open" => Pic::Icon(Lucide::Rocket),
        "macro.play" => Pic::Macro,
        "snippet.insert" => Pic::Snippet,
        "settings.page" | "settings.open" => Pic::Icon(Lucide::Settings),
        "profile.load" => Pic::Icon(Lucide::CircleUser),
        "desk.save" | "desk.restore" => Pic::Zones,
        "dns.set" => Pic::Icon(Lucide::Globe),
        "palette.open" => Pic::Search,
        "help.cheatsheet" => Pic::Sheet,
        "ring.open" => Pic::Ring,
        "look.toggle_mode" => Pic::Icon(Lucide::Sun),
        "clipboard.paste_plain" | "queue.paste_next" => Pic::Paste,
        "screen.copy_text" => Pic::Picture,
        "shelf.toggle" => Pic::Shelf,
        "everything.search" => Pic::Search,
        "audio.solo" => Pic::Call,
        "power.battery" | "power.next_plan" => Pic::Battery,
        "window.toggle_topmost" => Pic::OnTop,
        "window.maximize" => Pic::Maximize,
        "network.route" => Pic::Path,
        "core.toggle_pause" => Pic::Icon(Lucide::Pause),
        "core.reload" | "app.check_updates" => Pic::Icon(Lucide::RefreshCw),
        "core.quit" => Pic::Icon(Lucide::Power),
        "app.install_update" => Pic::Icon(Lucide::Download),
        "config.open" => Pic::Icon(Lucide::FolderOpen),
        "log.open" => Pic::Icon(Lucide::FileText),
        "awake.toggle" => Pic::Icon(Lucide::Coffee),
        "usage.show" => Pic::Icon(Lucide::Gauge),
        "network.check" => Pic::Icon(Lucide::Stethoscope),
        "network.dns" | "system.public_ip" => Pic::Icon(Lucide::Globe),
        "network.ping" => Pic::Icon(Lucide::Activity),
        "network.watch" => Pic::Icon(Lucide::Radar),
        "network.subnet" => Pic::Icon(Lucide::Calculator),
        "system.clean_temp" => Pic::Icon(Lucide::BrushCleaning),
        "system.empty_recycle_bin" => Pic::Icon(Lucide::Recycle),
        "system.screen_off" => Pic::Icon(Lucide::MonitorOff),
        "system.lock" => Pic::Icon(Lucide::Shield),
        i if i.contains("ghost") => Pic::Ghost,
        i if i.contains("mic") => Pic::Icon(Lucide::Mic),
        i if i.contains("snap") || i.contains("zone") => Pic::Zones,
        i => match actions::find(i).map(|a| a.group) {
            Some(Group::Clipboard) => Pic::List,
            Some(Group::Windows) => Pic::Move,
            Some(Group::Text) => Pic::Format,
            Some(Group::Audio) => Pic::Mixer,
            Some(Group::Macros) => Pic::Macro,
            Some(Group::Network) => Pic::Path,
            Some(Group::System) => Pic::Icon(Lucide::Monitor),
            Some(Group::Tools) => Pic::Icon(Lucide::Wrench),
            _ => Pic::Keyboard,
        },
    }
}

/// The drawing for a row of a page; the page itself when there is no row.
pub fn draw(title: &str, page: Page, cx: &App) -> Div {
    draw_on(pic_of(title, page), page, cx)
}

pub fn draw_one(pic: Pic, cx: &App) -> Div {
    draw_on(pic, Page::Home, cx)
}

fn draw_on(pic: Pic, page: Page, cx: &App) -> Div {
    let l = theme::look(cx);
    let d = Pen { l };
    let ink = hex(l.c.on_accent);
    let accent = l.accent();
    let screen = div()
        .relative()
        .flex_none()
        .w(px(W))
        .h(px(H))
        .rounded(px(10.))
        .border_1()
        .border_color(accent.opacity(0.40))
        .bg(accent.opacity(if l.c.dark { 0.10 } else { 0.07 }))
        .overflow_hidden();
    let parts: Vec<Div> = match pic {
        Pic::Move => vec![
            d.shape(20., 30., 104., 66.),
            d.main(72., 18., 108., 70.),
            d.pointer(148., 62.),
        ],
        Pic::Through => vec![
            d.rest(34., 22., 140., 78.),
            d.shape(84., 40., 40., 40.).rounded_full(),
            d.pointer(96., 52.),
        ],
        Pic::Maximize => vec![
            d.main(10., 10., 186., 100.),
            at(62., 34., 82., 52.)
                .border_1()
                .border_dashed()
                .border_color(ink),
            d.icon(168., 18., 18., Lucide::Maximize, ink),
        ],
        Pic::Mouse => vec![
            at(76., 14., 56., 92.)
                .rounded(px(28.))
                .bg(d.text(0.10))
                .border_1()
                .border_color(d.text(0.25)),
            d.line(103., 15., 1.).h(px(30.)),
            d.main(98., 24., 12., 26.).rounded(px(6.)),
        ],
        Pic::Fade => vec![
            d.main(22., 20., 84., 58.),
            d.main(62., 32., 84., 58.).opacity(0.55),
            d.main(102., 44., 84., 58.).opacity(0.25),
        ],
        Pic::Ghost => vec![
            d.line(24., 24., 120.),
            d.line(24., 40., 150.),
            d.line(24., 56., 96.),
            d.line(24., 72., 134.),
            d.line(24., 88., 70.),
            d.main(56., 16., 120., 88.).opacity(0.35),
            d.pointer(112., 60.),
        ],
        Pic::OnTop => vec![
            d.rest(20., 34., 110., 68.),
            d.main(76., 18., 110., 68.),
            d.icon(162., 26., 16., Lucide::Pin, ink),
        ],
        Pic::Full => vec![
            d.main(0., 0., W, H).rounded(px(0.)).opacity(0.85),
            d.icon(86., 42., 36., Lucide::Play, ink),
        ],
        Pic::Snap => vec![
            d.main(6., 6., 96., 108.),
            d.shape(118., 34., 76., 54.),
            d.icon(98., 50., 20., Lucide::ArrowLeft, hex(l.c.text)),
        ],
        Pic::Magnet => vec![
            d.rest(112., 22., 82., 78.),
            d.main(26., 22., 84., 78.),
            d.icon(56., 48., 26., Lucide::Magnet, ink),
        ],
        Pic::Zones => vec![
            d.main(8., 8., 116., 104.),
            d.rest(130., 8., 68., 49.),
            d.rest(130., 63., 68., 49.),
        ],
        Pic::List => vec![
            at(30., 14., 148., 24.)
                .rounded(px(7.))
                .bg(l.soft_accent())
                .border_1()
                .border_color(accent.opacity(0.6)),
            d.line(42., 24., 96.),
            d.line(42., 52., 118.),
            d.line(42., 74., 84.),
            d.line(42., 96., 104.),
        ],
        Pic::Paste => vec![
            d.rest(14., 18., 70., 86.),
            at(20., 26., 58., 16.).bg(l.gradient()),
            d.line(24., 54., 44.),
            d.line(24., 70., 34.),
            d.icon(92., 50., 22., Lucide::ArrowRight, hex(l.c.text)),
            d.rest(122., 18., 72., 86.),
            d.line(130., 32., 50.),
            at(130., 46., 52., 12.).bg(l.gradient()),
            d.line(130., 68., 40.),
        ],
        Pic::Popup => vec![
            d.line(20., 22., 90.),
            d.line(20., 96., 60.),
            d.main(52., 30., 104., 14.),
            d.rest(52., 46., 104., 46.),
            d.line(60., 56., 70.),
            d.line(60., 70., 54.),
        ],
        Pic::Picture => vec![
            d.main(26., 20., 88., 82.).rounded(px(8.)),
            d.icon(50., 42., 40., Lucide::Image, ink),
            d.line(126., 36., 56.),
            d.line(126., 52., 44.),
            d.line(126., 68., 52.),
        ],
        Pic::Files => vec![
            d.icon(36., 32., 58., Lucide::FileText, accent),
            d.icon(112., 32., 58., Lucide::Image, hex(l.c.second)),
        ],
        Pic::Format => vec![
            d.word(26., 26., 60., "Aa")
                .h(px(66.))
                .text_size(px(38.))
                .font_weight(FontWeight::BOLD)
                .text_color(accent),
            d.line(104., 34., 80.).h(px(8.)),
            d.main(104., 54., 62., 8.),
            d.line(104., 74., 72.),
        ],
        Pic::Secret => vec![
            d.icon(26., 34., 50., Lucide::Shield, accent),
            d.rest(90., 42., 96., 34.).rounded(px(8.)),
            d.word(90., 47., 96., "••••••"),
        ],
        Pic::Mixer => [64., 38., 84.]
            .into_iter()
            .enumerate()
            .flat_map(|(i, v)| {
                let y = 26. + 32. * i as f32;
                [
                    at(24., y + 4., 160., 5.).bg(d.text(0.18)),
                    d.main(24., y + 4., 1.6 * v, 5.),
                    at(24. + 1.6 * v - 7., y - 1., 14., 14.)
                        .rounded_full()
                        .bg(accent),
                ]
            })
            .collect(),
        Pic::Call => {
            let mut v = vec![
                d.main(24., 20., 38., 82.).rounded(px(10.)),
                d.icon(33., 50., 20., Lucide::Mic, ink),
            ];
            for i in 0..4 {
                let x = 84. + 28. * i as f32;
                v.push(d.shape(x, 34., 14., 68.));
                v.push(at(x, 82., 14., 20.).bg(d.text(0.35)));
            }
            v
        }
        Pic::Search => vec![
            at(20., 16., 168., 26.)
                .rounded(px(8.))
                .border_1()
                .border_color(accent),
            d.icon(28., 21., 16., Lucide::Search, accent),
            d.line(52., 26., 60.),
            d.line(32., 58., 130.),
            d.line(32., 76., 108.),
            d.line(32., 94., 122.),
        ],
        Pic::Shelf => vec![
            d.rest(136., 10., 60., 100.).rounded(px(8.)),
            d.main(144., 20., 44., 24.),
            d.main(144., 50., 44., 24.).opacity(0.6),
            d.main(20., 44., 44., 24.),
            d.icon(82., 46., 22., Lucide::ArrowRight, hex(l.c.text)),
        ],
        Pic::Keyboard => {
            let mut v = Vec::new();
            for (row, keys) in [[1.; 9], [1.; 9], [1.; 9]].iter().enumerate() {
                let mut x = 10. + 6. * row as f32;
                for i in 0..keys.len() {
                    if row == 1 && i == 0 {
                        v.push(d.key(10., 48., 38., "Hyper", true));
                        x = 52.;
                        continue;
                    }
                    if x + 18. > W - 8. {
                        break;
                    }
                    let lit = (row == 2 && i == 3) || (row == 0 && i == 5);
                    v.push(
                        d.key(x, 16. + 32. * row as f32, 18., "", lit)
                            .rounded(px(5.)),
                    );
                    x += 21.;
                }
            }
            v
        }
        Pic::Tap => {
            let label = if page == Page::Windows {
                "Alt"
            } else {
                "Hyper"
            };
            vec![
                d.key(44., 44., 56., label, true).h(px(34.)),
                d.icon(108., 50., 20., Lucide::ArrowRight, hex(l.c.text)),
                d.key(136., 44., 34., "?", false).h(px(34.)),
            ]
        }
        Pic::Sheet => (0..3)
            .flat_map(|c| (0..4).map(move |r| (c, r)))
            .flat_map(|(c, r)| {
                let (x, y) = (14. + 63. * c as f32, 16. + 25. * r as f32);
                [
                    d.line(x, y + 4., 28.),
                    d.main(x + 36., y, 18., 14.)
                        .opacity(if (c + r) % 2 == 0 { 1. } else { 0.45 }),
                ]
            })
            .collect(),
        Pic::Arrows => vec![
            d.key(46., 48., 26., "←", true),
            d.key(76., 48., 26., "↓", true),
            d.key(106., 48., 26., "↑", true),
            d.key(136., 48., 26., "→", true),
        ],
        Pic::Accent => vec![
            d.key(26., 44., 30., "a", false).h(px(34.)),
            d.icon(64., 50., 20., Lucide::ArrowRight, hex(l.c.text)),
            d.key(92., 44., 28., "á", true).h(px(34.)),
            d.key(124., 44., 28., "à", false).h(px(34.)),
            d.key(156., 44., 28., "ã", false).h(px(34.)),
        ],
        Pic::Ring => {
            let mut v: Vec<Div> = (0..8)
                .map(|i| {
                    let (dx, dy) = keywright_core::ring::position(i, 8, 42.);
                    let b = at(W / 2. + dx - 10., H / 2. + dy - 10., 20., 20.).rounded_full();
                    if i == 1 {
                        b.bg(l.gradient())
                    } else {
                        b.bg(d.text(0.14))
                    }
                })
                .collect();
            v.push(d.pointer(W / 2. - 8., H / 2. - 8.));
            v
        }
        Pic::Language => vec![
            d.main(38., 24., 74., 42.).rounded(px(12.)),
            d.word(38., 33., 74., "Hello").text_color(ink),
            d.rest(96., 58., 74., 42.).rounded(px(12.)),
            d.word(96., 67., 74., "Olá"),
        ],
        Pic::Explain => vec![
            d.icon(24., 28., 24., Lucide::Info, accent),
            d.line(60., 30., 118.),
            d.line(60., 46., 92.),
            d.line(60., 74., 118.).opacity(0.5),
            d.line(60., 90., 74.).opacity(0.5),
        ],
        Pic::Tray => vec![
            at(0., 92., W, 30.).rounded(px(0.)).bg(d.text(0.12)),
            d.main(150., 98., 18., 18.).rounded(px(5.)),
            at(174., 98., 18., 18.).bg(d.text(0.2)),
            at(80., 98., 18., 18.).bg(d.text(0.2)),
            at(104., 98., 18., 18.).bg(d.text(0.2)),
            d.icon(150., 68., 18., Lucide::ArrowDown, hex(l.c.text)),
        ],
        Pic::Notice => {
            let y = if l.cfg.notices == "top" { 10. } else { 88. };
            vec![
                d.line(22., 48., 120.),
                d.line(22., 64., 150.),
                d.rest(52., y, 104., 24.).rounded_full(),
                d.main(66., y + 10., 48., 4.),
                at(114., y + 10., 28., 4.).bg(d.text(0.2)),
            ]
        }
        Pic::Macro => {
            let mut v = vec![at(24., 59., 160., 3.).bg(d.text(0.22))];
            v.push(d.main(24., 59., 96., 3.));
            for (i, x) in [24., 62., 88., 120., 150., 184.].into_iter().enumerate() {
                let dot = at(x - 6., 54., 13., 13.).rounded_full();
                v.push(if i < 4 {
                    dot.bg(l.gradient())
                } else {
                    dot.bg(d.text(0.3))
                });
            }
            v.push(d.icon(110., 24., 20., Lucide::Play, accent));
            v
        }
        Pic::Snippet => vec![
            d.key(22., 46., 54., ":date", false).h(px(30.)),
            d.icon(84., 51., 20., Lucide::ArrowRight, hex(l.c.text)),
            d.key(112., 46., 78., "26/12/2026", true).h(px(30.)),
        ],
        Pic::Battery => vec![
            at(44., 36., 112., 50.)
                .rounded(px(10.))
                .border_2()
                .border_color(d.text(0.5)),
            at(158., 52., 6., 18.).bg(d.text(0.5)),
            d.main(50., 42., 78., 38.).rounded(px(6.)),
            d.icon(80., 51., 20., Lucide::Zap, ink),
        ],
        Pic::Path => {
            let mut v = vec![
                at(30., 60., 74., 2.).bg(accent),
                at(104., 60., 74., 2.).bg(hex(l.c.bad)),
            ];
            for (x, y) in [
                (30., 61.),
                (67., 61.),
                (104., 61.),
                (141., 61.),
                (178., 61.),
            ] {
                let far = x > 110.;
                let dot = at(x - 11., y - 11., 22., 22.).rounded_full();
                v.push(if far {
                    dot.bg(hex(l.c.window))
                        .border_2()
                        .border_color(hex(l.c.bad))
                } else {
                    dot.bg(l.gradient())
                });
            }
            v
        }
        Pic::Icon(i) => vec![
            d.main(74., 32., 60., 58.).rounded(px(16.)),
            d.icon(90., 47., 28., i, ink),
        ],
    };
    screen.children(parts)
}

/// The panel: the drawing, the name and what it does. `hide` closes it.
pub fn panel(
    title: &str,
    text: &str,
    pic: &str,
    page: Page,
    hide: impl IntoElement,
    cx: &App,
) -> Div {
    widgets::card(cx)
        .h_full()
        .child(
            v_flex()
                .size_full()
                .p_4()
                .gap_4()
                .items_center()
                .justify_center()
                .child(draw(pic, page, cx))
                .child(
                    v_flex()
                        .w_full()
                        .gap_1p5()
                        .items_center()
                        .text_center()
                        .child(
                            div()
                                .w_full()
                                .font_weight(FontWeight::SEMIBOLD)
                                .whitespace_normal()
                                .child(title.to_string()),
                        )
                        .child(
                            div()
                                .w_full()
                                .text_sm()
                                .text_color(hex(theme::look(cx).c.muted))
                                .whitespace_normal()
                                .child(text.to_string()),
                        ),
                )
                .child(h_flex()),
        )
        .child(div().absolute().top_2().right_2().child(hide))
}

#[cfg(test)]
mod tests {
    use super::ROWS;

    /// A renamed row would silently lose its drawing.
    #[test]
    fn every_drawing_belongs_to_a_row() {
        let pages = [
            include_str!("settings/pages.rs"),
            include_str!("settings/editors.rs"),
            include_str!("settings/extras.rs"),
            include_str!("settings/system.rs"),
        ]
        .concat();
        for (en, pt, _) in ROWS {
            assert!(pages.contains(&format!("\"{en}\"")), "{en}");
            assert!(pages.contains(&format!("\"{pt}\"")), "{pt}");
        }
    }
}

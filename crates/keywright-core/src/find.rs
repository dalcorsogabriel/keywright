//! The search of the settings window: every setting by its name and by the
//! words people use for it, in both languages, whatever the accents and with
//! room for a typo; and the commands.

use crate::actions::{ACTIONS, ActionInfo};
use crate::settings::Settings;

/// Reads and writes a setting that is only on or off.
pub type Switch = fn(&mut Settings) -> &mut bool;

/// A setting, a heading, or a whole page.
pub struct Entry {
    /// Id of the page it is on.
    pub page: &'static str,
    /// Its name on the page; the name of the page for a whole page.
    pub en: &'static str,
    pub pt: &'static str,
    /// Other words that lead to it.
    words: &'static str,
    /// It is the page itself.
    pub whole: bool,
    /// English name of what to show instead while the page leaves it out.
    pub near: Option<&'static str>,
    /// How to turn it on and off without leaving the search.
    pub switch: Option<Switch>,
}

impl Entry {
    pub fn name(&self, pt: bool) -> &'static str {
        if pt { self.pt } else { self.en }
    }

    /// Where it is, as `settings.page:` takes it.
    pub fn place(&self) -> String {
        if self.whole {
            self.page.into()
        } else {
            format!("{}/{}", self.page, self.en)
        }
    }

    const fn near(mut self, en: &'static str) -> Entry {
        self.near = Some(en);
        self
    }

    const fn on(mut self, f: Switch) -> Entry {
        self.switch = Some(f);
        self
    }
}

const fn row(page: &'static str, en: &'static str, pt: &'static str, words: &'static str) -> Entry {
    Entry {
        page,
        en,
        pt,
        words,
        whole: false,
        near: None,
        switch: None,
    }
}

const fn page(id: &'static str, en: &'static str, pt: &'static str, words: &'static str) -> Entry {
    let mut e = row(id, en, pt, words);
    e.whole = true;
    e
}

pub static ENTRIES: &[Entry] = &[
    // --- Whole pages ---
    page("home", "Home", "Início", "start dashboard painel resumo"),
    row(
        "home",
        "Blocks",
        "Blocos",
        "home page start customize personalizar show hide order mostrar esconder ordem tamanho size widgets layout painel dashboard tela inicial início",
    ),
    row(
        "home",
        "Hyper key line",
        "Linha da tecla Hyper",
        "home page tela inicial início top em cima esconder hide",
    )
    .on(|s| &mut s.home.hyper_line),
    row(
        "home",
        "Switches of every part",
        "Chaves de cada parte",
        "home page tela inicial início on off ligar desligar módulos modules esconder hide",
    )
    .on(|s| &mut s.home.switches),
    row(
        "home",
        "Commands on this page",
        "Comandos nesta página",
        "home page tela inicial início favorites favoritos buttons botões most used mais usados",
    )
    .near("Blocks"),
    page(
        "shortcuts",
        "Shortcuts",
        "Atalhos",
        "keys hotkeys keybindings teclas combinação comandos",
    ),
    page(
        "keyboard",
        "Keys & mouse",
        "Teclas e mouse",
        "keyboard teclado hyper capslock",
    ),
    page(
        "apps",
        "Apps",
        "Apps",
        "launch open programs abrir programas iniciar aplicativos sites pastas",
    ),
    page(
        "windows",
        "Windows",
        "Janelas",
        "move resize snap mover redimensionar encaixar",
    ),
    page(
        "clipboard",
        "Clipboard",
        "Área de transferência",
        "copy paste history copiar colar histórico cópias",
    ),
    page(
        "snippets",
        "Snippets",
        "Snippets",
        "text expansion expand espanso trechos textos abreviações expansão",
    ),
    page(
        "macros",
        "Macros",
        "Macros",
        "record replay automation gravar repetir automação",
    ),
    page(
        "audio",
        "Sound",
        "Som",
        "audio volume mixer microphone áudio microfone",
    ),
    page(
        "search",
        "Search & shelf",
        "Busca e prateleira",
        "files everything find arquivos procurar",
    ),
    page(
        "network",
        "Network",
        "Rede",
        "ip ping route traceroute mtr dns ports wifi internet rota portas sub-rede vigiar",
    ),
    page(
        "system",
        "This PC",
        "Este PC",
        "system battery memory sistema bateria memória limpeza computador",
    ),
    page(
        "general",
        "General",
        "Geral",
        "options preferences opções preferências",
    ),
    page(
        "look",
        "Appearance",
        "Aparência",
        "theme style colours colors visual tema estilo cores personalizar customize skin",
    ),
    page(
        "about",
        "About",
        "Sobre",
        "version update license versão atualização licença privacidade",
    ),
    // --- Keys & mouse ---
    row(
        "keyboard",
        "Hyper key",
        "Tecla Hyper",
        "capslock caps lock main modifier principal trocar",
    ),
    row(
        "keyboard",
        "When tapped alone",
        "Quando tocada sozinha",
        "hyper tap esc escape toque sozinho",
    )
    .near("Hyper key"),
    row(
        "keyboard",
        "Shift + tap = Caps Lock",
        "Shift + toque = Caps Lock",
        "capslock capitals uppercase maiúsculas",
    )
    .near("Hyper key")
    .on(|s| &mut s.keyboard.shift_tap_caps),
    row(
        "keyboard",
        "Hold time",
        "Tempo de segurar",
        "hyper delay milliseconds tapping atraso milissegundos demora",
    )
    .near("Hyper key"),
    row(
        "keyboard",
        "Arrows on the letters",
        "Setas nas letras",
        "hjkl ijkl vim navigation navegação",
    )
    .near("Hyper key"),
    row(
        "keyboard",
        "Show the shortcut sheet",
        "Mostrar a lista de atalhos",
        "cheat sheet help hold hyper cola ajuda segurar",
    )
    .near("Hyper key")
    .on(|s| &mut s.keyboard.cheat_sheet),
    row(
        "keyboard",
        "Accents with Hyper + Alt",
        "Acentos com Hyper + Alt",
        "characters special letters cedilha til caracteres especiais",
    )
    .on(|s| &mut s.keyboard.accents),
    row(
        "keyboard",
        "Mouse ring",
        "Menu no mouse",
        "radial pie circle wheel anel roda círculo botões",
    ),
    row(
        "keyboard",
        "Open by holding",
        "Abrir segurando",
        "ring radial mouse button middle side anel menu botão do meio lateral",
    ),
    row(
        "keyboard",
        "Time to hold the button",
        "Tempo segurando o botão",
        "ring delay milliseconds anel menu atraso demora",
    )
    .near("Open by holding"),
    row(
        "keyboard",
        "Remap keys",
        "Remapear teclas",
        "change swap replace trocar substituir bloquear tecla",
    ),
    row(
        "keyboard",
        "Use a keys.toml file",
        "Usar um arquivo keys.toml",
        "advanced config avançado layers camadas",
    )
    .on(|s| &mut s.keyboard.advanced_file),
    // --- Shortcuts ---
    row(
        "shortcuts",
        "Usage summary",
        "Resumo de uso",
        "statistics most used forgotten estatísticas mais usados esquecidos",
    ),
    row(
        "shortcuts",
        "Count which commands run",
        "Contar quais comandos rodam",
        "statistics usage telemetry privacy estatísticas uso privacidade",
    )
    .on(|s| &mut s.general.usage_stats),
    // --- Windows ---
    row(
        "windows",
        "Saved desks",
        "Mesas salvas",
        "layout workspace restore session arrange área de trabalho restaurar sessão",
    ),
    row(
        "windows",
        "Move and resize with the mouse",
        "Mover e redimensionar com o mouse",
        "alt drag gestures altsnap arrastar gestos",
    )
    .on(|s| &mut s.windows.enabled),
    row(
        "windows",
        "Modifier key",
        "Tecla modificadora",
        "alt win drag arrastar mover",
    ),
    row(
        "windows",
        "Let plain Alt+click through",
        "Deixar Alt+clique normal passar",
        "alt click",
    )
    .on(|s| &mut s.windows.click_through),
    row(
        "windows",
        "Double-click to maximize",
        "Clique duplo para maximizar",
        "double click dois cliques",
    )
    .on(|s| &mut s.windows.double_click_maximize),
    row(
        "windows",
        "Middle button",
        "Botão do meio",
        "always on top close minimize sempre visível fechar minimizar",
    ),
    row(
        "windows",
        "Mouse wheel",
        "Roda do mouse",
        "scroll opacity volume transparência rolar",
    ),
    row(
        "windows",
        "Transparency step",
        "Passo de transparência",
        "opacity opacidade",
    ),
    row(
        "windows",
        "Ghost window opacity",
        "Opacidade da janela fantasma",
        "transparent click-through transparente",
    ),
    row(
        "windows",
        "Highlight always-on-top windows",
        "Destacar janelas sempre visíveis",
        "pin border topmost fixar borda no topo",
    )
    .on(|s| &mut s.windows.topmost_border),
    row(
        "windows",
        "Leave full-screen apps alone",
        "Não mexer em apps em tela cheia",
        "games video fullscreen jogos vídeo",
    )
    .on(|s| &mut s.windows.skip_fullscreen),
    row(
        "windows",
        "Snap at screen edges",
        "Encaixar nas bordas da tela",
        "aero half maximize metade maximizar",
    )
    .on(|s| &mut s.windows.edge_snap),
    row(
        "windows",
        "Snap distance",
        "Distância do encaixe",
        "edge pixels borda",
    )
    .near("Snap at screen edges"),
    row(
        "windows",
        "Magnetic screen edges",
        "Bordas da tela magnéticas",
        "magnet stick ímã grudar",
    )
    .on(|s| &mut s.windows.magnet),
    row(
        "windows",
        "Stick to other windows",
        "Grudar em outras janelas",
        "magnet snap ímã encaixar",
    )
    .on(|s| &mut s.windows.magnet_windows),
    row(
        "windows",
        "Magnet strength",
        "Força do ímã",
        "distance pixels distância",
    )
    .near("Magnetic screen edges"),
    row(
        "windows",
        "Zones",
        "Zonas",
        "layout grid fancyzones tiling thirds halves grade terços metades dividir tela",
    ),
    row(
        "windows",
        "Gap between zones",
        "Espaço entre zonas",
        "margin padding margem",
    ),
    row(
        "windows",
        "Apps to leave alone",
        "Apps que não devem ser mexidos",
        "exclude ignore exceptions excluir ignorar exceções",
    ),
    // --- Clipboard ---
    row(
        "clipboard",
        "Keep a clipboard history",
        "Manter histórico",
        "copy enable copiar cópias ligar",
    )
    .on(|s| &mut s.clipboard.enabled),
    row(
        "clipboard",
        "Pause capturing",
        "Pausar captura",
        "stop private incognito parar privado anônimo",
    )
    .near("Keep a clipboard history"),
    row(
        "clipboard",
        "Items to keep",
        "Itens guardados",
        "limit how many maximum limite quantos máximo",
    )
    .near("Keep a clipboard history"),
    row(
        "clipboard",
        "Forget after",
        "Esquecer depois de",
        "days expire delete dias apagar expirar",
    )
    .near("Keep a clipboard history"),
    row(
        "clipboard",
        "Paste when picked",
        "Colar ao escolher",
        "automatic insert automático inserir",
    )
    .near("Keep a clipboard history")
    .on(|s| &mut s.clipboard.paste_on_pick),
    row(
        "clipboard",
        "Where the history opens",
        "Onde o histórico abre",
        "position mouse caret center posição cursor centro",
    )
    .near("Keep a clipboard history"),
    row(
        "clipboard",
        "Images and screenshots",
        "Imagens e prints",
        "pictures photos fotos capturas",
    )
    .near("Keep a clipboard history")
    .on(|s| &mut s.clipboard.images),
    row(
        "clipboard",
        "Search the text in images",
        "Buscar o texto das imagens",
        "ocr screenshots prints ler",
    )
    .near("Images and screenshots")
    .on(|s| &mut s.clipboard.image_text),
    row(
        "clipboard",
        "Largest image",
        "Maior imagem",
        "size megabytes tamanho",
    )
    .near("Images and screenshots"),
    row(
        "clipboard",
        "Copied files",
        "Arquivos copiados",
        "explorer paths caminhos",
    )
    .near("Keep a clipboard history")
    .on(|s| &mut s.clipboard.files),
    row(
        "clipboard",
        "Keep formatting",
        "Manter formatação",
        "rich text html rtf bold negrito cores",
    )
    .near("Keep a clipboard history")
    .on(|s| &mut s.clipboard.rich_text),
    row(
        "clipboard",
        "Skip passwords and card numbers",
        "Ignorar senhas e números de cartão",
        "sensitive privacy secret credit bank token sensível privacidade segredo banco",
    )
    .near("Keep a clipboard history")
    .on(|s| &mut s.clipboard.skip_sensitive),
    row(
        "clipboard",
        "Text from the screen",
        "Texto da tela",
        "ocr copy image language reconhecer copiar imagem idioma",
    ),
    row(
        "clipboard",
        "Keep line breaks",
        "Manter quebras de linha",
        "ocr paragraph screen parágrafo tela",
    )
    .on(|s| &mut s.screen_text.keep_lines),
    // --- Snippets ---
    row(
        "snippets",
        "Expand snippets",
        "Expandir snippets",
        "text expansion enable expansão ligar trechos",
    )
    .on(|s| &mut s.expansion.enabled),
    row(
        "snippets",
        "Backspace undoes",
        "Backspace desfaz",
        "undo revert voltar",
    )
    .near("Expand snippets")
    .on(|s| &mut s.expansion.undo_with_backspace),
    row(
        "snippets",
        "Date format",
        "Formato da data",
        "day month today dia mês hoje",
    )
    .near("Expand snippets"),
    row(
        "snippets",
        "Apps without snippets",
        "Apps sem snippets",
        "exclude ignore exceptions excluir ignorar exceções",
    ),
    // --- Macros ---
    row(
        "macros",
        "Macros",
        "Macros",
        "enable record ligar gravar gravação",
    )
    .on(|s| &mut s.macros.enabled),
    row(
        "macros",
        "Longest recording",
        "Gravação mais longa",
        "limit seconds limite segundos tempo",
    )
    .near("Macros"),
    row(
        "macros",
        "Record mouse movement",
        "Gravar movimento do mouse",
        "path pointer ponteiro caminho",
    )
    .near("Macros")
    .on(|s| &mut s.macros.record_moves),
    row(
        "macros",
        "Speed of new macros",
        "Velocidade de macros novas",
        "fast slow rápido lento",
    )
    .near("Macros"),
    // --- Sound ---
    row(
        "audio",
        "Audio shortcuts and mixer",
        "Atalhos de áudio e mixer",
        "volume sound enable som ligar",
    )
    .on(|s| &mut s.audio.enabled),
    row(
        "audio",
        "Volume step",
        "Passo do volume",
        "louder quieter percent aumentar abaixar porcento",
    ),
    row(
        "audio",
        "Where the mixer opens",
        "Onde o mixer abre",
        "position tray center posição bandeja centro",
    ),
    row(
        "audio",
        "Lower other sounds during calls",
        "Abaixar outros sons em chamadas",
        "ducking meeting teams zoom meet reunião ligação música",
    )
    .on(|s| &mut s.audio.duck_calls),
    row(
        "audio",
        "Volume of other sounds in a call",
        "Volume dos outros sons na chamada",
        "ducking meeting reunião ligação",
    )
    .near("Lower other sounds during calls"),
    row(
        "audio",
        "Microphone",
        "Microfone",
        "mute mic input mudo entrada",
    ),
    row(
        "audio",
        "Output devices",
        "Saídas de som",
        "speakers headphones headset default alto-falante caixa fone padrão",
    ),
    // --- Search & shelf ---
    row(
        "search",
        "Search with Everything",
        "Buscar com o Everything",
        "files find arquivos procurar voidtools",
    )
    .on(|s| &mut s.everything.enabled),
    row(
        "search",
        "Results to show",
        "Resultados mostrados",
        "limit everything files limite arquivos",
    )
    .near("Search with Everything"),
    row(
        "search",
        "Match the whole path",
        "Procurar no caminho inteiro",
        "folder everything pasta",
    )
    .near("Search with Everything")
    .on(|s| &mut s.everything.match_path),
    row(
        "search",
        "Use the shelf",
        "Usar a prateleira",
        "drag drop files hold arrastar soltar arquivos guardar",
    )
    .on(|s| &mut s.shelf.enabled),
    row(
        "search",
        "Keep it above other windows",
        "Manter acima das outras janelas",
        "shelf always on top prateleira sempre visível",
    )
    .near("Use the shelf")
    .on(|s| &mut s.shelf.always_on_top),
    // --- This PC ---
    row(
        "system",
        "Computer",
        "Computador",
        "name model nome modelo máquina",
    ),
    row("system", "Processor", "Processador", "cpu"),
    row("system", "Memory", "Memória", "ram"),
    row(
        "system",
        "Battery",
        "Bateria",
        "charge health wear carga saúde desgaste",
    ),
    row(
        "system",
        "Power plan",
        "Plano de energia",
        "battery performance saver bateria desempenho economia",
    ),
    row(
        "system",
        "Windows power settings",
        "Configurações de energia do Windows",
        "sleep screen suspender tela dormir",
    ),
    row(
        "system",
        "Keep awake turns off",
        "Manter acordado desliga",
        "awake sleep caffeine hours limit dormir suspender horas limite cafeína",
    ),
    // --- General ---
    row(
        "general",
        "Language",
        "Idioma",
        "english portuguese translation inglês português língua tradução",
    ),
    row(
        "general",
        "Show explanations",
        "Mostrar explicações",
        "help descriptions hints ajuda descrições dicas",
    )
    .on(|s| &mut s.general.explain),
    row(
        "general",
        "Windows program",
        "Programa do Windows",
        "install uninstall remove start menu instalar desinstalar remover menu iniciar",
    ),
    row(
        "general",
        "Start with Windows",
        "Iniciar com o Windows",
        "autostart startup boot login sign in ligar inicialização automático",
    ),
    row(
        "general",
        "On-screen feedback",
        "Avisos na tela",
        "osd notifications messages volume notificações mensagens",
    )
    .on(|s| &mut s.general.osd),
    row(
        "general",
        "Tell me when settings reload",
        "Avisar quando recarregar",
        "file notification arquivo notificação",
    )
    .on(|s| &mut s.general.notify_reload),
    row(
        "general",
        "Pause Keywright",
        "Pausar o Keywright",
        "disable stop everything desligar desativar tudo parar",
    ),
    row(
        "general",
        "Stop ping and route when minimized",
        "Parar ping e rota ao minimizar",
        "background network minutes limit battery segundo plano fundo rede minutos limite infinito",
    ),
    row(
        "general",
        "Backup",
        "Backup",
        "export import move another pc copy exportar importar cópia outro",
    ),
    row(
        "general",
        "Profiles",
        "Perfis",
        "work home switch trabalho casa trocar salvar configurações",
    ),
    row(
        "general",
        "Start over",
        "Recomeçar",
        "reset default restore factory redefinir padrão restaurar zerar",
    ),
    // --- Appearance ---
    row(
        "look",
        "Styles",
        "Estilos",
        "theme preset ready-made save own aurora crystal neon copper obsidian paper tema pronto salvar meu \
         cristal cobre central obsidiana papel",
    ),
    row(
        "look",
        "Mode",
        "Modo",
        "dark light night day theme escuro claro noite dia tema",
    ),
    row(
        "look",
        "Background",
        "Fundo",
        "colour color palette ocean graphite cor paleta oceano grafite",
    ),
    row(
        "look",
        "Main colour",
        "Cor principal",
        "color accent highlight destaque realce",
    ),
    row(
        "look",
        "Second colour",
        "Segunda cor",
        "color gradient degradê",
    ),
    row(
        "look",
        "Colour of each part",
        "Cor de cada parte",
        "color icons modules ícones módulos",
    ),
    row(
        "look",
        "Tint of the background",
        "Cor no fundo",
        "color tonalidade",
    ),
    row(
        "look",
        "Text",
        "Texto",
        "font typeface letter fonte letra tipografia",
    ),
    row(
        "look",
        "Titles",
        "Títulos",
        "font heading letter fonte letra cabeçalho",
    ),
    row(
        "look",
        "Size of the text",
        "Tamanho do texto",
        "font bigger smaller zoom fonte letra maior menor aumentar",
    ),
    row(
        "look",
        "Size of the titles",
        "Tamanho dos títulos",
        "font heading bigger fonte letra maior",
    ),
    row(
        "look",
        "Material",
        "Material",
        "glass mica solid acrylic blur vidro sólido desfoque acrílico",
    ),
    row(
        "look",
        "Shows through",
        "Transparência",
        "transparency opacity glass see-through opacidade vidro",
    )
    .near("Material"),
    row(
        "look",
        "Drawing behind",
        "Desenho no fundo",
        "aurora horizon grid pattern wallpaper horizonte grade padrão",
    ),
    row(
        "look",
        "Strength of the drawing",
        "Força do desenho",
        "aurora intensity intensidade",
    )
    .near("Drawing behind"),
    row(
        "look",
        "Corners",
        "Cantos",
        "round radius square arredondado quadrado raio",
    ),
    row(
        "look",
        "Movement",
        "Movimento",
        "animation motion effects speed animação efeitos animações",
    ),
    row(
        "look",
        "Light that follows the mouse",
        "Luz que segue o mouse",
        "pointer glow spotlight ponteiro brilho acender",
    )
    .on(|s| &mut s.look.pointer_light),
    row(
        "look",
        "Edges of the screen light up with Hyper",
        "Borda da tela acende com o Hyper",
        "glow edge brilho luz",
    )
    .on(|s| &mut s.look.edge_light),
    row(
        "look",
        "Menu",
        "Menu",
        "sidebar left right icons barra lateral esquerda direita ícones",
    ),
    row(
        "look",
        "Drawing beside the settings",
        "Desenho ao lado das opções",
        "side panel picture illustration hide remove painel lateral figura ilustração imagem \
         esconder tirar ocultar remover configurações",
    )
    .on(|s| &mut s.look.side_panel),
    row(
        "look",
        "Volume and other messages",
        "Volume e outros avisos",
        "notifications osd top bottom position notificações posição alto embaixo",
    ),
    row(
        "look",
        "Icons",
        "Ícones",
        "soft solid line suaves cheios traço",
    ),
    row(
        "look",
        "Chosen item",
        "Item escolhido",
        "selected highlight selecionado destaque",
    ),
    row(
        "look",
        "Charts",
        "Gráficos",
        "graph area line bars área linha barras",
    ),
    // --- About ---
    row(
        "about",
        "Check once a day",
        "Verificar uma vez por dia",
        "update new version automatic atualização atualizar versão nova automático",
    )
    .on(|s| &mut s.general.check_updates),
    row(
        "about",
        "Log",
        "Log",
        "registro problems errors diagnostics problemas erros diagnóstico",
    ),
    row(
        "about",
        "Report a problem",
        "Relatar um problema",
        "bug issue idea suggestion github help support erro ideia sugestão ajuda suporte",
    ),
    row(
        "about",
        "Diagnostic info",
        "Informações de diagnóstico",
        "version details copy support versão detalhes copiar suporte",
    ),
    row(
        "about",
        "Your files",
        "Seus arquivos",
        "folder log crash data location pasta registro falha dados onde",
    ),
];

/// The entry at a place written by [`Entry::place`].
pub fn at(place: &str) -> Option<&'static Entry> {
    ENTRIES.iter().find(|e| e.place() == place)
}

/// Lower case, without accents.
fn fold(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

fn words(s: &str) -> Vec<String> {
    fold(s)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

/// Words that say nothing about what is looked for.
const SMALL: &[&str] = &[
    "a", "an", "and", "as", "at", "by", "com", "como", "da", "das", "de", "do", "dos", "e", "em",
    "for", "from", "how", "i", "in", "is", "it", "my", "na", "nas", "no", "nos", "o", "of", "on",
    "os", "ou", "para", "por", "pra", "que", "se", "the", "to", "um", "uma", "with",
];

/// Edits that turn one word into the other: a letter more, less, different,
/// or two swapped.
fn edits(a: &[char], b: &[char]) -> usize {
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut now = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let same = usize::from(a[i - 1] != b[j - 1]);
            now[j] = (last[j - 1] + same).min(last[j] + 1).min(now[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                now[j] = now[j].min(before[j - 2] + 1);
            }
        }
        before = std::mem::replace(&mut last, now);
    }
    last[b.len()]
}

/// `asked` is `word`, or its start, with a slip of the finger. The first
/// letter has to be right.
fn slip(asked: &str, word: &str) -> bool {
    let a: Vec<char> = asked.chars().collect();
    let w: Vec<char> = word.chars().collect();
    let room = match a.len() {
        0..=3 => return false,
        4..=7 => 1,
        _ => 2,
    };
    if a[0] != w[0] {
        return false;
    }
    (a.len() - 1..=a.len() + 1)
        .filter(|n| *n <= w.len())
        .any(|n| edits(&a, &w[..n]) <= room)
}

/// How well one asked word fits a list of words, from 0 to 4; 1 is a word
/// that only resembles it.
fn fit(asked: &str, list: &[String]) -> u32 {
    let one = |w: &String| {
        if w == asked {
            4
        } else if w.starts_with(asked) {
            3
        } else if asked.len() >= 3 && w.contains(asked) {
            2
        } else if slip(asked, w) {
            1
        } else {
            0
        }
    };
    list.iter().map(one).max().unwrap_or(0)
}

/// A word asked for, and the least [`fit`] that counts: words that merely
/// resemble it are noise once it is found as it was typed.
struct Asked {
    word: String,
    least: u32,
}

/// How many of the asked words are found, and how well: names count more
/// than the other words.
fn rate(asked: &[Asked], name: &[String], rest: &[String]) -> (usize, u32) {
    let mut found = 0;
    let mut score = 0;
    for a in asked {
        let fit = |list| Some(fit(&a.word, list)).filter(|f| *f >= a.least);
        let (name, rest) = (fit(name).unwrap_or(0), fit(rest).unwrap_or(0));
        let s = (name * 10).max(rest * 4);
        found += usize::from(s > 0);
        score += s;
    }
    // Of two names with the same words the shorter one says it better.
    (found, (score * 10).saturating_sub(name.len().min(9) as u32))
}

#[derive(Default)]
pub struct Found {
    pub settings: Vec<&'static Entry>,
    pub commands: Vec<&'static ActionInfo>,
    /// Every word was found as it was typed.
    pub sure: bool,
}

impl Found {
    pub fn is_empty(&self) -> bool {
        self.settings.is_empty() && self.commands.is_empty()
    }
}

/// Every word of `text` is in `name` as it was typed: a whole word, its
/// start, or three letters or more inside it.
pub fn typed_in(text: &str, name: &str) -> bool {
    let name = words(name);
    let text = words(text);
    !text.is_empty() && text.iter().all(|w| fit(w, &name) >= 2)
}

/// Settings and commands for what was typed, the best first. When nothing
/// has every word, what has most of them.
pub fn find(text: &str) -> Found {
    let all = words(text);
    let mut asked: Vec<String> = all
        .iter()
        .filter(|w| !SMALL.contains(&w.as_str()))
        .cloned()
        .collect();
    if asked.is_empty() {
        asked = all;
    }
    if asked.is_empty() {
        return Found::default();
    }
    let page = |id: &str| {
        ENTRIES
            .iter()
            .find(|e| e.whole && e.page == id)
            .map_or("", |e| e.pt)
    };
    // Everything that can be found: its names, and its other words.
    let settings: Vec<_> = ENTRIES
        .iter()
        .map(|e| {
            let name = format!("{} {}", e.en, e.pt);
            // The page a setting is on helps to tell it from its namesakes.
            let rest = format!("{} {} {}", e.words, e.page, page(e.page));
            (words(&name), words(&rest), e)
        })
        .collect();
    let commands: Vec<_> = ACTIONS
        .iter()
        .map(|a| {
            let name = format!("{} {}", a.en, a.pt);
            let rest = format!("{} {}", a.help_en, a.help_pt);
            (words(&name), words(&rest), a)
        })
        .collect();
    let lists = || {
        let settings = settings.iter().flat_map(|(n, r, _)| [n, r]);
        settings.chain(commands.iter().flat_map(|(n, r, _)| [n, r]))
    };
    let asked: Vec<Asked> = asked
        .into_iter()
        .map(|word| {
            let least = if lists().any(|l| fit(&word, l) >= 3) {
                2
            } else {
                1
            };
            Asked { word, least }
        })
        .collect();
    let settings: Vec<_> = settings
        .iter()
        .map(|(name, rest, e)| (rate(&asked, name, rest), *e))
        .collect();
    let commands: Vec<_> = commands
        .iter()
        .map(|(name, rest, a)| (rate(&asked, name, rest), *a))
        .collect();
    let most = settings
        .iter()
        .map(|x| x.0.0)
        .chain(commands.iter().map(|x| x.0.0))
        .max()
        .unwrap_or(0);
    fn best<T: Copy>(list: Vec<((usize, u32), T)>, most: usize) -> Vec<T> {
        let mut list: Vec<_> = list
            .into_iter()
            .filter(|((found, _), _)| *found == most && most > 0)
            .collect();
        // Stable: equals stay in the order of the pages.
        list.sort_by_key(|((_, score), _)| std::cmp::Reverse(*score));
        list.into_iter().map(|(_, t)| t).collect()
    }
    Found {
        sure: most == asked.len() && asked.iter().all(|a| a.least > 1),
        settings: best(settings, most),
        commands: best(commands, most),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn names(text: &str) -> Vec<&'static str> {
        find(text).settings.iter().map(|e| e.en).collect()
    }

    fn first(text: &str) -> &'static str {
        names(text).first().copied().unwrap_or("nothing")
    }

    #[test]
    fn finds_by_name_in_both_languages() {
        assert_eq!(first("corners"), "Corners");
        assert_eq!(first("cantos"), "Corners");
        assert_eq!(first("Iniciar com o Windows"), "Start with Windows");
        assert_eq!(first("appearance"), "Appearance");
    }

    #[test]
    fn accents_and_capitals_do_not_matter() {
        assert_eq!(first("APARENCIA"), "Appearance");
        assert_eq!(first("aparência"), "Appearance");
        assert_eq!(first("icones"), "Icons");
    }

    #[test]
    fn a_word_that_exists_brings_nothing_that_only_resembles_it() {
        assert!(!names("mute").contains(&"Material"));
        assert!(!names("fonte").contains(&"Output devices"));
        assert!(find("mute").sure && !find("matreial").sure && !find("tema xyzzy").sure);
        assert!(typed_in("aparencia", "Configurações: Aparência"));
        assert!(!typed_in("tema", "Learning Perl (tutorials, examples)"));
        // A slip still finds it.
        assert_eq!(first("matreial"), "Material");
    }

    #[test]
    fn finds_by_the_words_people_use() {
        for (asked, name) in [
            ("fonte", "Text"),
            ("tema escuro", "Mode"),
            ("dark mode", "Mode"),
            ("animação", "Movement"),
            ("autostart", "Start with Windows"),
            ("tirar o desenho lateral", "Drawing beside the settings"),
            ("esconder painel", "Drawing beside the settings"),
            ("salvar tema", "Styles"),
            ("senha", "Skip passwords and card numbers"),
            ("minimizar ping", "Stop ping and route when minimized"),
            ("reunião", "Lower other sounds during calls"),
            ("ocr", "Text from the screen"),
        ] {
            assert!(
                names(asked).iter().take(3).any(|n| *n == name),
                "{asked}: {:?}",
                names(asked)
            );
        }
    }

    #[test]
    fn a_slip_of_the_finger_is_forgiven() {
        for (asked, name) in [
            ("trasnparencia", "Shows through"),
            ("volme step", "Volume step"),
            ("configuracoes de enrgia", "Windows power settings"),
            ("microfnoe", "Microphone"),
        ] {
            assert!(names(asked).contains(&name), "{asked}: {:?}", names(asked));
        }
        // Short words have to be right.
        assert!(!slip("fun", "sun"));
        assert!(!slip("fundo", "mundo"));
    }

    #[test]
    fn half_typed_words_already_find() {
        assert_eq!(first("corn"), "Corners");
        assert!(names("transp").contains(&"Shows through"));
        assert!(find("").is_empty());
        assert!(find(" ,. ").is_empty());
        assert!(find("xyzzyx").is_empty());
    }

    #[test]
    fn commands_are_found_too() {
        let f = find("mute");
        assert!(f.commands.iter().any(|a| a.id == "audio.mute"));
        let f = find("lixeira");
        assert!(
            f.commands
                .iter()
                .any(|a| a.id == "system.empty_recycle_bin")
        );
    }

    #[test]
    fn places_are_unique_and_lead_back() {
        let mut seen = HashSet::new();
        for e in ENTRIES {
            assert!(seen.insert(e.place()), "{} twice", e.place());
            assert!(std::ptr::eq(at(&e.place()).unwrap(), e));
            if let Some(near) = e.near {
                assert!(at(&format!("{}/{near}", e.page)).is_some(), "{near}");
            }
            assert!(
                ENTRIES.iter().any(|p| p.whole && p.page == e.page),
                "{}",
                e.page
            );
        }
        assert!(at("look/Nothing").is_none());
    }

    #[test]
    fn every_switch_has_a_setting_of_its_own() {
        let mut s = Settings::default();
        let mut seen = HashSet::new();
        for e in ENTRIES {
            if let Some(f) = e.switch {
                let v = f(&mut s);
                assert!(seen.insert(std::ptr::from_mut(v) as usize), "{}", e.en);
            }
        }
    }

    /// The name in `tr(p, "…", "…")` at the start of `code`.
    fn translated(code: &str) -> Option<(&str, &str)> {
        let code = code.trim_start().trim_start_matches('&');
        let code = code.strip_prefix("tr(")?.trim_start();
        let code = code.strip_prefix("p,")?.trim_start().strip_prefix('"')?;
        let (en, code) = code.split_once('"')?;
        let code = code.strip_prefix(',')?.trim_start().strip_prefix('"')?;
        let (pt, _) = code.split_once('"')?;
        Some((en, pt))
    }

    /// A setting that is added or renamed must be found by the search.
    #[test]
    fn knows_every_row_of_the_settings() {
        let pages = [
            include_str!("../../../apps/keywright/src/ui/settings/arrange.rs"),
            include_str!("../../../apps/keywright/src/ui/settings/pages.rs"),
            include_str!("../../../apps/keywright/src/ui/settings/editors.rs"),
            include_str!("../../../apps/keywright/src/ui/settings/extras.rs"),
            include_str!("../../../apps/keywright/src/ui/settings/look.rs"),
            include_str!("../../../apps/keywright/src/ui/settings/system.rs"),
        ]
        .concat();
        // Lines that show something and have nothing to set.
        let not_settings = [
            "Settings, snippets and keys",
            "History, macros and shelf (encrypted)",
            "Last crash report",
            "Most used in 30 days",
            "Shortcuts you forgot",
            "Faster with the keys",
            "Start from what is set here",
            "Shortcut",
        ];
        let mut shown = HashSet::new();
        for start in ["row(", "fact(", "group(", "section(", "part("] {
            for (i, _) in pages.match_indices(start) {
                let Some(name) = translated(&pages[i + start.len()..]) else {
                    continue;
                };
                shown.insert(name);
                if matches!(start, "row(" | "fact(") && !not_settings.contains(&name.0) {
                    assert!(
                        ENTRIES.iter().any(|e| (e.en, e.pt) == name),
                        "the search does not know {name:?}"
                    );
                }
            }
        }
        assert!(shown.len() > 90, "only {} names were read", shown.len());
        for e in ENTRIES.iter().filter(|e| !e.whole) {
            assert!(shown.contains(&(e.en, e.pt)), "no row is called {}", e.en);
        }
    }
}

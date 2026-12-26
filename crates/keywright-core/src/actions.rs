//! The catalog of actions a shortcut, the palette, the tray or
//! `keywright run` can start. One place for ids, names and explanations, in
//! English and Portuguese.
//!
//! Dynamic actions carry an argument after a colon:
//! `launch:<launcher id>`, `macro.play:<macro name>`,
//! `snippet.insert:<trigger>`, `settings.page:<page>`, `profile.load:<name>`,
//! `settings.page:<page>/<setting>`, `settings.find:<words>`,
//! `look.style:<name>`, `desk.restore:<name>`, `dns.set:<preset or name>`,
//! `network.route:<host>` (also ping and dns).

use crate::i18n::Lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    General,
    Clipboard,
    Windows,
    Text,
    Audio,
    Macros,
    Tools,
    Network,
    System,
}

impl Group {
    pub fn label(self, lang: Lang) -> &'static str {
        let pt = lang == Lang::Pt;
        match self {
            Group::General => {
                if pt {
                    "Geral"
                } else {
                    "General"
                }
            }
            Group::Clipboard => {
                if pt {
                    "Área de transferência"
                } else {
                    "Clipboard"
                }
            }
            Group::Windows => {
                if pt {
                    "Janelas"
                } else {
                    "Windows"
                }
            }
            Group::Text => {
                if pt {
                    "Texto"
                } else {
                    "Text"
                }
            }
            Group::Audio => {
                if pt {
                    "Som"
                } else {
                    "Sound"
                }
            }
            Group::Macros => "Macros",
            Group::Tools => {
                if pt {
                    "Ferramentas"
                } else {
                    "Tools"
                }
            }
            Group::Network => {
                if pt {
                    "Rede"
                } else {
                    "Network"
                }
            }
            Group::System => {
                if pt {
                    "Sistema"
                } else {
                    "System"
                }
            }
        }
    }
}

pub struct ActionInfo {
    pub id: &'static str,
    pub group: Group,
    pub en: &'static str,
    pub pt: &'static str,
    pub help_en: &'static str,
    pub help_pt: &'static str,
}

impl ActionInfo {
    pub fn label(&self, lang: Lang) -> &'static str {
        if lang == Lang::Pt { self.pt } else { self.en }
    }
    pub fn help(&self, lang: Lang) -> &'static str {
        if lang == Lang::Pt {
            self.help_pt
        } else {
            self.help_en
        }
    }
}

macro_rules! a {
    ($id:expr, $g:ident, $en:expr, $pt:expr, $hen:expr, $hpt:expr) => {
        ActionInfo {
            id: $id,
            group: Group::$g,
            en: $en,
            pt: $pt,
            help_en: $hen,
            help_pt: $hpt,
        }
    };
}

pub const ACTIONS: &[ActionInfo] = &[
    // General
    a!(
        "palette.open",
        General,
        "Command palette",
        "Paleta de comandos",
        "Search and run anything: actions, apps, snippets, macros, settings, a calculator.",
        "Busque e execute qualquer coisa: ações, apps, snippets, macros, configurações, calculadora."
    ),
    a!(
        "settings.open",
        General,
        "Settings",
        "Configurações",
        "Open this window.",
        "Abre esta janela."
    ),
    a!(
        "help.cheatsheet",
        General,
        "Shortcut sheet",
        "Folha de atalhos",
        "Show every Hyper shortcut on screen (also shown when you hold Hyper alone).",
        "Mostra todos os atalhos Hyper na tela (também aparece ao segurar o Hyper sozinho)."
    ),
    a!(
        "settings.find",
        General,
        "Search the settings",
        "Buscar nas configurações",
        "Finds any setting or command by its name or by what it does, and takes you there.",
        "Acha qualquer opção ou comando pelo nome ou pelo que faz, e leva até lá."
    ),
    a!(
        "look.toggle_mode",
        General,
        "Switch between light and dark",
        "Alternar claro e escuro",
        "Changes the look of Keywright's windows.",
        "Muda a aparência das janelas do Keywright."
    ),
    a!(
        "core.toggle_pause",
        General,
        "Pause or resume Keywright",
        "Pausar ou retomar o Keywright",
        "Turns every shortcut, remap, gesture and expansion off until you resume.",
        "Desliga atalhos, remapeamentos, gestos e expansões até você retomar."
    ),
    a!(
        "core.reload",
        General,
        "Reload configuration",
        "Recarregar configuração",
        "Read the configuration files again.",
        "Lê os arquivos de configuração de novo."
    ),
    a!(
        "core.quit",
        General,
        "Quit Keywright",
        "Sair do Keywright",
        "Close Keywright completely.",
        "Fecha o Keywright por completo."
    ),
    // Clipboard
    a!(
        "clipboard.open",
        Clipboard,
        "Clipboard history",
        "Histórico da área de transferência",
        "Everything you copied: search, pin, paste again. Images and files too.",
        "Tudo o que você copiou: busque, fixe, cole de novo. Imagens e arquivos também."
    ),
    a!(
        "clipboard.paste_plain",
        Clipboard,
        "Paste as plain text",
        "Colar como texto simples",
        "Paste the last copied text without its formatting (fonts, colours, links).",
        "Cola o último texto copiado sem formatação (fontes, cores, links)."
    ),
    a!(
        "clipboard.toggle_capture",
        Clipboard,
        "Pause clipboard history",
        "Pausar histórico",
        "Stop or restart keeping what you copy (for a moment of private work).",
        "Para ou volta a guardar o que você copia (para um momento de trabalho privado)."
    ),
    a!(
        "clipboard.clear",
        Clipboard,
        "Clear clipboard history",
        "Limpar histórico",
        "Delete every item that is not pinned.",
        "Apaga todos os itens não fixados."
    ),
    a!(
        "queue.toggle",
        Clipboard,
        "Paste in sequence: start or cancel",
        "Colar em sequência: iniciar/parar",
        "Copy several things one after the other, then paste them in the same order. Good for forms.",
        "Copie várias coisas, uma depois da outra, e cole na mesma ordem. Bom para formulários."
    ),
    a!(
        "queue.paste_next",
        Clipboard,
        "Paste the next in the sequence",
        "Colar o próximo da sequência",
        "Pastes the oldest copy still waiting. With no sequence running, starts one.",
        "Cola a cópia mais antiga que ainda espera. Sem sequência em andamento, inicia uma."
    ),
    // Windows
    a!(
        "window.toggle_topmost",
        Windows,
        "Always on top",
        "Sempre visível",
        "Keep the active window above all others (press again to undo).",
        "Mantém a janela ativa acima das outras (aperte de novo para desfazer)."
    ),
    a!(
        "window.ghost",
        Windows,
        "Ghost window",
        "Janela fantasma",
        "Makes the active window see-through, always on top, and lets clicks pass through it to what is behind. Use the tray menu or \"Restore ghost windows\" to bring it back.",
        "Deixa a janela ativa transparente, sempre na frente, e os cliques passam através dela para o que está atrás. Use o menu da bandeja ou \"Restaurar janelas fantasma\" para voltar."
    ),
    a!(
        "window.unghost_all",
        Windows,
        "Restore ghost windows",
        "Restaurar janelas fantasma",
        "Brings every ghost window back to normal.",
        "Volta todas as janelas fantasma ao normal."
    ),
    a!(
        "window.maximize_in_zone",
        Windows,
        "Maximize or restore",
        "Maximizar ou restaurar",
        "Maximize the active window, or restore it.",
        "Maximiza a janela ativa, ou restaura."
    ),
    a!(
        "window.almost_maximize",
        Windows,
        "Almost maximize",
        "Quase maximizar",
        "Fill the screen but keep a small margin around the window.",
        "Ocupa a tela, mas com uma pequena margem em volta."
    ),
    a!(
        "window.center",
        Windows,
        "Center window",
        "Centralizar janela",
        "Move the active window to the middle of its screen.",
        "Move a janela ativa para o meio da tela."
    ),
    a!(
        "window.minimize",
        Windows,
        "Minimize window",
        "Minimizar janela",
        "Minimize the active window.",
        "Minimiza a janela ativa."
    ),
    a!(
        "window.zone_left",
        Windows,
        "Zone to the left",
        "Zona à esquerda",
        "Move the active window into the zone on its left (repeat to keep going).",
        "Move a janela ativa para a zona à esquerda (repita para continuar)."
    ),
    a!(
        "window.zone_right",
        Windows,
        "Zone to the right",
        "Zona à direita",
        "Move the active window into the zone on its right.",
        "Move a janela ativa para a zona à direita."
    ),
    a!(
        "window.zone_up",
        Windows,
        "Zone above",
        "Zona acima",
        "Move the active window into the zone above.",
        "Move a janela ativa para a zona acima."
    ),
    a!(
        "window.zone_down",
        Windows,
        "Zone below",
        "Zona abaixo",
        "Move the active window into the zone below.",
        "Move a janela ativa para a zona abaixo."
    ),
    a!(
        "window.monitor_next",
        Windows,
        "Next monitor",
        "Próximo monitor",
        "Send the active window to the next screen, keeping its place.",
        "Manda a janela ativa para a próxima tela, na mesma posição."
    ),
    a!(
        "window.monitor_prev",
        Windows,
        "Previous monitor",
        "Monitor anterior",
        "Send the active window to the previous screen.",
        "Manda a janela ativa para a tela anterior."
    ),
    a!(
        "desk.save",
        Windows,
        "Save the desk",
        "Salvar a mesa",
        "Remembers which apps are open and where each window is. Kept encrypted on this PC.",
        "Guarda quais apps estão abertos e onde está cada janela. Fica criptografado neste PC."
    ),
    a!(
        "desk.restore",
        Windows,
        "Restore the last desk",
        "Restaurar a última mesa",
        "Puts every window of the desk saved last back in its place and opens the apps that are missing.",
        "Põe cada janela da última mesa salva no lugar e abre os apps que faltam."
    ),
    // Text
    a!(
        "text.upper",
        Text,
        "UPPERCASE selection",
        "Seleção em MAIÚSCULAS",
        "Turn the selected text into capitals, in any app.",
        "Transforma o texto selecionado em maiúsculas, em qualquer app."
    ),
    a!(
        "text.lower",
        Text,
        "lowercase selection",
        "Seleção em minúsculas",
        "Turn the selected text into small letters.",
        "Transforma o texto selecionado em minúsculas."
    ),
    a!(
        "text.title",
        Text,
        "Title Case selection",
        "Seleção Em Título",
        "Capitalize Each Word (small words stay small).",
        "Inicial Maiúscula Em Cada Palavra (palavras curtas ficam minúsculas)."
    ),
    a!(
        "text.sentence",
        Text,
        "Sentence case selection",
        "Seleção em frase",
        "First letter of each sentence in capitals.",
        "Primeira letra de cada frase em maiúscula."
    ),
    a!(
        "text.one_line",
        Text,
        "Join lines",
        "Juntar linhas",
        "Put the selected lines on one line.",
        "Coloca as linhas selecionadas numa só."
    ),
    a!(
        "text.trim",
        Text,
        "Trim spaces",
        "Tirar espaços",
        "Remove extra spaces at the start and end of each line.",
        "Remove espaços sobrando no início e no fim de cada linha."
    ),
    a!(
        "text.sort_lines",
        Text,
        "Sort lines",
        "Ordenar linhas",
        "Sort the selected lines A to Z.",
        "Ordena as linhas selecionadas de A a Z."
    ),
    a!(
        "text.dedupe_lines",
        Text,
        "Remove duplicate lines",
        "Remover linhas repetidas",
        "Keep the first copy of each line.",
        "Mantém a primeira cópia de cada linha."
    ),
    a!(
        "text.snake",
        Text,
        "snake_case selection",
        "Seleção em snake_case",
        "For code: words_joined_like_this.",
        "Para código: palavras_assim."
    ),
    a!(
        "text.kebab",
        Text,
        "kebab-case selection",
        "Seleção em kebab-case",
        "For code and links: words-joined-like-this.",
        "Para código e links: palavras-assim."
    ),
    a!(
        "text.camel",
        Text,
        "camelCase selection",
        "Seleção em camelCase",
        "For code: wordsJoinedLikeThis.",
        "Para código: palavrasAssim."
    ),
    a!(
        "expansion.toggle",
        Text,
        "Text expansion on/off",
        "Expansão de texto liga/desliga",
        "Turn snippets on or off.",
        "Liga ou desliga os snippets."
    ),
    // Audio
    a!(
        "audio.mixer",
        Audio,
        "Volume mixer",
        "Mixer de volume",
        "Volume of each app, and the output device.",
        "Volume de cada app e o dispositivo de saída."
    ),
    a!(
        "audio.volume_up",
        Audio,
        "Volume up",
        "Aumentar volume",
        "Raise the system volume.",
        "Aumenta o volume do sistema."
    ),
    a!(
        "audio.volume_down",
        Audio,
        "Volume down",
        "Diminuir volume",
        "Lower the system volume.",
        "Diminui o volume do sistema."
    ),
    a!(
        "audio.mute",
        Audio,
        "Mute sound",
        "Silenciar som",
        "Mute or unmute the speakers.",
        "Silencia ou reativa o som."
    ),
    a!(
        "audio.mic_mute",
        Audio,
        "Mute microphone",
        "Silenciar microfone",
        "Mute or unmute the default microphone (for calls).",
        "Silencia ou reativa o microfone padrão (para chamadas)."
    ),
    a!(
        "audio.next_output",
        Audio,
        "Next output device",
        "Próxima saída de som",
        "Switch the default output (speakers, headphones, HDMI...).",
        "Troca a saída padrão (alto-falantes, fones, HDMI...)."
    ),
    a!(
        "audio.app_up",
        Audio,
        "Volume up for the app in front",
        "Aumentar volume do app em uso",
        "Raise only the volume of the app you are using (its own mixer slider).",
        "Aumenta só o volume do app que você está usando (o controle dele no mixer)."
    ),
    a!(
        "audio.app_down",
        Audio,
        "Volume down for the app in front",
        "Diminuir volume do app em uso",
        "Lower only the volume of the app you are using.",
        "Diminui só o volume do app que você está usando."
    ),
    a!(
        "audio.app_mute",
        Audio,
        "Mute the app in front",
        "Silenciar o app em uso",
        "Mute or unmute only the app you are using.",
        "Silencia ou reativa só o app que você está usando."
    ),
    a!(
        "audio.solo",
        Audio,
        "Only hear the app in front",
        "Ouvir só o app em uso",
        "Mutes every other app; run it again to bring their sound back.",
        "Silencia todos os outros apps; rode de novo para trazer o som deles de volta."
    ),
    a!(
        "audio.next_input",
        Audio,
        "Next microphone",
        "Próximo microfone",
        "Switch the default microphone (headset, webcam, built-in...).",
        "Troca o microfone padrão (headset, webcam, embutido...)."
    ),
    a!(
        "media.play_pause",
        Audio,
        "Play / pause",
        "Tocar / pausar",
        "The media Play/Pause key: works with Spotify, browsers, players.",
        "A tecla de mídia Tocar/Pausar: funciona com Spotify, navegadores, players."
    ),
    a!(
        "media.next",
        Audio,
        "Next track",
        "Próxima faixa",
        "The media Next key.",
        "A tecla de mídia Próxima."
    ),
    a!(
        "media.previous",
        Audio,
        "Previous track",
        "Faixa anterior",
        "The media Previous key.",
        "A tecla de mídia Anterior."
    ),
    // Macros
    a!(
        "macro.record_toggle",
        Macros,
        "Record a macro",
        "Gravar macro",
        "Start or stop recording keys and clicks. A red pill shows while recording.",
        "Inicia ou para a gravação de teclas e cliques. Uma pílula vermelha aparece enquanto grava."
    ),
    a!(
        "macro.play_last",
        Macros,
        "Play the last macro",
        "Tocar a última macro",
        "Play the most recent macro. Esc three times stops it.",
        "Toca a macro mais recente. Esc três vezes para."
    ),
    a!(
        "macro.stop",
        Macros,
        "Stop the macro",
        "Parar a macro",
        "Stop a macro that is playing.",
        "Para uma macro que está tocando."
    ),
    // Tools
    a!(
        "screen.copy_text",
        Tools,
        "Copy text from the screen",
        "Copiar texto da tela",
        "Select an area and the text in it goes to the clipboard: images, videos, error windows. Read by Windows on this PC; the picture is not kept.",
        "Selecione uma área e o texto dela vai para a área de transferência: imagens, vídeos, janelas de erro. Lido pelo Windows neste PC; a imagem não é guardada."
    ),
    a!(
        "ring.open",
        Tools,
        "Mouse ring",
        "Menu no mouse",
        "Your chosen actions in a circle around the pointer. Can also open by holding a mouse button.",
        "Suas ações escolhidas num círculo em volta do ponteiro. Também abre segurando um botão do mouse."
    ),
    a!(
        "everything.search",
        Tools,
        "Search files (Everything)",
        "Buscar arquivos (Everything)",
        "Instant file search through Everything, if it is installed.",
        "Busca instantânea de arquivos pelo Everything, se estiver instalado."
    ),
    a!(
        "shelf.toggle",
        Tools,
        "Shelf",
        "Prateleira",
        "A floating tray to park files while you work.",
        "Uma bandeja flutuante para guardar arquivos enquanto você trabalha."
    ),
    a!(
        "awake.toggle",
        Tools,
        "Keep awake",
        "Manter acordado",
        "Stop the PC from sleeping or turning off the screen until you turn it off.",
        "Impede o PC de dormir ou apagar a tela até você desligar."
    ),
    a!(
        "config.open",
        Tools,
        "Open configuration folder",
        "Abrir pasta de configuração",
        "Where settings.toml and snippets.toml live.",
        "Onde ficam settings.toml e snippets.toml."
    ),
    a!(
        "log.open",
        Tools,
        "Open the log",
        "Abrir o log",
        "What Keywright did (never what you typed).",
        "O que o Keywright fez (nunca o que você digitou)."
    ),
    a!(
        "app.check_updates",
        General,
        "Check for updates",
        "Procurar atualizações",
        "Asks GitHub whether a newer Keywright exists. Nothing about you is sent.",
        "Pergunta ao GitHub se há um Keywright mais novo. Nada sobre você é enviado."
    ),
    a!(
        "app.install_update",
        General,
        "Install the update and restart",
        "Instalar a atualização e reiniciar",
        "Downloads the new version, checks it against its checksum and restarts.",
        "Baixa a nova versão, confere com o checksum e reinicia."
    ),
    // Network
    a!(
        "network.open",
        Network,
        "Network tools",
        "Ferramentas de rede",
        "Addresses, live route, ping, DNS, ports, watched servers and subnets in one window.",
        "Endereços, rota ao vivo, ping, DNS, portas, servidores vigiados e sub-redes em uma janela."
    ),
    a!(
        "network.check",
        Network,
        "Is it the internet or is it me?",
        "É a internet ou sou eu?",
        "Tests the Wi-Fi or cable, the router, the internet, DNS and web pages, and says where the problem is. Contacts 1.1.1.1 and www.msftconnecttest.com, only when you ask.",
        "Testa o Wi-Fi ou cabo, o roteador, a internet, o DNS e as páginas, e diz onde está o problema. Fala com 1.1.1.1 e www.msftconnecttest.com, só quando você pede."
    ),
    a!(
        "system.copy_ip",
        Network,
        "Copy my IP address",
        "Copiar meu endereço IP",
        "Copies the local IPv4 address of the connected adapter.",
        "Copia o endereço IPv4 local do adaptador conectado."
    ),
    a!(
        "system.public_ip",
        Network,
        "Copy my public IP address",
        "Copiar meu IP público",
        "Asks api.ipify.org for the address the internet sees and copies it. Only runs when you ask.",
        "Pergunta ao api.ipify.org o endereço que a internet vê e o copia. Só roda quando você pede."
    ),
    a!(
        "system.flush_dns",
        Network,
        "Clear the DNS cache",
        "Limpar o cache DNS",
        "Same as ipconfig /flushdns. Helps when a site moved or will not load.",
        "O mesmo que ipconfig /flushdns. Ajuda quando um site mudou ou não carrega."
    ),
    a!(
        "network.route",
        Network,
        "Live route (traceroute, MTR)",
        "Rota ao vivo (traceroute, MTR)",
        "Every hop to a host, measured once a second, and where it gets worse.",
        "Cada salto até um servidor, medido uma vez por segundo, e onde piora."
    ),
    a!(
        "network.ping",
        Network,
        "Ping",
        "Ping",
        "Delay, jitter and loss of a host or a port, live.",
        "Atraso, jitter e perda de um servidor ou porta, ao vivo."
    ),
    a!(
        "network.dns",
        Network,
        "DNS lookup",
        "Consulta DNS",
        "Asks any DNS server for A, AAAA, MX, TXT and other records.",
        "Pergunta a qualquer servidor DNS por registros A, AAAA, MX, TXT e outros."
    ),
    a!(
        "network.ports",
        Network,
        "Ports",
        "Portas",
        "What listens on this PC, and a test of the ports of another.",
        "O que escuta neste PC, e um teste das portas de outro."
    ),
    a!(
        "network.watch",
        Network,
        "Watch servers",
        "Vigiar servidores",
        "Tells you when a server, port or site goes down, and when it is back.",
        "Avisa quando um servidor, porta ou site cai, e quando volta."
    ),
    a!(
        "network.subnet",
        Network,
        "Subnet calculator",
        "Calculadora de sub-redes",
        "Mask, range and hosts of a network, and how it splits.",
        "Máscara, faixa e hosts de uma rede, e como ela se divide."
    ),
    // System (quick actions)
    a!(
        "usage.show",
        General,
        "Usage summary",
        "Resumo de uso",
        "Which commands you use most and which shortcuts you forgot. Counts names of commands only, on this PC.",
        "Quais comandos você mais usa e quais atalhos esqueceu. Conta só nomes de comandos, neste PC."
    ),
    a!(
        "power.next_plan",
        System,
        "Next power plan",
        "Próximo plano de energia",
        "Switches to the next Windows power plan (e.g. Balanced → High performance → Power saver).",
        "Troca para o próximo plano de energia do Windows (ex.: Equilibrado → Alto desempenho → Economia)."
    ),
    a!(
        "power.battery",
        System,
        "Battery status",
        "Estado da bateria",
        "Shows charge, power source and battery health on screen.",
        "Mostra carga, fonte de energia e saúde da bateria na tela."
    ),
    a!(
        "system.clean_temp",
        System,
        "Clean temporary files",
        "Limpar arquivos temporários",
        "Deletes items in your Temp folder older than a day. Files in use are skipped.",
        "Apaga itens da sua pasta Temp com mais de um dia. Arquivos em uso são pulados."
    ),
    a!(
        "system.empty_recycle_bin",
        System,
        "Empty the Recycle Bin",
        "Esvaziar a Lixeira",
        "Windows asks for confirmation first.",
        "O Windows pede confirmação antes."
    ),
    a!(
        "system.restart_explorer",
        System,
        "Restart Explorer",
        "Reiniciar o Explorer",
        "Fixes a stuck taskbar or Start menu. Open File Explorer windows close.",
        "Resolve barra de tarefas ou menu Iniciar travados. Janelas do Explorador de Arquivos fecham."
    ),
    a!(
        "system.screen_off",
        System,
        "Turn the screen off",
        "Desligar a tela",
        "The screen comes back when you move the mouse or press a key.",
        "A tela volta ao mexer o mouse ou apertar uma tecla."
    ),
    a!(
        "system.lock",
        System,
        "Lock the PC",
        "Bloquear o PC",
        "Same as Win+L.",
        "O mesmo que Win+L."
    ),
];

pub fn find(id: &str) -> Option<&'static ActionInfo> {
    ACTIONS.iter().find(|a| a.id == id)
}

/// Splits `launch:notes` into ("launch", "notes").
pub fn split(id: &str) -> (&str, Option<&str>) {
    match id.split_once(':') {
        Some((a, b)) => (a, Some(b)),
        None => (id, None),
    }
}

/// A readable name for any action id, including dynamic ones.
/// `launcher_name` resolves launcher ids.
pub fn label(id: &str, lang: Lang, launcher_name: impl Fn(&str) -> Option<String>) -> String {
    let pt = lang == Lang::Pt;
    if let Some(a) = find(id) {
        return a.label(lang).to_string();
    }
    match split(id) {
        ("launch", Some(l)) => {
            let n = launcher_name(l).unwrap_or_else(|| l.to_string());
            if pt {
                format!("Abrir {n}")
            } else {
                format!("Open {n}")
            }
        }
        ("macro.play", Some(m)) => {
            if pt {
                format!("Tocar macro \u{201c}{m}\u{201d}")
            } else {
                format!("Play macro \u{201c}{m}\u{201d}")
            }
        }
        ("snippet.insert", Some(t)) => {
            if pt {
                format!("Inserir snippet {t}")
            } else {
                format!("Insert snippet {t}")
            }
        }
        ("profile.load", Some(p)) => {
            if pt {
                format!("Mudar para o perfil {p}")
            } else {
                format!("Switch to profile {p}")
            }
        }
        ("desk.restore", Some(d)) => {
            if pt {
                format!(
                    "Restaurar a mesa \u{201c}{}\u{201d}",
                    crate::desks::label(d, pt)
                )
            } else {
                format!(
                    "Restore desk \u{201c}{}\u{201d}",
                    crate::desks::label(d, pt)
                )
            }
        }
        (v, Some(host)) if v.starts_with("network.") => {
            let tool = find(v).map_or(v, |a| a.label(lang));
            format!("{tool}: {host}")
        }
        ("dns.set", Some(d)) => format!("DNS: {}", crate::dns::label(d, pt)),
        ("look.style", Some(s)) => {
            let name = crate::look::PRESETS
                .iter()
                .find(|p| p.id == s)
                .map_or(s, |p| if pt { p.pt } else { p.en });
            format!("{}: {name}", if pt { "Estilo" } else { "Style" })
        }
        ("settings.page", Some(p)) => {
            if pt {
                format!("Configurações: {p}")
            } else {
                format!("Settings: {p}")
            }
        }
        _ => id.to_string(),
    }
}

/// Commands about the window in front or what is on the screen. Run from a
/// popup, they must wait until the popup is gone and the user's window is
/// back.
pub fn acts_behind_popup(id: &str) -> bool {
    (id.starts_with("window.") && id != "window.unghost_all")
        || id.starts_with("text.")
        || id.starts_with("text:")
        || id.starts_with("audio.app_")
        || id.starts_with("macro.play")
        || id.starts_with("screen.copy_text")
        || matches!(
            id,
            "audio.solo" | "clipboard.paste_plain" | "queue.paste_next"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_unique_and_defaults_known() {
        let mut ids: Vec<&str> = ACTIONS.iter().map(|a| a.id).collect();
        ids.sort_unstable();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n, "duplicate action id");
        for s in crate::settings::default_shortcuts() {
            assert!(
                find(&s.action).is_some(),
                "default uses unknown {}",
                s.action
            );
        }
    }

    #[test]
    fn dynamic_labels() {
        let name = |id: &str| (id == "app1").then(|| "Notepad".to_string());
        assert_eq!(label("launch:app1", Lang::En, name), "Open Notepad");
        assert_eq!(label("launch:zz", Lang::Pt, |_| None), "Abrir zz");
        assert!(label("macro.play:Test", Lang::En, |_| None).contains("Test"));
        assert_eq!(label("dns.set:auto", Lang::Pt, |_| None), "DNS: Automático");
        assert_eq!(
            label("look.style:paper", Lang::Pt, |_| None),
            "Estilo: Papel"
        );
        assert_eq!(label("look.style:Mine", Lang::En, |_| None), "Style: Mine");
        assert_eq!(
            label("clipboard.open", Lang::Pt, |_| None),
            "Histórico da área de transferência"
        );
    }

    #[test]
    fn commands_about_the_window_in_front_wait_for_the_popup() {
        for id in [
            "window.center",
            "text.upper",
            "macro.play:Login",
            "queue.paste_next",
            "screen.copy_text",
        ] {
            assert!(acts_behind_popup(id), "{id}");
        }
        for id in ["window.unghost_all", "palette.open", "queue.toggle"] {
            assert!(!acts_behind_popup(id), "{id}");
        }
    }
}

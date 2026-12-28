//! UI strings for the tray (DESIGN.md "Voice"). English and Brazilian
//! Portuguese first; Spanish and Italian come later.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Pt,
}

impl Lang {
    /// From a BCP-47 tag such as `pt-BR`, `pt-PT` or `en-US`.
    pub fn from_tag(tag: &str) -> Lang {
        let primary = tag
            .split(['-', '_'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match primary.as_str() {
            "pt" => Lang::Pt,
            _ => Lang::En,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Strings {
    pub tip_running: &'static str,
    pub tip_paused: &'static str,
    pub pause: &'static str,
    pub resume: &'static str,
    pub reload: &'static str,
    pub open_config: &'static str,
    pub open_log: &'static str,
    pub start_at_login: &'static str,
    pub quit: &'static str,
    pub paused_title: &'static str,
    pub paused_body: &'static str,
    pub config_error_title: &'static str,
    pub config_reloaded: &'static str,
    pub already_running: &'static str,
    pub hook_failed: &'static str,
}

const EN: Strings = Strings {
    tip_running: "Keywright — running",
    tip_paused: "Keywright — paused",
    pause: "Pause\tHyper+Esc",
    resume: "Resume\tHyper+Esc",
    reload: "Reload configuration",
    open_config: "Open configuration folder",
    open_log: "Open log",
    start_at_login: "Start with Windows",
    quit: "Quit Keywright",
    paused_title: "Keywright paused",
    paused_body: "Your keyboard works as normal. Hyper+Esc or the tray menu resumes.",
    config_error_title: "Configuration not applied",
    config_reloaded: "Configuration reloaded.",
    already_running: "Keywright is already running. It lives in the tray (^ next to the clock).",
    hook_failed: "Keyboard features could not start. See the log.",
};

const PT: Strings = Strings {
    tip_running: "Keywright — ativo",
    tip_paused: "Keywright — pausado",
    pause: "Pausar\tHyper+Esc",
    resume: "Retomar\tHyper+Esc",
    reload: "Recarregar configuração",
    open_config: "Abrir pasta de configuração",
    open_log: "Abrir log",
    start_at_login: "Iniciar com o Windows",
    quit: "Sair do Keywright",
    paused_title: "Keywright pausado",
    paused_body: "O teclado funciona normalmente. Hyper+Esc ou o menu da bandeja retoma.",
    config_error_title: "Configuração não aplicada",
    config_reloaded: "Configuração recarregada.",
    already_running: "O Keywright já está rodando. Ele fica na bandeja (^ ao lado do relógio).",
    hook_failed: "Os recursos de teclado não iniciaram. Veja o log.",
};

pub fn strings(lang: Lang) -> &'static Strings {
    match lang {
        Lang::En => &EN,
        Lang::Pt => &PT,
    }
}

/// Messages written in English by code that does not know the language, and
/// the same in Portuguese. `{}` stands for any text, translated too.
const KNOWN: &[(&str, &str)] = &[
    ("only one output device", "só há um dispositivo de saída"),
    ("only one microphone", "só há um microfone"),
    ("no microphone found", "nenhum microfone encontrado"),
    (
        "no connected network adapter",
        "nenhum adaptador de rede conectado",
    ),
    ("could not lock the PC", "não foi possível bloquear o PC"),
    ("no zone in that direction", "não há zona nessa direção"),
    ("the desk needs a name", "a mesa precisa de um nome"),
    ("power plan not found", "plano de energia não encontrado"),
    (
        "not available on this Windows version",
        "não disponível nesta versão do Windows",
    ),
    ("the file is not there", "o arquivo não está lá"),
    (
        "this is not a Keywright backup",
        "isto não é um backup do Keywright",
    ),
    (
        "Windows kept the previous servers",
        "o Windows manteve os servidores anteriores",
    ),
    ("the command did not start", "o comando não começou"),
    ("the command took too long", "o comando demorou demais"),
    ("type a name", "digite um nome"),
    (
        "a name can't contain < > : \" / \\ | ? *",
        "um nome não pode ter < > : \" / \\ | ? *",
    ),
    (
        "a name can't end with a dot",
        "um nome não pode terminar com ponto",
    ),
    ("Windows reserves that name", "o Windows reserva esse nome"),
    ("use at most {} characters", "use no máximo {} caracteres"),
    ("no address", "nenhum endereço"),
    (
        "\"{}\" cannot be a DNS server",
        "\"{}\" não pode ser um servidor DNS",
    ),
    (
        "encryption is not available; nothing is written",
        "a criptografia não está disponível; nada é gravado",
    ),
    ("no profile \"{}\"", "não há perfil \"{}\""),
    ("no .yml files in {}", "nenhum arquivo .yml em {}"),
    // Shortcuts and remapped keys.
    ("empty shortcut", "atalho vazio"),
    (
        "a double tap names one key: double+shift",
        "um toque duplo tem uma tecla só: double+shift",
    ),
    (
        "\"{}\" can't be double-tapped (use Shift, Ctrl or Alt)",
        "\"{}\" não aceita toque duplo (use Shift, Ctrl ou Alt)",
    ),
    ("\"{}\" is not a modifier", "\"{}\" não é um modificador"),
    ("unknown key \"{}\"", "tecla desconhecida \"{}\""),
    (
        "a shortcut needs a key besides the modifiers",
        "um atalho precisa de uma tecla além dos modificadores",
    ),
    (
        "a key cannot be remapped to itself",
        "uma tecla não pode virar ela mesma",
    ),
    ("remap: {}", "remapeamento: {}"),
    (
        "remap of {} skipped: it is the Hyper key",
        "remapeamento de {} ignorado: é a tecla Hyper",
    ),
    ("remap {}: {}", "remapeamento de {}: {}"),
    (
        "{} is remapped twice for {}",
        "{} foi remapeada duas vezes em {}",
    ),
    ("{} is remapped twice", "{} foi remapeada duas vezes"),
    ("shortcut \"{}\": {}", "atalho \"{}\": {}"),
    (
        "{} is assigned twice in {}; only the first one works",
        "{} está em dois comandos em {}; só o primeiro funciona",
    ),
    (
        "{} is assigned twice; only the first one works",
        "{} está em dois comandos; só o primeiro funciona",
    ),
    (
        "{}: only Hyper shortcuts can be limited to one app ({})",
        "{}: só atalhos com Hyper podem valer num app só ({})",
    ),
    (
        "{} overlaps another double tap",
        "{} coincide com outro toque duplo",
    ),
    (
        "{}: that is the Hyper key itself",
        "{}: essa é a própria tecla Hyper",
    ),
    ("{}: that is the Hyper key", "{}: essa é a tecla Hyper"),
    (
        "{} needs a Hyper key (Keyboard → Hyper key)",
        "{} precisa de uma tecla Hyper (Teclado → Tecla Hyper)",
    ),
    (
        "{}: Hyper combines with Shift only",
        "{}: o Hyper só combina com Shift",
    ),
    (
        "{} replaces the arrow key on that letter",
        "{} toma o lugar da seta nessa letra",
    ),
    (
        "{} has no Ctrl, Alt or Win: it would stop that key from typing",
        "{} não tem Ctrl, Alt nem Win: a tecla deixaria de digitar",
    ),
    ("accents: {}", "acentos: {}"),
    (
        "{}: this key cannot be a global shortcut",
        "{}: essa tecla não pode ser um atalho global",
    ),
    (
        "{}: already used by Windows or another app",
        "{}: já é usado pelo Windows ou por outro app",
    ),
];

/// What the `{}` of `pattern` stand for in `msg`, if it has that form.
fn holes<'a>(pattern: &str, msg: &'a str) -> Option<Vec<&'a str>> {
    let mut parts = pattern.split("{}");
    let mut rest = msg.strip_prefix(parts.next()?)?;
    let mut out = Vec::new();
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        let at = match (part, parts.peek()) {
            // The last piece has to end the message.
            (_, None) => rest.len().checked_sub(part.len())?,
            _ => rest.find(part)?,
        };
        let after = rest.get(at..)?.strip_prefix(part)?;
        out.push(&rest[..at]);
        rest = after;
    }
    rest.is_empty().then_some(out)
}

/// A message in the language of the user. Unknown ones stay as they are.
pub fn known(msg: &str, pt: bool) -> String {
    let found = KNOWN
        .iter()
        .filter(|_| pt)
        .find_map(|(en, p)| Some((*p, holes(en, msg)?)));
    let Some((p, holes)) = found else {
        return msg.to_string();
    };
    let mut parts = p.split("{}");
    let mut out = parts.next().unwrap_or_default().to_string();
    for (part, hole) in parts.zip(holes) {
        out.push_str(&known(hole, pt));
        out.push_str(part);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portuguese_variants_map_to_pt_and_the_rest_to_english() {
        assert_eq!(Lang::from_tag("pt-BR"), Lang::Pt);
        assert_eq!(Lang::from_tag("pt_PT"), Lang::Pt);
        assert_eq!(Lang::from_tag("it-IT"), Lang::En);
        assert_eq!(Lang::from_tag(""), Lang::En);
    }

    #[test]
    fn messages_with_names_in_them_are_translated() {
        assert_eq!(known("type a name", true), "digite um nome");
        assert_eq!(known("type a name", false), "type a name");
        assert_eq!(known("something else: ç", true), "something else: ç");
        assert_eq!(
            known("shortcut \"foo+k\": \"foo\" is not a modifier", true),
            "atalho \"foo+k\": \"foo\" não é um modificador"
        );
        assert_eq!(
            known("remap F1: unknown key \"zz\"", true),
            "remapeamento de F1: tecla desconhecida \"zz\""
        );
        assert_eq!(
            known(
                "Hyper + V is assigned twice in code.exe; only the first one works",
                true
            ),
            "Hyper + V está em dois comandos em code.exe; só o primeiro funciona"
        );
        assert_eq!(
            known("F1 is remapped twice", true),
            "F1 foi remapeada duas vezes"
        );
        // As many holes on both sides.
        for (en, pt) in KNOWN {
            assert_eq!(en.matches("{}").count(), pt.matches("{}").count(), "{en}");
        }
    }

    #[test]
    fn tray_tooltips_fit_the_windows_limit() {
        // NOTIFYICONDATA.szTip holds 128 UTF-16 units including the NUL.
        for s in [strings(Lang::En), strings(Lang::Pt)] {
            assert!(s.tip_running.encode_utf16().count() < 128);
            assert!(s.tip_paused.encode_utf16().count() < 128);
            // Balloon text: szInfo holds 256 units.
            assert!(s.already_running.encode_utf16().count() < 256);
            assert!(s.paused_body.encode_utf16().count() < 256);
        }
    }
}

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

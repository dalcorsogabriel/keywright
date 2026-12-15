//! A short description of this PC, for the System page.

use crate::cleanup::human_size;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Disk {
    /// "C:".
    pub letter: String,
    pub free: u64,
    pub total: u64,
}

impl Disk {
    /// "120.5 GB free of 237.0 GB".
    pub fn text(&self, pt: bool) -> String {
        let f = if pt { "livres de" } else { "free of" };
        format!("{} {f} {}", human_size(self.free), human_size(self.total))
    }

    /// Share used, 0–100.
    pub fn used_percent(&self) -> u8 {
        self.free
            .saturating_mul(100)
            .checked_div(self.total)
            .map_or(0, |free| (100 - free.min(100)) as u8)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SysInfo {
    pub computer: String,
    pub user: String,
    /// "Windows 11 Pro 24H2 (build 26100)".
    pub windows: String,
    pub cpu: String,
    pub cores: usize,
    pub uptime_secs: u64,
    pub ram_total: u64,
    pub ram_free: u64,
    /// Local fixed and removable drives only (network drives can block).
    pub disks: Vec<Disk>,
}

impl SysInfo {
    pub fn memory_text(&self, pt: bool) -> String {
        let used = self.ram_total.saturating_sub(self.ram_free);
        let pct = (used.saturating_mul(100))
            .checked_div(self.ram_total)
            .unwrap_or(0);
        if pt {
            format!(
                "{} de {} em uso ({pct}%)",
                human_size(used),
                human_size(self.ram_total)
            )
        } else {
            format!(
                "{} of {} in use ({pct}%)",
                human_size(used),
                human_size(self.ram_total)
            )
        }
    }
}

/// Registry names say "Windows 10" on Windows 11; the build tells them apart.
pub fn windows_name(product: &str, display: &str, build: u32) -> String {
    let product = if build >= 22000 {
        product.replace("Windows 10", "Windows 11")
    } else {
        product.to_string()
    };
    let mut s = product.trim().to_string();
    if !display.is_empty() {
        s.push(' ');
        s.push_str(display.trim());
    }
    if build > 0 {
        s.push_str(&format!(" (build {build})"));
    }
    s
}

/// "3 days 4 h", "5 h 12 min", "8 min".
pub fn uptime_text(secs: u64, pt: bool) -> String {
    let (d, h, m) = (secs / 86_400, secs % 86_400 / 3600, secs % 3600 / 60);
    let days = |n: u64| match (n == 1, pt) {
        (true, true) => "dia",
        (false, true) => "dias",
        (true, false) => "day",
        (false, false) => "days",
    };
    if d > 0 {
        format!("{d} {} {h} h", days(d))
    } else if h > 0 {
        format!("{h} h {m} min")
    } else {
        format!("{m} min")
    }
}

/// Battery state and wear, when the PC has one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub on_ac: bool,
    /// Capacity when new and today, in mWh (0 = unknown).
    pub design_mwh: u32,
    pub full_mwh: u32,
    /// Charge cycles (0 = not reported).
    pub cycles: u32,
}

impl Battery {
    /// Today's full charge as a share of the new battery's, 0–100.
    pub fn health(&self) -> Option<u8> {
        if self.design_mwh == 0 || self.full_mwh == 0 {
            return None;
        }
        Some((u64::from(self.full_mwh) * 100 / u64::from(self.design_mwh)).min(100) as u8)
    }

    /// "82% · charging" / "82% · na bateria".
    pub fn status_text(&self, pt: bool) -> String {
        let state = match (self.on_ac, pt) {
            (true, true) => "na tomada",
            (true, false) => "plugged in",
            (false, true) => "na bateria",
            (false, false) => "on battery",
        };
        format!("{}% · {state}", self.percent)
    }

    /// "Health 87% (41.2 of 47.0 Wh) · 312 cycles".
    pub fn health_text(&self, pt: bool) -> Option<String> {
        let h = self.health()?;
        let wh = |m: u32| f64::from(m) / 1000.0;
        let mut s = if pt {
            format!(
                "Saúde {h}% ({:.1} de {:.1} Wh)",
                wh(self.full_mwh),
                wh(self.design_mwh)
            )
        } else {
            format!(
                "Health {h}% ({:.1} of {:.1} Wh)",
                wh(self.full_mwh),
                wh(self.design_mwh)
            )
        };
        if self.cycles > 0 {
            s.push_str(&if pt {
                format!(" · {} ciclos", self.cycles)
            } else {
                format!(" · {} cycles", self.cycles)
            });
        }
        Some(s)
    }
}

/// A Windows power plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerPlan {
    /// The plan's GUID, as Windows prints it.
    pub id: String,
    pub name: String,
    pub active: bool,
}

/// The plan after the active one, wrapping around.
pub fn next_plan(plans: &[PowerPlan]) -> Option<&PowerPlan> {
    if plans.len() < 2 {
        return None;
    }
    let i = plans.iter().position(|p| p.active).unwrap_or(0);
    plans.get((i + 1) % plans.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_times() {
        assert_eq!(
            windows_name("Windows 10 Pro", "24H2", 26100),
            "Windows 11 Pro 24H2 (build 26100)"
        );
        assert_eq!(
            windows_name("Windows 10 Home", "", 19045),
            "Windows 10 Home (build 19045)"
        );
        assert_eq!(uptime_text(90_000, false), "1 day 1 h");
        assert_eq!(uptime_text(200_000, true), "2 dias 7 h");
        assert_eq!(uptime_text(3_700, false), "1 h 1 min");
        assert_eq!(uptime_text(59, false), "0 min");
    }

    #[test]
    fn sizes_and_shares() {
        let d = Disk {
            letter: "C:".into(),
            free: 25 << 30,
            total: 100 << 30,
        };
        assert_eq!(d.used_percent(), 75);
        assert_eq!(d.text(false), "25.0 GB free of 100.0 GB");
        assert_eq!(Disk::default().used_percent(), 0);
        let s = SysInfo {
            ram_total: 8 << 30,
            ram_free: 2 << 30,
            ..SysInfo::default()
        };
        assert_eq!(s.memory_text(false), "6.0 GB of 8.0 GB in use (75%)");
    }

    #[test]
    fn battery_health() {
        let b = Battery {
            percent: 82,
            on_ac: false,
            design_mwh: 47_000,
            full_mwh: 41_200,
            cycles: 312,
        };
        assert_eq!(b.health(), Some(87));
        assert_eq!(b.status_text(true), "82% · na bateria");
        assert_eq!(
            b.health_text(false).unwrap(),
            "Health 87% (41.2 of 47.0 Wh) · 312 cycles"
        );
        let unknown = Battery {
            full_mwh: 1,
            ..Default::default()
        };
        assert_eq!(unknown.health(), None);
        // A new battery can report more than its design capacity.
        let fresh = Battery {
            design_mwh: 50_000,
            full_mwh: 51_000,
            ..Default::default()
        };
        assert_eq!(fresh.health(), Some(100));
    }

    #[test]
    fn next_power_plan_wraps() {
        let plan = |id: &str, active| PowerPlan {
            id: id.into(),
            name: id.into(),
            active,
        };
        let list = [plan("a", false), plan("b", false), plan("c", true)];
        assert_eq!(next_plan(&list).unwrap().id, "a");
        assert!(next_plan(&[plan("only", true)]).is_none());
    }
}

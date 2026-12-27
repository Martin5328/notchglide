//! Filtro sin dependencias de Windows. El reloj se pasa explícitamente para probar los límites.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub timeout_ms: u64,
    pub mode_idle: bool,
    pub smart_reverse: bool,
    pub reverse_threshold: u8,
    pub first_guard: bool,
    pub hotkey: bool,
    pub auto_recover: bool,
    pub debug: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            timeout_ms: 500,
            mode_idle: true,
            smart_reverse: false,
            reverse_threshold: 3,
            first_guard: false,
            hotkey: false,
            auto_recover: true,
            debug: false,
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Self {
        let mut cfg = Self::default();
        for line in text.trim_start_matches('\u{feff}').lines() {
            let Some((key, value)) = line.split('#').next().unwrap_or("").split_once('=') else {
                continue;
            };
            let value = value.trim().to_ascii_lowercase();
            let flag = |fallback| match value.as_str() {
                "true" | "1" | "yes" | "on" => true,
                "false" | "0" | "no" | "off" => false,
                _ => fallback,
            };
            match key.trim().to_ascii_lowercase().as_str() {
                "timeout_ms" => {
                    if let Ok(n) = value.parse::<u64>() {
                        cfg.timeout_ms = n.clamp(10, 60_000)
                    }
                }
                "mode" if value == "first" || value == "idle" => cfg.mode_idle = value == "idle",
                "smart_reverse" => cfg.smart_reverse = flag(cfg.smart_reverse),
                "reverse_threshold" => {
                    if let Ok(n @ 2..=20) = value.parse() {
                        cfg.reverse_threshold = n
                    }
                }
                "first_guard" => cfg.first_guard = flag(cfg.first_guard),
                "hotkey" => cfg.hotkey = flag(cfg.hotkey),
                "auto_recover" => cfg.auto_recover = flag(cfg.auto_recover),
                "debug" => cfg.debug = flag(cfg.debug),
                _ => (),
            }
        }
        cfg
    }
}

#[derive(Clone, Copy, Default)]
pub struct Filter {
    dir: i32,
    anchor: u64,
    opposite: u8,
    initial: bool,
}

impl Filter {
    pub fn tick(&mut self, now: u64, raw: i32, cfg: &Config) -> i32 {
        if raw == 0 {
            return 0;
        }
        let dir = raw.signum();
        if self.dir == 0 || now.saturating_sub(self.anchor) >= cfg.timeout_ms {
            *self = Self {
                dir,
                anchor: now,
                opposite: 0,
                initial: cfg.first_guard,
            };
            return raw;
        }
        if cfg.mode_idle {
            self.anchor = now;
        }
        if dir == self.dir {
            self.opposite = 0;
            self.initial = false;
            return raw;
        }
        // El inicio se puede rectificar únicamente con los ticks 2 y 3 en contra.
        if cfg.smart_reverse || self.initial {
            self.opposite = self.opposite.saturating_add(1);
            if (self.initial && self.opposite == 2)
                || (cfg.smart_reverse && self.opposite >= cfg.reverse_threshold)
            {
                self.dir = dir;
                self.opposite = 0;
                self.initial = false;
                return raw;
            }
        }
        // El delta de Windows es un i16. +32768 no se puede representar.
        self.dir * raw.abs().min(i16::MAX as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sequence(settings: &str, input: &[i32]) -> Vec<i32> {
        let cfg = Config::parse(settings);
        let mut f = Filter::default();
        input
            .iter()
            .enumerate()
            .map(|(i, &n)| f.tick(i as u64 * 40, n, &cfg))
            .collect()
    }

    #[test]
    fn readme_example() {
        let mut filter = Filter::default();
        let config = Config::parse(include_str!("config.txt"));
        for (i, input) in [-120, -120, 120, -120, -120].into_iter().enumerate() {
            assert_eq!(filter.tick(i as u64 * 80, input, &config), -120);
        }
        assert_eq!(filter.tick(320 + 499, 120, &config), -120);
        assert_eq!(filter.tick(320 + 499 + 500, 120, &config), 120);
    }

    #[test]
    fn shipped_defaults() {
        assert_eq!(Config::parse(include_str!("config.txt")), Config::default());
        assert_eq!(
            Config::parse("timeout_ms=500\nmode=idle\ndebug=false"),
            Config::default()
        );
        assert_eq!(
            sequence("", &[-30, 120, 60, 1, 240, -5]),
            [-30, -120, -60, -1, -240, -5]
        );
    }

    #[test]
    fn every_tick_extends_idle_even_when_corrected() {
        let mut f = Filter::default();
        let c = Config::default();
        assert_eq!(f.tick(0, 120, &c), 120);
        for i in 1..=1000 {
            assert_eq!(f.tick(i * 499, -60, &c), 60);
        }
        assert_eq!(f.tick(499_500, -120, &c), -120);
        assert_eq!(f.tick(500_001, 120, &c), 120);
    }

    #[test]
    fn classic_matches_original_for_all_short_patterns() {
        for mut bits in 0..65536 {
            let mut f = Filter::default();
            let mut dir = 0;
            let mut now = 0;
            for _ in 0..8 {
                let raw = if bits & 1 == 0 { -120 } else { 120 };
                let gap = if bits & 2 == 0 { 499 } else { 500 };
                bits >>= 2;
                now += gap;
                if dir == 0 || gap >= 500 {
                    dir = raw;
                }
                assert_eq!(f.tick(now, raw, &Config::default()), dir);
            }
        }
    }

    #[test]
    fn existing_config_keeps_its_timeout() {
        let c = Config::parse("timeout_ms=700\nmode=idle");
        let mut f = Filter::default();
        assert_eq!(f.tick(0, 120, &c), 120);
        assert_eq!(f.tick(699, -120, &c), 120);
        assert_eq!(f.tick(1399, -120, &c), -120);
    }

    #[test]
    fn first_mode_unchanged() {
        let mut f = Filter::default();
        let c = Config::parse("mode=first");
        assert_eq!(f.tick(0, 1, &c), 1);
        assert_eq!(f.tick(499, -1, &c), 1);
        assert_eq!(f.tick(500, -1, &c), -1);
    }

    #[test]
    fn smart_needs_consecutive_ticks() {
        assert_eq!(
            sequence("smart_reverse=true", &[1, -1, -1, 1, -1, -1, -1, 1, 1, 1]),
            [1, 1, 1, 1, 1, 1, -1, -1, -1, 1]
        );
        assert_eq!(
            sequence("smart_reverse=true\nreverse_threshold=2", &[-1, 1, 1]),
            [-1, -1, 1]
        );
    }

    #[test]
    fn guard_only_at_start() {
        assert_eq!(
            sequence("first_guard=true", &[1, -1, -1, 1, 1, 1]),
            [1, 1, -1, -1, -1, -1]
        );
        assert_eq!(
            sequence("first_guard=true", &[1, -1, 1, -1, -1, -1]),
            [1, 1, 1, 1, 1, 1]
        );
        assert_eq!(
            sequence(
                "first_guard=true\nsmart_reverse=true",
                &[-1, 1, 1, -1, -1, -1]
            ),
            [-1, -1, 1, 1, 1, -1]
        );
    }

    #[test]
    fn expiry_resets_candidates_and_zero_is_ignored() {
        let c = Config::parse("smart_reverse=true\nfirst_guard=true");
        let mut f = Filter::default();
        for (t, raw, out) in [
            (0, 1, 1),
            (10, -1, 1),
            (500, 0, 0),
            (710, -1, -1),
            (800, 1, -1),
            (850, 1, 1),
        ] {
            assert_eq!(f.tick(t, raw, &c), out);
        }
    }

    #[test]
    fn safe_config_parsing() {
        let c = Config::parse("\u{feff}timeout_ms=999999\nmode=bad\nreverse_threshold=1\nsmart_reverse=maybe\nHOTKEY = Yes # ok\nauto_recover=off");
        assert_eq!(
            c,
            Config {
                timeout_ms: 60000,
                hotkey: true,
                auto_recover: false,
                ..Config::default()
            }
        );
        assert_eq!(Config::parse("timeout_ms=0").timeout_ms, 10);
    }
}

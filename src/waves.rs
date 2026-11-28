//! Hand-editable enemy wave files.
//!
//! Each level pairs a tile map with a `.waves` file. The file is embedded with
//! `include_str!` and parsed when the level starts. See `levels/level1.waves`
//! for the full format and examples.

use crate::data::EnemyKind;

pub const DEFAULT_PREP: f32 = 20.0;
pub const DEFAULT_INTERMISSION: f32 = 20.0;

/// One batch of identical enemies inside a wave.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveGroup {
    pub kind: EnemyKind,
    pub count: u32,
    pub interval: f32,
    pub delay: f32,
    /// 1-based map spawn point.
    pub spawn: u8,
    /// 1-based route variant for that spawn. `1` is the shortest route.
    pub path: u16,
    pub hp_mul: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wave {
    pub name: String,
    pub groups: Vec<WaveGroup>,
}

impl Wave {
    /// None for an unused entrance, otherwise whether this lane sends a boss.
    pub fn entrance_boss(&self, spawn: u8) -> Option<bool> {
        let mut groups = self
            .groups
            .iter()
            .filter(|g| g.spawn == spawn && g.count > 0)
            .peekable();
        groups.peek()?;
        Some(groups.any(|g| g.kind.is_boss()))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WaveSet {
    pub prep: f32,
    pub intermission: f32,
    pub waves: Vec<Wave>,
}

impl Default for WaveSet {
    fn default() -> Self {
        Self {
            prep: DEFAULT_PREP,
            intermission: DEFAULT_INTERMISSION,
            waves: Vec::new(),
        }
    }
}

impl WaveSet {
    pub fn parse(src: &str) -> Result<Self, String> {
        let mut set = Self::default();
        let mut current: Option<Wave> = None;

        for (index, raw) in src.lines().enumerate() {
            let line_no = index + 1;
            let line = raw.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }

            if let Some(rest) = line.strip_prefix("wave ") {
                if let Some(wave) = current.take() {
                    set.waves.push(wave);
                }
                current = Some(parse_wave_header(rest, line_no)?);
                continue;
            }

            if let Some(value) = line.strip_prefix("prep=") {
                set.prep = parse_seconds(value, line_no, "prep")?;
                continue;
            }
            if let Some(value) = line.strip_prefix("intermission=") {
                set.intermission = parse_seconds(value, line_no, "intermission")?;
                continue;
            }

            let wave = current
                .as_mut()
                .ok_or_else(|| format!("line {line_no}: spawn group must follow a wave header"))?;
            wave.groups.push(parse_group(line, line_no)?);
        }

        if let Some(wave) = current {
            set.waves.push(wave);
        }
        if set.waves.is_empty() {
            return Err("no waves found".to_string());
        }
        for (index, wave) in set.waves.iter().enumerate() {
            if wave.name.is_empty() {
                return Err(format!("wave {} has an empty name", index + 1));
            }
            if wave.groups.is_empty() {
                return Err(format!(
                    "wave {} '{}' has no spawn groups",
                    index + 1,
                    wave.name
                ));
            }
        }
        Ok(set)
    }

    /// Every group's spawn must exist in the loaded map. Path variants are
    /// checked when the wave is launched because they depend on the spawn.
    pub fn validate_spawns(&self, spawn_count: usize) -> Result<(), String> {
        for (wave_index, wave) in self.waves.iter().enumerate() {
            for group in &wave.groups {
                if group.spawn as usize > spawn_count || group.spawn == 0 {
                    return Err(format!(
                        "wave {} '{}' uses spawn={} but the map has {} spawn point(s)",
                        wave_index + 1,
                        wave.name,
                        group.spawn,
                        spawn_count
                    ));
                }
            }
        }
        Ok(())
    }
}

fn parse_wave_header(rest: &str, line_no: usize) -> Result<Wave, String> {
    let Some(after) = rest.trim().strip_prefix('"') else {
        return Err(format!("line {line_no}: wave name must be quoted"));
    };
    let Some((name, trailing)) = after.split_once('"') else {
        return Err(format!("line {line_no}: unterminated wave name"));
    };
    if !trailing.trim().is_empty() {
        return Err(format!("line {line_no}: unexpected text after wave name"));
    }
    Ok(Wave {
        name: name.trim().to_string(),
        groups: Vec::new(),
    })
}

fn parse_group(line: &str, line_no: usize) -> Result<WaveGroup, String> {
    let mut tokens = line.split_whitespace();
    let id = tokens
        .next()
        .ok_or_else(|| format!("line {line_no}: empty spawn group"))?;
    let kind =
        EnemyKind::from_id(id).ok_or_else(|| format!("line {line_no}: unknown enemy '{id}'"))?;

    let mut group = WaveGroup {
        kind,
        count: 1,
        interval: 0.0,
        delay: 0.0,
        spawn: 1,
        path: 1,
        hp_mul: 1.0,
    };
    for token in tokens {
        let Some((key, value)) = token.split_once('=') else {
            return Err(format!("line {line_no}: expected key=value, got '{token}'"));
        };
        match key {
            "count" => {
                group.count = value
                    .parse::<u32>()
                    .map_err(|_| format!("line {line_no}: invalid count '{value}'"))?;
            }
            "interval" => group.interval = parse_seconds(value, line_no, "interval")?,
            "delay" => group.delay = parse_seconds(value, line_no, "delay")?,
            "spawn" => {
                group.spawn = value
                    .parse::<u8>()
                    .map_err(|_| format!("line {line_no}: invalid spawn '{value}'"))?;
            }
            "path" => {
                group.path = value
                    .parse::<u16>()
                    .map_err(|_| format!("line {line_no}: invalid path '{value}'"))?;
            }
            "hp" => {
                group.hp_mul = value
                    .parse::<f32>()
                    .map_err(|_| format!("line {line_no}: invalid hp '{value}'"))?;
            }
            _ => return Err(format!("line {line_no}: unknown group field '{key}'")),
        }
    }

    if group.count == 0 {
        return Err(format!("line {line_no}: count must be at least 1"));
    }
    if group.interval < 0.0 || group.delay < 0.0 {
        return Err(format!(
            "line {line_no}: interval and delay must not be negative"
        ));
    }
    if group.spawn == 0 {
        return Err(format!("line {line_no}: spawn is 1-based"));
    }
    if group.path == 0 {
        return Err(format!("line {line_no}: path is 1-based"));
    }
    if group.hp_mul <= 0.0 {
        return Err(format!("line {line_no}: hp must be positive"));
    }
    Ok(group)
}

fn parse_seconds(value: &str, line_no: usize, field: &str) -> Result<f32, String> {
    let seconds = value
        .parse::<f32>()
        .map_err(|_| format!("line {line_no}: invalid {field} '{value}'"))?;
    if seconds < 0.0 {
        return Err(format!("line {line_no}: {field} must not be negative"));
    }
    Ok(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_waves_groups_spawns_paths_and_defaults() {
        let set = WaveSet::parse(
            r#"
            prep=12
            intermission=8
            wave "First"
              wolf count=3 interval=1.5 delay=2 spawn=2 path=3 hp=1.25
              rat
            wave "Second"
              boar count=2
            "#,
        )
        .unwrap();

        assert_eq!(set.prep, 12.0);
        assert_eq!(set.intermission, 8.0);
        assert_eq!(set.waves.len(), 2);
        assert_eq!(set.waves[0].name, "First");
        assert_eq!(set.waves[0].groups[0].kind, EnemyKind::Wolf);
        assert_eq!(set.waves[0].groups[0].count, 3);
        assert_eq!(set.waves[0].groups[0].spawn, 2);
        assert_eq!(set.waves[0].groups[0].path, 3);
        assert_eq!(set.waves[0].groups[0].hp_mul, 1.25);
        assert_eq!(set.waves[0].groups[1].count, 1);
        assert_eq!(set.waves[0].groups[1].spawn, 1);
        assert_eq!(set.waves[0].groups[1].path, 1);
        assert_eq!(set.waves[1].name, "Second");
    }

    #[test]
    fn comments_and_blank_lines_are_ignored() {
        let set = WaveSet::parse(
            r#"
            # a comment
            wave "Only" # trailing comment
              rat count=2 # another
            "#,
        )
        .unwrap();
        assert_eq!(set.waves.len(), 1);
        assert_eq!(set.waves[0].groups.len(), 1);
    }

    #[test]
    fn rejects_unknown_fields_and_bad_values() {
        for (source, needle) in [
            (
                "wave \"x\" extra=1\n  rat",
                "unexpected text after wave name",
            ),
            ("wave \"x\"\n  nope count=1", "unknown enemy"),
            ("wave \"x\"\n  rat count=0", "count"),
            ("wave \"x\"\n  rat path=0", "path"),
            ("wave \"x\"\n  rat spawn=0", "spawn"),
            ("wave \"x\"\n  rat nope=1", "unknown group field"),
            ("wave \"x\"\n  rat count=x", "invalid count"),
            ("wave \"unterminated\n  rat", "unterminated"),
            ("rat count=1", "must follow"),
        ] {
            let error = WaveSet::parse(source).unwrap_err();
            assert!(
                error.contains(needle),
                "error {error:?} should mention {needle:?}"
            );
        }
    }

    #[test]
    fn validates_spawn_numbers() {
        let set = WaveSet::parse("wave \"x\"\n  rat spawn=3").unwrap();
        assert!(set.validate_spawns(2).is_err());
        assert!(set.validate_spawns(3).is_ok());
    }
}

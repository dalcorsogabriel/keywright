//! What the Home page shows: which blocks, in which order and how wide, and
//! how they fill the rows.

use serde::{Deserialize, Serialize};

/// Commands the user can put in the Commands block.
pub const MAX_COMMANDS: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HomeCfg {
    /// The blocks in order: a name, with `-` before it when it is hidden and
    /// `:small`, `:medium` or `:wide` after it for another width. What is
    /// not named comes after, the way it is at first. Empty = as at first.
    pub blocks: Vec<String>,
    /// The line with the Hyper key and the two lists of commands.
    pub hyper_line: bool,
    /// The switches of every part of the app.
    pub switches: bool,
    /// What the Commands block runs. Empty = what is used most.
    pub commands: Vec<String>,
}

impl Default for HomeCfg {
    fn default() -> Self {
        HomeCfg {
            blocks: Vec::new(),
            hyper_line: true,
            switches: true,
            commands: Vec::new(),
        }
    }
}

impl HomeCfg {
    pub fn normalize(&mut self) {
        self.blocks = write(&read(&self.blocks));
        let mut seen = Vec::new();
        for c in &self.commands {
            let c = c.trim();
            if !c.is_empty() && !seen.iter().any(|s| s == c) {
                seen.push(c.to_string());
            }
        }
        seen.truncate(MAX_COMMANDS);
        self.commands = seen;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Block {
    Internet,
    Copies,
    Sound,
    Macros,
    Windows,
    Shelf,
    Pc,
    Servers,
    Commands,
}

impl Block {
    /// In the order they have at first.
    pub const ALL: [Block; 9] = [
        Block::Internet,
        Block::Copies,
        Block::Sound,
        Block::Macros,
        Block::Windows,
        Block::Shelf,
        Block::Pc,
        Block::Servers,
        Block::Commands,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Block::Internet => "internet",
            Block::Copies => "copies",
            Block::Sound => "sound",
            Block::Macros => "macros",
            Block::Windows => "windows",
            Block::Shelf => "shelf",
            Block::Pc => "pc",
            Block::Servers => "servers",
            Block::Commands => "commands",
        }
    }

    fn at_first(self) -> Place {
        Place {
            block: self,
            on: !matches!(self, Block::Servers | Block::Commands),
            size: match self {
                Block::Internet | Block::Copies => Size::Medium,
                _ => Size::Small,
            },
        }
    }
}

/// How much of a row a block asks for: a third, half, all of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Small,
    Medium,
    Wide,
}

impl Size {
    pub const ALL: [Size; 3] = [Size::Small, Size::Medium, Size::Wide];

    pub fn id(self) -> &'static str {
        match self {
            Size::Small => "small",
            Size::Medium => "medium",
            Size::Wide => "wide",
        }
    }

    pub fn from_id(id: &str) -> Option<Size> {
        Size::ALL.into_iter().find(|s| s.id() == id)
    }
}

/// A block, where the list puts it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub block: Block,
    pub on: bool,
    pub size: Size,
}

/// Every block once, in the order of the list.
pub fn read(list: &[String]) -> Vec<Place> {
    let mut out: Vec<Place> = Vec::new();
    for text in list {
        let text = text.trim().to_lowercase();
        let (on, text) = match text.strip_prefix('-') {
            Some(rest) => (false, rest),
            None => (true, text.as_str()),
        };
        let (name, size) = match text.split_once(':') {
            Some((name, size)) => (name.trim(), Size::from_id(size.trim())),
            None => (text.trim(), None),
        };
        let Some(block) = Block::ALL.into_iter().find(|b| b.id() == name) else {
            continue;
        };
        if out.iter().any(|p| p.block == block) {
            continue;
        }
        let size = size.unwrap_or(block.at_first().size);
        out.push(Place { block, on, size });
    }
    for b in Block::ALL {
        if !out.iter().any(|p| p.block == b) {
            out.push(b.at_first());
        }
    }
    out
}

/// The list to keep; empty when everything is as at first, so that a later
/// version may still change that.
pub fn write(places: &[Place]) -> Vec<String> {
    if places.iter().copied().eq(Block::ALL.map(Block::at_first)) {
        return Vec::new();
    }
    places
        .iter()
        .map(|p| {
            let hidden = if p.on { "" } else { "-" };
            let name = p.block.id();
            if p.size == p.block.at_first().size {
                format!("{hidden}{name}")
            } else {
                format!("{hidden}{name}:{}", p.size.id())
            }
        })
        .collect()
}

/// Moves a block to where another one is; the ones between make room.
pub fn move_to(places: &mut Vec<Place>, what: Block, to: Block) {
    let at = |b: Block| places.iter().position(|p| p.block == b);
    if let (Some(from), Some(to)) = (at(what), at(to)) {
        let p = places.remove(from);
        places.insert(to, p);
    }
}

/// How many blocks fit side by side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Room {
    /// Thirds and halves.
    Wide,
    /// Two at most.
    Two,
    One,
}

/// The four blocks that come first at first have an arrangement of their
/// own: a tall one beside the other three.
#[derive(Debug, Clone, PartialEq)]
pub struct Rows {
    pub tall: bool,
    /// The rows (after the four when `tall`): each block with its share of
    /// the row in twelfths. Every row is full.
    pub rows: Vec<Vec<(Block, f32)>>,
}

pub fn rows(places: &[Place], room: Room) -> Rows {
    let shown: Vec<Place> = places.iter().copied().filter(|p| p.on).collect();
    let tall = room == Room::Wide
        && shown.len() >= 4
        && shown[..4]
            .iter()
            .copied()
            .eq(Block::ALL[..4].iter().map(|b| b.at_first()));
    let rest = &shown[if tall { 4 } else { 0 }..];
    let ask = |p: &Place| match (room, p.size) {
        (Room::One, _) | (_, Size::Wide) => 12.,
        (Room::Two, _) | (_, Size::Medium) => 6.,
        (Room::Wide, Size::Small) => 4.,
    };
    let sum = |row: &[(Block, f32)]| row.iter().map(|(_, w)| w).sum::<f32>();
    let mut rows: Vec<Vec<(Block, f32)>> = Vec::new();
    for p in rest {
        let w = ask(p);
        match rows.last_mut() {
            Some(row) if sum(row) + w <= 12. => row.push((p.block, w)),
            _ => rows.push(vec![(p.block, w)]),
        }
    }
    // One small block alone at the end gets company from the row before.
    if let [.., before, last] = rows.as_mut_slice()
        && before.len() > 2
        && last.len() == 1
        && last[0].1 < 6.
        && let Some(b) = before.pop()
    {
        last.insert(0, b);
    }
    for row in &mut rows {
        let all = sum(row);
        for (_, w) in row.iter_mut() {
            *w *= 12. / all;
        }
    }
    Rows { tall, rows }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(text: &str) -> Vec<String> {
        text.split_whitespace().map(String::from).collect()
    }

    fn drawn(text: &str, room: Room) -> (bool, Vec<Vec<(&'static str, i32)>>) {
        let r = rows(&read(&list(text)), room);
        let rows = r.rows.iter().map(|row| {
            row.iter()
                .map(|(b, w)| (b.id(), w.round() as i32))
                .collect()
        });
        (r.tall, rows.collect())
    }

    /// Hides everything that is not named.
    fn only(text: &str) -> String {
        let mut all = text.to_string();
        for b in Block::ALL {
            if !list(text)
                .iter()
                .any(|t| t.split(':').next() == Some(b.id()))
            {
                all.push_str(&format!(" -{}", b.id()));
            }
        }
        all
    }

    #[test]
    fn at_first_the_file_says_nothing() {
        let places = read(&[]);
        assert_eq!(places.len(), Block::ALL.len());
        assert_eq!(write(&places), Vec::<String>::new());
        let mut cfg = HomeCfg {
            blocks: list("internet copies:medium sound macros windows shelf pc -servers -commands"),
            ..Default::default()
        };
        cfg.normalize();
        assert_eq!(cfg, HomeCfg::default());
    }

    #[test]
    fn a_list_comes_back_as_it_was() {
        let text = "pc:wide -sound servers internet copies:small macros windows -shelf commands";
        assert_eq!(write(&read(&list(text))), list(text));
    }

    #[test]
    fn a_list_written_by_hand_is_forgiven() {
        let places = read(&list("PC nonsense pc -Shelf sound:huge :wide -"));
        assert_eq!(places.len(), Block::ALL.len());
        assert_eq!(
            write(&places)[..3],
            ["pc".to_string(), "-shelf".into(), "sound".into()]
        );
        // What the list does not name is still there, as at first.
        assert!(
            places
                .iter()
                .any(|p| p.block == Block::Internet && p.on && p.size == Size::Medium)
        );
        assert!(places.iter().any(|p| p.block == Block::Servers && !p.on));
    }

    #[test]
    fn the_first_arrangement_stays_while_its_four_do() {
        let (tall, rows) = drawn("", Room::Wide);
        assert!(tall);
        assert_eq!(rows, [[("windows", 4), ("shelf", 4), ("pc", 4)]]);
        let (tall, rows) = drawn("internet copies sound macros -shelf windows", Room::Wide);
        assert!(tall);
        assert_eq!(rows, [[("windows", 6), ("pc", 6)]]);
        assert!(!drawn("internet:wide", Room::Wide).0);
        assert!(!drawn("copies internet", Room::Wide).0);
        assert!(!drawn("", Room::Two).0);
    }

    #[test]
    fn every_row_is_full_and_nothing_is_lost() {
        for text in [
            "",
            "pc",
            "pc:wide sound",
            "-internet",
            "-internet -copies -sound",
            "servers commands",
            "sound:medium pc:wide shelf",
            "-internet -copies -sound -macros -windows -shelf -pc",
        ] {
            let places = read(&list(text));
            for room in [Room::Wide, Room::Two, Room::One] {
                let r = rows(&places, room);
                for row in &r.rows {
                    let sum: f32 = row.iter().map(|(_, w)| w).sum();
                    assert!((sum - 12.).abs() < 0.01, "{text} {room:?} {row:?}");
                    assert!(row.len() <= 3);
                }
                let n = r.rows.iter().flatten().count() + if r.tall { 4 } else { 0 };
                assert_eq!(n, places.iter().filter(|p| p.on).count(), "{text}");
            }
        }
    }

    #[test]
    fn a_small_one_is_not_left_alone_at_the_end() {
        let (_, rows) = drawn(&only("pc sound macros windows"), Room::Wide);
        assert_eq!(
            rows,
            [[("pc", 6), ("sound", 6)], [("macros", 6), ("windows", 6)]]
        );
        // One that asked for the room keeps it.
        let (_, rows) = drawn(&only("pc sound macros windows:wide"), Room::Wide);
        assert_eq!(
            rows,
            [
                vec![("pc", 4), ("sound", 4), ("macros", 4)],
                vec![("windows", 12)]
            ]
        );
        assert_eq!(
            drawn(&only("pc"), Room::Wide).1,
            [[("pc", 12)]],
            "a single one takes all"
        );
        assert!(drawn(&only(""), Room::Wide).1.is_empty());
    }

    #[test]
    fn moving_puts_a_block_where_the_other_one_is() {
        let names = |p: &[Place]| p.iter().map(|p| p.block.id()).collect::<Vec<_>>();
        let mut p = read(&[]);
        move_to(&mut p, Block::Internet, Block::Sound);
        assert_eq!(names(&p)[..4], ["copies", "sound", "internet", "macros"]);
        move_to(&mut p, Block::Pc, Block::Copies);
        assert_eq!(names(&p)[..4], ["pc", "copies", "sound", "internet"]);
        let before = p.clone();
        move_to(&mut p, Block::Pc, Block::Pc);
        assert_eq!(p, before);
    }

    #[test]
    fn commands_are_tidied() {
        let mut cfg = HomeCfg {
            commands: list("a.b a.b c.d"),
            ..Default::default()
        };
        cfg.commands.push("  ".into());
        cfg.commands.extend((0..30).map(|i| format!("x.{i}")));
        cfg.normalize();
        assert_eq!(cfg.commands.len(), MAX_COMMANDS);
        assert_eq!(cfg.commands[..2], ["a.b".to_string(), "c.d".into()]);
    }
}

//! The two data-dir files `pernix expert ask` writes and pernixd's sweep reads again
//! (expert-agents D3): one format for both.

/// `<data>/expert-chats`: a `<cs> <item>` line per chat, an [`Opened`] line per terminal.
pub const CHATS_FILE: &str = "expert-chats";
/// `<data>/expert-run`: a [`run_name`] folder per agent file.
pub const RUN_DIR: &str = "expert-run";

/// The `expert-chats` line of a terminal an `ask` opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened<'a> {
    pub cs: &'a str,
    pub item: &'a str,
    pub terminal: &'a str,
    pub asker: &'a str,
    pub turn: u32,
    /// The pid of the ask.
    pub pid: u32,
}

impl<'a> Opened<'a> {
    pub fn line(&self) -> String {
        let Opened {
            cs,
            item,
            terminal,
            asker,
            turn,
            pid,
        } = self;
        format!("{cs} {item} {terminal} {asker} {turn} {pid}")
    }

    /// None for a chat line or any other shape.
    pub fn parse(line: &'a str) -> Option<Self> {
        match line.split(' ').collect::<Vec<_>>()[..] {
            [cs, item, terminal, asker, turn, pid] => Some(Opened {
                cs,
                item,
                terminal,
                asker,
                turn: turn.parse().ok()?,
                pid: pid.parse().ok()?,
            }),
            _ => None,
        }
    }
}

/// `<cs>.<ask pid>`, the folder of one agent file in [`RUN_DIR`].
pub fn run_name(cs: &str, pid: u32) -> String {
    format!("{cs}.{pid}")
}

/// The chat and pid of a [`run_name`]; None for another name.
pub fn parse_run_name(name: &str) -> Option<(&str, u32)> {
    let (cs, pid) = name.rsplit_once('.')?;
    crate::ConsultId::parse(cs).ok()?;
    Some((cs, pid.parse().ok()?))
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandTable {
    commands: Vec<Command>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Command {
    name: String,
    standard: Option<u8>,
}

impl CommandTable {
    pub(crate) fn new<'a>(names: impl IntoIterator<Item = &'a str>, standard: &[&str]) -> Self {
        let commands = names.into_iter().map(|name| Command {
            name: name.into(),
            standard: standard.iter().position(|s| *s == name).map(|i| i as u8),
        });
        Self {
            commands: commands.collect(),
        }
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.commands.iter().map(|c| c.name.as_str())
    }

    pub fn name(&self, opcode: u8) -> Option<&str> {
        Some(&self.commands.get(opcode as usize)?.name)
    }

    pub fn standard_opcode(&self, opcode: u8) -> Option<u8> {
        self.commands.get(opcode as usize)?.standard
    }
}

use clap::Args;

pub const SSH: &str = "\
Examples:
  murmur ssh laptop              Open a terminal on laptop
  murmur ssh laptop -- uptime    Run one command there
  murmur ssh laptop --check      Show if it can work, and what is missing
  murmur ssh laptop --allow      Let murmur open laptop, once for this machine

murmur uses your own SSH setup if that works. If not, it makes a key for this one
connection. The other machine takes the key out again after at most a minute.

The first --allow from another machine asks for the PIN and for the password of the
room. On the machine itself, the PIN is enough.";

#[derive(Debug, Args)]
pub struct Ssh {
    /// One of your machines, as in `murmur machines`
    pub machine: String,
    /// What to run there instead of a shell
    #[arg(last = true, value_name = "COMMAND")]
    pub command: Vec<String>,
    /// Show the SSH server, the user and what is missing
    #[arg(long, conflicts_with_all = ["command", "allow", "forbid", "ask", "window"])]
    pub check: bool,
    /// Let murmur open connections to that machine, and agents ask for commands there
    #[arg(long, conflicts_with_all = ["command", "forbid", "ask", "window"])]
    pub allow: bool,
    /// End what --allow began
    #[arg(long, conflicts_with_all = ["command", "ask", "window"])]
    pub forbid: bool,
    /// With --allow: the port of the SSH server there, if it is not in its settings
    #[arg(long, value_name = "NUMBER", requires = "allow")]
    pub port: Option<u16>,
    /// Ask the Human to allow this one command, wait, and print what it says
    #[arg(long, requires_all = ["command", "why"], conflicts_with = "window")]
    pub ask: bool,
    /// With --ask: why the command is needed
    #[arg(long, value_name = "TEXT", requires = "ask")]
    pub why: Option<String>,
    /// With --ask: the folder there to run it in [default: the home folder]
    #[arg(long, value_name = "PATH", requires = "ask")]
    pub folder: Option<String>,
    /// Open a new terminal window with the connection
    #[arg(long, conflicts_with = "command")]
    pub window: bool,
    /// With --window: the machine where you sit [default: this one]
    #[arg(long, value_name = "MACHINE", requires = "window")]
    pub on: Option<String>,
    /// Use only your own SSH setup
    #[arg(long, conflicts_with = "fresh")]
    pub own: bool,
    /// Use a new key of murmur, even if your own setup works
    #[arg(long)]
    pub fresh: bool,
    /// Give the command a terminal, for programs such as htop
    #[arg(long, short = 't', requires = "command")]
    pub terminal: bool,
    /// In a window of its own: keep it open after an error, to read it
    #[arg(long, hide = true)]
    pub keep_open: bool,
    /// Do not ask for confirmation
    #[arg(long, short)]
    pub yes: bool,
}

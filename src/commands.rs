//! Shared by the plugin and the `zeshij` binary (`cli/`, included with `#[path]`, D35.6): no
//! dependencies, so the binary gets no plugin code and the `.wasm` no binary code.

/// The commands of the pipe payload (`<command> <args>`). The binary's subcommands are these plus
/// its local ones; a test on each side keeps the two lists equal.
#[cfg(test)]
pub const COMMANDS: [&str; 6] = ["connect", "last", "list", "mkdir", "preview", "root"];

/// Sessions the binary creates outside Zellij for one command (D35.3): never in the history, in
/// `/cache/paths`, in `list` or in the picker (P28).
pub const BRIDGE_PREFIX: &str = "zeshij-bridge-";

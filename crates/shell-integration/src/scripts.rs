//! Embedded shell integration scripts bundled into the binary.

pub const BASH_INTEGRATION: &str = include_str!("../scripts/bash/integration.sh");
pub const ZSH_INTEGRATION: &str = include_str!("../scripts/zsh/integration.zsh");
pub const ZSH_WRAPPER_ZSHRC: &str = include_str!("../scripts/zsh/wrapper.zshrc");
pub const ZSH_WRAPPER_ZSHENV: &str = include_str!("../scripts/zsh/wrapper.zshenv");
pub const POWERSHELL_INTEGRATION: &str = include_str!("../scripts/powershell/integration.ps1");
pub const WSL_INSTALL_SCRIPT: &str = include_str!("../scripts/wsl/install.sh");
pub const CMD_PROMPT_SETUP: &str = include_str!("../scripts/cmd/prompt-setup.txt");

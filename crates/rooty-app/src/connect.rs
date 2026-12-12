//! Starting a session for a host (FR-015, FR-016, FR-017f, FR-017j): the `ssh` command with
//! the user's config choice, keep-alives when the host sets none, the Flatpak resize wrapper,
//! and the askpass environment for saved or prompted secrets. Host keys are handled by `ssh`
//! itself in the terminal (research R1); Rooty only explains failures afterwards.

use std::path::{Path, PathBuf};

use rooty_inventory::Host;
use rooty_ssh::askpass::{Token, session_env};
use rooty_ssh::command::{Sandbox, SshCommand};
use rooty_terminal::core::pty::Spawn;

/// What every session of this run shares.
#[derive(Debug, Clone)]
pub struct ConnectContext {
    /// Native or Flatpak.
    pub sandbox: Sandbox,
    /// The `ssh` found by discovery (or the user's choice).
    pub ssh_program: PathBuf,
    /// The SSH config file Rooty reads.
    pub config_file: PathBuf,
    /// The default `~/.ssh/config` (no `-F` when the user kept it).
    pub default_config: PathBuf,
    /// The program `ssh` runs as askpass (Rooty itself, or the Flatpak wrapper).
    pub askpass_program: Option<PathBuf>,
    /// Whether `DISPLAY` is set (Linux askpass needs one).
    pub display_set: bool,
}

/// Askpass for one connection attempt.
#[derive(Debug, Clone)]
pub struct AskpassSession {
    /// The session's token.
    pub token: Token,
    /// Its socket.
    pub endpoint: String,
}

/// The `ssh` command for an interactive session to `host`.
#[must_use]
pub fn session_command(
    host: &Host,
    ctx: &ConnectContext,
    askpass: Option<&AskpassSession>,
) -> SshCommand {
    let mut cmd = SshCommand::new(ctx.sandbox.clone())
        .program(&ctx.ssh_program)
        .config_choice(&ctx.config_file, &ctx.default_config)
        .forward_resize();
    if let (Some(program), Some(a)) = (&ctx.askpass_program, askpass) {
        for (k, v) in session_env(program, &a.token, &a.endpoint, ctx.display_set) {
            cmd = cmd.env(k, v);
        }
    }
    cmd.session(&host.id, host.effective.server_alive_interval)
}

/// The `ssh` command of a metrics probe for `host` (FR-019–FR-023): never a prompt, no askpass,
/// unknown keys refused unless the host's own config relaxes checking (FR-016c).
#[must_use]
pub fn probe_command(host: &Host, ctx: &ConnectContext) -> SshCommand {
    SshCommand::new(ctx.sandbox.clone())
        .program(&ctx.ssh_program)
        .config_choice(&ctx.config_file, &ctx.default_config)
        .probe(
            &host.id,
            rooty_metrics::probe::relaxed(host.host_key_policy),
        )
}

/// [`session_command`] ready for the PTY.
#[must_use]
pub fn session_spawn(host: &Host, ctx: &ConnectContext, askpass: Option<&AskpassSession>) -> Spawn {
    Spawn::from_ssh(&session_command(host, ctx, askpass))
}

/// The askpass program: the Rooty executable, or in the Flatpak the wrapper script in
/// `data_dir` (host `ssh` cannot run `/app/bin/rooty`).
#[must_use]
pub fn askpass_program(sandbox: &Sandbox, data_dir: &Path) -> Option<PathBuf> {
    match sandbox {
        Sandbox::Flatpak => rooty_ssh::askpass::write_flatpak_wrapper(data_dir)
            .map_err(|e| tracing::warn!(error = %e, "askpass wrapper not written"))
            .ok(),
        Sandbox::None => std::env::current_exe().ok(),
    }
}

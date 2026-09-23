use anyhow::{bail, Context, Result};
use std::process::Command;

const DESKTOP_FILE: &str = "ppu.desktop";

fn run(cmd: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(cmd)
        .args(args)
        .status()
        .with_context(|| format!("running `{cmd} {}`", args.join(" ")))?;
    if !status.success() {
        bail!("`{cmd} {}` exited with {status}", args.join(" "));
    }
    Ok(())
}

/// Registers ppu.desktop as the handler for an arbitrary URI scheme, e.g.
/// "steam" so steam:// links are routed through ppu's rules too.
pub fn register_scheme(scheme: &str) -> Result<()> {
    let mime = format!("x-scheme-handler/{scheme}");
    run("xdg-mime", &["default", DESKTOP_FILE, &mime])?;
    println!("ppu now handles {mime} links.");
    Ok(())
}

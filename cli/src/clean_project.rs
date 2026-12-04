use std::process::{Command, Stdio};

use crate::CleanArgs;

pub fn clean_project(_args: CleanArgs) -> anyhow::Result<()> {
    let status = Command::new("cargo")
        .arg("clean")
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()?;
    if !status.success() {
        anyhow::bail!("cargo clean failed with {status}");
    }
    Ok(())
}

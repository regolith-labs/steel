use std::process::{Command, Stdio};

use crate::BuildArgs;

pub fn build_project(_args: BuildArgs) -> anyhow::Result<()> {
    let status = Command::new("cargo")
        .arg("build-sbf")
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()?;
    if !status.success() {
        anyhow::bail!("cargo build-sbf failed with {status}");
    }
    Ok(())
}

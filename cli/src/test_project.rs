use std::process::{Command, Stdio};

use crate::TestArgs;

pub fn test_project(args: TestArgs) -> anyhow::Result<()> {
    let mut command = Command::new("cargo");
    command.arg("test-sbf");

    if args.nocapture {
        command.arg("--").arg("--nocapture");
    }

    let status = command
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()?;
    if !status.success() {
        anyhow::bail!("cargo test-sbf failed with {status}");
    }

    Ok(())
}

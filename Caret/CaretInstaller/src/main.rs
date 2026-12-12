#![windows_subsystem = "windows"]

use anyhow::{Result, ensure};
use caret_installer::{Installation, Options, shell, wizard};
use std::{env, ffi::OsStr, process::ExitCode};

fn run(uninstall: bool, quiet: bool) -> Result<()> {
    let installation = Installation::machine()?;
    let existing = installation.existing()?;
    if quiet {
        ensure!(uninstall, "Use /quiet with /uninstall.");
        if let Some(options) = existing {
            installation.uninstall(&options.dir, |_, _| {})?;
            shell::refresh();
        }
        return Ok(());
    }
    let upgrade = existing.is_some();
    ensure!(
        !uninstall || upgrade,
        "No registered Caret installation was found."
    );
    let options = match existing {
        Some(options) => options,
        None => Options {
            dir: shell::default_folder()?,
            desktop: true,
            menu: true,
        },
    };
    wizard::show(options, upgrade, uninstall)
}

fn main() -> ExitCode {
    let flag = |name: &str| env::args_os().skip(1).any(|v| v.eq_ignore_ascii_case(name));
    let uninstall = flag("/uninstall")
        || env::current_exe().ok().is_some_and(|p| {
            p.file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case(OsStr::new("uninstall.exe")))
        });
    let quiet = flag("/quiet");
    match shell::with_com(|| run(uninstall, quiet)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            if !quiet {
                wizard::report_error(&format!("{e:#}"));
            }
            ExitCode::FAILURE
        }
    }
}

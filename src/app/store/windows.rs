// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use std::sync::OnceLock;

pub(in crate::app) fn restrict(path: &Path) -> Result<()> {
    let win = std::env::var_os("SystemRoot").context("missing Windows directory")?;
    let inheritance = if path.is_dir() { "(OI)(CI)" } else { "" };
    let grant = format!("*{}:{inheritance}F", user_sid()?);
    let status = Command::new(PathBuf::from(win).join(r"System32\icacls.exe"))
        .arg(path)
        .args(["/inheritance:r", "/grant:r", &grant])
        .output()?;
    ensure!(
        status.status.success(),
        "could not restrict access to private key data"
    );
    Ok(())
}

pub(in crate::app) fn library(path: &Path) -> Result<()> {
    static CHECKED: OnceLock<PathBuf> = OnceLock::new();
    private_directory(path, &CHECKED)
}

pub(super) fn scratch(path: &Path) -> Result<()> {
    static CHECKED: OnceLock<PathBuf> = OnceLock::new();
    private_directory(path, &CHECKED)
}

fn private_directory(path: &Path, checked: &OnceLock<PathBuf>) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::create_dir(path) {
        Ok(()) => restrict(path)?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            ensure!(
                path.symlink_metadata()?.is_dir(),
                "expected a private library"
            );
            if checked.get().is_some_and(|p| p == path) {
                return Ok(());
            }
            // Do not change permissions on a directory supplied by the user.
            // Compare SIDs directly so this also works on localized Windows.
            let win = std::env::var_os("SystemRoot").context("missing Windows directory")?;
            let result = Command::new(
                PathBuf::from(win).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
            )
            // A background owner cannot rely on loading the Get-Acl provider.
            // Read the directory descriptor without importing shell modules.
            .env_remove("PSModulePath")
            .env("RSK_ACL_PATH", path)
            .args([
                "-NonInteractive",
                "-NoProfile",
                "-Command",
                r"
                    $ErrorActionPreference = 'Stop'
                    $PSModuleAutoLoadingPreference = 'None'
                    $acl = [System.IO.Directory]::GetAccessControl($env:RSK_ACL_PATH)
                    $user = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
                    $trusted = @($user,'S-1-5-18','S-1-5-32-544')
                    $type = [Security.Principal.SecurityIdentifier]
                    if ($acl.GetOwner($type).Value -notin $trusted) {exit 10}
                    $rules = $acl.GetAccessRules($true,$true,$type)
                    if (!$rules.Count) {exit 11}
                    foreach ($rule in $rules) {
                        if ($rule.AccessControlType -eq 'Allow' -and
                            $rule.IdentityReference.Value -notin $trusted) {exit 12}
                    }
                    exit 0
                ",
            ])
            .output()?;
            match result.status.code() {
                Some(0) => {}
                Some(10..=12) => bail!(
                    "use a private library accessible only to the current user, SYSTEM and administrators"
                ),
                _ => bail!("could not read Windows directory permissions"),
            }
        }
        Err(e) => return Err(e.into()),
    }
    let _ = checked.set(path.to_owned());
    Ok(())
}

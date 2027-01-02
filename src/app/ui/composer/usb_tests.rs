// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2027 RS-Key contributors

use super::*;
use std::process::Command;

#[test]
#[ignore = "requires the packaged emulator with its pinned images"]
fn requests_attach_to_a_cold_button_board() -> Result<()> {
    let path = std::env::var_os("RSK_EMU_TEST_APP").context("Set RSK_EMU_TEST_APP")?;
    let home = tempfile::tempdir()?;
    let cli = |args: &[&str]| {
        Command::new(&path)
            .args(args)
            .arg("--json")
            .env("RSK_EMU_HOME", home.path().join("library"))
            .output()
    };
    let started = cli(&[
        "start",
        "--name",
        "probe",
        "--backend",
        "picoem",
        "--board",
        "default",
        "--offline",
        "--export-only",
    ])?;
    ensure!(started.status.success(), "Cold start failed");
    let probe = || -> Result<()> {
        let row: Value = serde_json::from_slice(&started.stdout)?;
        let path = Path::new(row["control"].as_str().context("control")?);
        let id = row["session"].as_str().context("session")?;
        let port = u16::try_from(row["export_port"].as_u64().context("export_port")?)?;
        let mut bus = Bus::connect(path, id, port).context("Attach the built-in client")?;
        ensure!(
            Bus::connect(path, id, port).is_err(),
            "Export was claimed twice"
        );
        let wait = Duration::from_secs(30);
        let info = bus.exchange(false, &[rsk_fido::consts::CTAP_GET_INFO], wait)?;
        ensure!(matches!(info.as_slice(), [0, _, ..]), "GetInfo failed");
        let select = [0, 0xa4, 4, 0, 6, 0xd2, 0x76, 0, 1, 0x24, 1, 0];
        let response = bus.exchange(true, &select, wait)?;
        ensure!(response.ends_with(&[0x90, 0]), "OpenPGP SELECT failed");
        Ok(())
    };
    let result = probe();
    ensure!(
        cli(&["stop", "probe"])?.status.success(),
        "Could not stop the test key"
    );
    result
}

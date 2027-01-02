// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 RS-Key contributors

use super::*;
use egui::{Context, Event, Pos2};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixListener;

#[test]
fn the_same_buttons_send_gestures_or_answer_the_current_request() -> Result<()> {
    let dir = store::temporary().tempdir()?;
    let path = dir.path().join("input.sock");
    let listener = UnixListener::bind(&path)?;
    listener.set_nonblocking(true)?;
    let timeout = Duration::from_secs(3);
    for (waiting, x, action, gesture) in [
        (false, 60., "button", Some("click")),
        (false, 160., "button", Some("hold")),
        (true, 60., "touch", None),
        (true, 160., "deny", None),
    ] {
        let ctx = Context::default();
        configure(&ctx);
        let mut d = Device::new(path.clone());
        let request = waiting.then_some("test/1");
        d.status = json!({"process":true,"panel":false,"request":request,"waiting":waiting,
                          "actions":["button","touch","deny"]});
        d.prompt = json!({"request":request,"actions":["touch","deny"]});
        let mut draw = |events| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        let r = Rect::from_min_size(Pos2::ZERO, vec2(192., 38.));
                        Row::board(&d, 1480).unwrap().show(ui, &mut d, r, true);
                    });
            });
        };
        let pos = egui::pos2(x, 19.);
        let button = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        draw(vec![]);
        draw(vec![Event::PointerMoved(pos), button(true), button(false)]);
        assert!(d.busy(), "no {action} command");
        let start = Instant::now();
        let mut stream = loop {
            match listener.accept() {
                Ok((s, _)) => break s,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock && start.elapsed() < timeout =>
                {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(e) => return Err(e.into()),
            }
        };
        // On macOS an accepted socket inherits the listener's nonblocking mode.
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(timeout))?;
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line)?;
        writeln!(stream, "{}", json!({"v":1,"id":1,"result":{}}))?;
        let q: Value = serde_json::from_str(&line)?;
        assert_eq!(q["action"], action);
        assert_eq!(q["request"], json!(request));
        assert_eq!(q["gesture"], json!(gesture));
        assert_eq!(
            q["duration"],
            json!((gesture == Some("hold")).then_some(1480))
        );
    }
    Ok(())
}

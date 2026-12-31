mod behavior;
mod carry;
mod desktop;
mod movement;
mod pointer;
mod render;
mod settings;
mod sky;
mod travel;
mod window;

use airoom_plugin_sdk::{error::AiRoomError, serve};
use desktop::Desktop;
use render::Pet;
use settings::{parse, Command, Settings};
use std::{sync::mpsc, time::Duration};
use window::{init_display, run_window};

type Reply = Result<serde_json::Value, String>;
type Request = (Command, mpsc::Sender<Reply>);

fn main() -> std::io::Result<()> {
    let (tx, rx) = mpsc::channel::<Request>();
    if std::env::args().nth(1).as_deref() == Some("--preview") {
        if !init_display() {
            return Err(std::io::Error::other("No local GTK display available"));
        }
        run_window(
            rx,
            None,
            Desktop::default(),
            Pet::new(Settings::default()).map_err(std::io::Error::other)?,
        );
        return Ok(());
    }
    let rpc = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .build()?
            .block_on(serve("desktop-pet", move |method, params| {
                let tx = tx.clone();
                async move {
                    let command = parse(&method, &params).map_err(AiRoomError::InvalidInput)?;
                    let (reply, response) = mpsc::channel();
                    tx.send((command, reply))
                        .map_err(|_| AiRoomError::Other("Window stopped".into()))?;
                    let status = response
                        .recv_timeout(Duration::from_secs(4))
                        .map_err(|_| AiRoomError::Other("Window timeout".into()))?
                        .map_err(AiRoomError::Other)?;
                    Ok(status)
                }
            }))
    });
    let mut desktop = Desktop::load();
    let mut settings = Settings::default();
    desktop.merge(&mut settings);
    while let Ok((command, reply)) = rx.recv() {
        match command {
            Command::Restore(mut cfg) | Command::Sync(mut cfg) => {
                desktop.merge(&mut cfg);
                settings = cfg;
                if !desktop.visible() {
                    let _ = reply.send(Ok(desktop.status(false, &settings)));
                    continue;
                }
            }
            Command::Show(cfg) => {
                if let Some(mut cfg) = cfg {
                    desktop.merge(&mut cfg);
                    settings = cfg;
                }
            }
            other => {
                let keep_visible = desktop.visible() && !matches!(other, Command::Hide);
                match other {
                    Command::Update(cfg) => settings = cfg,
                    Command::Pick(n) => settings.coat = n,
                    Command::Chase(on) => settings.chase = on,
                    Command::Hide => (),
                    _ => {
                        let _ = reply.send(Ok(desktop.status(false, &settings)));
                        continue;
                    }
                }
                desktop.save(keep_visible, None, &settings);
                let _ = reply.send(Ok(desktop.status(false, &settings)));
                continue;
            }
        }
        if !init_display() {
            let _ = reply.send(Err("No local GTK display available".into()));
            continue;
        }
        match Pet::new(settings.clone()) {
            Ok(pet) => {
                run_window(rx, Some(reply), desktop, pet);
                break;
            }
            Err(e) => {
                let _ = reply.send(Err(e));
            }
        }
    }
    rpc.join().unwrap()
}

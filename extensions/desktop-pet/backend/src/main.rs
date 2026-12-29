mod behavior;
mod render;
mod settings;
mod window;

use airoom_plugin_sdk::{error::AiRoomError, serve};
use render::Pet;
use serde_json::json;
use settings::{parse, Command, Settings};
use std::{sync::mpsc, time::Duration};
use window::{init_display, run_window};

type Reply = Result<bool, String>;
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
                    let visible = response
                        .recv_timeout(Duration::from_secs(4))
                        .map_err(|_| AiRoomError::Other("Window timeout".into()))?
                        .map_err(AiRoomError::Other)?;
                    Ok(json!({"visible":visible}))
                }
            }))
    });
    let mut settings = Settings::default();
    while let Ok((command, reply)) = rx.recv() {
        match command {
            Command::Show(cfg) => {
                if !init_display() {
                    let _ = reply.send(Err("No local GTK display available".into()));
                    continue;
                }
                match Pet::new(cfg.unwrap_or_else(|| settings.clone())) {
                    Ok(pet) => {
                        run_window(rx, Some(reply), pet);
                        break;
                    }
                    Err(e) => {
                        let _ = reply.send(Err(e));
                    }
                }
            }
            Command::Update(cfg) => {
                settings = cfg;
                let _ = reply.send(Ok(false));
            }
            _ => {
                let _ = reply.send(Ok(false));
            }
        }
    }
    rpc.join().unwrap()
}

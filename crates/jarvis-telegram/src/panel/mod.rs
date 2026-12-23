// The panel: a Telegram Mini App with the screen, files, mouse and the rest.
// The server listens only on 127.0.0.1, a tunnel gives it a public address.

mod auth;
mod methods;
mod server;
#[cfg(test)]
mod tests;
mod tunnel;

use std::sync::Arc;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::api::Api;
use crate::config::{Config, PanelState, Store};
use crate::Host;

// never returns. `address` is empty while the panel can not be opened from the phone
pub async fn serve(url: &str, config: &Config, store: &Store, host: Arc<dyn Host>, address: &watch::Sender<String>) {
    let Ok(api) = Api::new(url, &config.bot_token) else { return std::future::pending().await };
    let api = Arc::new(api);

    if !config.panel_enabled {
        store.set_panel(PanelState::Off);
        return sync_button(&api, store, &host, address.subscribe()).await;
    }

    let listener = loop {
        match TcpListener::bind(("127.0.0.1", config.panel_port)).await {
            Ok(listener) => break listener,
            Err(e) => {
                error!("Panel: port {}: {}", config.panel_port, e);
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        }
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(config.panel_port);
    let app = server::router(store.clone(), host.clone(), api.clone());

    let public = async {
        if config.panel_url.is_empty() {
            tunnel::run(port, store, address).await;
        } else {
            address.send_replace(config.panel_url.trim_end_matches('/').to_string());
            store.set_panel(PanelState::Online);
            std::future::pending().await
        }
    };

    tokio::select! {
        result = axum::serve(listener, app) => error!("Panel: {:?}", result),
        _ = public => {}
        _ = sync_button(&api, store, &host, address.subscribe()) => {}
    }
    std::future::pending().await
}

// the version makes Telegram load fresh files after an update
pub fn page(address: &str) -> String {
    format!("{}/?v={}", address, env!("CARGO_PKG_VERSION"))
}

// the button to the left of the message field opens the panel while it is available
async fn sync_button(api: &Api, store: &Store, host: &Arc<dyn Host>, address: watch::Receiver<String>) {
    let mut done = None;
    loop {
        let now = (store.load().owner_id, address.borrow().clone());
        if now.0 != 0 && done.as_ref() != Some(&now) {
            let page = (!now.1.is_empty()).then(|| page(&now.1));
            let text = if host.is_russian() { "Панель" } else { "Panel" };
            match api.set_menu_button(now.0, text, page.as_deref()).await {
                Ok(()) => done = Some(now),
                Err(e) => warn!("Panel: could not set the button: {}", e),
            }
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
}

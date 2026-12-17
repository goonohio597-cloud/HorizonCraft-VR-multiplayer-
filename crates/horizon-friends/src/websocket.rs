//! Local TCP adapter for the hosted WebSocket relay.
use futures_util::{SinkExt, StreamExt};
use std::{collections::HashMap, io, net::{SocketAddr, TcpListener}, sync::{Mutex, OnceLock}};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpStream};
use tokio_tungstenite::{connect_async, tungstenite::Message};

static PROXIES: OnceLock<Mutex<HashMap<String, SocketAddr>>> = OnceLock::new();

/// Share one loopback TCP adapter for every connection to the same WSS URL.
pub fn local_proxy(url: &str) -> io::Result<SocketAddr> {
    if !url.starts_with("wss://") {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "relay must use wss://"));
    }
    let proxies = PROXIES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(address) = proxies.lock().unwrap().get(url).copied() { return Ok(address); }
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let address = listener.local_addr()?;
    let target = url.to_owned();
    std::thread::Builder::new().name("horizon-wss-relay".into()).spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime, Err(error) => { eprintln!("Horizon relay runtime: {error}"); return; }
        };
        let listener = match tokio::net::TcpListener::from_std(listener) {
            Ok(listener) => listener, Err(error) => { eprintln!("Horizon relay listener: {error}"); return; }
        };
        runtime.block_on(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, _)) => { let url = target.clone(); tokio::spawn(async move { bridge(stream, url).await; }); }
                    Err(error) => { eprintln!("Horizon relay accept: {error}"); tokio::time::sleep(std::time::Duration::from_millis(250)).await; }
                }
            }
        });
    })?;
    proxies.lock().unwrap().insert(url.to_owned(), address);
    Ok(address)
}

async fn bridge(local: TcpStream, url: String) {
    let Ok((websocket, _)) = connect_async(url.as_str()).await else { return; };
    let (mut ws_write, mut ws_read) = websocket.split();
    let (mut tcp_read, mut tcp_write) = tokio::io::split(local);
    let to_ws = async {
        let mut buffer = vec![0u8; 16 * 1024];
        loop {
            let n = tcp_read.read(&mut buffer).await?;
            if n == 0 { break; }
            ws_write.send(Message::Binary(buffer[..n].to_vec().into())).await.map_err(io::Error::other)?;
        }
        Ok::<(), io::Error>(())
    };
    let from_ws = async {
        while let Some(message) = ws_read.next().await {
            match message {
                Ok(Message::Binary(bytes)) => tcp_write.write_all(&bytes).await?,
                Ok(Message::Ping(_)) | Ok(Message::Pong(_)) => {},
                Ok(Message::Close(_)) | Err(_) => break,
                Ok(_) => {},
            }
        }
        Ok::<(), io::Error>(())
    };
    tokio::select! { _ = to_ws => {}, _ = from_ws => {} }
}

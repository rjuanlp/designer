//! Windows named-pipe transport for the running Designer document session.

use std::{io, sync::mpsc, thread, time::Duration};

use designer_engine::bridge::{
    MAX_MESSAGE_BYTES, SessionReply, SessionRequest, windows_session_pipe,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::windows::named_pipe::{NamedPipeServer, ServerOptions},
    sync::{mpsc as async_mpsc, oneshot},
};

/// One parsed MCP request awaiting execution on GPUI's main thread.
pub struct PendingRequest {
    /// Session operation to execute.
    pub command: SessionRequest,
    /// Receives the result after the GUI session applies the request.
    pub reply: oneshot::Sender<SessionReply>,
}

/// Start the single-instance Windows pipe and fail if its name is already in use.
pub fn start_pipe_server(
    requests: async_mpsc::UnboundedSender<PendingRequest>,
) -> Result<(), String> {
    start_pipe_server_at(requests, windows_session_pipe())
}

/// How long the running application has to answer when it is asked for a
/// window.
const PATIENCE: Duration = Duration::from_secs(5);

/// Ask the application that is already running, if there is one that keeps its
/// data in the same place, for a window or to open a file. Returns whether it
/// did.
pub fn ask_running(open: Option<&std::path::Path>) -> bool {
    let request = SessionRequest::OpenWindow {
        data_dir: designer_engine::identity::data_dir(),
        path: open.map(|path| std::path::absolute(path).unwrap_or_else(|_| path.to_owned())),
    };
    ask_at(windows_session_pipe(), request)
}

fn ask_at(pipe_name: String, request: SessionRequest) -> bool {
    let (sender, answer) = mpsc::channel();
    // One that does not answer must not keep this one from starting.
    thread::spawn(move || {
        // The program may have stopped waiting.
        let _ = sender.send(ask(&pipe_name, &request).unwrap_or(false));
    });
    answer.recv_timeout(PATIENCE).unwrap_or(false)
}

fn ask(pipe_name: &str, request: &SessionRequest) -> io::Result<bool> {
    use std::io::{BufRead as _, Write as _};
    let mut tries = 0;
    let mut pipe = loop {
        let open = (std::fs::OpenOptions::new().read(true).write(true)).open(pipe_name);
        match open {
            Ok(pipe) => break pipe,
            // Between one client and the next the pipe is busy.
            Err(error) if error.kind() != io::ErrorKind::NotFound && tries < 50 => {
                tries += 1;
                thread::sleep(Duration::from_millis(20));
            }
            Err(error) => return Err(error),
        }
    };
    let mut line = serde_json::to_vec(request)?;
    line.push(b'\n');
    pipe.write_all(&line)?;
    let mut answer = String::new();
    io::BufReader::new(pipe).read_line(&mut answer)?;
    let answer = serde_json::from_str::<SessionReply>(&answer)?;
    Ok(matches!(answer, SessionReply::Ok { .. }))
}

fn start_pipe_server_at(
    requests: async_mpsc::UnboundedSender<PendingRequest>,
    pipe_name: String,
) -> Result<(), String> {
    let (ready_sender, ready_receiver) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("designer-mcp-pipe".into())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread()
                .enable_io()
                .enable_time()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    let _ = ready_sender.send(Err(error.to_string()));
                    return;
                }
            };
            if let Err(error) = runtime.block_on(run_pipe_server(requests, ready_sender, pipe_name))
            {
                eprintln!("Designer MCP pipe stopped: {error}");
            }
        })
        .map_err(|error| format!("start MCP pipe thread: {error}"))?;

    ready_receiver
        .recv_timeout(Duration::from_secs(5))
        .map_err(|error| format!("MCP pipe did not start: {error}"))?
}

async fn run_pipe_server(
    requests: async_mpsc::UnboundedSender<PendingRequest>,
    ready: mpsc::SyncSender<Result<(), String>>,
    pipe_name: String,
) -> io::Result<()> {
    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .reject_remote_clients(true)
        .create(&pipe_name)
        .inspect_err(|error| {
            let _ = ready.send(Err(format!("create live MCP pipe: {error}")));
        })?;
    let _ = ready.send(Ok(()));
    let permits = std::sync::Arc::new(tokio::sync::Semaphore::new(8));
    loop {
        let permit = permits
            .clone()
            .acquire_owned()
            .await
            .map_err(io::Error::other)?;
        // A client that leaves at once must not stop the server.
        let connected = server.connect().await;
        let next = ServerOptions::new()
            .reject_remote_clients(true)
            .create(&pipe_name)?;
        let client = std::mem::replace(&mut server, next);
        if let Err(error) = connected {
            eprintln!("Designer MCP pipe client left: {error}");
            continue;
        }
        let requests = requests.clone();
        tokio::spawn(async move {
            let _permit = permit;
            if let Err(error) = handle_client(client, requests).await {
                eprintln!("Designer MCP pipe request failed: {error}");
            }
        });
    }
}

async fn handle_client(
    pipe: NamedPipeServer,
    requests: async_mpsc::UnboundedSender<PendingRequest>,
) -> io::Result<()> {
    let (reader, mut writer) = tokio::io::split(pipe);
    let mut reader = BufReader::new(reader).take(MAX_MESSAGE_BYTES as u64 + 2);
    let mut line = Vec::new();
    let bytes = tokio::time::timeout(Duration::from_secs(10), reader.read_until(b'\n', &mut line))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "session request read timed out"))??;
    let reply = if bytes == 0 || bytes > MAX_MESSAGE_BYTES + 1 {
        SessionReply::Error {
            error: "empty or oversized session request".into(),
        }
    } else {
        match serde_json::from_slice::<SessionRequest>(&line) {
            Ok(command) => {
                let (reply_sender, reply_receiver) = oneshot::channel();
                if requests
                    .send(PendingRequest {
                        command,
                        reply: reply_sender,
                    })
                    .is_err()
                {
                    SessionReply::Error {
                        error: "the editor session is no longer available".into(),
                    }
                } else {
                    reply_receiver
                        .await
                        .unwrap_or_else(|_| SessionReply::Error {
                            error: "the editor session closed before replying".into(),
                        })
                }
            }
            Err(error) => SessionReply::Error {
                error: format!("invalid session request: {error}"),
            },
        }
    };

    let serialize = |reply: &SessionReply| {
        serde_json::to_vec(reply)
            .map_err(|error| io::Error::other(format!("serialize MCP pipe response: {error}")))
    };
    let mut response = serialize(&reply)?;
    if response.len() > MAX_MESSAGE_BYTES {
        response = serialize(&SessionReply::Error {
            error: "the document is too large to send whole".into(),
        })?;
    }
    writer.write_all(&response).await?;
    writer.write_all(b"\n").await?;
    writer.shutdown().await
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Write};

    use designer_core::Document;
    use designer_engine::{Session, bridge::execute_session_request};
    use serde_json::Value;

    use super::*;

    #[test]
    fn a_second_start_asks_the_one_running() {
        let pipe_name = format!(r"\\.\pipe\designer-session-ask-{}", std::process::id());
        let request = || SessionRequest::OpenWindow {
            data_dir: "data".into(),
            path: Some("a.dsg".into()),
        };
        assert!(!ask_at(pipe_name.clone(), request()), "nobody is running");
        let (sender, mut requests) = async_mpsc::unbounded_channel();
        start_pipe_server_at(sender, pipe_name.clone()).expect("server starts");
        let running = thread::spawn(move || {
            for accepts in [true, false] {
                let pending = requests.blocking_recv().expect("asked");
                assert!(matches!(
                    pending.command,
                    SessionRequest::OpenWindow { path: Some(path), .. } if path.ends_with("a.dsg")
                ));
                let reply = if accepts {
                    SessionReply::Ok {
                        result: Value::Null,
                    }
                } else {
                    SessionReply::Error {
                        error: "another place".into(),
                    }
                };
                pending.reply.send(reply).expect("it waits");
            }
        });
        assert!(ask_at(pipe_name.clone(), request()));
        assert!(!ask_at(pipe_name, request()));
        running.join().expect("answered twice");
    }

    #[test]
    fn named_pipe_requests_run_against_the_session_receiver() {
        let pipe_name = format!(r"\\.\pipe\designer-session-test-{}", std::process::id());
        let (sender, mut requests) = async_mpsc::unbounded_channel();
        start_pipe_server_at(sender, pipe_name.clone()).expect("server starts");
        let (second_sender, _) = async_mpsc::unbounded_channel();
        let error = start_pipe_server_at(second_sender, pipe_name.clone())
            .expect_err("second GUI reports a startup error");
        assert!(error.contains("create live MCP pipe:"), "{error}");
        assert!(!error.contains("sending half is closed"));

        // Clients that leave without asking anything do not stop the server.
        for _ in 0..12 {
            let open = || {
                std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&pipe_name)
            };
            while open().is_err() {
                thread::sleep(Duration::from_millis(5));
            }
        }

        let client_pipe = pipe_name.clone();
        let client = thread::spawn(move || {
            let mut pipe = loop {
                let pipe = std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open(&client_pipe);
                match pipe {
                    Ok(pipe) => break pipe,
                    // Between one client and the next the pipe is busy.
                    Err(_) => thread::sleep(Duration::from_millis(5)),
                }
            };
            serde_json::to_writer(&mut pipe, &SessionRequest::ReadDocument)
                .expect("serialize request");
            pipe.write_all(b"\n").expect("write delimiter");
            pipe.flush().expect("flush request");
            let mut response = String::new();
            BufReader::new(pipe)
                .read_line(&mut response)
                .expect("read response");
            serde_json::from_str::<Value>(&response).expect("parse response")
        });

        let pending = requests.blocking_recv().expect("GUI request");
        let mut session = Session::new(Document::empty("live"));
        let result = execute_session_request(&mut session, pending.command).expect("execute read");
        pending
            .reply
            .send(SessionReply::Ok { result })
            .expect("reply to pipe client");

        let response = client.join().expect("client thread exits");
        assert_eq!(response["status"], "ok");
        assert_eq!(response["result"]["document"]["name"], "live");
    }
}

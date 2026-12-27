//! Query the user's signed-in CLI over stdio. No prompts or credentials are needed.
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::Stdio,
    sync::mpsc,
    thread,
    time::Duration,
};

use super::sources::{Limits, now};
use crate::platform;
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;

fn response(reader: &mut impl BufRead, id: u64) -> Result<Value> {
    loop {
        let mut line = String::new();
        let n = reader.by_ref().take(1024 * 1024).read_line(&mut line)?;
        ensure!(n > 0, "Codex closed the connection.");
        let reply: Value = serde_json::from_str(&line)?;
        if reply["id"].as_u64() == Some(id) {
            ensure!(
                reply.get("result").is_some(),
                "Codex could not read usage. Check your ChatGPT sign-in."
            );
            return Ok(reply);
        }
    }
}

fn exchange(mut input: impl Write, mut output: impl BufRead) -> Result<Limits> {
    input.write_all(b"{\"id\":0,\"method\":\"initialize\",\"params\":{\"clientInfo\":{\"name\":\"rust_via\",\"version\":\"0.1.0\"}}}\n")?;
    input.flush()?;
    response(&mut output, 0)?;
    input.write_all(
        b"{\"method\":\"initialized\"}\n{\"id\":1,\"method\":\"account/rateLimits/read\"}\n",
    )?;
    input.flush()?;
    let reply = response(&mut output, 1)?;
    Ok(Limits::codex(&reply["result"], now()))
}

pub fn fetch() -> Result<Limits> {
    let mut child = platform::codex_command()
        .arg("app-server")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Cannot start Codex. Install the signed-in Codex CLI on PATH.")?;
    let input = child.stdin.take().expect("piped stdin");
    let output = child.stdout.take().expect("piped stdout");
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let _ = send.send(exchange(input, BufReader::new(output)));
    });
    let answer = receive.recv_timeout(Duration::from_secs(12));
    let _ = child.kill();
    let _ = child.wait();
    match answer {
        Ok(result) => result,
        Err(_) => bail!("Codex did not respond in time."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn initializes_before_requesting_only_limits() {
        let mut commands = Vec::new();
        let replies = br#"{"id":0,"result":{}}
{"method":"account/updated"}
{"id":1,"result":{"rateLimits":{"primary":{"usedPercent":35}}}}
"#;
        let limits = exchange(&mut commands, &replies[..]).unwrap();
        assert_eq!(limits.primary.unwrap().used, 35);
        let lines = String::from_utf8(commands).unwrap();
        let calls = lines
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap()["method"].clone())
            .collect::<Vec<_>>();
        assert_eq!(
            calls,
            ["initialize", "initialized", "account/rateLimits/read"]
        );
        assert!(exchange(Vec::new(), &b"{\"id\":0,\"error\":{}}\n"[..]).is_err());
    }
}

//! Windows handles storage locally. The Linux service manager runs in WSL
//! over a private stdin/stdout pipe, with no extra listening port.
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::ffi::OsStrExt,
    process::{Child, ChildStdout, Command, Stdio},
};

pub fn random() -> Result<String> {
    let mut buf = [0u8; 24];
    getrandom::fill(&mut buf).map_err(|_| anyhow::anyhow!("Random source unavailable"))?;
    Ok(buf.iter().map(|b| format!("{b:02x}")).collect())
}
fn disk() -> Result<Value> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            dir: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let path: Vec<u16> = std::env::home_dir()
        .context("No user folder")?
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let (mut available, mut total) = (0, 0);
    // SAFETY: the UTF-16 directory is terminated, output pointers live for the call.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut available,
            &mut total,
            std::ptr::null_mut(),
        )
    };
    ensure!(ok != 0, "Cannot measure Windows disk space");
    Ok(json!({"free":available/1024,"total":total/1024}))
}
pub struct App(Option<(Child, BufReader<ChildStdout>)>);
impl App {
    pub fn new() -> Result<Self> {
        Ok(Self(None))
    }
    fn forward(&mut self, b: &Value) -> Result<Value> {
        if self.0.is_none() {
            let mut child = Command::new("wsl.exe")
                .args(["--exec", "bough", "bridge"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?;
            let reader = BufReader::new(child.stdout.take().context("Missing WSL output")?);
            self.0 = Some((child, reader));
        }
        let (child, reader) = self.0.as_mut().unwrap();
        writeln!(child.stdin.as_mut().context("Missing WSL input")?, "{b}")?;
        let mut line = String::new();
        ensure!(
            reader.read_line(&mut line)? > 0,
            "Install bough in WSL for development services"
        );
        let mut value: Value = serde_json::from_str(&line)?;
        if let Some(error) = value["error"].as_str() {
            anyhow::bail!("{error}")
        }
        Ok(value["data"].take())
    }
    pub fn request(&mut self, b: &Value) -> Result<Value> {
        let response = self.forward(b);
        if response.is_err()
            && self
                .0
                .as_mut()
                .is_some_and(|(c, _)| c.try_wait().ok().flatten().is_some())
        {
            self.0 = None;
        }
        if b["op"] == "state" {
            let mut state=response.unwrap_or_else(|_|json!({"arch":std::env::consts::ARCH,"native":[],"images":[],"agents":[],"cwd":"", "offline":true}));
            state["disk"] = disk()?;
            state["os"] = json!("windows");
            return Ok(state);
        }
        response
    }
}

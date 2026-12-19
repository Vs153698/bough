mod storage;
mod web;

fn print_disk() -> anyhow::Result<i32> {
    let info = storage::Scanner::default().request(
        &serde_json::json!({"op":"disk_scan","deep":std::env::args().any(|s|s=="--deep")}),
    )?;
    println!("{info}");
    Ok(0)
}

#[cfg(unix)]
include!("unix.rs");

#[cfg(windows)]
mod windows;
#[cfg(windows)]
fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--version" | "-V") => println!("bough {}", env!("CARGO_PKG_VERSION")),
        Some("--help" | "-h") => println!("bough ui | disk | --version\nService commands require Bough in WSL."),
        Some("ui") | None => {
            web::serve(args.collect())?;
        }
        Some("disk") => {
            print_disk()?;
        }
        _ => {
            let code = std::process::Command::new("wsl.exe")
                .args(["--exec", "bough"])
                .args(std::env::args_os().skip(1))
                .status()?;
            std::process::exit(code.code().unwrap_or(1));
        }
    }
    Ok(())
}

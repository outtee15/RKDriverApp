//! Reads the whole configuration of the connected keyboard and prints it as JSON.
//! Read-only.
use rk_protocol::{HidApi, Keyboard, transport};
fn main() -> anyhow::Result<()> {
    let mut api = HidApi::new()?;
    let found = transport::list(&mut api)?;
    let f = found.first().ok_or_else(|| anyhow::anyhow!("no keyboard found"))?;
    let mut k = Keyboard::new(transport::open(&api, f)?);
    let at = std::time::Instant::now();
    let s = k.read_state(f.pid)?;
    eprintln!("read in {:?}", at.elapsed());
    println!("{}", serde_json::to_string_pretty(&s)?);
    Ok(())
}

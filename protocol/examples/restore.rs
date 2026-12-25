//! Writes a file made by `dump` back to the active profile: `restore <file>`.
use rk_protocol::*;
fn main() -> anyhow::Result<()> {
    let path = std::env::args().nth(1).ok_or_else(|| anyhow::anyhow!("usage: restore <file>"))?;
    let want: State = serde_json::from_slice(&std::fs::read(path)?)?;
    let mut api = HidApi::new()?;
    let f = transport::list(&mut api)?.into_iter().next().ok_or_else(|| anyhow::anyhow!("no keyboard found"))?;
    let mut k = Keyboard::new(transport::open(&api, &f)?);
    let mut s = k.read_state(f.pid)?;
    anyhow::ensure!(s.pid == want.pid && s.profile == want.profile, "the file is for another keyboard or profile");
    let mut values = vec![];
    for (now, old) in s.keys.iter().zip(&want.keys) {
        values.extend(
            (0..SLOTS as u8)
                .filter(|n| old.get(*n) != UNSET && old.get(*n) != now.get(*n))
                .map(|n| kv(old.code, n, old.get(n))),
        );
    }
    println!("{} values differ", values.len());
    if !values.is_empty() {
        k.write_values(&mut s, &values)?;
    }
    if s.light != want.light {
        k.write_light(&mut s, &want.light)?;
    }
    if s.global != want.global {
        k.write_global(&mut s, want.global)?;
    }
    if s.keys.iter().zip(&want.keys).any(|(a, b)| a.rgb != b.rgb) {
        k.write_rgb(&mut s, &want.keys.iter().map(|k| (k.code, k.rgb)).collect::<Vec<_>>())?;
    }
    k.save()?;
    let now = k.read_state(f.pid)?;
    anyhow::ensure!(now == want, "the keyboard still differs from the file");
    println!("restored");
    Ok(())
}

//! Exercises every kind of write on a connected keyboard, then restores it.
//!
//! Touches only Pause, Print, the lighting brightness and the global travel of
//! the active profile. Never uses factory reset, calibration, polling rate,
//! system switch or firmware commands. Macro memory cannot be read back, so the
//! macro check only runs with `--macro`.
use rk_protocol::{keyboard::MACRO_BASE, *};

const KEY: u8 = 72;
const OTHER: u8 = 70;

fn check(name: &str, r: anyhow::Result<()>, failed: &mut u32) {
    match r {
        Ok(()) => println!("ok    {name}"),
        Err(e) => {
            *failed += 1;
            println!("FAIL  {name}: {e:#}");
        }
    }
}

fn main() -> anyhow::Result<()> {
    let mut api = HidApi::new()?;
    let found = transport::list(&mut api)?;
    let f = found.first().ok_or_else(|| anyhow::anyhow!("no keyboard found"))?;
    let mut k = Keyboard::new(transport::open(&api, f)?);
    let before = k.read_state(f.pid)?;
    let mut s = before.clone();
    let mut failed = 0;
    println!("{} {} protocol {:?}", s.info.name, s.info.firmware, s.info.protocol);

    let r = k.write_values(
        &mut s,
        &[
            kv(KEY, slot::MODE, 0x20),
            kv(KEY, slot::ACTUATION, 1230),
            kv(KEY, slot::RT_PRESS, 150),
            kv(KEY, slot::RT_RELEASE, 250),
            kv(KEY, slot::DEAD_PRESS, 110),
            kv(KEY, slot::DEAD_RELEASE, 120),
            kv(KEY, slot::FN0 + 3, 0x1105),
        ],
    );
    check("travel, rapid trigger, dead zones, key map", r, &mut failed);

    let a = Adv::Dks { keys: [4, 0xF101, 0, 7], marks: [1, 24, 0, 130], travel: [1400, 3000] };
    check("DKS", k.write_adv(&mut s, KEY, &a), &mut failed);
    println!("      stored: {:?}", s.adv(KEY));
    for a in [
        Adv::Mpt { keys: [4, 0xF101, 7], travel: [500, 1000, 1500] },
        Adv::Mt { hold: 224, tap: 0xF101, delay_ms: 230 },
        Adv::Tgl { key: 26, delay_ms: 990 },
        Adv::End { key: 0xF101 },
        Adv::Socd { keys: [KEY, OTHER], out: [0x7201, 7], bind_output: true, mode: 3 },
    ] {
        let name = format!("{a:?}");
        check(&name, k.write_adv(&mut s, KEY, &a), &mut failed);
        println!("      stored: {:?} touch {:?}", s.adv(KEY), s.key(KEY).unwrap().touch_mode());
    }
    println!("      partner: {:?}", s.adv(OTHER));
    check("remove SOCD", k.clear_adv(&mut s, KEY), &mut failed);
    if s.adv(KEY).is_some() || s.adv(OTHER).is_some() {
        failed += 1;
        println!("FAIL  SOCD still present");
    }

    if std::env::args().any(|a| a == "--macro") {
        let steps: Vec<_> = (0..12).map(|i| MacroStep { key: 4 + i / 2, release: i % 2 == 1, delay_ms: 30 }).collect();
        for index in [0, 1] {
            check("macro", k.write_macro(&mut s, KEY, &steps, index, 1, 40), &mut failed);
            let x = s.key(KEY).unwrap();
            println!(
                "      {:?} address {} length {} (base {MACRO_BASE}) raw {:?}",
                s.adv(KEY),
                x.get(slot::MACRO_ADDR),
                x.get(slot::MACRO_LEN),
                x.raw
            );
        }
        check("remove macro", k.clear_adv(&mut s, KEY), &mut failed);
    }

    let mut l = s.light.clone();
    l.brightness = if l.brightness == 0 { 1 } else { l.brightness - 1 };
    l.sleep_min = 3;
    check("lighting", k.write_light(&mut s, &l), &mut failed);
    let r = k.write_rgb(&mut s, &[(KEY, [1, 2, 3])]);
    check("key colour", r, &mut failed);
    if s.key(KEY).unwrap().rgb != [1, 2, 3] {
        failed += 1;
        println!("FAIL  key colour not stored");
    }
    let g = Global { actuation: before.range.max, dead_press: 0, dead_release: 0 };
    check("global travel at the maximum", k.write_global(&mut s, g), &mut failed);
    let over = k.write_global(&mut s, Global { actuation: before.range.max + 100, ..g });
    println!("      above the maximum: {over:?}");

    // Changes must survive a profile change.
    let home = s.profile;
    let changed = s.clone();
    check("other profile", k.set_profile(&mut s, (home + 1) % 4), &mut failed);
    check("back", k.set_profile(&mut s, home), &mut failed);
    println!(
        "      changes kept across profiles: light {} colour {} keys {}",
        s.light == changed.light,
        s.key(KEY).unwrap().rgb == [1, 2, 3],
        s.keys.iter().zip(&changed.keys).all(|(a, b)| a.raw == b.raw)
    );

    // Restore.
    let mut old = vec![];
    for code in [KEY, OTHER] {
        let x = before.key(code).unwrap();
        old.extend((0..SLOTS as u8).filter(|n| x.get(*n) != UNSET).map(|n| kv(code, n, x.get(n))));
    }
    check("restore keys", k.write_values(&mut s, &old), &mut failed);
    check("restore lighting", k.write_light(&mut s, &before.light), &mut failed);
    check("restore colour", k.write_rgb(&mut s, &[(KEY, before.key(KEY).unwrap().rgb)]), &mut failed);
    check("restore travel", k.write_global(&mut s, before.global), &mut failed);
    let after = k.read_state(f.pid)?;
    if after == before {
        println!("ok    keyboard is exactly as it was");
    } else {
        failed += 1;
        for (a, b) in after.keys.iter().zip(&before.keys).filter(|(a, b)| a != b) {
            println!("DIFF  now {a:?}\n      was {b:?}");
        }
        println!("FAIL  not fully restored: light {:?} global {:?}", after.light, after.global);
    }
    anyhow::ensure!(failed == 0, "{failed} checks failed");
    Ok(())
}

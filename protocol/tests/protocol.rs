use rk_protocol::{
    sim::SimKeyboard,
    wire::{self, cmd},
    *,
};

fn open() -> (Keyboard, State) {
    let mut k = Keyboard::new(SimKeyboard::default());
    let s = k.read_state(5638).unwrap();
    (k, s)
}

#[test]
fn framing_matches_packets_captured_from_a_c84() {
    // Replies carry the same checksum rule: `5c 04 80 14 00 21 01 ff`.
    assert_eq!(wire::checksum(4, 0x80, 0xFF), 0x14);
    assert_eq!(wire::checksum(0x39, 0xA3, 0x00), 0x6D);
    let p = wire::encode(cmd::SYNC, &[1, 2, 3, 4, 255, 255]);
    assert_eq!(p[..10], [0x5C, 6, 1, wire::checksum(6, 1, 255), 1, 2, 3, 4, 255, 255]);
    assert!(p[10..].iter().all(|b| *b == 0));
}

#[test]
fn reads_identity_and_layout() {
    let (_, s) = open();
    assert_eq!(s.info.name, "RK C84");
    assert_eq!(s.info.protocol, [1, 0, 7]);
    assert_eq!(s.info.firmware, "App V0.0.7");
    assert_eq!(s.info.serial, "SIMULATED-000001");
    assert_eq!(s.range, Range { step: 10, min: 10, max: 3500 });
    assert_eq!(s.keys.len(), 84);
    assert_eq!(s.at(2, 2).unwrap().code, 26);
    assert_eq!(s.key(1).unwrap().layer(0), 0xF001);
    assert_eq!(s.light.colors[0], [255, 0, 0]);
    assert_eq!(s.os, Some(Os::Windows));
}

#[test]
fn key_values_round_trip_across_packets() {
    let (mut k, mut s) = open();
    let values: Vec<_> = s.keys.iter().map(|x| kv(x.code, slot::DEAD_RELEASE, 100 + x.code as u16)).collect();
    k.write_values(&mut s, &values).unwrap();
    let again = k.read_state(5638).unwrap();
    assert_eq!(again, s);
    assert_eq!(again.key(26).unwrap().get(slot::DEAD_RELEASE), 126);
    assert_eq!(again.key(26).unwrap().get(slot::DEAD_PRESS), 200);
}

#[test]
fn every_advanced_key_round_trips() {
    let (mut k, mut s) = open();
    let all = [
        Adv::Dks { keys: [4, 0xF101, 0, 7], marks: [1, 24, 0, 130], travel: [1400, 3000] },
        Adv::Mpt { keys: [4, 5, 0x7201], travel: [500, 1000, 1500] },
        Adv::Mt { hold: 224, tap: 4, delay_ms: 200 },
        Adv::Tgl { key: 26, delay_ms: 990 },
        Adv::End { key: 44 },
        Adv::Socd { keys: [4, 7], out: [0x7201, 7], bind_output: true, mode: 3 },
    ];
    for adv in all {
        k.write_adv(&mut s, 4, &adv).unwrap();
        let mut fresh = k.read_state(5638).unwrap();
        assert_eq!(fresh.adv(4), Some(adv.clone()));
        if matches!(adv, Adv::Socd { .. }) {
            assert_eq!(fresh.adv(7), Some(adv));
        }
        k.clear_adv(&mut fresh, 4).unwrap();
        assert!(fresh.keys.iter().all(|x| fresh.adv(x.code).is_none()));
        s = fresh;
    }
}

#[test]
fn advanced_keys_keep_the_touch_mode() {
    let (mut k, mut s) = open();
    k.write_values(&mut s, &[kv(4, slot::MODE, 0x20)]).unwrap();
    k.write_adv(&mut s, 4, &Adv::End { key: 5 }).unwrap();
    assert_eq!(s.key(4).unwrap().touch_mode(), TouchMode::Rapid);
    k.clear_adv(&mut s, 4).unwrap();
    assert_eq!(s.key(4).unwrap().touch_mode(), TouchMode::Rapid);
}

#[test]
fn macros_are_assigned() {
    let (mut k, mut s) = open();
    let steps: Vec<_> = (0..20).map(|i| MacroStep { key: 4, release: i % 2 == 1, delay_ms: 30 }).collect();
    k.write_macro(&mut s, 72, &steps, 2, 1, 70_000).unwrap();
    assert_eq!(s.adv(72), Some(Adv::Macro { index: 2, mode: 1, repeat: 65530, delay_ms: 70_000 }));
    assert!(k.write_macro(&mut s, 72, &[], 0, 0, 0).is_err());
}

#[test]
fn light_rgb_and_global_round_trip() {
    let (mut k, mut s) = open();
    let mut l = s.light.clone();
    (l.brightness, l.mode, l.forward, l.sleep_min, l.colors[6]) = (1, light_mode::CUSTOM, false, 0, [1, 2, 3]);
    k.write_light(&mut s, &l).unwrap();
    k.write_rgb(&mut s, &[(4, [9, 8, 7]), (79, [1, 1, 1])]).unwrap();
    k.write_global(&mut s, Global { actuation: 1230, dead_press: 0, dead_release: 0 }).unwrap();
    let fresh = k.read_state(5638).unwrap();
    assert_eq!(fresh.light, l);
    assert_eq!(fresh.key(4).unwrap().rgb, [9, 8, 7]);
    assert_eq!(fresh.global.actuation, 1230);
    // A refused value surfaces as an error instead of being shown as saved.
    let e = k.write_global(&mut s, Global { actuation: 3600, ..Default::default() }).unwrap_err();
    assert!(e.to_string().contains("bad parameter"), "{e}");
}

#[test]
fn profiles_are_separate() {
    let (mut k, mut s) = open();
    k.write_values(&mut s, &[kv(4, slot::FN0, 5)]).unwrap();
    k.set_profile(&mut s, 2).unwrap();
    assert_eq!((s.profile, s.key(4).unwrap().layer(0)), (2, 4));
    k.set_profile(&mut s, 0).unwrap();
    assert_eq!(s.key(4).unwrap().layer(0), 5);
    assert!(k.set_profile(&mut s, 4).is_err());
}

#[test]
fn lost_replies_are_retried_then_reported() {
    let mut k = Keyboard::new(SimKeyboard::dropping(1));
    assert!(k.info().is_ok());
    let mut k = Keyboard::new(SimKeyboard::dropping(99));
    assert!(k.info().unwrap_err().to_string().contains("did not answer"));
}

/// A second program using the keyboard: its answers show up between ours.
struct Shared(SimKeyboard, Vec<wire::Report>, u8);

impl transport::Transport for Shared {
    fn write(&mut self, r: &wire::Report) -> anyhow::Result<()> {
        for slot in [self.2 % 28, 17] {
            let mut p = [255u8; 57];
            p[0] = 0;
            for i in 0..14 {
                p[1 + 4 * i..5 + 4 * i].copy_from_slice(&[4 + i as u8, slot, 0, 0]);
            }
            self.0.write(&wire::encode(cmd::KEY, &p))?;
        }
        self.0.write(&wire::encode(cmd::ORDER, &[wire::order::REPORT_RATE, 7, 255, 255]))?;
        self.2 += 1;
        while let Some(x) = self.0.read(0)? {
            self.1.push(x);
        }
        self.0.write(r)
    }
    fn read(&mut self, t: i32) -> anyhow::Result<Option<wire::Report>> {
        if !self.1.is_empty() {
            return Ok(Some(self.1.remove(0)));
        }
        self.0.read(t)
    }
}

#[test]
fn answers_meant_for_another_program_are_ignored() {
    let clean = open().1;
    let mut k = Keyboard::new(Shared(SimKeyboard::default(), vec![], 0));
    let mut s = k.read_state(5638).unwrap();
    assert_eq!(s, clean);
    let adv = Adv::Dks { keys: [4, 5, 6, 7], marks: [1, 2, 4, 24], travel: [700, 2900] };
    for code in [4, 5, 72] {
        k.write_adv(&mut s, code, &adv).unwrap();
        assert_eq!(s.adv(code), Some(adv.clone()));
    }
}

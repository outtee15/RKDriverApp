//! Keyboards that speak this protocol.

pub struct Model {
    pub pid: u16,
    pub name: &'static str,
}

pub const VID: u16 = 0x1CA2;

pub const MODELS: &[Model] = &[
    Model { pid: 5636, name: "RK-C98" },
    Model { pid: 5637, name: "RK-C68" },
    Model { pid: 5638, name: "RK-C84" },
    Model { pid: 5639, name: "RK-C87" },
    Model { pid: 5640, name: "RK C96" },
    Model { pid: 5641, name: "RK-C61" },
    Model { pid: 5642, name: "RK M75HE" },
    Model { pid: 5643, name: "RK X87" },
    Model { pid: 5646, name: "RK-C98 DE" },
    Model { pid: 5647, name: "RK-C98 FR" },
    Model { pid: 5648, name: "RK-C98 ES" },
    Model { pid: 5649, name: "RK-C98 JP" },
    Model { pid: 5650, name: "RK C68 FR" },
    Model { pid: 5651, name: "RK C68 DE" },
    Model { pid: 5652, name: "RK C68 ES" },
    Model { pid: 5653, name: "RK C68 JP" },
    Model { pid: 5654, name: "RK C68" },
    Model { pid: 5655, name: "RK-C61 ES" },
    Model { pid: 5657, name: "RK M75HE UK" },
    Model { pid: 5658, name: "RK-C61 FR" },
    Model { pid: 5659, name: "RK M75HE ES" },
];

pub fn by_id(vid: u16, pid: u16) -> Option<&'static Model> {
    (vid == VID).then(|| MODELS.iter().find(|m| m.pid == pid)).flatten()
}

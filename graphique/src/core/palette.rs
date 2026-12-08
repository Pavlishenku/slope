#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const fn hex(v: u32) -> Rgb {
        Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    }

    pub fn mix(self, other: Rgb, t: f64) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f64 + (b as f64 - a as f64) * t).round() as u8;
        Rgb(m(self.0, other.0), m(self.1, other.1), m(self.2, other.2))
    }

    pub const fn rgba(self) -> [u8; 4] {
        [self.0, self.1, self.2, 255]
    }
}

impl From<[u8; 3]> for Rgb {
    fn from(c: [u8; 3]) -> Self {
        Rgb(c[0], c[1], c[2])
    }
}

pub const BG_TOP: Rgb = Rgb::hex(0x0d1117);

pub const BG_BOTTOM: Rgb = Rgb::hex(0x141a24);

pub const PANEL: Rgb = Rgb::hex(0x161b22);

pub const ALT_ROW: Rgb = Rgb::hex(0x11161e);

pub const BORDER: Rgb = Rgb::hex(0x30363d);

pub const TEXT: Rgb = Rgb::hex(0xf0f6fc);

pub const TEXT_SOFT: Rgb = Rgb::hex(0xc9d1d9);

pub const MUTED: Rgb = Rgb::hex(0x8b949e);

pub const STEEL: Rgb = Rgb::hex(0x929aa4);

pub const STEEL_DARK: Rgb = Rgb::hex(0x565d66);

pub const BLUE: Rgb = Rgb::hex(0x58a6ff);

pub const BLUE_FILL: Rgb = Rgb::hex(0x366397);

pub const ORANGE: Rgb = Rgb::hex(0xf0883e);

pub const ORANGE_FILL: Rgb = Rgb::hex(0x8a522c);

pub const GREEN: Rgb = Rgb::hex(0x3fb950);

pub const YELLOW: Rgb = Rgb::hex(0xe3b341);

pub const PURPLE: Rgb = Rgb::hex(0xbc8cff);

pub const PINK: Rgb = Rgb::hex(0xf778ba);

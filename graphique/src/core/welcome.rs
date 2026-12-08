use super::display::{Align, DisplayList, Prim, Role, TextBlock};
use super::i18n::{tr, Key, Lang};
use super::palette::{BG_BOTTOM, BG_TOP, GREEN, MUTED, TEXT, TEXT_SOFT};
use super::raster::{text_width, Canvas};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WelcomeLayout {
    pub x: i32,

    pub title: i32,
    pub subtitle: i32,
    pub open: i32,
    pub prompt: i32,

    pub run_x: i32,
}

pub fn block_width(lang: Lang) -> i32 {
    [
        text_width(tr(lang, Key::AppName), 4),
        text_width(tr(lang, Key::WelcomeSubtitle), 1),
        text_width(tr(lang, Key::WelcomeOpen), 1),
        text_width(tr(lang, Key::WelcomeRun), 1) + 12,
    ]
    .into_iter()
    .max()
    .unwrap_or(0)
}

pub fn welcome_layout(w: i32, h: i32, lang: Lang) -> WelcomeLayout {
    let widest = block_width(lang);
    let x = ((w - widest) / 2).max(8);
    let y = (h / 2 - 10).max(48);
    WelcomeLayout {
        x,
        title: y,
        subtitle: y + 16,
        open: y + 36,
        prompt: y + 52,
        run_x: x + 12,
    }
}

pub fn welcome_list(w: i32, h: i32, lang: Lang) -> DisplayList {
    let mut d = DisplayList::new(w, h);
    d.push(
        Role::Background,
        Prim::Background {
            top: BG_TOP,
            bottom: BG_BOTTOM,
            band: 4,
        },
    );
    let l = welcome_layout(d.width, d.height, lang);
    let r = Role::Welcome;
    let first = d.items.len();
    for (at, key, colour, scale) in [
        ((l.x, l.title), Key::AppName, TEXT, 4),
        ((l.x, l.subtitle), Key::WelcomeSubtitle, MUTED, 1),
        ((l.x, l.open), Key::WelcomeOpen, TEXT_SOFT, 1),
        ((l.x, l.prompt), Key::WelcomePrompt, GREEN, 1),
        ((l.run_x, l.prompt), Key::WelcomeRun, TEXT_SOFT, 1),
    ] {
        d.text(r, at, tr(lang, key), colour, None, scale, Align::Left);
    }
    d.blocks.push(TextBlock {
        items: (first..d.items.len()).collect(),
        x: l.x,
        width: block_width(lang),
    });
    d
}

pub fn paint_welcome(c: &mut Canvas, lang: Lang) {
    welcome_list(c.width(), c.height(), lang).paint(c);
}

pub fn render_welcome(w: i32, h: i32, lang: Lang) -> Canvas {
    welcome_list(w, h, lang).render()
}

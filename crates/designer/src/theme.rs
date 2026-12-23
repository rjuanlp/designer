//! Interface design tokens. Components must take every color and dimension
//! from here; values authored by users are document data, not tokens.

use designer_engine::preferences::Accent;

use crate::strings::Screen;

/// One color family: the band of a mode and the shades derived from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hue {
    /// Header and, in the light theme, active tool and main buttons. White
    /// reads on it.
    pub band: u32,
    /// The band darkened, for wells on it.
    pub deep: u32,
    /// Active tool and main buttons in the dark theme: the band, lightened
    /// where it would sink into the panels. White reads on it.
    pub fill: u32,
    /// The band lightened until it reads on the dark panels.
    pub light: u32,
    /// Tint for selected rows in the light theme.
    pub soft_light: u32,
    /// Tint for selected rows in the dark theme.
    pub soft_dark: u32,
}

/// The shades of a mode, in the order of the fields of [`Hue`].
const fn hue_of([band, deep, fill, light, soft_light, soft_dark]: [u32; 6]) -> Hue {
    Hue {
        band,
        deep,
        fill,
        light,
        soft_light,
        soft_dark,
    }
}

/// Everything a theme decides.
struct Scheme {
    /// Colors of Diseñar, Animar and Prototipar.
    modes: [Hue; 3],
    /// Surfaces of the light theme.
    light: Palette,
    /// Surfaces of the dark theme.
    dark: Palette,
    /// A header of its own instead of the mode's band, light and dark:
    /// background, well and text. The mode then colors its tab.
    header: Option<[[u32; 3]; 2]>,
}

/// The neutrals of a theme, tinted with its color, over the light or dark
/// values every theme shares. The mode fills in the rest.
const fn surfaces(
    base: Palette,
    [
        app,
        panel,
        well,
        row,
        raised,
        border,
        hover,
        text,
        text_muted,
    ]: [u32; 9],
) -> Palette {
    Palette {
        app,
        panel,
        well,
        row,
        raised,
        border,
        hover,
        text,
        text_muted,
        ..base
    }
}

const PLUM: Scheme = Scheme {
    modes: [
        hue_of([0x5c2380, 0x3b0857, 0x7c45a3, 0xd7a6fe, 0xf3e7fe, 0x402d50]),
        hue_of([0xc4164f, 0x920136, 0xc4164f, 0xfe9eac, 0xffe6e8, 0x53272e]),
        hue_of([0xa05000, 0x733800, 0xa05000, 0xfea669, 0xffe8d9, 0x502c12]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xe2dbe7, 0xfcfafe, 0xf0ecf4, 0xf6f3f9, 0xfefeff, 0xdad3de, 0xeae3ee, 0x1e1723,
            0x5c5263,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x160f1a, 0x201726, 0x302537, 0x271d2d, 0x34283c, 0x44374d, 0x3c3044, 0xf6f1f9,
            0xbaacc4,
        ],
    ),
    header: None,
};

const SEA: Scheme = Scheme {
    modes: [
        hue_of([0x0a5c62, 0x023c40, 0x266f75, 0x65d1da, 0xd5f4f6, 0x003f44]),
        hue_of([0xbc3d12, 0x8c2701, 0xbc3d12, 0xfea388, 0xffe7e0, 0x53291e]),
        hue_of([0x1f5c9e, 0x093e72, 0x2864a7, 0x8fc2fe, 0xe1eefe, 0x1d3857]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xd1e2e2, 0xf7fcfc, 0xe5f0f0, 0xeef6f6, 0xfdfefe, 0xcad9d9, 0xdbeae9, 0x0c1e1e,
            0x445c5c,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x031517, 0x061f22, 0x112f33, 0x0a2629, 0x133337, 0x204347, 0x1a3b3f, 0xebf6f7,
            0x99babe,
        ],
    ),
    header: None,
};

const RASPBERRY: Scheme = Scheme {
    modes: [
        hue_of([0xc4164f, 0x920136, 0xc4164f, 0xfe9eac, 0xffe6e8, 0x53272e]),
        hue_of([0x5f1033, 0x360019, 0x964461, 0xfa9ebc, 0xfee6ec, 0x512736]),
        hue_of([0x9a4e00, 0x6d3602, 0x9a4e00, 0xfca76b, 0xffe8d9, 0x502d12]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xe8dadc, 0xfefafb, 0xf5ebed, 0xf9f2f4, 0xfffefe, 0xdfd2d4, 0xefe2e5, 0x241619,
            0x645155,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x1c0d11, 0x27151a, 0x392228, 0x2f1b20, 0x3e262c, 0x50343b, 0x472d33, 0xfbf0f3,
            0xc8aab0,
        ],
    ),
    header: None,
};

const CREAM: Scheme = Scheme {
    modes: [
        hue_of([0xc4164f, 0x920136, 0xc4164f, 0xfe9eac, 0xffe6e8, 0x53272e]),
        hue_of([0xa05000, 0x733800, 0xa05000, 0xfea669, 0xffe8d9, 0x502c12]),
        hue_of([0x4f2065, 0x2f0640, 0x7b4c94, 0xd9a6f5, 0xf5e7fd, 0x422c4e]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xe8dccb, 0xfefbf5, 0xf4ede1, 0xf9f4eb, 0xfffefc, 0xdfd4c4, 0xefe5d5, 0x231906,
            0x63543b,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x18100a, 0x231911, 0x34271d, 0x2a1f16, 0x382b21, 0x493a2e, 0x403227, 0xf8f2ee,
            0xbfafa3,
        ],
    ),
    header: Some([
        [0xffefd0, 0xf5ddb0, 0x2b1038],
        [0x38291c, 0x251a11, 0xfff3dc],
    ]),
};

const FOREST: Scheme = Scheme {
    modes: [
        hue_of([0x1f5e38, 0x073e20, 0x35724b, 0x8ad1a0, 0xddf4e3, 0x174026]),
        hue_of([0xa8431c, 0x7c2a07, 0xa8431c, 0xffa383, 0xffe7df, 0x522a1c]),
        hue_of([0x2a5b7d, 0x143c57, 0x38688b, 0x81c6f9, 0xddf0fe, 0x113a55]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xd7e1d7, 0xf9fcf9, 0xe9f0e9, 0xf1f6f1, 0xfdfefd, 0xcfd9cf, 0xe0e9e0, 0x141e14,
            0x4d5b4d,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x0a150d, 0x101f14, 0x1d2f22, 0x16261a, 0x203325, 0x2e4333, 0x273b2c, 0xeef6f0,
            0xa4b9a8,
        ],
    ),
    header: None,
};

const COBALT: Scheme = Scheme {
    modes: [
        hue_of([0x2146c7, 0x0f2992, 0x2b54d5, 0x9fbdff, 0xe5edff, 0x273558]),
        hue_of([0xb84200, 0x862f01, 0xb84200, 0xfea381, 0xfee7df, 0x522a1b]),
        hue_of([0x0b6b6b, 0x044949, 0x177171, 0x65d2d1, 0xd5f4f3, 0x004040]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xd8deea, 0xf9fbff, 0xeaeef6, 0xf2f4fa, 0xfefefe, 0xd0d6e1, 0xe1e6f1, 0x151a26,
            0x4f5767,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x0b1121, 0x121a2e, 0x1e2942, 0x172137, 0x222d47, 0x2f3c5a, 0x283550, 0xeef4fe,
            0xa4b3d2,
        ],
    ),
    header: None,
};

const MIDNIGHT: Scheme = Scheme {
    modes: [
        hue_of([0x262c52, 0x0f122f, 0x58608a, 0xabb9fe, 0xe7ecff, 0x2d3358]),
        hue_of([0x6a45d9, 0x4c2ba4, 0x6a45d9, 0xbab3fe, 0xebeafe, 0x353156]),
        hue_of([0x0a6a85, 0x03495d, 0x126e89, 0x6fcced, 0xd7f2fd, 0x003d4f]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xdbdde8, 0xfafbfe, 0xecedf5, 0xf3f4f9, 0xfefeff, 0xd3d5df, 0xe3e6ef, 0x181a24,
            0x525664,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x070917, 0x0f1223, 0x1c2036, 0x14182b, 0x1f233a, 0x2d324d, 0x262b43, 0xf1f3fd,
            0xaab1ce,
        ],
    ),
    header: None,
};

const GRAPHITE: Scheme = Scheme {
    modes: [
        hue_of([0x2b2b2b, 0x181818, 0x636363, 0xbebebe, 0xededed, 0x373737]),
        hue_of([0x4a4a4a, 0x2d2d2d, 0x636363, 0xbebebe, 0xededed, 0x373737]),
        hue_of([0x6b6b6b, 0x4c4c4c, 0x6b6b6b, 0xbebebe, 0xededed, 0x373737]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xdedede, 0xfbfbfb, 0xeeeeee, 0xf4f4f4, 0xfefefe, 0xd6d6d6, 0xe6e6e6, 0x1b1b1b,
            0x575757,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x121212, 0x1b1b1b, 0x2a2a2a, 0x222222, 0x2e2e2e, 0x3d3d3d, 0x353535, 0xf3f3f3,
            0xb2b2b2,
        ],
    ),
    header: None,
};

const CLAY: Scheme = Scheme {
    modes: [
        hue_of([0x8f3a1a, 0x652105, 0x9c4627, 0xffa384, 0xffe7df, 0x522a1c]),
        hue_of([0x5c611b, 0x3e4205, 0x636924, 0xbdc578, 0xecf0d7, 0x373a0c]),
        hue_of([0x1f5c68, 0x073d46, 0x326d79, 0x68cfe4, 0xd6f3fa, 0x033e48]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xebdad1, 0xfefaf8, 0xf7ebe5, 0xfbf3ee, 0xfefefe, 0xe2d2ca, 0xf2e3db, 0x26160e,
            0x685145,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x1a0f0a, 0x261711, 0x37251e, 0x2e1d17, 0x3c2921, 0x4d372f, 0x443028, 0xfaf1ee,
            0xc5ada4,
        ],
    ),
    header: None,
};

const LAVENDER: Scheme = Scheme {
    modes: [
        hue_of([0x6440cc, 0x462698, 0x6541cd, 0xbbb3fe, 0xeceafe, 0x363156]),
        hue_of([0xb3246f, 0x850c4f, 0xb3246f, 0xff99c3, 0xfee5ee, 0x502739]),
        hue_of([0x17695c, 0x03483e, 0x237264, 0x6dd3bf, 0xd7f4ed, 0x004137]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xe0dbed, 0xfbfaff, 0xefecf8, 0xf5f3fc, 0xfefefe, 0xd7d3e4, 0xe8e3f3, 0x1c1728,
            0x59526b,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x130f1e, 0x1c182a, 0x2c263d, 0x231e32, 0x2f2941, 0x3f3854, 0x37314a, 0xf4f2fc,
            0xb4aecb,
        ],
    ),
    header: Some([
        [0xe1d7fd, 0xcdbef6, 0x2c1c66],
        [0x322752, 0x211838, 0xefe9ff],
    ]),
};

const MINT: Scheme = Scheme {
    modes: [
        hue_of([0x02684a, 0x014631, 0x096b4d, 0x99d7bb, 0xe0f2e9, 0x223d31]),
        hue_of([0xaf2c1f, 0x81140a, 0xaf2c1f, 0xffb1a3, 0xfee7e3, 0x512a24]),
        hue_of([0x5d34a4, 0x3e1a76, 0x8460d2, 0xcbbcff, 0xeeeafd, 0x393052]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xd3e3db, 0xf7fcfa, 0xe7f1ec, 0xeff7f3, 0xfdfefe, 0xccdad3, 0xdceae3, 0x0d1e17,
            0x465d52,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x06160f, 0x092017, 0x153025, 0x0f271d, 0x163428, 0x254537, 0x1f3c30, 0xecf6f1,
            0x9bbbac,
        ],
    ),
    header: Some([
        [0xc9f5e1, 0xa6e5ca, 0x0c3b2c],
        [0x1b4236, 0x0f2a21, 0xe2fbf0],
    ]),
};

const LEMON: Scheme = Scheme {
    modes: [
        hue_of([0x6c5901, 0x493c01, 0x6c5901, 0xd6c78f, 0xf1eddd, 0x3d371e]),
        hue_of([0xb60254, 0x81043a, 0xb60254, 0xfeadbf, 0xfde6ea, 0x502932]),
        hue_of([0x0c54a0, 0x01376f, 0x155aa7, 0xa2cafe, 0xe2eeff, 0x223853]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xe1dfd0, 0xfcfbf6, 0xf0eee5, 0xf6f5ee, 0xfefefd, 0xd9d7c9, 0xe9e7d9, 0x1d1b0b,
            0x5b5742,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x151205, 0x1f1c07, 0x2f2b13, 0x26220c, 0x332e13, 0x423e21, 0x3a361c, 0xf5f4ea,
            0xb8b396,
        ],
    ),
    header: Some([
        [0xffe46b, 0xf0cc3f, 0x2e2600],
        [0x463d0b, 0x2c2605, 0xfff4b8],
    ]),
};

const SKY: Scheme = Scheme {
    modes: [
        hue_of([0x0068a5, 0x004976, 0x0068a5, 0x96cefe, 0xe0effd, 0x1e3950]),
        hue_of([0x9e4604, 0x712e00, 0x9e4604, 0xfeb38d, 0xffe7dc, 0x4f2c1a]),
        hue_of([0xae1a69, 0x7e0349, 0xae1a69, 0xffaacb, 0xfee5ee, 0x4f2938]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xd3e0e8, 0xf8fcfe, 0xe7eff5, 0xeff6f9, 0xfdfeff, 0xccd8e0, 0xdce8f0, 0x0e1c24,
            0x475a65,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x07141c, 0x0b1e28, 0x172d39, 0x11242f, 0x19313e, 0x274150, 0x213946, 0xecf5fa,
            0x9cb7c7,
        ],
    ),
    header: Some([
        [0xd6ecff, 0xb2d8fa, 0x0b2a4a],
        [0x1e3a55, 0x12273b, 0xe3f2ff],
    ]),
};

const BUBBLEGUM: Scheme = Scheme {
    modes: [
        hue_of([0xbe037d, 0x8b005a, 0xbe037d, 0xfeaad1, 0xfee5f0, 0x4e293b]),
        hue_of([0x7935c6, 0x561c93, 0x7935c6, 0xd1b9fe, 0xf0e9ff, 0x3b2f51]),
        hue_of([0x08686c, 0x02464a, 0x08686c, 0x92d5d9, 0xdef1f2, 0x1e3c3e]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xead9e0, 0xfff9fc, 0xf6eaef, 0xfaf2f5, 0xfffefe, 0xe1d1d8, 0xf1e1e8, 0x25141c,
            0x674f59,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x1c0d14, 0x28141e, 0x3a212d, 0x301a24, 0x3f2431, 0x513241, 0x472c39, 0xfbf0f4,
            0xc9a7b6,
        ],
    ),
    header: Some([
        [0xffd3e6, 0xf8b2d1, 0x4a0b2e],
        [0x4d2139, 0x331324, 0xffe3f0],
    ]),
};

const SUNSET: Scheme = Scheme {
    modes: [
        hue_of([0xbe3b02, 0x8c2900, 0xbe3b02, 0xfdb29b, 0xfde7e1, 0x512b1f]),
        hue_of([0x70279a, 0x4d0c6e, 0x9b54c8, 0xddb3fd, 0xf3e8fc, 0x402d4e]),
        hue_of([0xc00652, 0x8b0339, 0xc00652, 0xfdaebc, 0xfee6e9, 0x512931]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xdddcee, 0xfbfbfe, 0xedecf8, 0xf4f3fc, 0xfefefd, 0xd5d4e5, 0xe5e4f5, 0x1a172a,
            0x56536d,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x120f20, 0x1b172e, 0x2a2641, 0x211d36, 0x2d2847, 0x3d3859, 0x35314f, 0xf3f2fe,
            0xb1add2,
        ],
    ),
    header: None,
};

const WINE: Scheme = Scheme {
    modes: [
        hue_of([0x6b1426, 0x42000f, 0xb65963, 0xfcb0b4, 0xfee6e7, 0x4c2c2f]),
        hue_of([0x785214, 0x543600, 0x785214, 0xe2c297, 0xf5ebdf, 0x423421]),
        hue_of([0x3f5830, 0x253919, 0x4a643b, 0xb9d0ad, 0xe8efe5, 0x303a2c]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xe9dada, 0xfefafa, 0xf5ebeb, 0xfaf2f2, 0xfffefe, 0xe0d2d2, 0xf0e2e2, 0x241616,
            0x655151,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x1b0e0e, 0x271616, 0x382424, 0x2e1c1c, 0x3d2627, 0x4f3536, 0x462e2f, 0xfaf0f0,
            0xc7aaaa,
        ],
    ),
    header: None,
};

const AURORA: Scheme = Scheme {
    modes: [
        hue_of([0x017044, 0x014d2e, 0x017044, 0x95dab1, 0xdff3e6, 0x1f3e2d]),
        hue_of([0x6834c6, 0x491a92, 0x8456e8, 0xc9bdfd, 0xedeafd, 0x383053]),
        hue_of([0x0d687e, 0x054757, 0x0d687e, 0x8fd3e9, 0xdef1f7, 0x1d3c45]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xd7def1, 0xfafbfe, 0xe9eefa, 0xf1f4fe, 0xfffefd, 0xcfd6e7, 0xdfe6f7, 0x13192c,
            0x4d5670,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x0c1122, 0x131a31, 0x202845, 0x182039, 0x222c4b, 0x303b5d, 0x2a3453, 0xeff3fd,
            0xa4b1d7,
        ],
    ),
    header: None,
};

const INK: Scheme = Scheme {
    modes: [
        hue_of([0x282622, 0x0e0d0a, 0x5c5b56, 0xc9c7c3, 0xededeb, 0x373735]),
        hue_of([0xb7191c, 0x86020b, 0xb7191c, 0xffb0a6, 0xfee7e4, 0x512a25]),
        hue_of([0x254c96, 0x102e6a, 0x3057a3, 0xabc8fd, 0xe4edfe, 0x283752]),
    ],
    light: surfaces(
        LIGHT,
        [
            0xe0deda, 0xfbfbf9, 0xefeeeb, 0xf5f4f2, 0xfefefe, 0xd7d6d2, 0xe7e6e2, 0x1c1a16,
            0x595650,
        ],
    ),
    dark: surfaces(
        DARK,
        [
            0x14120e, 0x1d1b16, 0x2c2a23, 0x24211b, 0x302d26, 0x403d35, 0x38352e, 0xf4f3f0,
            0xb5b2a9,
        ],
    ),
    header: Some([
        [0xf5f1e6, 0xe3dccb, 0x1a1814],
        [0x2b2924, 0x191814, 0xf7f4ec],
    ]),
};

fn scheme(accent: Accent) -> &'static Scheme {
    match accent {
        Accent::Plum => &PLUM,
        Accent::Sea => &SEA,
        Accent::Raspberry => &RASPBERRY,
        Accent::Cream => &CREAM,
        Accent::Forest => &FOREST,
        Accent::Cobalt => &COBALT,
        Accent::Midnight => &MIDNIGHT,
        Accent::Graphite => &GRAPHITE,
        Accent::Clay => &CLAY,
        Accent::Lavender => &LAVENDER,
        Accent::Mint => &MINT,
        Accent::Lemon => &LEMON,
        Accent::Sky => &SKY,
        Accent::Bubblegum => &BUBBLEGUM,
        Accent::Sunset => &SUNSET,
        Accent::Wine => &WINE,
        Accent::Aurora => &AURORA,
        Accent::Ink => &INK,
    }
}

/// The color family of a mode in a theme.
pub fn hue(accent: Accent, mode: Screen) -> Hue {
    let [design, animate, prototype] = scheme(accent).modes;
    match mode {
        Screen::Design => design,
        Screen::Animate => animate,
        Screen::Preview => prototype,
    }
}

/// Semantic colors, as `0xRRGGBB` (`shadow` is `0xRRGGBBAA`).
///
/// Surfaces come in tiers so the interface reads in depth: `app` is the
/// recessed area around the canvas, `panel` the side panels and windows,
/// `well` the fields sunk into them and `raised` what floats above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// Window background behind the panels.
    pub app: u32,
    /// Side panels, timeline and floating windows.
    pub panel: u32,
    /// Fields and groups of options.
    pub well: u32,
    /// Heading rows inside a panel.
    pub row: u32,
    /// Surfaces that float above the canvas, such as the tool bar.
    pub raised: u32,
    /// Shadow under raised surfaces, with alpha.
    pub shadow: u32,
    /// Darkening behind a floating window, with alpha.
    pub scrim: u32,
    /// Lines between panels and around controls.
    pub border: u32,
    /// Primary text.
    pub text: u32,
    /// Secondary text and inactive labels.
    pub text_muted: u32,
    /// Background of a hovered control.
    pub hover: u32,
    /// Background of the header.
    pub band: u32,
    /// Wells on the header.
    pub band_deep: u32,
    /// Text on the header and its wells.
    pub band_text: u32,
    /// The chosen mode in the header.
    pub tab: u32,
    /// Its name.
    pub tab_text: u32,
    /// The mode's color: active tool and main buttons.
    pub selected: u32,
    /// Background of the selected row in a list, a quiet tint of the accent.
    pub selected_soft: u32,
    /// Text on a selected background.
    pub selected_text: u32,
    /// The mode's color for icons, curves and lines on the panels.
    pub accent: u32,
    /// Keyboard focus ring.
    pub focus_ring: u32,
}

impl Palette {
    /// The colors of a theme while in a mode.
    pub fn new(accent: Accent, mode: Screen, dark: bool) -> Self {
        let hue = hue(accent, mode);
        let scheme = scheme(accent);
        let selected = if dark { hue.fill } else { hue.band };
        let (header, tab, tab_text) = match scheme.header {
            Some(header) => (header[usize::from(dark)], selected, 0xffffff),
            None => ([hue.band, hue.deep, 0xffffff], 0xffffff, hue.band),
        };
        let [band, band_deep, band_text] = header;
        Self {
            band,
            band_deep,
            band_text,
            tab,
            tab_text,
            selected,
            selected_soft: if dark { hue.soft_dark } else { hue.soft_light },
            accent: if dark { hue.light } else { hue.band },
            ..if dark { scheme.dark } else { scheme.light }
        }
    }

    /// The same roles for controls placed on the header's band, whose names
    /// also appear over it.
    pub fn on_band(self) -> Self {
        Self {
            well: self.band_deep,
            raised: self.band_deep,
            border: self.band_deep,
            hover: self.band_deep,
            text: self.band_text,
            text_muted: self.band_text,
            focus_ring: self.band_text,
            ..self
        }
    }

    /// The colors between two palettes, while one replaces the other.
    /// Shadows carry alpha and change at once.
    pub fn mix(self, to: Self, at: f32) -> Self {
        let c = |from, to| mix(from, to, at);
        Self {
            app: c(self.app, to.app),
            panel: c(self.panel, to.panel),
            well: c(self.well, to.well),
            row: c(self.row, to.row),
            raised: c(self.raised, to.raised),
            shadow: to.shadow,
            scrim: to.scrim,
            border: c(self.border, to.border),
            text: c(self.text, to.text),
            text_muted: c(self.text_muted, to.text_muted),
            hover: c(self.hover, to.hover),
            band: c(self.band, to.band),
            band_deep: c(self.band_deep, to.band_deep),
            band_text: c(self.band_text, to.band_text),
            tab: c(self.tab, to.tab),
            tab_text: c(self.tab_text, to.tab_text),
            selected: c(self.selected, to.selected),
            selected_soft: c(self.selected_soft, to.selected_soft),
            selected_text: c(self.selected_text, to.selected_text),
            accent: c(self.accent, to.accent),
            focus_ring: c(self.focus_ring, to.focus_ring),
        }
    }
}

/// What every dark theme shares. The scheme and the mode replace the zeros.
const DARK: Palette = Palette {
    app: 0,
    panel: 0,
    well: 0,
    row: 0,
    raised: 0,
    shadow: 0x0000_008c,
    scrim: 0x0000_008c,
    border: 0,
    text: 0,
    text_muted: 0,
    hover: 0,
    band: 0,
    band_deep: 0,
    band_text: 0,
    tab: 0,
    tab_text: 0,
    selected: 0,
    selected_soft: 0,
    selected_text: 0xffffff,
    accent: 0,
    focus_ring: 0x7fb4ff,
};

/// What every light theme shares. The scheme and the mode replace the zeros.
const LIGHT: Palette = Palette {
    app: 0,
    panel: 0,
    well: 0,
    row: 0,
    raised: 0,
    shadow: 0x1b17_1d33,
    scrim: 0x0000_0066,
    border: 0,
    text: 0,
    text_muted: 0,
    hover: 0,
    band: 0,
    band_deep: 0,
    band_text: 0,
    tab: 0,
    tab_text: 0,
    selected: 0,
    selected_soft: 0,
    selected_text: 0xffffff,
    accent: 0,
    focus_ring: 0x0b5fd1,
};

/// The color between two others, from 0 to 1.
pub fn mix(from: u32, to: u32, at: f32) -> u32 {
    let at = at.clamp(0.0, 1.0);
    [16, 8, 0].into_iter().fold(0, |color, shift| {
        let (a, b) = ((from >> shift) & 0xff, (to >> shift) & 0xff);
        let channel = (a as f32 + (b as f32 - a as f32) * at).round() as u32;
        color | (channel << shift)
    })
}

/// WCAG 2 relative luminance of an sRGB color.
pub fn luminance(color: u32) -> f64 {
    let channel = |shift: u32| {
        let value = f64::from((color >> shift) & 0xff) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

/// Dimensions in logical pixels.
pub mod metrics {
    /// Initial window size.
    pub const WINDOW_WIDTH: f32 = 1440.0;
    /// Initial window height.
    pub const WINDOW_HEIGHT: f32 = 900.0;
    /// Smallest supported window width.
    pub const MIN_WINDOW_WIDTH: f32 = 390.0;
    /// Smallest supported window height.
    pub const MIN_WINDOW_HEIGHT: f32 = 560.0;
    /// Below this width the side panels and canvas are shown one at a time.
    pub const NARROW_BREAKPOINT: f32 = 840.0;

    /// Height of the header.
    pub const HEADER_HEIGHT: f32 = 48.0;
    /// Height of a panel's heading.
    pub const BAR_HEIGHT: f32 = 40.0;
    /// Thickness of the floating tool bar.
    pub const TOOLBAR: f32 = 44.0;
    /// Side of a tool in the floating tool bar.
    pub const TOOL: f32 = 32.0;
    /// Distance from the start of one tool to the next.
    pub const TOOL_PITCH: f32 = 36.0;
    /// Length of the handle that drags the tool bar.
    pub const TOOLBAR_HANDLE: f32 = 24.0;
    /// Free space between the canvas edge and what floats over it.
    pub const FLOAT_MARGIN: f32 = 16.0;
    /// Height of the page list.
    pub const PAGES_HEIGHT: f32 = 96.0;
    /// Width of the layers panel.
    pub const LAYERS_WIDTH: f32 = 248.0;
    /// Width of the inspector panel.
    pub const INSPECTOR_WIDTH: f32 = 272.0;
    /// Height of the expanded components panel, including its header.
    pub const COMPONENTS_HEIGHT: f32 = 260.0;
    /// Height of the expanded timeline, including its header.
    pub const TIMELINE_HEIGHT: f32 = 272.0;
    /// Height of a list row and of a control.
    pub const ROW_HEIGHT: f32 = 28.0;
    /// Indentation per tree level.
    pub const INDENT: f32 = 14.0;
    /// Side of a color swatch.
    pub const SWATCH: f32 = 16.0;
    /// Width kept for the zoom percentage so the tool bar does not shift.
    pub const ZOOM_LABEL_WIDTH: f32 = 56.0;
    /// Side of an interface icon.
    pub const ICON: f32 = 16.0;
    /// Side of an icon that marks a row, such as a layer's component role.
    pub const ICON_SMALL: f32 = 12.0;
    /// Width of a property label column.
    pub const LABEL_WIDTH: f32 = 84.0;

    /// Spacing scale.
    pub const SPACE_XS: f32 = 4.0;
    /// Spacing scale.
    pub const SPACE_S: f32 = 8.0;
    /// Spacing scale.
    pub const SPACE_M: f32 = 12.0;
    /// Spacing scale.
    pub const SPACE_L: f32 = 24.0;
    /// Spacing scale.
    pub const SPACE_XL: f32 = 32.0;

    /// Corner radius of fields.
    pub const RADIUS_FIELD: f32 = 5.0;
    /// Corner radius of controls.
    pub const RADIUS: f32 = 6.0;
    /// Corner radius of the floating tool bar.
    pub const RADIUS_L: f32 = 10.0;
    /// Corner radius of floating windows.
    pub const RADIUS_XL: f32 = 14.0;
    /// Vertical offset of the shadow under a raised surface.
    pub const SHADOW_OFFSET: f32 = 4.0;
    /// Blur of the shadow under a raised surface.
    pub const SHADOW_BLUR: f32 = 12.0;

    /// Type scale.
    pub const TEXT_S: f32 = 12.0;
    /// Fixed command status row, independent of message length.
    pub const STATUS_HEIGHT: f32 = 28.0;
    /// Type scale.
    pub const TEXT_M: f32 = 13.0;
    /// Type scale.
    pub const TEXT_L: f32 = 18.0;
    /// Type scale.
    pub const TEXT_XL: f32 = 26.0;

    /// Side of the logo in the header.
    pub const LOGO: f32 = 26.0;
    /// Side of the logo on the start screen.
    pub const SPLASH_LOGO: f32 = 240.0;
    /// Size of the name on the start screen.
    pub const SPLASH_NAME: f32 = 38.0;

    /// Free space kept around the page content when it is fitted to the
    /// canvas, in physical pixels.
    pub const CANVAS_MARGIN: f64 = 48.0;
}

/// How the workspace arranges its panels for a window width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutMode {
    /// Layers, canvas and inspector side by side.
    Wide,
    /// One of them at a time, chosen with a switcher.
    Narrow,
}

/// Choose the workspace layout for a window width in logical pixels.
pub fn layout_mode(window_width: f32) -> LayoutMode {
    if window_width < metrics::NARROW_BREAKPOINT {
        LayoutMode::Narrow
    } else {
        LayoutMode::Wide
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: u32, b: u32) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn text_meets_wcag_aa_on_every_surface_in_every_theme() {
        for (accent, mode, dark) in Accent::ALL.into_iter().flat_map(|accent| {
            Screen::ALL
                .into_iter()
                .flat_map(move |mode| [(accent, mode, false), (accent, mode, true)])
        }) {
            let palette = Palette::new(accent, mode, dark);
            let name = format!("{accent:?} {mode:?} dark={dark}");
            for (label, foreground, background) in [
                ("text on panel", palette.text, palette.panel),
                ("text on well", palette.text, palette.well),
                ("text on raised", palette.text, palette.raised),
                ("text on selected row", palette.text, palette.selected_soft),
                (
                    "muted on selected row",
                    palette.text_muted,
                    palette.selected_soft,
                ),
                ("muted on well", palette.text_muted, palette.well),
                ("muted on raised", palette.text_muted, palette.raised),
                ("text on app", palette.text, palette.app),
                ("text on hover", palette.text, palette.hover),
                ("muted on panel", palette.text_muted, palette.panel),
                ("muted on app", palette.text_muted, palette.app),
                ("text on row", palette.text, palette.row),
                ("selected", palette.selected_text, palette.selected),
                ("text on header", palette.band_text, palette.band),
                ("text on header well", palette.band_text, palette.band_deep),
                ("mode on its tab", palette.tab_text, palette.tab),
                ("accent on panel", palette.accent, palette.panel),
                (
                    "accent on selected row",
                    palette.accent,
                    palette.selected_soft,
                ),
            ] {
                let ratio = contrast(foreground, background);
                assert!(ratio >= 4.5, "{name}: {label} contrast is {ratio:.2}");
            }
            let button = contrast(palette.selected, palette.raised);
            assert!(button >= 1.9, "{name}: buttons sink in, {button:.2}");
            // Non-text indicators need 3:1 against what surrounds them.
            for background in [palette.panel, palette.app, palette.well, palette.raised] {
                let ratio = contrast(palette.focus_ring, background);
                assert!(ratio >= 3.0, "{name}: focus ring contrast is {ratio:.2}");
            }
        }
    }

    #[test]
    fn themes_and_their_modes_look_different() {
        let designs = Accent::ALL.map(|accent| Palette::new(accent, Screen::Design, false));
        for (index, one) in designs.iter().enumerate() {
            for other in &designs[index + 1..] {
                assert_ne!((one.band, one.app), (other.band, other.app));
            }
        }
        for accent in Accent::ALL {
            let [a, b, c] = Screen::ALL.map(|mode| hue(accent, mode).band);
            assert!(a != b && b != c && a != c, "{accent:?}");
        }
    }

    #[test]
    fn mixing_reaches_both_ends() {
        assert_eq!(mix(0x123456, 0xfedcba, 0.0), 0x123456);
        assert_eq!(mix(0x123456, 0xfedcba, 1.0), 0xfedcba);
        assert_eq!(mix(0x000000, 0xffffff, 0.5), 0x808080);
    }

    #[test]
    fn narrow_layout_applies_at_phone_width_only() {
        assert_eq!(layout_mode(metrics::MIN_WINDOW_WIDTH), LayoutMode::Narrow);
        assert_eq!(layout_mode(metrics::NARROW_BREAKPOINT), LayoutMode::Wide);
        assert_eq!(layout_mode(metrics::WINDOW_WIDTH), LayoutMode::Wide);
    }

    #[test]
    fn side_panels_fit_beside_a_usable_canvas_in_wide_layout() {
        let canvas = metrics::NARROW_BREAKPOINT - metrics::LAYERS_WIDTH - metrics::INSPECTOR_WIDTH;
        assert!(canvas >= 300.0, "canvas would be {canvas} wide");
    }
}

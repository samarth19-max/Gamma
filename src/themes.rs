//! Built-in themes — Gamma-style visual identity packs rendered via CSS variables.
//!
//! A theme defines palette, fonts, background treatment and card surface styling.
//! Themes apply identically in the editor, present mode, published share pages and exports.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Theme {
    pub id: &'static str,
    pub name: &'static str,
    pub dark: bool,
    pub fonts: Fonts,
    pub colors: Colors,
    pub bg: Background,
    pub radius: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Fonts {
    pub display: &'static str,
    pub body: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Colors {
    pub bg: &'static str,
    pub surface: &'static str,
    pub text: &'static str,
    pub muted: &'static str,
    pub accent1: &'static str,
    pub accent2: &'static str,
    pub accent3: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Background {
    /// solid | gradient | mesh | grid | dots | glow
    pub style: &'static str,
    pub css: &'static str,
}

pub const THEMES: [Theme; 9] = [
    Theme {
        id: "aurora",
        name: "Aurora",
        dark: false,
        fonts: Fonts { display: "'Sora', 'Inter', sans-serif", body: "'Inter', sans-serif" },
        colors: Colors {
            bg: "#f6f7fb",
            surface: "#ffffff",
            text: "#1a1d29",
            muted: "#5c6270",
            accent1: "#6d5ef2",
            accent2: "#22b8cf",
            accent3: "#f7b731",
        },
        bg: Background {
            style: "mesh",
            css: "radial-gradient(60% 80% at 10% 10%, #e6e2ff66 0%, transparent 60%), radial-gradient(50% 60% at 90% 20%, #d2f3ff66 0%, transparent 60%), radial-gradient(40% 50% at 50% 100%, #ffe9c266 0%, transparent 60%)",
        },
        radius: "18px",
    },
    Theme {
        id: "midnight",
        name: "Midnight",
        dark: true,
        fonts: Fonts { display: "'Sora', 'Inter', sans-serif", body: "'Inter', sans-serif" },
        colors: Colors {
            bg: "#0e1220",
            surface: "#171c2f",
            text: "#eef1fa",
            muted: "#98a0b8",
            accent1: "#7c8cff",
            accent2: "#38d9c0",
            accent3: "#f59fb3",
        },
        bg: Background {
            style: "glow",
            css: "radial-gradient(50% 60% at 80% 0%, #7c8cff33 0%, transparent 60%), radial-gradient(40% 50% at 10% 100%, #38d9c026 0%, transparent 60%)",
        },
        radius: "16px",
    },
    Theme {
        id: "sunset",
        name: "Sunset",
        dark: false,
        fonts: Fonts { display: "'DM Serif Display', Georgia, serif", body: "'Inter', sans-serif" },
        colors: Colors {
            bg: "#fff7f0",
            surface: "#ffffff",
            text: "#3d2c2c",
            muted: "#8a6f6a",
            accent1: "#f4633a",
            accent2: "#ffb020",
            accent3: "#c04c8c",
        },
        bg: Background {
            style: "gradient",
            css: "linear-gradient(135deg, #fff3e6 0%, #ffe4ec 55%, #fde5ff 100%)",
        },
        radius: "20px",
    },
    Theme {
        id: "botanical",
        name: "Botanical",
        dark: false,
        fonts: Fonts { display: "'Fraunces', Georgia, serif", body: "'Inter', sans-serif" },
        colors: Colors {
            bg: "#f2f7ef",
            surface: "#ffffff",
            text: "#1e2d22",
            muted: "#5f7264",
            accent1: "#2f7d4f",
            accent2: "#88b04b",
            accent3: "#d9a441",
        },
        bg: Background {
            style: "dots",
            css: "radial-gradient(#2f7d4f14 1.5px, transparent 1.5px)",
        },
        radius: "14px",
    },
    Theme {
        id: "notebook",
        name: "Notebook",
        dark: false,
        fonts: Fonts { display: "'Patrick Hand', 'Comic Sans MS', cursive", body: "'Inter', sans-serif" },
        colors: Colors {
            bg: "#fbf8f1",
            surface: "#fffefb",
            text: "#2b2b33",
            muted: "#6f6f7a",
            accent1: "#e6635c",
            accent2: "#4f9cf9",
            accent3: "#f2b134",
        },
        bg: Background {
            style: "grid",
            css: "linear-gradient(#3b3b4610 1px, transparent 1px), linear-gradient(90deg, #3b3b4610 1px, transparent 1px)",
        },
        radius: "10px",
    },
    Theme {
        id: "blueprint",
        name: "Blueprint",
        dark: true,
        fonts: Fonts { display: "'Space Grotesk', 'Inter', sans-serif", body: "'Inter', sans-serif" },
        colors: Colors {
            bg: "#0b2545",
            surface: "#13315c",
            text: "#e8f0fb",
            muted: "#8ea9c9",
            accent1: "#4cc9f0",
            accent2: "#f4d35e",
            accent3: "#ee964b",
        },
        bg: Background {
            style: "grid",
            css: "linear-gradient(#4cc9f01a 1px, transparent 1px), linear-gradient(90deg, #4cc9f01a 1px, transparent 1px)",
        },
        radius: "12px",
    },
    Theme {
        id: "graphite",
        name: "Graphite",
        dark: true,
        fonts: Fonts { display: "'Inter', sans-serif", body: "'Inter', sans-serif" },
        colors: Colors {
            bg: "#141414",
            surface: "#1f1f21",
            text: "#f2f2f2",
            muted: "#9b9ba1",
            accent1: "#e8e8e8",
            accent2: "#b8b8bd",
            accent3: "#8f8f96",
        },
        bg: Background {
            style: "solid",
            css: "linear-gradient(180deg, #171717 0%, #101010 100%)",
        },
        radius: "8px",
    },
    Theme {
        id: "monochrome",
        name: "Monochrome",
        dark: false,
        fonts: Fonts { display: "'Libre Baskerville', Georgia, serif", body: "'Inter', sans-serif" },
        colors: Colors {
            bg: "#fafafa",
            surface: "#ffffff",
            text: "#111111",
            muted: "#666666",
            accent1: "#111111",
            accent2: "#555555",
            accent3: "#999999",
        },
        bg: Background {
            style: "solid",
            css: "none",
        },
        radius: "6px",
    },
    Theme {
        id: "editorial",
        name: "Warm Editorial",
        dark: false,
        fonts: Fonts { display: "'Libre Baskerville', Georgia, serif", body: "'Inter', sans-serif" },
        colors: Colors {
            bg: "#dcceb9",
            surface: "#f9f5ef",
            text: "#2b231b",
            muted: "#7a6f60",
            accent1: "#8a6b3d",
            accent2: "#b08d57",
            accent3: "#4b285a",
        },
        bg: Background {
            style: "solid",
            css: "linear-gradient(180deg, #dcceb9 0%, #d2c3a8 100%)",
        },
        radius: "14px",
    },
];

pub fn get_theme(id: &str) -> Option<&'static Theme> {
    THEMES.iter().find(|t| t.id == id)
}

pub fn theme_or_default(id: &str) -> &'static Theme {
    get_theme(id).unwrap_or(&THEMES[0])
}

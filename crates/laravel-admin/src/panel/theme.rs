use serde_json::{Value, json};

use crate::panel::Panel;

const STEPS: [u16; 11] = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950];
const LIGHTNESS: [f64; 11] = [0.977, 0.95, 0.9, 0.83, 0.74, 0.65, 0.56, 0.48, 0.4, 0.33, 0.25];
const CHROMA: [f64; 11] = [0.08, 0.17, 0.35, 0.6, 0.85, 1.0, 1.0, 0.9, 0.78, 0.65, 0.5];
const LIGHT_STEP: usize = 6;
const DARK_STEP: usize = 4;
const MIN_CONTRAST: f64 = 4.5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Color {
    Slate,
    Gray,
    Red,
    Orange,
    Amber,
    Yellow,
    Lime,
    Green,
    Emerald,
    Teal,
    Cyan,
    Sky,
    Blue,
    Indigo,
    Violet,
    Purple,
    Fuchsia,
    Pink,
    Rose,
    Custom { lightness: f64, chroma: f64, hue: f64 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Oklch {
    l: f64,
    c: f64,
    h: f64,
}

impl Color {
    /// A colour from a hex literal such as `#4f46e5`, for colours written in code.
    ///
    /// # Panics
    ///
    /// Panics when `hex` is not three or six hex digits; use [`try_hex`](Self::try_hex) for user input.
    #[must_use]
    pub fn hex(hex: &str) -> Self {
        Self::try_hex(hex).unwrap_or_else(|error| panic!("{error}"))
    }

    /// A colour from a hex string of three or six digits, with or without the `#`.
    ///
    /// # Errors
    ///
    /// Fails when `hex` is not a hex colour.
    pub fn try_hex(hex: &str) -> laravel::Result<Self> {
        let invalid = || laravel::Error::msg(format!("`{hex}` is not a hex colour such as `#4f46e5`"));
        let digits = hex.trim().trim_start_matches('#');
        if !digits.is_ascii() || !digits.chars().all(|digit| digit.is_ascii_hexdigit()) {
            return Err(invalid());
        }
        let expanded: String = match digits.len() {
            3 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
            6 => digits.to_owned(),
            _ => return Err(invalid()),
        };
        let channel = |range: std::ops::Range<usize>| u8::from_str_radix(&expanded[range], 16).map_err(|_| invalid());
        let oklch = from_srgb([channel(0..2)?, channel(2..4)?, channel(4..6)?]);
        Ok(Self::Custom {
            lightness: oklch.l,
            chroma: oklch.c,
            hue: oklch.h,
        })
    }

    #[must_use]
    pub fn oklch(lightness: f64, chroma: f64, hue: f64) -> Self {
        Self::Custom { lightness, chroma, hue }
    }

    fn anchor(self) -> Oklch {
        let (l, c, h) = match self {
            Self::Slate => (0.554, 0.041, 257.0),
            Self::Gray => (0.551, 0.027, 264.0),
            Self::Red => (0.637, 0.237, 25.3),
            Self::Orange => (0.705, 0.213, 47.6),
            Self::Amber => (0.769, 0.188, 70.1),
            Self::Yellow => (0.795, 0.184, 86.0),
            Self::Lime => (0.768, 0.233, 130.9),
            Self::Green => (0.723, 0.219, 149.6),
            Self::Emerald => (0.696, 0.17, 162.5),
            Self::Teal => (0.704, 0.14, 182.5),
            Self::Cyan => (0.715, 0.143, 215.2),
            Self::Sky => (0.685, 0.169, 237.3),
            Self::Blue => (0.623, 0.214, 259.8),
            Self::Indigo => (0.585, 0.233, 277.1),
            Self::Violet => (0.606, 0.25, 292.7),
            Self::Purple => (0.627, 0.265, 303.9),
            Self::Fuchsia => (0.667, 0.295, 322.2),
            Self::Pink => (0.656, 0.241, 354.3),
            Self::Rose => (0.645, 0.246, 16.4),
            Self::Custom { lightness, chroma, hue } => (lightness, chroma, hue),
        };
        Oklch { l, c, h }
    }

    fn scale(self) -> [Oklch; 11] {
        let anchor = self.anchor();
        let exact = matches!(self, Self::Custom { .. });
        let shift = if exact { anchor.l - LIGHTNESS[LIGHT_STEP] } else { 0.0 };
        let peak = if exact { anchor.c } else { anchor.c.min(0.3) };
        let mut scale = [anchor; 11];
        for (index, shade) in scale.iter_mut().enumerate() {
            let weight = if index <= LIGHT_STEP {
                index as f64 / LIGHT_STEP as f64
            } else {
                (STEPS.len() - 1 - index) as f64 / (STEPS.len() - 1 - LIGHT_STEP) as f64
            };
            *shade = in_gamut(Oklch {
                l: LIGHTNESS[index] + shift * weight,
                c: peak * CHROMA[index],
                h: anchor.h,
            });
        }
        scale
    }
}

#[derive(Debug, Clone, Default)]
pub struct Colors {
    primary: Option<Color>,
    danger: Option<Color>,
    success: Option<Color>,
    warning: Option<Color>,
    info: Option<Color>,
}

impl Colors {
    #[must_use]
    pub fn primary(mut self, color: Color) -> Self {
        self.primary = Some(color);
        self
    }

    #[must_use]
    pub fn danger(mut self, color: Color) -> Self {
        self.danger = Some(color);
        self
    }

    #[must_use]
    pub fn success(mut self, color: Color) -> Self {
        self.success = Some(color);
        self
    }

    #[must_use]
    pub fn warning(mut self, color: Color) -> Self {
        self.warning = Some(color);
        self
    }

    #[must_use]
    pub fn info(mut self, color: Color) -> Self {
        self.info = Some(color);
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Radius {
    None,
    Small,
    Medium,
    Large,
    ExtraLarge,
    Rem(f32),
}

impl Radius {
    fn rem(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Small => 0.25,
            Self::Medium => 0.5,
            Self::Large => 0.75,
            Self::ExtraLarge => 1.0,
            Self::Rem(rem) => rem,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Density {
    Compact,
    #[default]
    Comfortable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DarkMode {
    #[default]
    Auto,
    Light,
    Dark,
}

impl DarkMode {
    fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Theme {
    colors: Colors,
    font: Option<String>,
    font_url: Option<String>,
    radius: Option<Radius>,
    density: Density,
    dark_mode: DarkMode,
    toggle: bool,
    logo: Option<String>,
    logo_dark: Option<String>,
    favicon: Option<String>,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            colors: Colors::default(),
            font: None,
            font_url: None,
            radius: None,
            density: Density::default(),
            dark_mode: DarkMode::default(),
            toggle: true,
            logo: None,
            logo_dark: None,
            favicon: None,
        }
    }
}

impl Panel {
    #[must_use]
    pub fn colors(mut self, change: impl FnOnce(Colors) -> Colors) -> Self {
        self.theme.colors = change(self.theme.colors);
        self
    }

    #[must_use]
    pub fn font(mut self, family: impl Into<String>) -> Self {
        self.theme.font = Some(family.into());
        self
    }

    #[must_use]
    pub fn font_url(mut self, url: impl Into<String>) -> Self {
        self.theme.font_url = Some(url.into());
        self
    }

    #[must_use]
    pub fn radius(mut self, radius: Radius) -> Self {
        self.theme.radius = Some(radius);
        self
    }

    #[must_use]
    pub fn density(mut self, density: Density) -> Self {
        self.theme.density = density;
        self
    }

    #[must_use]
    pub fn dark_mode(mut self, mode: DarkMode) -> Self {
        self.theme.dark_mode = mode;
        self
    }

    /// Hides the user's dark mode toggle.
    #[must_use]
    pub fn without_dark_mode_toggle(mut self) -> Self {
        self.theme.toggle = false;
        self
    }

    #[must_use]
    pub fn dark_mode_toggle(mut self, enabled: bool) -> Self {
        self.theme.toggle = enabled;
        self
    }

    #[must_use]
    pub fn brand_logo(mut self, url: impl Into<String>) -> Self {
        self.theme.logo = Some(url.into());
        self
    }

    #[must_use]
    pub fn brand_logo_dark(mut self, url: impl Into<String>) -> Self {
        self.theme.logo_dark = Some(url.into());
        self
    }

    #[must_use]
    pub fn favicon(mut self, url: impl Into<String>) -> Self {
        self.theme.favicon = Some(url.into());
        self
    }

    pub(crate) fn favicon_url(&self) -> Option<&str> {
        self.theme.favicon.as_deref()
    }

    pub(crate) fn theme_prop(&self) -> Value {
        let theme = &self.theme;
        json!({
            "css": theme.css(),
            "fontUrl": theme.font_stylesheet(),
            "darkMode": theme.dark_mode.name(),
            "darkModeToggle": theme.toggle,
            "logo": theme.logo,
            "logoDark": theme.logo_dark,
            "favicon": theme.favicon,
        })
    }
}

impl Theme {
    fn font_stylesheet(&self) -> Option<String> {
        if let Some(url) = &self.font_url {
            return Some(url.clone());
        }
        let family = self.font.as_ref()?;
        let slug = family.to_lowercase().replace(' ', "-");
        Some(format!("https://fonts.bunny.net/css?family={slug}:400,500,600,700"))
    }

    pub(crate) fn css(&self) -> String {
        let mut variables: Vec<(String, String)> = Vec::new();
        let colors = &self.colors;
        if let Some(color) = colors.primary {
            primary(color, &mut variables);
        }
        if let Some(color) = colors.danger {
            danger(color, &mut variables);
        }
        if let Some(color) = colors.success {
            badge("green", "chart-3", "admin-chart-green", color, &mut variables);
        }
        if let Some(color) = colors.warning {
            badge("yellow", "chart-4", "admin-chart-yellow", color, &mut variables);
        }
        if let Some(color) = colors.info {
            badge("blue", "chart-2", "admin-chart-blue", color, &mut variables);
        }
        if let Some(family) = &self.font {
            let stack = format!("\"{family}\", ui-sans-serif, system-ui, sans-serif");
            variables.push(("font-sans".into(), stack));
        }
        if let Some(radius) = self.radius {
            variables.push(("radius".into(), format!("{}rem", trim(f64::from(radius.rem()), 3))));
        }
        if self.density == Density::Compact {
            variables.push(("spacing".into(), "0.2125rem".into()));
        }
        if variables.is_empty() {
            return String::new();
        }
        let body: String = variables
            .iter()
            .map(|(name, value)| format!("--{name}:{value};"))
            .collect();
        format!(":root{{{body}}}")
    }
}

fn primary(color: Color, variables: &mut Vec<(String, String)>) {
    let scale = color.scale();
    let (light, light_foreground) = readable(scale[LIGHT_STEP]);
    let (dark, dark_foreground) = readable(scale[DARK_STEP]);
    let soft_light = scale[1];
    let soft_dark = Oklch {
        l: 0.29,
        c: scale[9].c * 0.7,
        h: scale[9].h,
    };
    for name in ["primary", "brand"] {
        variables.push((name.into(), pair(light, dark)));
        variables.push((format!("{name}-foreground"), pair(light_foreground, dark_foreground)));
    }
    variables.push(("brand-soft".into(), pair(soft_light, soft_dark)));
    push_scale("primary", &scale, variables);
}

fn danger(color: Color, variables: &mut Vec<(String, String)>) {
    let scale = color.scale();
    let (light, light_foreground) = readable(scale[LIGHT_STEP]);
    let (dark, dark_foreground) = readable(scale[DARK_STEP]);
    variables.push(("destructive".into(), pair(light, dark)));
    variables.push(("destructive-foreground".into(), pair(light_foreground, dark_foreground)));
    variables.push(("admin-chart-red".into(), pair(scale[LIGHT_STEP], scale[DARK_STEP])));
    push_badge("red", &scale, variables);
    push_scale("danger", &scale, variables);
}

fn badge(name: &str, chart: &str, admin_chart: &str, color: Color, variables: &mut Vec<(String, String)>) {
    let scale = color.scale();
    push_badge(name, &scale, variables);
    variables.push((chart.into(), pair(scale[LIGHT_STEP], scale[DARK_STEP])));
    variables.push((admin_chart.into(), format!("var(--{chart})")));
    let label = match name {
        "green" => "success",
        "yellow" => "warning",
        _ => "info",
    };
    push_scale(label, &scale, variables);
}

fn push_badge(name: &str, scale: &[Oklch; 11], variables: &mut Vec<(String, String)>) {
    let dark_background = Oklch {
        l: 0.3,
        c: scale[9].c * 0.8,
        h: scale[9].h,
    };
    variables.push((format!("admin-badge-{name}-bg"), pair(scale[1], dark_background)));
    variables.push((format!("admin-badge-{name}-fg"), pair(scale[7], scale[2])));
}

fn push_scale(name: &str, scale: &[Oklch; 11], variables: &mut Vec<(String, String)>) {
    for (step, shade) in STEPS.iter().zip(scale) {
        variables.push((format!("{name}-{step}"), css(*shade)));
    }
}

fn pair(light: Oklch, dark: Oklch) -> String {
    format!("light-dark({}, {})", css(light), css(dark))
}

fn css(color: Oklch) -> String {
    format!("oklch({} {} {})", trim(color.l, 3), trim(color.c, 3), trim(color.h, 1))
}

fn trim(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

fn readable(background: Oklch) -> (Oklch, Oklch) {
    let mut background = background;
    for _ in 0..40 {
        let foreground = foreground_for(background);
        if contrast(background, foreground) >= MIN_CONTRAST {
            return (background, foreground);
        }
        let toward_dark = contrast(background, DARK_TEXT) >= contrast(background, LIGHT_TEXT);
        background.l = (background.l + if toward_dark { 0.01 } else { -0.01 }).clamp(0.0, 1.0);
        background = in_gamut(background);
    }
    (background, foreground_for(background))
}

const LIGHT_TEXT: Oklch = Oklch {
    l: 0.99,
    c: 0.0,
    h: 0.0,
};
const DARK_TEXT: Oklch = Oklch {
    l: 0.18,
    c: 0.0,
    h: 0.0,
};

fn foreground_for(background: Oklch) -> Oklch {
    let tint = |text: Oklch| Oklch {
        c: if text.l > 0.5 { 0.005 } else { 0.03 },
        h: background.h,
        ..text
    };
    let (light, dark) = (tint(LIGHT_TEXT), tint(DARK_TEXT));
    if contrast(background, light) >= contrast(background, dark) {
        light
    } else {
        dark
    }
}

fn to_linear(color: Oklch) -> [f64; 3] {
    let a = color.c * color.h.to_radians().cos();
    let b = color.c * color.h.to_radians().sin();
    let l = (color.l + 0.396_337_777_4 * a + 0.215_803_757_3 * b).powi(3);
    let m = (color.l - 0.105_561_345_8 * a - 0.063_854_172_8 * b).powi(3);
    let s = (color.l - 0.089_484_177_5 * a - 1.291_485_548 * b).powi(3);
    [
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701 * s,
    ]
}

fn in_srgb(color: Oklch) -> bool {
    to_linear(color)
        .iter()
        .all(|channel| (-0.0005..=1.0005).contains(channel))
}

fn in_gamut(mut color: Oklch) -> Oklch {
    while !in_srgb(color) && color.c > 0.0 {
        color.c = (color.c - 0.002).max(0.0);
    }
    color
}

fn from_srgb(rgb: [u8; 3]) -> Oklch {
    let linear = rgb.map(|channel| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    let [r, g, b] = linear;
    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();
    let lightness = 0.210_454_255_3 * l + 0.793_617_785 * m - 0.004_072_046_8 * s;
    let a = 1.977_998_495_1 * l - 2.428_592_205 * m + 0.450_593_709_9 * s;
    let b = 0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766 * s;
    let chroma = a.hypot(b);
    let hue = if chroma < 1e-4 {
        0.0
    } else {
        b.atan2(a).to_degrees().rem_euclid(360.0)
    };
    Oklch {
        l: lightness,
        c: chroma,
        h: hue,
    }
}

fn luminance(color: Oklch) -> f64 {
    let [r, g, b] = to_linear(color).map(|channel| channel.clamp(0.0, 1.0));
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: Oklch, b: Oklch) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMED: [Color; 19] = [
        Color::Slate,
        Color::Gray,
        Color::Red,
        Color::Orange,
        Color::Amber,
        Color::Yellow,
        Color::Lime,
        Color::Green,
        Color::Emerald,
        Color::Teal,
        Color::Cyan,
        Color::Sky,
        Color::Blue,
        Color::Indigo,
        Color::Violet,
        Color::Purple,
        Color::Fuchsia,
        Color::Pink,
        Color::Rose,
    ];

    #[test]
    fn scales_run_from_light_to_dark_inside_srgb() {
        for color in NAMED {
            let scale = color.scale();
            for pair in scale.windows(2) {
                assert!(pair[0].l > pair[1].l, "{color:?} is not getting darker");
            }
            assert!(scale.iter().all(|shade| in_srgb(*shade)), "{color:?} leaves sRGB");
        }
    }

    #[test]
    fn button_text_is_readable_in_light_and_dark() {
        for color in NAMED {
            let scale = color.scale();
            for step in [LIGHT_STEP, DARK_STEP] {
                let (background, foreground) = readable(scale[step]);
                assert!(
                    contrast(background, foreground) >= MIN_CONTRAST,
                    "{color:?} step {step}: {:.2}",
                    contrast(background, foreground)
                );
            }
        }
    }

    #[test]
    fn custom_colours_keep_their_hue_and_stay_readable() {
        for hex in ["#4f46e5", "#facc15", "#10b981", "#ffffff", "#000000", "#888"] {
            let color = Color::hex(hex);
            let scale = color.scale();
            let (background, foreground) = readable(scale[LIGHT_STEP]);
            assert!(contrast(background, foreground) >= MIN_CONTRAST, "{hex}");
        }
        let Color::Custom { hue, .. } = Color::hex("#4f46e5") else {
            unreachable!()
        };
        assert!((hue - 277.0).abs() < 3.0, "{hue}");
    }

    #[test]
    fn a_custom_colour_lands_on_the_light_button_step() {
        let color = Color::hex("#4f46e5");
        let anchor = color.anchor();
        let step = color.scale()[LIGHT_STEP];
        assert!((step.l - anchor.l).abs() < 0.001);
    }

    #[test]
    fn hex_round_trips_through_oklch() {
        let white = from_srgb([255, 255, 255]);
        assert!((white.l - 1.0).abs() < 0.001 && white.c < 0.001);
        let black = from_srgb([0, 0, 0]);
        assert!(black.l < 0.001);
        assert!(contrast(white, black) > 20.9);
    }

    #[test]
    fn css_carries_the_overrides_and_nothing_else() {
        assert_eq!(Theme::default().css(), "");
        let theme = Theme {
            colors: Colors::default().primary(Color::Indigo).danger(Color::Rose),
            font: Some("Inter".into()),
            radius: Some(Radius::Large),
            density: Density::Compact,
            ..Theme::default()
        };
        let css = theme.css();
        assert!(css.starts_with(":root{"));
        for variable in [
            "--primary:light-dark(oklch(",
            "--primary-foreground:",
            "--brand-soft:",
            "--primary-500:",
            "--destructive:",
            "--admin-badge-red-bg:",
            "--font-sans:\"Inter\"",
            "--radius:0.75rem",
            "--spacing:0.2125rem",
        ] {
            assert!(css.contains(variable), "{variable} missing from {css}");
        }
        assert!(!css.contains("--admin-badge-green-bg"));
    }

    #[test]
    fn fonts_load_from_bunny_unless_told_otherwise() {
        let theme = Theme {
            font: Some("Open Sans".into()),
            ..Theme::default()
        };
        assert_eq!(
            theme.font_stylesheet().as_deref(),
            Some("https://fonts.bunny.net/css?family=open-sans:400,500,600,700")
        );
        let theme = Theme {
            font_url: Some("/fonts.css".into()),
            ..theme
        };
        assert_eq!(theme.font_stylesheet().as_deref(), Some("/fonts.css"));
    }

    #[test]
    fn try_hex_reports_bad_input_and_matches_hex() {
        assert_eq!(Color::try_hex("#4f46e5").unwrap(), Color::hex("#4f46e5"));
        assert_eq!(Color::try_hex("fff").unwrap(), Color::hex("#ffffff"));
        for bad in ["", "#12", "#12345", "#gggggg", "#4f46e5ff", "#ééé"] {
            assert!(Color::try_hex(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_dark_mode_toggle_can_be_hidden_with_a_flag() {
        let shown = Panel::default();
        assert_eq!(shown.theme_prop()["darkModeToggle"], true);
        assert_eq!(
            shown.clone().without_dark_mode_toggle().theme_prop()["darkModeToggle"],
            false
        );
        assert_eq!(shown.dark_mode_toggle(false).theme_prop()["darkModeToggle"], false);
    }
}

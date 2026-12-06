# Theming

Theme settings are builder methods on the panel. They become CSS variables and are shared with the frontend, so no stylesheet needs editing.

```rust
panel
    .name("Playground Admin")
    .colors(|colors| colors.primary(Color::Indigo))
    .radius(Radius::Large)
    .density(Density::Compact)
    .font("Inter")
    .dark_mode(DarkMode::Auto)
    .brand_logo("/images/logo.svg")
    .brand_logo_dark("/images/logo-white.svg")
    .favicon("/favicon.ico")
```

## Colors

`colors(|colors| ..)` takes any of `primary`, `danger`, `success`, `warning` and `info`. Each takes a `Color`; the panel builds a full 50 to 950 scale from it, with light and dark variants, picking foreground colors that keep a 4.5:1 contrast.

| Color | Values |
| --- | --- |
| Named | `Slate`, `Gray`, `Red`, `Orange`, `Amber`, `Yellow`, `Lime`, `Green`, `Emerald`, `Teal`, `Cyan`, `Sky`, `Blue`, `Indigo`, `Violet`, `Purple`, `Fuchsia`, `Pink`, `Rose` |
| `Color::hex("#4f46e5")` | For literals in code: three or six digits; panics on anything else. The color is used as the base shade of the scale. |
| `Color::try_hex(text)` | The same, returning an error instead of panicking; use it for values from a database or settings page. |
| `Color::oklch(l, c, h)` | Exact base color. |

| Role | Affects |
| --- | --- |
| `primary` | Buttons, links, focus rings, the sidebar's active item (`--primary`, `--brand`, `--primary-50` to `--primary-950`) |
| `danger` | Destructive buttons and red badges and charts |
| `success`, `warning`, `info` | Green, yellow and blue badges and chart series |

Badge and chart colors are mapped by name: a `BadgeColumn` color of `"green"` takes the `success` color, `"yellow"` the `warning`, `"blue"` the `info` and `"red"` the `danger`.

## Other settings

| Method | Values |
| --- | --- |
| `radius(Radius)` | `None`, `Small` (0.25rem), `Medium` (0.5rem), `Large` (0.75rem), `ExtraLarge` (1rem), `Rem(f32)` |
| `density(Density)` | `Comfortable` (default) or `Compact` (smaller spacing unit) |
| `font(family)` | Sets the sans font. Unless you also give `font_url`, the family is loaded from Bunny Fonts (weights 400, 500, 600 and 700). |
| `font_url(url)` | A stylesheet URL for the font. Use with `font` for self-hosted or other CDNs. |
| `dark_mode(DarkMode)` | `Auto` (follow the system, default), `Light`, `Dark` |
| `without_dark_mode_toggle()` | Hide the user's toggle, which is shown by default. |
| `brand_logo(url)`, `brand_logo_dark(url)` | The panel's logo, and its variant for dark mode. |
| `favicon(url)` | Added to the page head. |
| `name(text)` | The name shown in the panel's header. |

The same theme is applied to the login and other auth pages.

## Going further

For anything beyond these knobs, change the app's stylesheet: the frontend uses Tailwind 4 and shadcn-style variables (`--background`, `--card`, `--sidebar`, and so on). Your `resources/css/app.css` imports `@laravel-admin/react/styles.css`; add overrides after that import. Plugins can add CSS with `Panel::stylesheet(url)`.

## Gotchas

- Theme variables are written on `:root` of each page; each panel has its own theme.
- An unset method leaves the package default; there is no way to reset one after setting it.
- With the toggle on, the user's choice is kept in the browser's local storage.

# Localization and RTL

The panel ships English, Czech and Arabic. Any other language is a JSON file in your application.

```rust
panel
    .locale("en")
    .locales(["en", "cs", "ar"])
```

With more than one locale a language switcher appears in the shell. The choice is stored in a cookie (`admin_locale`, scoped per panel). `POST {path}/-/locale` with `{ "locale": "cs" }` sets it and redirects back; a locale that is not in the panel's list answers 422.

| Method | Purpose |
| --- | --- |
| `locale(code)` | The default locale, offered even when `locales` does not list it, in either call order. `locale("cs")` alone makes a Czech-only panel. Default `en`. |
| `locales([..])` | The locales a user may pick (the default is added). With none, only the default is offered. |
| `locale_using(\|user, request\| async { Ok(Some(code)) })` | A signed-in user's stored preference. A returned code that is one of the panel's locales wins over the cookie; `None` leaves the cookie in charge. Runs once per request and shares the panel's user lookup. The switcher only sets the cookie, so save the user's choice yourself if it should stick. |
| `lang_path(dir)` | Where to read your language files. Default `lang`, relative to the working directory. |

## Language files

Put one flat or nested JSON file per locale in `lang/`, named by the code (`de.json`, `pt-BR.json`). Nested objects are flattened to dotted keys. Your file is merged over the built-in catalog of the same code, so you only override what you need; a locale the crate does not ship is built entirely from your file, falling back to English for missing keys. Lookup order is the exact code (`pt-BR`), the language (`pt`), the panel's default, then `en`.

```json
{
  "locale.name": "Deutsch",
  "resources.posts.label": "Beitrag",
  "resources.posts.plural_label": "Beitraege",
  "resources.posts.fields.title": "Titel",
  "fields.email": "E-Mail",
  "table.search": "Suchen"
}
```

The playground's `lang/cs.json` and `lang/ar.json` show the resource-level keys; the built-in catalog is `lang/en.json` in the crate, and copy its keys to translate the interface.

### What is translated automatically

| Key | Translates |
| --- | --- |
| `resources.{slug}.label`, `resources.{slug}.plural_label` | A resource's labels, in the navigation, titles and buttons. |
| `resources.{slug}.fields.{name}` | A field or column label on that resource, when the label is the default (the humanized name). |
| `fields.{name}` | The same label on every resource. |
| `pages.{slug}.label` | A page's navigation label. |
| the English text itself | Any other label or text you wrote in English that matches the English catalog (for example `"Save"`), via its key. |
| `locale.name` | The name shown in the switcher; common languages have one built in. |

A label you set explicitly (`TextInput::make("title").label("Headline")`) is only translated when the text or a key matches; to translate an explicit label, add a catalog entry whose key is the label text itself (`"Headline": "Schlagzeile"`).

Fields on the page that hold data (rows, values, records) are never translated; only labels, placeholders, helper texts, headings, descriptions and similar interface text are.

### Plurals and parameters

A message can have parameters in braces and plural forms separated by `|`, each optionally named (`zero`, `one`, `two`, `few`, `many`, `other`) or exact (`=0`):

```json
{ "palette.results": "one:{count} result|other:{count} results" }
```

Plural categories follow the language: Czech and Slovak (`one`, `few`, `other`), Arabic (six forms), Polish, Russian and Ukrainian, Hebrew, French and Portuguese, East Asian languages (one form), and the English rule for everything else.

### In your code

```rust
use laravel_admin::{trans, trans_with, trans_choice, label, locale};

let title = trans("pages.dashboard");
let hello = trans_with("greeting", [("name", user.name.as_str())]);
let rows = trans_choice("palette.results", 3);
let text = label("Save");
let code = locale();
```

`trans` returns the key itself when nothing matches. `label` translates English text through the catalog and returns it unchanged otherwise. These read the locale of the current request, falling back to the panel's default outside one. The interface strings of the frontend are sent once per locale as a cached shared prop (`admin.i18n`); keys beginning with `server.` stay on the server.

## Right to left

`direction(code)` is `rtl` for Arabic, Hebrew, Persian, Urdu, Pashto, Sindhi, Uyghur, Yiddish, Divehi and Sorani, otherwise `ltr`, judged by the language part of the code. The shared props carry `locale`, `dir` and the list of locales (`code`, `label`, `dir`), and the frontend switches the layout to follow the direction. The login pages follow it too. Nothing in your code needs to change; use logical properties (`ms-*`, `ps-*`, `start`, `end`) in custom React components rather than left and right.

## Gotchas

- The locale is chosen per panel by cookie unless `locale_using` returns the user's stored preference.
- Notifications sent by queued import and export jobs have no request, so they use the panel's default locale.
- The default locale is taken at boot; a code in `locales` without a language file shows English text, and its code as the name unless it is a common language.
- Language files are read once at boot.
- Numbers and dates are formatted by the browser's `Intl` for the active locale; the stored values are not changed.

# AI agents

The crate ships [Agent Skills](https://agentskills.io) that teach coding agents (Claude Code, Codex, Cursor and others) how to build with the panel, next to the skills a Laravel for Rust application already has in `.agents/skills/`.

`laravel admin:install` installs them. To install or update them on their own:

```sh
laravel admin:skills
```

The command writes the skills into `.agents/skills/` and adds a line for each to the `## Skills` list of `AGENTS.md` when the file exists. Commit the result.

| Skill | Covers |
| --- | --- |
| `building-admin-panels` | Where the installed documentation is, the panel, resources, navigation, infolists, relation managers, the generators. Start here. |
| `admin-forms` | Fields, layouts, validation, conditions, live fields, relationship selects, uploads. |
| `admin-tables-and-actions` | Columns, filters, search, pagination, actions, export, import, soft deletes. |
| `admin-pages-and-widgets` | Custom pages, form pages, widgets, React components in the shell. |
| `admin-auth-and-tenancy` | Login modes, the `can_*` hooks and policies, tenants and ownership. |
| `testing-admin-panels` | Feature tests of pages, actions, live forms, widgets and tenant isolation. |

## Version-matched documentation

These pages are packaged with the crate, so an agent reads the documentation of the version in your `Cargo.lock` instead of guessing from other admin panels. The `building-admin-panels` skill carries a script that prints where they are:

```sh
.agents/skills/building-admin-panels/scripts/docs-path.sh
```

It needs `cargo` and `python3`.

## Updating

Run `laravel admin:skills` again after updating the crate. It rewrites the files that differ from the ones the installed version ships, leaves the rest alone, and says which changed; a second run prints "The admin skills are up to date."

| Flag | Effect |
| --- | --- |
| `--dry-run` | List what would be created or updated without writing. |
| `--path <dir>` | Install somewhere other than `.agents/skills`, such as `.claude/skills`. |
| `--root <dir>` | The application's root, default `.`. |

## Gotchas

- An update overwrites the six skills' own files, including your edits to them. Keep your application's conventions in `AGENTS.md` or in skills of your own; review an update with `git diff`.
- Skills of other names are never touched, and a line already in `AGENTS.md` is not rewritten.
- With `--path`, a new `## Skills` section in `AGENTS.md` names that directory; an existing section keeps its own wording.

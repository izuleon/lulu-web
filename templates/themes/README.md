# Theme template overrides

Optional. If `templates/themes/<theme-id>/sections/<type>.html.tera` exists,
it is used instead of `templates/sections/<type>.html.tera` while that theme
is active. Use this for layout changes; colours and fonts belong in
`static/themes/<theme-id>/tokens.css`.

Copy the default partial as a starting point and keep the same context
variables (`sec`, `sec_idx`, `images`, `works_json`, `theme`).
See `context/themes.md`.

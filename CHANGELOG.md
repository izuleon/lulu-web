# Changelog

What changed **for the site owner**, newest first. Add an entry on every
deploy and tag the release (`git tag vX.Y.Z`) so `just rollback` and
backups can name a version.

## Unreleased — v0.2.0 (rebuild)

### For visitors
* Pages are rendered on the server: faster first paint, works without
  JavaScript, and search engines / link previews see the real content
  (Open Graph tags, `sitemap.xml`, `robots.txt`).
* Every portfolio item has its own shareable page, `/work/<name>`; the
  pop-up updates the address bar so it can be copied and shared.
* Images are served as resized WebP: the home page went from **6.5 MB to
  0.35 MB**.
* Pop-ups show every image of a project (carousel when there are two or
  more).
* Accessibility: skip link, keyboard-friendly modal and carousel, better
  text contrast, alt text everywhere.
* Fixed garbled characters ("â€”", "Â©") in the footer and one project
  description.

### For the admin
* Sign-in now asks for a username (default `admin`); passwords are stored
  hashed (argon2), must be at least 8 characters, and sessions last 7 days
  (extended while you use the admin).
* Too many wrong passwords from one place → a 15-minute pause.
* **History** tab: every save is kept with an optional note; preview any
  old version and restore it (restores can be undone too).
* **Theme** tab: switch between "Dark Studio" and "Light Gallery", preview
  a theme before activating, and a styleguide page that shows every
  component.
* Clear error messages that point at the exact field that needs fixing;
  unsaved edits are kept if the connection drops.
* Work categories can be renamed/added in the editor.
* SVG uploads are blocked (security); large uploads are checked before
  processing.

### Behind the scenes
* PostgreSQL instead of SQLite, with automatic migrations.
* Scripted deploy that builds on the server and keeps the site up during
  the build, plus one-command rollback and backups.
* Error-only log files with a reference code shown to the user.

## v0.1.0
* Single-page site with SQLite CMS (initial version).

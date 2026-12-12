# Renderer plan

Working notes for building the `renderer` service (the last item in phase 1).
Temporary: once the renderer is done, the lasting decisions go into
`nerve-centre-roadmap.html` and this file is deleted.

Design page with the layout preview, tint swatches and dithering comparison:
<https://claude.ai/artifact/S9tXANh9Sew3AyomJhBBAz>

## What it does

Subscribes to the dashboard's topics, keeps the latest state in memory, draws
the dashboard and serves it over HTTP for the display (and any browser).
Redraws when the data changes or a source goes stale or recovers.

## Pipeline

```
MQTT messages ─► State ─► View ─► SVG text ─► pixels ─► six-ink PNG ─► HTTP
               (part 1)  (part 2)  (part 3)   (part 4)   (part 6)    (parts 4–5)
```

**Functional core, imperative shell.** Only the ends touch the outside world
(MQTT in, HTTP out). Every stage in between is a pure function: same input,
same output, no I/O. `view(&state, now)` takes the time as a parameter, so
tests can set any moment and check staleness, night hours and the week strip.

## Parts

Each part is split into a/b where it's large, compile-checked, tested, clippy-
and rustfmt-clean in a scratch copy before it's handed over. New concepts are
flagged and explained.

### Part 1: crate, config and state
- **1a, nerve-core:** `Connection::subscribe(config, service, filters:
  Vec<String>)`. The event loop sends every filter in one SUBSCRIBE
  (`try_subscribe_many`) on each connect. data-service and the `listen`
  example pass `vec![topics.all()]`.
- **1b, `State`:**
  - `Option<Received<T>>` for each data topic. `Received` holds the decoded
    data plus the envelope `ts`, which is when the data last *changed*
    because pollers publish only on change.
  - `services: HashMap<String, ServiceStatus>`, keyed by service name. It's
    a plain `ServiceStatus` with no `ts`, because a heartbeat's `ts` only
    means "last heard". Staleness uses `last_success`.
  - `State::new(&Topics)` builds the topic names once. `State::filters`
    lists the four filters: `tfl/status`, `tfl/planned`,
    `weather/forecast` and `service/+`.
  - `apply(topic, payload) -> Result<Outcome, serde_json::Error>`, where
    `Outcome` is `Updated`, `Older` or `Ignored`. Topic names come from
    `Topics` and are matched with an `if`/`else` chain, never hard-coded.
    Data older than what's held is dropped, so replays and redeliveries
    can't move the state backwards. On an error the state is unchanged.
  - Tests:
    - each topic lands in its own field
    - newer data replaces older
    - older data is dropped
    - malformed messages leave the state unchanged
    - other topics and other roots are ignored
- **1c, config and main loop:**
  - Config is `[mqtt]` only for now. `[renderer]` fields arrive with the
    code that reads them, because rustc warns about fields that are never
    read: `timezone` and poll intervals in part 2, `listen` in part 4. The
    rows come from `tfl/status`, so the renderer doesn't need a list of
    lines.
  - The loop subscribes, calls `apply`, logs errors and always acks.
  - A temporary one-line summary of the state prints after each update.
    Part 4 replaces it.
- New:
  - a generic struct and an `impl<T: Payload>` block
  - inferring `T` from where the result goes
  - writing through `&mut Option<…>`
  - why `match` can't match runtime strings
  - `impl IntoIterator` arguments
  - nested functions and `impl Fn` closure arguments
- Note for part 2: poller-tfl only moves `last_success` forward on *status*
  fetches. So the week strip's staleness follows poller-tfl as a whole, and a
  failing planned-works fetch alone doesn't mark it stale.

### Part 2: the view model
`view(&State, &Settings, now) -> Dashboard`: a tree of ready-to-draw values.
These are formatted text (`"07:51"`, `"8°"`, `"Wed 4"`), numbers only where
part 3 needs geometry (rain %), and enums where part 3 chooses a style
(`Level`, `Condition`, `night`). Part 3 makes no decisions.

- **2a, groundwork:**
  - `Level::from_code` moves from poller-tfl into nerve-core.
  - The renderer becomes a library plus a thin `main.rs`, so `pub` items
    aren't dead code and part 3's example can use them.
  - `State` keeps the last known `last_success` when a report has none. A
    Last Will or a fresh restart sends `null`.
  - `[renderer]` config: `timezone`, `tfl_poll_seconds`,
    `weather_poll_seconds`.
- **2b, freshness and the board:**
  - A panel is `Waiting` (no data yet) or `Ready { data, freshness }`.
  - It's **stale** when its poller's `last_success` is missing or older than
    3 × the poll interval. Offline but recently successful is not stale, so
    a redeploy doesn't flash it.
  - Fresh panels show `changed HH:MM` from the data `ts`. Stale panels show
    `No update since HH:MM` from `last_success`.
  - Times not from today get a weekday, e.g. `Mon 21:40`.
  - Board rows are sorted by display name. Each row has the line ID (its
    colour), name, level and text.
  - Text: the distinct descriptions at the line's worst level, joined with
    ` · ` (e.g. Jubilee `Severe Delays · Part Suspended`), **as TfL writes
    them**.
- **2c, weather:**
  - The "now" block as formatted text, with conditions named as on the
    design page.
  - The next 6 hours starting after `now`, each flagged `night` from today's
    sunrise and sunset.
  - Fewer than 6 → "Forecast ends at midnight".
- **2d, week strip:**
  - Today plus 6 days, in London dates: `Today`, `Wed 4`, …
  - A period counts for a day if it overlaps that day's **service day,
    04:30–04:30 London time**. TfL's works end at about 00:29, so calendar
    dates would add a false extra day.
  - Periods that have already ended are dropped.
  - One chip per line per day, at its worst level that day, ordered worst
    first, then by name.
  - More than 2 → the worst chip plus a `+N more` chip.
  - Names come from the status message, because planned data only has IDs.
  - The header uses the planned data `ts` and poller-tfl staleness.
- Tests use a fixed `now`, including a clock-change week and the design
  page's scenarios (quiet, disrupted, stale, evening).
- New:
  - `chrono-tz` conversions and `TimeDelta`
  - date arithmetic
  - enums that make invalid states unrepresentable
  - a library and a binary in one package

### Part 3: the SVG template and pixels
`draw(&Dashboard) -> String` (SVG), then resvg draws it to a full-colour
PNG. Rasterising moved here from part 4: browsers can't use our embedded font
(resvg ignores `@font-face`, and a browser substitutes a font when it isn't
installed), so only resvg's own output is an exact preview.

- Font: the original **Atkinson Hyperlegible**, static Regular and Bold TTFs
  from Google Fonts (`ofl/atkinsonhyperlegible`), committed with `OFL.txt` in
  `crates/renderer/fonts/` and embedded with `include_bytes!`. Not "Next",
  which is variable-only.
- The SVG uses exact ink values (`#ff0000`, …) and tint keys. Part 6 maps them
  to inks, so part 3 previews look like a bright screen version.
- Widths come from `ttf-parser` advance widths, ignoring kerning, which errs
  slightly wide, so trimmed text always fits.
- Modules:
  - `fonts`: measure, `fit` with `…`, `wrap`
  - `svg`: element builder, XML escaping
  - `colours`: inks, tint keys, line colours
  - `icons`: weather icons
  - `draw`: the layout
  - `raster`: resvg with the embedded fonts, reused by part 4
- `cargo run -p renderer --example render` writes
  `target/renders/{quiet,disrupted,stale,evening}.{svg,png}`.
- **3a fonts** → **3b** SVG builder, colours, `raster`, headers and board,
  first PNG → **3c** weather and icons → **3d** week strip and all four
  scenarios.
- New:
  - `include_bytes!`, font units and advance widths
  - `std::fmt::Write`
  - struct update syntax (`..Default::default()`)
  - XML escaping
  - the usvg → resvg → tiny-skia pipeline
  - SVG paths and arcs

### Part 4: HTTP (first live result)
- axum serves `/dashboard.png` and `/dashboard.svg`, using part 3's `raster`.
- Wiring: MQTT message → update state → debounced redraw → latest image
  handed to the HTTP side.
- New: axum routing and shared state; `tokio::sync::watch` (holds only the
  latest value); `spawn_blocking` (drawing is CPU work); debouncing (the four
  retained messages arrive together at startup, so draw once, not four times).
- Outcome: `http://<dev machine>:8080/dashboard.png` shows live data.

### Part 5: staleness and HTTP caching
- **5a, timer and heartbeat:**
  - A tick at the start of every minute looks at the dashboard again. Each
    tick's deadline is worked out afresh from the wall clock (not
    `interval_at`, which would drift from it, e.g. after NTP corrects the
    Pi's clock at boot). The view depends on `now`
    in more ways than staleness: the next weather hours, night shading,
    midnight (`Today`, weekday stamps, finished works). The existing
    `Dashboard` comparison means a tick only draws when something visible
    changed.
  - Each tick publishes `service/renderer` online. `last_success` = the last
    time the served image was confirmed up to date: drawn successfully, or
    the view unchanged. A failed draw doesn't count. Shutdown passes it to
    `disconnect`.
  - Its own heartbeat comes back through `service/+`. Dropped the plan to
    ignore it: it costs one `view()` a minute, and the persistent session
    keeps old subscriptions, so narrowing the filters wouldn't help either.
  - Drawing moves into a `Drawer` struct (`shown`, `images`,
    `last_success`) with one `refresh` method, used by the debounce and the
    tick.
  - Tests: the "time to the next minute" function, on and just before the
    minute; `refresh` draws once, then only confirms.
- **5b, HTTP caching:**
  - `ETag` = SHA-256 of the content (`sha2` crate), first 16 hex characters,
    computed once per drawing and stored in `Rendered`; PNG and SVG each have
    their own. A content hash, not a counter: a counter restarts after a
    redeploy and could match a different picture.
  - `If-None-Match` (a list, `W/` weak forms, `*`) matching → `304 Not
    Modified`, no body, still with `ETag` and `Cache-Control`. The
    battery-powered display then skips both download and refresh.
  - `Cache-Control: max-age` from `[renderer] refresh_seconds = 300`.
    Commute-hour schedule in phase 2.
  - Tests through the router: headers on 200, 304 on a match, 200 on a
    different ETag, list/weak/`*` forms.
- New: `Instant` vs wall-clock time, async methods on `&mut self`, HTTP conditional requests, cryptographic hashes and hex, the
  `HeaderMap` extractor.
- Parked for phase 2: if the renderer itself dies, the display keeps its last
  image; the display client needs its own "server unreachable" warning.

### Part 6: the six-ink PNG (step two)
- Per-pixel pass over resvg's output:
  - exact ink → unchanged
  - tint key colour → Bayer 4 × 4 ordered dither between its inks
  - pattern key → its pattern (closed hatch)
  - anything else (anti-aliased edges) → nearest ink; near-greys go to black or
    white by brightness
- Written as a palette PNG with exactly six entries, pure values, in the inky
  library's order: black, white, yellow, red, blue, green. Uses the `png` crate.
- Unit tests on known pixels (e.g. the Victoria key gives the expected 4 × 4
  pattern).
- Turn off anti-aliasing where possible (`shape-rendering="crispEdges"`, and
  check what resvg supports for text).
- New: Bayer matrix, palette PNGs (`PLTE` chunk, bit depth).

### Part 7: deploy
- systemd unit, deploy config, Mosquitto user `renderer`, `justfile`
  (`services` and `deploy-all`).
- Check the dashboard from a phone on the home network: phase 1's outcome.

## Choices made

- **axum** for HTTP: built on tokio, the most widely used Rust web framework.
  `tiny_http` isn't async.
- **Hand-written SVG helpers**, not a template engine: the layout is mostly
  arithmetic, and it's a direct port of the mockup code.
- **Persistent MQTT session unchanged**: retained messages give current state;
  messages queued during a restart just update the state before the first draw.
- **Live data in development**: run the pollers on the dev machine too so they
  publish to `dev/`. Fixtures cover parts 2 and 3 without a broker.
- **PNG, not JPEG**: JPEG is lossy and has no palette mode, so the inky library
  would treat it as full colour and dither it again.
- Crate versions at planning time (1 Nov 2026): `resvg` 0.49, `axum` 0.8,
  `png` 0.18, `ttf-parser` 0.25. Rechecked 5 Dec 2026: `resvg` 0.50
  (`default-features = false, features = ["text"]`, so no system fonts),
  `ttf-parser` 0.25. 12 Dec 2026: `axum` 0.8.9, `tower` 0.5, `sha2` 0.11.

## Design reference

### Layout (800 × 480, accent-tint style)
- **Tube board**, x 20–470. Header "Tube" (bold 20) with "changed HH:MM"
  (14, right-aligned), rule at y 42. 12 rows from y 48, 27.5 px each
  (`top = round(48 + i × 27.5)`). Per row: black-outlined TfL colour stripe
  (7 × 20 at x 20), line name bold 18 at x 36, status cell 220 × 22 at x 250.
- **Divider** x 490, y 14–378.
- **Weather**, x 506–784. Header as the board. Now: icon (80) at (551, 96),
  temperature bold 64 at (604, 120); three 16 px lines at y 150, 171, 192
  (condition · feels, high/low · rain %, wind and gusts). Next 6 hours in
  columns of 278/6: hour (bold 14) y 220, icon (32) at y 245, temperature y 283,
  rain bar on baseline y 350 (height = chance × 0.5), chance % at y 368.
  "Forecast ends at midnight" in the empty columns.
- **Week strip**: rule y 386, "THIS WEEK" caps header at y 405, 7 day columns
  of 764/7 from x 20. "Today" in a black label; other days bold 14 at y 427.
  Up to 2 chips per day (19 high, at y 435 and 457), coloured by severity, with
  a 6 px line-colour stripe on the left edge; "–" when a day is empty.

### Status cells
| Level | Treatment |
|---|---|
| good | green square (12, black outline) + "Good service" |
| minor | yellow block, black bold text |
| severe | red block, white bold text |
| closed | hatched block, black outline, text on a white label |
| unknown | dashed outline |
| stale panel | colour removed: dashed outlines, header turned black with "No update since HH:MM" |

### Tints
Ordered dither: threshold `(BAYER[y % 4][x % 4] + 0.5) / 16`, pick the first
ink whose cumulative weight exceeds it.
`BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]`

| Use | Key | Mix |
|---|---|---|
| Bakerloo | `#b36305` | red 45, yellow 20, black 35 |
| Elizabeth | `#6950a1` | blue 55, red 45 |
| Hammersmith & City | `#f4a9be` | red 35, white 65 |
| Jubilee | `#a0a5a9` | black 45, white 55 |
| Metropolitan | `#9b0056` | red 60, blue 40 |
| Victoria | `#0098d4` | blue 55, white 35, green 10 |
| Waterloo & City | `#93ceba` | green 40, blue 15, white 45 |
| Cloud fill | `#c9c9c9` | black 25, white 75 |
| Closed hatch | `#7f7f80` | pattern: black where `(x + y) % 6 < 2`, else white |

Central, Circle, District, Northern and Piccadilly use a solid ink
(red, yellow, green, black, blue).

### Colours
- Inks as written to the PNG: pure values (`#000000`, `#ffffff`, `#ffff00`,
  `#ff0000`, `#0000ff`, `#00ff00`). The real panel is duller.
- Blue only for rain; yellow always outlined in black; green only for good.
- Font: Atkinson Hyperlegible. Minimum 13 px.

## Inky library facts (inky_e673.py)

- `set_image(image, saturation=0.5)` requires exactly 800 × 480.
- Palette-mode image with exactly 6 colours → `Dither.NONE`, nearest match to
  the pure palette. Anything else → Floyd–Steinberg against a palette blended
  between pure and measured panel colours.
- Ink order: black, white, yellow, red, blue, green (remapped to panel codes
  0, 1, 2, 3, 5, 6).
- `show()` waits up to 32 s for the refresh.
- Dependencies: `gpiod`, `gpiodevice`, `spidev`, `numpy`, Pillow. Needs SPI
  and I2C; chip-select error fix: `dtoverlay=spi0-0cs`.

## Later (phase 2, not part of this plan)

- Python display client: wake, conditional GET, `set_image`, `show`, sleep;
  "not updating since …" banner on failure or low battery; reports battery
  voltage.
- Wake schedule by commute hours via `Cache-Control`.
- Battery hardware choice (Pi Zero 2 W with a power board, or Inky Frame 7.3").
- Check the tints and the text on them against the real inks.

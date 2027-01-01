# Luma development

## Layout

```text
Cargo.toml / Cargo.lock       Rust workspace and pinned dependencies
src/                         Rust launcher, platform adapter and GLES2 shaders
assets/                      Editable SVGs, fonts, wallpapers, translations and artwork metadata
vector-geometry/             Shared fill tessellation, vector boundary coverage, glyph rasteriser
tools/vector-assets/         Host-only SVG compiler
tools/                       Asset preparation, SDK/runtime setup, packaging and release feed
tests/                       Desktop rendering and mocked HTTP smoke scripts
tv/autostart.sh              Optional cold-boot launch hook
tv/home.sh / luma-helper         Optional root-only native Home integration
tv/screensaver.sh, tv/screensaver/  Optional root-only takeover of LG's screensaver
dist/                        Generated ARM IPK, checksum and Homebrew feed
.build/                      Generated assets, SDK/runtime caches and rendering diagnostics
```

The launcher is rendered natively, without React, JSX, Vite or a browser runtime. Node/pnpm
remain build/deployment tools for Sharp, the webOS CLI and formatting/linting. The installed app
is the Rust executable `luma`, with app ID `com.ecklf.luma`. The companion pages in
`assets/wallpaper-upload/` and `assets/tile-editor/` are plain HTML/CSS/JavaScript, embedded in the
native executable and served temporarily to the owner's phone or computer; they do not render the
TV interface.

## Toolchain and commands

```sh
nix develop
pnpm install --frozen-lockfile
pnpm assets
pnpm dev
```

The flake supplies Rust 1.93, Cargo/rustfmt/Clippy, Node.js 24, pnpm 10.34.5, SDL2, pkg-config,
woff2, Python/fontTools, CMake and Git. Linux includes Mesa and Xvfb. Supported Nix hosts are
Apple Silicon macOS and ARM64/x86-64 Linux. Without Nix, supply those tools and Rust 1.88+,
including `armv7-unknown-linux-gnueabi` for TV builds. No browser installation is needed.

| Command                   | Purpose                                                                     |
| ------------------------- | --------------------------------------------------------------------------- |
| `pnpm dev [--options]`    | Run the desktop preview                                                     |
| `pnpm assets [--4k]`      | Prepare fonts, vector artwork and raster backgrounds                        |
| `pnpm screenshots`        | Capture the main screen, its scrolled grid, General and Inputs into `docs/` |
| `pnpm assets:vector`      | Recompile bundled SVG icon/logo meshes                                      |
| `pnpm sdk`                | Download/relocate a pinned host webOS SDK                                   |
| `pnpm runtime`            | Prepare checksum-pinned SDL-webOS                                           |
| `pnpm build`              | Release ARM cross-build using `WEBOS_NDK`                                   |
| `pnpm run package`        | Assets, cross-build, IPK verification and Homebrew feed                     |
| `pnpm deploy --device tv` | Build/install/launch through an ares device profile                         |
| `pnpm check`              | Oxlint and workspace Clippy, without executing tests                        |
| `pnpm format:check`       | Rust and tooling/document formatting checks                                 |
| `pnpm test`               | Release-tooling and Rust workspace unit tests                               |
| `pnpm test:icons`         | Mocked runtime icon reads and bundled vector checks                         |
| `pnpm test:smoke`         | Desktop rendering, mocked weather and localization checks                   |
| `pnpm changeset`          | Add a release note and requested version bump to a PR                       |
| `pnpm version:check`      | Check synchronized app release versions                                     |

The TV target is ARMv7 **soft-float calling convention**, `gnueabi`, not `gnueabihf`. Codegen
uses the NDK's Cortex-A9/VFP baseline with NEON disabled for Rust code. Hardware floating point
is enabled without changing the calling convention; the pinned compiler emits unstable-feature
warnings for those target switches. `src/webos-compat.rs` implements `getauxval` for the SDK's
older libc by reading real kernel auxiliary values, used by Rust startup and TLS CPU detection.

The NDK's SDL is a link-time stub with Wayland disabled. `tools/webos-runtime.mjs` instead pins
SDL-webOS `release-2.30.12-webos.5`, standard SDL ABI, with archive/library SHA-256 verification.
It is linked and packaged with runtime name `libSDL2-2.0.so.0`, loaded from `$ORIGIN/lib`.
Desktop pkg-config paths are isolated from the ARM build. `WEBOS_NATIVE_LIBS` can point to
explicitly selected ARM webOS shared libraries; SDL overrides must have a real webOS/Wayland
backend. Avoid copying the whole SDK library directory or the TV's graphics drivers/libc.

## Controls and navigation

### Headless desktop runs

`--headless` (or `LUMA_HEADLESS=1`) runs the desktop build without a visible window: on macOS SDL
runs as a background app (no Dock icon, no activation), the window is created hidden, frames are
drawn and counted but never presented (paced to 60 Hz, as a vsynced swap would be, so
time-based animations finish within the same frame budget), and hide/focus-loss window events
are ignored. Captures
(`--screenshot`) and state dumps are unaffected, since they already render offscreen. The smoke
scripts and `tools/screenshots.mjs` set it on macOS, so a local run never takes the foreground.

### Documentation screenshots

`pnpm screenshots` generates `docs/home.png`, `docs/apps.png`, `docs/settings.png`,
`docs/inputs.png` and `docs/screensaver.png`, linked by the README. It builds the desktop executable without the TV feature,
uses isolated temporary preferences, sample inventory and a fixed date/time, and captures actual
1920×1080 OpenGL framebuffers. Weather is unconfigured, so no real weather APIs are contacted.
It does not execute the test suites. A desktop display is required; on headless Linux use
`xvfb-run -a pnpm screenshots`. These images document the native design, not TV hardware behavior.

### Input

| Input                         | Action                                                        |
| ----------------------------- | ------------------------------------------------------------- |
| Arrows                        | Move focus, revealing remote-focused content                  |
| OK / Enter                    | Activate on release                                           |
| Hold OK for 600 ms            | App options (**Move** first), or input settings on a glyph    |
| Arrows in move mode           | Move the app one slot (Up/Down a whole row)                   |
| OK or Back in move mode       | Keep the new order without launching                          |
| Hold the pointer on an app    | Pick it up: move to drag, release to drop (still: options)    |
| Escape / Back / Backspace     | Parent navigation, overlay dismissal or Recent apps from Home |
| Hold Back / Escape for 600 ms | Open Recent apps while Luma is focused                        |
| Menu / M / right-click        | App or background options side popup                          |
| Pointer / wheel               | Hover, click, hold and scrolling                              |
| F5                            | Refresh inventory                                             |

Backspace deletes while editing. Native Back uses SDL's webOS-specific keycode. Back dismisses
the keyboard first; Weather Location then returns to its parent Location row, HDMI choices to
that HDMI row, and the Background gallery to Background in the sidebar. Back from the sidebar
returns to the main screen with the Settings icon focused. **System** in the sidebar groups
**Refresh apps & inputs** and the vector power-icon **Quit app** action separately from General
preferences.
OK (or a pointer click) on a grid card launches the app, as on tvOS; inputs and Recent apps launch
directly too. Holding OK on any app, or pressing Menu, opens its side popup with **Move** first and
focused, then **Open**, hide/show and **Delete app**. **Move** starts move mode for that app: the
arrows move it one slot at a time (Left/Right through the order, wrapping across rows, Up/Down a
whole row) and the other cards shift to their new slots at once. Nothing animates: the moving
card keeps its focus highlight with a slightly stronger rim (3.5 px), there is no jiggle and no
arrow indicator, and the other cards are dimmed. OK or Back keeps the new order (OK never launches
there). Each step is saved. Nothing on the grid changes while the menu is open: move mode starts
only when **Move** is chosen.

With the Magic Remote pointer, holding the button on a card for the long-press duration picks it
up without changing anything on the grid; moving the pointer past 16 px then drags it (the card follows the pointer, drawn over the others, and the
slot under the pointer is outlined), and releasing drops it into that slot, shifting the others
and ending move mode. Releasing without moving opens the card's options, like a long press. In
move mode from the menu, pressing on the moving card drags it the same way. Only the dragged
card's drawing follows the pointer; every hit region stays at its slot until the drop
(`State::drag_start`/`drag_move`/`drag_end`, a 16 px threshold).
Background cards open the same side popup with **Use background** first and **Delete background**
only for inactive backgrounds. Deletion requires confirmation with **Cancel** focused by default.
Uploaded images are deleted on the wallpaper worker; bundled assets remain in the package, with
their gallery removal persisted in preferences. The active background is protected in both the
UI and deletion worker. Back restores the gallery card by identity even after catalog changes.
LG's Settings and More buttons retain their system menus, with no custom key interception.
Deletion opens a separate confirmation with **Cancel** focused by default. Cancel or Back returns
to the side popup. Once deletion is sent, dismissal does not cancel the platform operation.
The popup has action icons on the far right, without a title, close button or embedded shortcut hints. The
confirmation has no heading and identifies the app in its warning text.
Luma (including former app IDs and the Home identity), Homebrew Channel, test-preview cards and
all apps in the `com.webos.*`, `com.palm.*` and `com.lge.*` namespaces cannot be deleted. This
conservative vendor protection includes Live TV, Web Browser, Settings and potentially removable
LG apps, rather than relying on firmware to reject unsafe removals. The worker calls
`org.webosbrew.hbchannel.service/exec` once to run the packaged native Rust
`luma-helper uninstall-app` command. It sends one `com.webos.appInstallService/remove` subscription with
`{"id":"APP_ID","subscribe":true}` and waits for status 31, not the initial acceptance reply.
The normal endpoint was manually verified removing Content Store DAZN on webOS 26, whereas
Homebrew's `uninstall` endpoint (`dev/remove`) returned `FAILED_REMOVE` for that app. The helper
rechecks protected IDs, bounds output to 64 KiB/64 replies, terminates luna-send after completion
or a 15-second deadline and has a separate 20-second native transport budget. Luma refreshes inventory after
success. After a failed or timed-out request the worker makes up to three bounded, read-only
inventory checks. An app absent from a complete inventory confirms removal even if its completion
reply was lost. Otherwise the error closes the popup and refreshes inventory without deleting
preferences. Uninstall mutations are never automatically retried. Desktop deletion changes only
in-memory sample inventory. Verify app opening, real deletion, denial and focus restoration
manually on a TV, including Home-takeover mode.
The **Clock** subpage contains **Clock format** (12-hour or 24-hour) and **Time format** (`HH:MM`
or `HH:MM:SS`, defaulting to `HH:MM`). Choosing a format returns to its row in Clock, and Back
from Clock restores its General row. With seconds shown, the header clock redraws once per second
instead of once per minute. Existing saved hour and seconds preferences are retained.
Until a format is chosen there (stored as `clock_24`), Dutch uses 24 hours and English 12; an
earlier saved `hour_24: true` still counts as a choice. On the main screen the localized date
follows the clock inside the line, so Dutch keeps its lowercase ("maandag 9 november"), and the
screensaver shows it the same way.
General has an **App names** row that toggles On/Off directly (stored in `show_app_names`, default
On). As on tvOS, On shows the title beneath the focused grid card only, fading in with the focus
lift; Off never shows titles. The former separate Home (`show_home_names`) preference is ignored
now that there is one grid; the legacy `show_names` preference does not override the default.
Captions never reserve layout space or extend a card's hit region.
**Settings → Widgets** groups **Date**, **Greeting**, **Weather**, **Shortcuts**, and **Inputs** as separate subpages.
Weather location and temperature choices return to Weather; Back from a widget returns to its row
in Widgets. Input visibility/naming choices return to Inputs, then its Widgets row.
**Widgets → Inputs → Show widget** (`show_inputs`, default Off) adds the visible inputs as small
glyphs (the device icon, a green dot when connected, dim when not) at the start of the top bar,
left of the Apps and Settings icons. Focus names the input and its status
beneath it, OK switches to it, and a long OK opens its existing settings (show mode and name). Off, inputs stay available on the TV remote and
in the Inputs subpage, which keeps per-input visibility and names.
Existing greeting, weather, shortcut and input preferences are unchanged. Every Settings list
(pages, subpages and the Background gallery alike) fades out over 52 px above the bottom
safe-area line (y 1020) instead of being cut at the screen edge, and remote focus and wheel
scrolling keep the focused row, and the last row when scrolled to the end, above that fade. The
bound lives in one place (`SETTINGS_SAFE_BOTTOM`/`SETTINGS_LIST_FADE`), so new rows need no work.
**Widgets → Greeting → Show widget** is the first row and hides only the greeting text, preserving the saved name,
date and weather. Weather moves up beneath the clock line when the greeting is hidden, and the
grid follows it. It defaults to enabled for existing and new installations.
**Widgets → Date** contains **Show widget** (enabled by default) and **Date format**. Choose the
existing localized weekday/month/day display (default), `DD.MM.YYYY`, `MM/DD/YYYY`, or `YYYY-MM-DD`.
Choosing a format returns to its Date row; Back from Date restores its Widgets row. The date
shares the clock's line, so hiding it moves nothing; the chosen format is preserved.
Lists render behind the fixed sidebar, navigation and background actions without viewport
clipping; they fade out just above their first row, beneath the content title line that shows the
section and subpage path (tvOS-style breadcrumbs). Pointer interaction and remote focus retain their
safe content viewports, which start below that title line.
The **Greeting** subpage contains **Name** and **Clear name**. Selecting Name opens the text keyboard
(the system keyboard on the TV) and the name is appended to the Home greeting ("Good evening, Ana.").
Long greetings scale down to fit their single-line area, centred vertically without moving the
weather summary or the grid. Short greetings retain their original size.
The keyboard starts empty; closing it without a name preserves the saved value. Clear name removes
it. Preferences are saved when the keyboard closes, including automatic system-keyboard dismissal.
Back from Greeting restores its Widgets row; App names returns to General. Input name removal
also uses **Clear name**.
Choice checkmarks identify saved values, while the bright row fill identifies only the current focus.

Luma has one main screen, as the tvOS Home Screen: a top shelf (the clock with the date on the
same line, then the greeting and one row of weather) and under it one six-column grid of every
app. One constant, `SCREEN_MARGIN` (64 px), sets the vertical rhythm: the clock's digits start
that far below the top of the screen and the third card row ends that far above the bottom. Rows
are 76 px apart (tighter than the HIG's 100; the focused caption still fits between them), so
the grid starts at y 396 and up to 18 cards need no scrolling. The shelf takes the space left
above the grid, starting 28 px below the clock line. Hiding the greeting or weather moves the
weather up but leaves the grid at the bottom margin. The third row's focused caption reaches into
that margin (it ends near y 1070), as tvOS captions do. There is no tab bar and no
TV-settings button (the remote's own Settings button remains). The grid holds every
visible app in the user's own order (`app_order`). On the first run it is built once from the
former favourites (first, in their saved order) and then every other app by title, and saved;
newly installed apps and new shortcuts are appended; hidden apps keep their place for when they
are shown again. The former `favorites` key is only read for that migration. Two small
icons sit at the top right on the clock's line, left to right: **Apps** (LG's app store,
`com.webos.app.discovery`, launched from the icon and left out of the grid and Hidden apps) and
**Settings** (full screen). Without the store app only Settings shows.
They are 44 px glass circles with a glyph; focus lifts one onto a white circle and names it
beneath. There is no favourites block or pinning any more: every app is moved the same way.

Up/Down follow the six-column grid indices, including offscreen rows, so the shelf cannot steal
mid-grid navigation; Left/Right stay within a row. Up from the first row: the left-hand columns reach the shelf's weather button (when no location
is set) and the right-hand columns the top-bar icon above them. Right from the weather button
reaches the icons, Left from the first icon returns to it, and Down from an icon enters the
column beneath it. Pointer clicks work on every icon. With more than three rows,
focusing a row below the third scrolls the grid by whole rows so the top visible row sits just
below the clock, collapsing (moving and dimming) the shelf; returning to the first row brings it
back (eased by `src/motion.rs`). Wheel scrolling moves the page directly. Pointer hover/down never moves the
clicked control.

There is no app search (this fork removed it; with few apps the grid holds them all). Hidden apps
leave the grid and are listed by title in **Settings → General → Hidden apps**, whose row shows how
many there are; OK on one shows it on the main screen again, and an empty state explains the list
when nothing is hidden. The keyboard remains for text fields such as the weather location.
Category filters were removed.

TV editing uses the system keyboard through SDL-webOS, except for the weather location. Desktop
editing uses the custom panel. The weather location always uses Luma's tvOS-style linear
keyboard (TV and desktop): one row of keys (letters, digits, Space, Delete, Clear, Done) that
scrolls so the focused key stays near the middle, the typed text above it, and live location
suggestions beneath it. Once typing pauses for 350 ms with at least two characters, the existing
weather worker searches (same generation IDs and stale-reply suppression as the explicit search);
Down reaches the suggestions and OK picks one, saves it and closes the keyboard. Back keeps the
typed text for the explicit search button, as before.

HDMI status refreshes every two seconds while the TV's Home or input settings are visible and
focused. Only inputs are read on the existing platform worker; installed apps, artwork and saved
preferences are not reloaded. At most one input read is queued, errors retain the last valid data
and retry after ten seconds, and an unchanged snapshot does not redraw. Holds, reordering, overlays,
loading and hidden/unfocused pages pause polling and defer pending snapshots, keeping pointer
targets stationary through release. A later complete inventory supersedes deferred input data.
Auto visibility remains cable-based: boolean `hdmiPlugIn` takes priority over `connected`, with
the existing fallback when unavailable or malformed. Optional boolean `hdmiSignalExist` changes
only the detail to **No signal** when a cable is present. A stale positive signal cannot override
an unplugged cable. A powered dongle stays visible in Auto even without signal; On/Off overrides
and older firmware without signal information retain their behavior.

System text events update app/location queries; Done/Back stops editing and restores focus.

### Recent apps

Press Back on Home to open Recent apps, or hold Back (Escape on desktop) for 600 ms from any page.
Short Back navigates on release. Back in an overlay, the system keyboard or
move mode keeps its immediate dismissal behavior; Backspace keeps its editing/navigation role.
Losing window focus cancels an unfinished hold. This is an app-local shortcut while Luma is focused.
SDL-webOS Back (scancode 482) and long-Back Exit (505) are normalized before rust-sdl2 decodes the
event, since the native keymap can leave their keycodes unset and the Rust scancode enum does not
include them. Both Back and Exit access policies are claimed before video initialization. The
native Exit signal opens the switcher without waiting for another timer; repeat/dismissal events
are consumed until release, so the same press cannot dismiss an overlay and then reopen it from Home.

The switcher follows the tvOS app switcher: one horizontal row of large landscape cards on a
dimmed, blurred wallpaper. It appears and disappears at once, complete in its first frame (no
crossfade), while moving between cards keeps a short, non-bouncy carousel movement. The focused
card is centred, lifted with a deep shadow
and titled beneath; its neighbours are smaller and dimmer at the sides, without overlapping. Cards
are painted and hit-tested back-to-front.
Dismissal restores parent input and the parent interface immediately. Card hit targets never
move; pointer interruption pauses carousel movement.
Pointer hover/down preserves the current card positions and interrupts remote carousel movement.
The backdrop is the blurred wallpaper under a 50% dimming layer. Only the focused card has a caption; there are no action buttons,
empty-state subtitle, heading, separate dismiss button, card count, footer instructions or Home
header shortcut. Up immediately lifts the focused card off the top of the screen; after a successful
close, the remaining cards slide into the gap and the next card comes forward. A failed close
returns the card to the stack. Exiting cards have no hit target, and closing the final card finishes
its exit before showing the empty state. Held-Up repeats are ignored to prevent
unintentionally closing more apps as the next card becomes focused. Back dismisses the switcher; Quit app remains an
explicit Settings → System action.

| Input                 | Action                                      |
| --------------------- | ------------------------------------------- |
| Left / Right or wheel | Browse recent cards                         |
| OK on a card          | Launch the app                              |
| Up from a card        | Close that card immediately                 |
| Pointer               | Select a card                               |
| Back                  | Return to the exact previous page and focus |

The platform worker uses the stock-Home operations captured on webOS 26:

| Operation | Luna endpoint                                 | Payload                                                                                            |
| --------- | --------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| History   | `com.webos.service.recent/listRecents`        | `{}`                                                                                               |
| Close one | `com.webos.service.recent/removeRecent`       | `{"appId":"APP_ID"}`                                                                               |
| Launch    | `com.webos.service.applicationmanager/launch` | `{"id":"APP_ID","params":{},"reason":"recent","checkUpdateOnLaunch":true,"autoInstallation":true}` |

Service-name capitalization is significant. These fixed calls go through the native process's
authenticated Homebrew Channel `exec` connection, using bounded root `luna-send` commands and no
application impersonation. Mutations are sent once, checked for `returnValue: true`, then history
is refreshed. They are not automatically retried after an ambiguous timeout. One request is active
per overlay; generation IDs discard late replies after dismissal or reopening. Read/action errors
stay in the overlay with a read-only Retry action and diagnostic details in stderr.

History order is preserved, including input entries, with Luma/Home identities and duplicates
excluded. The native integration still needs manual verification in both normal-tile and
Home-takeover modes, including app/input launching, closing individual apps, short/long Back,
focus restoration and service-denial handling.

Cards share the Home/Apps face renderer: the same exact-ID curated vectors, surfaces, relative logo
proportions, installed icons and generic fallbacks. Recent splash/snapshot artwork is not loaded.
Installed icons keep the existing artwork worker and bounded caches. No TV images or recent history
are bundled or saved into preferences. System and OTNCABI installation roots are supported by the
bounded reader.

Desktop preview uses in-memory sample history and simulated mutations, with no TV calls:

```sh
pnpm dev --script recents,await-recents
```

`hold-back` is also a scripted opening action. Desktop smoke scenarios render normal, close-one,
empty, launch, pointer and Home Back flows; unit tests cover hold timing, cancelled
presses, stale responses, failures, navigation, the instant open and close, and consistent card artwork.

## Custom wallpaper uploads

**Settings → Background → Add a background** opens a native modal with a QR code and a
temporary HTTP URL. On a phone or computer on the same network, choose a JPEG, PNG or WebP,
enter a name, then drag the preview or use the zoom/position sliders to compose a 16:9 crop.
**Add to TV** adds the named image to the gallery without selecting it. Close the TV modal
and choose its thumbnail to use it. The upload page is currently English; the TV modal is localized.

The phone accepts files up to 16 MiB and 32 megapixels, applies image orientation, and exports
only the selected 1920×1080 JPEG crop. The native worker independently verifies the image format,
exact output dimensions, a 12 MiB transport cap and a 32 MiB decoder allocation limit. It strips
source metadata by re-encoding, generates a 480×270 thumbnail, and applies the same base opacity
and readability gradients as bundled wallpapers. Processing and discovery run off the SDL thread;
GPU uploads remain on SDL. Nothing is fetched from external services.

The gallery holds up to 20 uploaded images under `wallpapers/custom-<random-id>/` beside the
selected preferences file. The phone page shows this resolved absolute directory path. Names are
trimmed, control-free and limited to 40 characters; they
never become file paths. Files and metadata are committed in a new directory by atomic rename,
with immutable paths so existing GPU texture caches cannot show an older upload. Root Home
preserves the app storage owner's UID/GID for new directories and files. Preferences retain only
the generated selected ID. Invalid metadata and entries with missing files are skipped; an unavailable selected image
renders the bundled default without destroying the saved selection. These files survive app
updates, and normal/takeover launches using the shared preferences location use the same gallery.
Custom images are not used as LG's launch splash: runtime splash updates are skipped for them,
and takeover boot staging uses a bundled fallback.

The only fixed action is **Upload**, at the right of the title line. Backgrounds always show
with their readability shading (the former Gradient toggle and its unshaded `-plain` wallpapers
are no longer used; new uploads still keep a metadata-stripped `original.jpg` beside the shaded
image). The former Rotation (`wallpaper_cycle`), Night wallpaper (`night_background`), Text size
(`larger_text`) and Reduced motion (`reduced_motion`) settings are gone too; preference files
that still carry them load and drop them. `splash_background` preserves the manual selection
across unrelated saves, package restaging and process restarts; old preferences fall back to
`background`.

The native process binds an ephemeral port on one private/link-local IPv4 interface only while
the upload modal is open and visible, with a fixed ten-minute session lifetime. Closing the modal,
hiding Luma or exiting invalidates the session. On TV, losing focus also closes the modal and
invalidates the session; desktop previews keep it alive when switching to a browser. An unpredictable 128-bit capability
URL, exact Host/Origin checks, a custom upload header, no CORS, and restrictive browser security
headers limit access. The 8-character case-sensitive base-58 token has about 47 bits of entropy;
each session accepts at most 64 local requests and expires after ten minutes. HTTP is **not
encrypted**; use a trusted local network. The URL is not logged.
The branded code follows the small center-logo approach shown in
[Vercel's QR example](https://github.com/vercel/examples/tree/main/container-images/demo/apps/qr):
Luma uses high error correction, light modules on the modal's dark background, and a compact center
mark. QR readers vary in their support for inverted polarity; the URL remains visible as a manual
fallback.
Requests are serialized and bounded by header/body sizes and a deadline, with cancellation checks
while reading and before committing. No user-controlled path is opened by the server. No privileged
helper or permanent system service is installed. Networks with client isolation, IPv6-only access
or an inbound firewall may prevent the phone reaching the server; this needs manual TV verification.

`pnpm test:wallpapers` checks browser crop/name math. Rust wallpaper tests use generated images,
isolated temporary storage and loopback HTTP only. Scripted desktop runs bind the upload server
to loopback rather than the real LAN; `await-upload` waits for the modal's link or error state.
Verify the QR code, phone drag/zoom, upload,
TV selection/restart, normal/takeover access, cancellation and timeout on real hardware; desktop
checks do not establish webOS jail networking permissions or TV/browser behavior.

## Shortcut editing on a phone or computer

**Settings → Widgets → Shortcuts → Configure** opens the same QR modal as the wallpaper
upload, served by its own worker (`src/tile-editor.rs`). Both share `src/companion.rs`: interface
choice, token, QR code, request parsing, Host/Origin checks and security headers are identical,
including the ten-minute lifetime and invalidation on close, focus loss, hiding or exit. A page load
needs about six requests, so a session accepts up to 256 instead of 64. The page is English, like
the upload page.

When the modal opens, the worker takes a copy of the saved tiles and serves `tiles.json` (tiles,
choosable icons with their bundled SVG markup, and the limit). `POST save`, `remove` and `send`
need the session token in `X-Luma-Token` and a JSON body of at most 4 KiB. Saves are validated with
the preference validation rules (`clean_input_name`, `valid_tile_url`, `TILE_ICONS`, `TILE_LIMIT`,
`new_tile_id`).
Creation and editing are available only on this companion page, which uses a flat background.
The TV lists saved shortcuts as selectable description rows matching HDMI settings. Pressing one
opens a popup with **Test shortcut** and **Remove shortcut**; Back returns to the same row.
The System version retains a separate muted, non-interactive surface. Removal clears the
shortcut from preferences, the app order and hidden apps without attempting a platform uninstall.
Each accepted companion change sends the complete list back to the launcher:
new tiles join the end of the app order, removed ones leave the order and hidden apps, and
preferences are saved. Accepted changes are revisioned and queued before replying to the page;
reopening retains the worker's latest list until the launcher acknowledges every pending revision.
Changes are applied even if the modal closed meanwhile, since the page was already told they were
saved. The TV modal blocks other input, so the two editors never interleave.
`send` makes the request from the TV with the same client as a tile press (five-second timeout, no
redirects or proxy) without saving, and reports the result to the page.

`pnpm test:tiles` checks the page helpers. Rust tests cover validation, the routes, header checks
and session rotation over loopback; `await-tile-editor` waits for the modal's link in scripted runs.
Verify scanning, editing and a test request against a real webhook on TV hardware.

## Splash images

`pnpm assets` renders one 1920×1080 PNG per background into `.build/assets/splash/` from the shaded
wallpapers. `tools/package.mjs` ships them under `splash/` plus `splash.png` (the default background),
which `appinfo.json` names as `splashBackground`, with `bgColor` set to the UI base colour so the
frame between the splash and the first draw is not black. On a normal TV launch and after successful
preference saves, the native platform worker passes the loaded background to the native
`luma-helper sync-splash` command through Homebrew Channel's elevated `exec` service. It atomically updates
the installed `splash.png` and the matching enabled Home stage, skipping identical images. Desktop
and isolated `--preferences` / `--test-extra-apps` runs do not update launch splashes. The first launch
after installation or a package update can still show the packaged default until this sync completes;
later launches use the saved selection. Already-root Home processes use the Rust file operation directly, avoiding a Homebrew/child-process round trip. With Home takeover enabled, the native Home helper
copies the selected background's splash into the staged Home app on every apply, reading the saved
preferences from the TV storage candidates in `storage.rs`. Production installations prefer internal
storage; developer installations prefer developer storage, with existing files taking precedence over
the legacy installation-local preferences. Reapplying an active Home mount also refreshes the splash.
`pnpm test:home` checks splash selection, runtime updates and mounted refreshes with a mocked filesystem
and no TV calls. Verify the system-rendered splash on a real TV by changing Background, quitting Luma,
and relaunching its normal tile; desktop checks cannot establish SAM/compositor image caching behavior.

## tvOS design language

Luma follows current Apple tvOS (tvOS 26/27, Liquid Glass) in look and motion, at the logical
1920×1080 layout where tvOS points map 1:1 to pixels. The constants live at the top of
`src/view.rs`; motion lives in `src/motion.rs`.

- **Layout**: an 80 × 60 safe area; six columns of 260 × 156 (5:3) cards with 40 between them and
  76 between rows (pitch 300 × 232; the HIG's 100 was more space than wanted), holding every app
  beneath the top shelf; the store and Settings, and optionally the inputs, are
  small icons in the top bar.
- **Type**: the tvOS text styles with Inter instead of SF Pro. The bundled Inter 4.1 subset keeps
  its `opsz` axis, so text of 32 px and up (Title 2, Title 3, Headline) uses Inter Display and
  smaller text uses Inter (one font file, instantiated by `tools/font-weights.py`). Tracking is
  light (titles about -2%, body text none). The date reads in sentence case. Title 2 (57/68, greeting),
  Title 3 (48/56, overlay and sidebar titles), Headline (38/46, section headings), Callout (31/38),
  Body (29/36, rows and captions), Caption 1 (25/32, values and status) and Caption 2 (23/30, the
  smallest text anywhere).
- **Focus** is static on app and wallpaper cards, everywhere in Settings and in every overlay
  (the context menu, alerts, the keyboard, Recents): it changes in the
  first frame after the key, with no lift, spring, tilt or fade on the item itself. A focused
  app or wallpaper card is drawn 10% larger around its centre (`view::FOCUS_GROW`, settled on
  the TV), about 6% brighter, with a soft, wide shadow (blur 48 px, offset 21 px, opacity 0.41;
  Light appearance halves shadow opacity) so it looks lifted. There is no rim or outline, other
  cards are not dimmed, nothing animates, hit regions never move, and the size does not change
  while a card is pressed. A grown card that would cross the 64 px screen margin (the third
  row's bottom edge) is shifted back inside it, and it leaves 27 px of the 40 px gap to its
  neighbours. Its title appears beneath it; resting cards keep the same small resting shadow.
  The `focus_style` and `focus_grow` keys from the trials on the TV are ignored on load.
  In Settings the
  focused sidebar entry, row, choice, button or key turns opaque white with dark labels and its
  shadow at once, at its own rectangle (`Scene::lift` is 0 there and in overlays), and holding OK
  keeps that look (the release acts in the same frame). A focused list row is drawn above its
  neighbours so its shadow falls over them. Selected items (the sidebar section, the background)
  stay highlighted. Hit regions never move.
- **Overlays** (the context menu, delete and other alerts, the keyboard, Recents) open and close
  at once, complete in their first frame: no fade or scale. Opening or closing one is drawn like a
  page switch (in full, with all its glyphs). While OK is held on an item, the menu a long press
  opens is prepared off screen (`State::with_hold_preview`), so its labels are rasterised on the
  glyph worker before the 600 ms hold fires and the menu is drawn in that very frame. Only the
  passive notice pill keeps its short fade.
- **Motion** elsewhere (Home's top-bar icons and input glyphs): a gained
  focus lifts on a light spring (damping 0.76 at 34 rad/s: about 2.3% overshoot, at rest after
  about 200 ms; rows 2.5%, buttons 6%); pressed items return to their resting size. Small
  controls (the top-bar icons and input glyphs) respond in the frame focus moves: the gaining one
  starts 40% lifted and the losing one drops to 60% before the next motion tick, then a stiffer
  spring (0.85 at 55 rad/s) and a faster release settle both in about 120 ms. The main grid and
  shelf scroll with a critically damped exponential (about 250 ms); Settings lists, which only
  scroll to keep the focused row inside their fade, take about 120 ms (none when the row is
  already visible). Switching a Settings section or opening a subpage has no fade, and neither
  has a page switch (opening Settings, Back to Home): the first frame of the new page is
  complete, with its wallpaper dim, glass and text. That frame is redrawn in full (partial
  redraw's damage history is reset) and waits for any of the new page's glyphs the worker has
  not finished (normally none: idle preparation has rasterised them). Controls always use the logical, unanimated
  positions; the drawn content follows. Wheel and pointer scrolling and list changes snap
  immediately. `State::animating()` keeps presenting only while a value is moving.
- **Liquid Glass**: GLES2 has no backdrop blur, so `pnpm assets` writes a 480 × 270 blurred copy
  of every background, with 30% more saturation, slightly lower contrast and a light glass tint
  baked in (rather than dimming) (`wallpapers/<id>-blur.jpg` and `<id>-plain-blur.jpg`), and the
  upload worker writes `wallpaper-blur.jpg` and `original-blur.jpg` for uploads. Glass panels
  (`Scene::glass`) draw that copy at the same screen coordinates inside their rounded rectangle
  (`Draw::Backdrop`, one textured pass), add a soft highlight band along the top edge and a 1 px
  edge (`Draw::Rim`) that is white (about 36%) at the top and faintly dark at the bottom. The top-bar icons, the
  settings sidebar and rows, context menus, alerts, keyboard, notices and companion dialogs use it; menus, alerts and Recents put the blurred
  copy behind the whole stage. Uploads made before this change have no blurred copy and fall back
  to a dark translucent fill. There is no
  real-time blur or refraction.
- **Corners** are continuous (superellipse) as on tvOS: the rounded-rectangle distance in
  `paint.frag` uses a p = 3 norm in the corner, normalised by the radius so mediump floats cannot
  overflow, over a corner 1.2× the nominal radius so it reads as the same size; capsules and
  circles keep circular ends. App faces, glass, buttons and shadows share the shape. The cost is
  three `pow` calls per pixel of every rounded shape (unmeasured on Mali-class TVs).
- **Notices**: a compact glass pill in Caption 1, centred with its bottom on the safe-area line
  (y 1020). It fades in and rises 10 px (240 ms), dismisses itself
  as before, and a new notice replaces the current one. It may cover part of the bottom card row
  while shown.
- **Wallpaper dim**: the main screen dims its wallpaper by a constant 20% (near-black,
  `HOME_DIM`) behind the shelf and grid, in the dark appearance. It is static: it does not
  animate or react to focus or to any app. It lies directly on the wallpaper, so the renderer
  folds it into the wallpaper's own pass at no extra full-screen cost. Settings and Light keep
  their own treatment.
- **Appearance** (Settings › General: Dark (default), Light or Automatic): Light brightens the
  finished scene in one pass (`light_appearance` in `src/view.rs`): a white scrim over the
  wallpaper, a white layer on each glass panel, near-black text and interface icons instead of
  white, white instead of dark veils, and softer shadows. Focused white surfaces and their labels
  are unchanged, and the screensaver stays dark. Automatic is light between today's sunrise and
  sunset at the weather location, which the forecast now requests (`daily=sunrise,sunset`,
  `forecast_days=1`, cached with the reading), and between 07:00 and 21:00 without a location or
  forecast. The scrim is one more full-screen layer while Light applies.
- **Screensaver** (Settings › General › Screensaver: Off, 1, 5, 10 (default), 15 or 30 minutes):
  after that long without a remote key, pointer movement or text input while Luma is visible and
  in front, the screen turns pure black (#000000, so an OLED's pixels are off) with a minimal
  digital clock: the time in Inter at Title 1 scale (76 px) in light grey (#bebebe) and the date
  beneath it in Callout in a dimmer grey (#7c7c7c), in the clock and date formats from Settings
  (24-hour and a lowercase date in Dutch). Nothing else is drawn. Against burn-in the block jumps
  every 5 s (`SCREENSAVER_STEP`) to a new pseudo-random place that keeps it whole inside the
  80 × 60 safe area. Around each jump it fades out at the old place and in at the new one
  (`SCREENSAVER_FADE`, 350 ms each, smoothstep ease-in-out): only its opacity changes, never
  above the resting grey, and it never slides. Frames are drawn only during those two fades and
  when the minute changes; in between the loop sleeps until the next fade-out is due. It replaces the whole scene, so nothing behind it is reachable; any key or
  pointer movement only ends it. Hidden or unfocused, the timer does not run, and returning to
  Luma restarts it. The former Screensaver clock toggle and the wallpaper slideshow are gone.
  Scripts can start it with the `screensaver` action.
- The focus highlight, glass and the second optical size are unverified on TV hardware.

## Vector rendering

`assets/ui-icons/` holds standalone SVGs exported from the original Lucide/control artwork,
including the supplied PlayStation/Apple TV marks. `assets/logos/` holds original bundled logos.
`tools/vector-assets/` parses SVGs with usvg, resolves stroke outlines and transforms, and uses
the shared lyon tessellator to emit `.lvec` geometry. The format contains positions, edge offsets,
vertex colors and coverage; holes, round strokes and the bundled gradients are preserved.
Gradient colors are adaptively sampled at build time. The TV uploads each mesh lazily once and
draws with a texture-free GLES2 shader. No SVG parser runs on the TV. Installed app PNG/JPEG/WebP artwork, wallpaper photos, tile-background
images and the webOS installation icon remain raster assets. See [assets.md](assets.md) for licenses.

Luma requests 4× MSAA for its window (2× and single-sample as fallbacks if EGL refuses a
configuration). Under MSAA, vector logos and icons draw their exact outline: the shader zeroes
the boundary offsets (`u_fringe`), so fringe triangles collapse and no one-pixel ramp can
overlap a neighbour's and show a seam. Only when the GPU grants no samples do they fall back to
the analytic one-pixel ramp. Text never depends on MSAA (see [Text](#text) below).
`LUMA_MSAA=0` forces a single-sample window to check that fallback. Diagnostics report the
samples requested and obtained, and `last_presented.multisample_samples` the actual window's;
offscreen captures can still be single-sample.

Shape edges use a one-drawable-pixel box filter centred on the edge, and rectangles (and logo
placement) snap to whole drawable pixels. A straight edge is then a single step, and a one-pixel
border is fully opaque. On TVs that scale a 1080p graphics plane up to the panel, half-covered
edge pixels would otherwise become soft two-pixel bands. `LUMA_SNAP=0` keeps logical positions
for comparison.

### Installed app artwork

TV inventory retains each app's `folderPath`, `largeIcon` and `icon`. Visible cards resolve artwork
from that metadata and the installed `appinfo.json`, preferring large icons and falling back to
the regular icon or `icon.png`. Developer, store and system application directories are supported,
including absolute/`file://` paths and relative resource paths. Curated vector brand logos retain
their existing display treatment; other apps use their own installed artwork and an automatically
sampled card colour. Missing, corrupt or unsupported artwork uses the existing generic treatment.

Discovery, bounded file reads, decoding and colour sampling run on a dedicated worker. If the
jailed app cannot read an asset directly, the native process calls Homebrew Channel's elevated
`exec` service with the packaged native `luma-helper read-app-icon` command. It returns bounded
image bytes without writing collected files or changing filesystem permissions. PNG, JPEG and WebP
are supported; runtime SVG parsing is not required. Source files are limited to 512 KiB and
2048×2048 pixels; decoded icons are at most 256×256 with a 16 MiB/256-entry CPU cache. GPU uploads
stay on the SDL thread and share the existing 48 MiB texture cache. Pending/unavailable icons do
not block input, and failures are cached until inventory is refreshed.

Installed artwork is fitted like a curated logo. The worker samples the card colour from the
icon's opaque edges, then trims what differs from it by too little to be logo (transparent
margins and flat padding in that colour) with a small margin, and the renderer scales the trimmed
logo to one optical area on the 260 × 156 card (about 46 % × 51 % of it, capped at 66 % of the
width and 60 % of the height). A small square icon and a wide wordmark therefore carry similar
visual weight, on a card filled with their own edge colour, not a restyled one.

Inventory also refreshes at startup and whenever the window becomes visible. Decoded icons are
keyed by app ID, version and icon paths, so those refreshes keep them and retry only previous
failures; an updated app has a new version and is read again. **Refresh apps** (or desktop F5)
invalidates all artwork, including previous failures; request tokens discard stale replies. Check newly installed/updated apps and both normal tile and Home-takeover
launches on a real TV to verify sandbox access. These paths are covered with mocked filesystem
and worker tests, not live-TV calls in automated checks.

Dumped TV artwork, collected icon/colour maps, and their collection tools have been removed.
Desktop previews use curated vector logos or generic/category artwork for other demo apps.
Asset generation clears retired dumped-artwork outputs from older build caches, and packaging
continues rejecting those legacy files. Adding support for an installed TV app's icon does not
require collecting artwork or changing JSON.

### Curated brand cards and the desktop demo

`src/branding.rs` contains the exact app-ID allowlist for 42 curated brand and utility cards. Titles and
partial ID matches do not select vector overrides. In particular, Amazon Alexa retains its own
installed icon rather than receiving Prime Video branding. NOW / Now TV recognizes `now.tv`
and `nowtv`; WOW, Sky Q and the separate Hong Kong Now TV service are not treated as aliases.
Unknown regional IDs continue using their installed artwork. Verify additional aliases against
that TV's inventory before adding them to the allowlist.

The aliases include developer fixtures and community webOS inventories, including
[FHEM's LGTV app IDs](https://github.com/fhem/LGTV_WebOS/blob/master/lib/FHEM/Devices/LGTV/LGTVWebOS.pm),
[a UK webOS inventory](https://github.com/chrispab/AutoHome/blob/master/items/CT_LGWebOS_TV.items),
and the [UK streaming catalogue](https://github.com/tjeffree/webOS-Streaming-Aggregator/blob/main/frontend/src/services/appCatalog.js).
These sources do not establish that every alias is available on every region/firmware combination.

Every curated logo has an app in `demo_inventory()`, including all 29 expanded streaming/music
brands. Open them with `pnpm dev --script home` and scroll the grid. A unit check
keeps the SVG directory, curated catalogue and demo inventory aligned. `pnpm test:brands` renders
every card through the actual desktop renderer and writes `.build/brands-gallery.png` for visual
review. Like the other smoke scripts, it uses isolated preferences and no TV or real weather API.
The gallery also runs as part of `pnpm test:smoke`. Asset source/licence details are in [assets.md](assets.md).

Live TV (`com.webos.app.livetv`) and Web Browser (`com.webos.app.browser`) also have dedicated
SVG-backed demo cards: a blue/cyan TV display with a live indicator, and a matching globe with a
navigation pointer. Both are original Luma vector artwork. The focused card's caption remains available when
names are visible. `Brand::artwork_size()` sets optical sizing per brand, keeping heavy wordmarks
such as Hulu, Joyn and Plex closer to the visual weight of Apple TV, YouTube, Das Erste and ARTE.

### Text

Text reads the bundled TTF's advances, kerning and line metrics lazily on the SDL thread and lays
runs out in logical units; laid-out runs (glyph indices and pen positions, no geometry) are cached
up to 512 entries. Only Inter ships (no CJK fallback font, since the UI is English and Dutch); a
missing character draws Inter's missing-glyph box. There is no LCD subpixel rendering, font
hinting or complex-script shaping.

Glyphs are rasterised on the CPU by a dedicated worker thread (`luma-glyphs`,
`src/glyph_atlas.rs`), which opens its own copy of each font instance on first use. The rasteriser
(`luma_vector_geometry::raster`) samples each pixel row with 32 sub-scanlines; on each, the true
non-zero winding rule gives the spans inside the outline and each span adds its exact horizontal
share to the pixels it covers, quantised to 256 levels. Inter keeps overlapping contours (an "n"
is a stem plus an overlapping arch); the winding rule fills them as one shape, so there is no
seam where they meet and no double coverage where their edges coincide inside a pixel (an
edge-area accumulator would show up to 0.5 too much there). The error is at most 1/64 for
horizontal edges and smaller for slanted ones. Sizes are quantised to a quarter physical pixel.

Finished bitmaps go into a CPU cache (8 MiB/8192 entries, least recently used first out) and are
packed into one single-channel atlas texture (`GL_LUMINANCE` on GLES 2, `GL_RED` on desktop):
1024² (1 MiB), growing once to 2048² if a single frame needs more. Shelf packing leaves a cleared
one-texel border around every glyph. Nothing is freed individually: when the atlas fills, it is
cleared and the frame is built again, repacking the current glyphs from their CPU copies (uploads
only). The SDL thread only uploads (`glTexSubImage2D`) and draws. Each glyph is one textured quad
whose origin and baseline snap to a whole physical pixel, so its bitmap lands 1:1 on the
drawable; consecutive text with the same clip and fade is one draw call.

Coverage blends in sRGB, which thins light-on-dark edges. `glyph.vert` derives an exponent from
the text colour's luminance: light text has its coverage raised to the power 0.7 (about 1/1.43,
`LIGHT_TEXT_COVERAGE_EXPONENT`), dark text stays linear, and mid tones blend between the two.

A frame that needs a glyph the worker has not finished waits up to 4 ms for it, then draws without
it (or with a packed size of the same glyph scaled, as during an animated size change); when it
arrives the loop redraws in full. The first frame and screenshots wait up to 3 s, so no text pops
in at launch. Idle page preparation requests the other pages' glyphs without waiting. Measured on
a desktop release build (Apple silicon): the first main screen needs 66 glyphs, rasterised in
about 1.8 ms on the worker, with 0.06–0.5 ms on the SDL thread for uploads and waiting; the first
General page needs 76 glyphs in about 2.1 ms, with up to 2 ms on the SDL thread. Each start writes
its own figures to `first_frame_text` in `luma-diagnostics.json`; TV figures are unmeasured.

`raster::reference_coverage` point-samples an outline 16 × 16 per pixel; tests compare the
rasteriser with it on synthetic overlaps, curves and partial pixels, and on Inter's "n", "m", "e",
"G", "o", "a", "s", "g", "H" and "8" at 29, 57 and 152 px (when `pnpm assets` has generated the
fonts): fully covered pixels must be opaque (no seam), uncovered ones empty (no spike), and edges
within the samplings' error.

webOS discards stderr, so Luma also writes its startup facts to `luma-diagnostics.json` next to
the preferences file, replacing it at every start and drawable change: the text path, the MSAA
sample counts requested and obtained (and any refused), how vector edges are drawn, the first
frame's glyph atlas fill (glyphs, worker milliseconds, SDL-thread milliseconds, uploads), the
drawable size and density, the GL vendor, renderer and version strings, the SDL video driver and
the partial-redraw mode. Read it over SSH to see what the TV actually granted.

The same file carries `frame_stats`, rolling figures for the time Luma is visible and in front
(on webOS: focused; time behind other apps is not counted). Luma draws only when something
changed, so the gaps between frames say nothing about smoothness (the first version measured
them: 45.7 ms mean over 16 frames in 110 s on the TV, which was only how sparse the frames
were). It records instead:

- `input_to_frame`: from handling a key or pointer event to the presented frame that shows its
  effect (count, mean, 95th percentile, maximum); an event that changed nothing on screen is not
  timed;
- `frame_time`: each presented frame from the start of its scene build to the end of its swap
  (count, mean, 95th percentile, maximum), with `frames_over_16_7ms` and `frames_over_33ms`;
- frames presented, partial and full redraws and the partial share, and the seconds in front.

Each event or frame adds a few numbers and one bucket of a fixed 0.25 ms histogram on the SDL
thread (no allocation or sorting); samples above 250 ms share the last bucket, so a 95th
percentile shows at most 250 ms while the maximum stays exact. A `luma-diagnostics` thread merges
the figures with the startup facts and replaces the file, at most once a minute and once more
when Luma exits. The idle reference before frame statistics was 10.9 MB RSS and about 0.1 % of
one core.

Raster artwork has a 48 MiB cache budget. Diagnostics include atlas and bitmap bytes, glyph
uploads and pending glyphs, text quads, draw calls and missing/failed artwork/glyphs. Idle screens
draw on demand; VSync paces animation.

## Resolution and profiling

### Rendering requests and captures

The shipping default requests 1920×1080 and retains a 1920×1080 logical layout. Drawable-aware
vector coverage follows the actual SDL framebuffer. `--resolution 4k` is an **experimental**
native surface request, not a guaranteed panel-output mode. The TV compositor can constrain or
rescale it. A 4K screenshot or drawable alone does not prove 1:1 panel presentation.

```sh
pnpm dev --resolution 4k --profile-frames 180 --diagnostics .build/profile.json
pnpm dev --script 'home,down' --frames 90 --capture-scale 2 --screenshot .build/home-4k.png
```

`--resolution` also accepts `1080p` or `WIDTHxHEIGHT`. Explicit TV requests use a borderless
window, avoiding SDL desktop-fullscreen overriding the dimensions. `--capture-scale 2` uses a
separate 3840×2160 offscreen target and leaves the actual window unchanged. Font/vector geometry
uses that target's physical coverage rather than enlarging a 1080p image. Optional `@2x` wallpaper
images need both `pnpm assets --4k` and `node tools/package.mjs --4k`; default packages exclude
them even if they remain in an old cache. Source photographic detail still limits sharpness.

### 4K TV investigation

Manual testing on 2026-10-23 used an **LG OLED55C57LA (C5), webOS 26, chip `O22A3`, driver
`lg1kdrm`**. A contributor reported similar corruption on a C3 in
[#25](https://github.com/ecklf/lg-luma/issues/25). Usable native 4K UI presentation has not been
established on these tested TVs.

The C5's default EGLFS JSON reported `1920x1080`, and the active DRM state independently confirmed
a 1080p compositor framebuffer and output mode. The connector advertised `3840x2160`, and
`/proc/lg/fbdev/drm-helper/check_mode` reported `3840x2160: ok` (`7680x4320: err`). FB0 reported
`cfg.max_xres = 1920`, `cfg.max_yres = 1080` and virtual size `1920,2160`, consistent with two
stacked 1080p buffers rather than a 4K framebuffer.

The startup script uses Weston-style arguments and a `weston.ini` with `backend=drm-backend.so`
and `override-output-from-env=true`. Its product environment also generates the EGLFS JSON.
Inspect the actual startup path and DRM state; the JSON alone does not establish which output
configuration is active.

A temporary compositor-level test bind-mounted patched copies of `surface-manager.sh` and
`eglfs_starfish.env`, requesting matching 3840×2160 compositor and primary output geometry, then
restarted `surface-manager-daemon.service`. Systemd scheduled restoration after 90 seconds.

| Observation                  | Default            | Forced 4K test                  |
| ---------------------------- | ------------------ | ------------------------------- |
| Compositor framebuffer       | 1920×1080          | 3840×2160                       |
| Format                       | ABGR8888 with AFBC | ABGR8888 with AFBC              |
| Pitch                        | 7680 bytes         | 15360 bytes                     |
| Plane source and destination | 1920×1080          | 3840×2160                       |
| Active DRM mode              | 1920×1080 at 60 Hz | 3840×2160 at 60 Hz              |
| Visible picture              | Normal             | Flickering lines and corruption |

Restoring the original configuration returned the picture to normal. This was a system compositor
experiment, not a supported Luma setting or installation procedure.

**Mode acceptance, a 4K drawable or screenshot, and even matching 4K framebuffer/plane/CRTC
dimensions do not prove correct panel presentation.** Check the visible output and use a
pixel-resolution test pattern before claiming 1:1 presentation. The corruption's exact cause is
unresolved: FB0's configured maximum and compatibility metadata alone do not establish a physical
hardware limit or explain the failure. These results do not prove that 4K graphics are impossible
on every LG TV; they establish that the tested override does not produce a usable picture on this C5.
An app-side resolution request alone does not resolve that display-path failure.

For read-only inspection in the TV's root SSH shell (paths depend on firmware):

```sh
cat /sys/kernel/debug/dri/0/state
cat /proc/lg/fbdev/status
cat /proc/lg/fbdev/drm-helper/status
cat /proc/lg/fbdev/drm-helper/check_mode
```

**4K video playback is a separate capability.** LG's
[app resolution specifications](https://webostv.developer.lge.com/develop/specifications/app-resolution)
distinguish 1080p graphics from 4K video on UHD TVs. Native media players can route decoded video
through a separate video plane while drawing their UI at 1080p. For example,
[PlxNative documents its default 1080p UI drawable](https://github.com/GLinnik21/plx-native/blob/13bed25004df4c89f8bcba9558b571b8ed962bd0/rust-modules/base/src/surface.rs#L10-L25)
alongside 4K video support. That media path does not demonstrate a usable 4K OpenGL graphics path
for Luma; bypassing the browser does not by itself reconfigure LG's graphics output pipeline.

### Frame profiling

`--profile-frames N` forces redraws and measures swap-to-swap intervals after ten warmup
presentations. Hidden windows pause profiling. Capture stalls are excluded. CPU submission is
not a GPU timestamp, and `--frames` counts event-loop iterations, not presentation rate.
Inspect `window`, `drawable`, `drawable_is_4k`, `last_presented`, `capture` and `profile` in JSON.
Do not infer 60 fps from a successful VSync request; measure actual TV pacing and transitions.
`LUMA_PROFILE_SKIP=wallpaper,image,app,shape,gradient,shadow,text` (or `all`) leaves those draws
out, to find which part of a scene costs GPU time. On an LG webOS 5 TV (Mali-TDVX) the cost
tracks covered area: a full-screen layer takes about 7 ms at 1080p, and MSAA costs nothing
measurable.

### Partial redraw

Each frame redraws only what changed since the frame its back buffer holds. `src/damage.rs`
compares consecutive scenes command by command, realigning after inserted or removed commands
such as a focus shadow; the union of changes since the buffer's frame (EGL buffer age) is the only
area cleared and drawn, with a scissor intersected with each clip, and commands entirely outside
it are not laid out. `EGL_KHR_partial_update` also tells the driver which tiles to keep (webOS
Mali); `EGL_EXT_buffer_age` alone still allows the smaller redraw. The EGL entry points come from
the libEGL SDL loaded, and only with a current EGL context, so GLX/CGL/WGL contexts always draw in
full. Unknown buffer ages, changed clip or fade state, a new drawable and screenshot captures draw
the whole frame, as does `LUMA_PARTIAL=0`. The startup log names the mode
(`Luma partial redraw: …`).

`LUMA_DAMAGE_VERIFY=1` compares every frame with the same scene drawn in full offscreen at the
window's sample count and reports differing pixels in the diagnostics (`damage_verify`, with the
full frames as baseline). `--profile-frames` diagnostics include `redrawn_fraction_mean` and a
per-frame `timeline` of interval, compose, render and swap time and redrawn share.

Full-screen translucent fills drawn straight over the wallpaper (the Recents backdrop and
gradient) each map a pixel p to p * (1 - a) + c * a, so together they are p * m + k. The renderer
draws the wallpaper once with m and k per vertex (16 strips keep gradients' colour-alpha products
exact) instead of one full-screen pass per fill.

### Idle preparation

The first visit to a page pays for laying out its text, rasterising new glyphs, loading logo
meshes and uploading icons. After each inventory, once the screen has been still for 1.5 s, Luma builds
the other pages' scenes without drawing them (`Renderer::prepare`), Home and then every Settings
section, one per idle wake, so their glyphs are rasterised before focus reaches them; the TV log
reports each (`Luma prewarm: …`). The script action `prewarm` triggers it at once, and the
profiling timeline records first-use work per frame (`glyph_ms`, `vector_ms`, `image_ms`).

## TV startup diagnostics

SAM passes launch metadata as a JSON object in `argv[1]`. The CLI skips that object while leaving
the original process arguments available to SDL/libhelpers. To expose the actual developer-mode
sandbox's stdout/stderr, close Luma and run in the TV's root SSH shell:

```sh
APP=/media/developer/apps/usr/palm/applications/com.ecklf.luma
XDG_RUNTIME_DIR=/tmp/xdg RUST_BACKTRACE=1 /usr/bin/jailer \
  -t native_devmode -i com.ecklf.luma -p "$APP" \
  "$APP/luma" '{"@system_native_app":true,"nid":"com.ecklf.luma"}'
```

Startup prints accepted launch parameters, SDL driver, actual sample count, cumulative stage
timings, first-frame latency and vector-text cache size. Timings begin inside the executable and
exclude SAM/jailer process-launch overhead. The IPK is unpacked at install, not every launch.
A previous vector-font startup on the development TV presented its first frame in 399 ms;
new rendering paths still need their own hardware comparisons. SDL helper `getAppInfo` or
`getSystemSettings` registration calls can report permission warnings; they have not blocked
the verified interface/inventory runs. Normal launch/relaunch behavior should be checked too.

The native adapter registers LS2 connections from the executable and calls `LSCallOneReply`.
Anonymous names avoid collisions with SDL's registration; the hub still applies the executable's
role. `luna-send-pub -a` app impersonation is rejected on the development webOS 26 TV and is not
used; the only `-a` use is the root system-bus `luna-send` that holds a staged Home's lifecycle
registration (see [Home lifecycle on webOS 10/11](#home-lifecycle-on-webos-1011)). Native requests run on one worker's private GLib context with a 6.5-second budget and 2 MiB
reply limit. Errors include URI and the bus refusal. Fixed inventory commands run via elevated
Homebrew Channel `exec`, parsing complete multi-line `luna-send -n 1` JSON replies. Input-read
failures preserve the last valid inputs. No failed inventory read substitutes demo apps on TV.

### Optional native Home integration

`tv/home.sh` and the native Rust `luma-helper` executable are packaged beside `luma`. They are a root-only, explicit integration
for webOS 10/25 and 11/26 (and webOS 5/6 and 9/24, see below). `enable` stages a native manifest with ID `com.webos.app.home` and
symlinks to the installed executable, libraries and assets under `/var/lib/luma-home/app`, then
bind-mounts it over `/usr/palm/applications/com.webos.app.home`. SAM rereads that one app through
`blockSystemApp` followed by `releaseBlockSystemApp`, including `forceBlockSystemApp: false` when
the TV schema requires it. The script verifies the reported manifest before stopping the previous
Home process. It attempts to restore LG Home if applying the mount or refreshing SAM fails.

Before staging, `enable` closes the normal Luma instance with `closeByAppId` and waits up to five
seconds for it to leave the running list. The TV's `close` endpoint identifies a process, so passing
the package ID there can return `no app matched by pid`. If closing reports an error, the script
rechecks the running list and proceeds only if the normal instance has already exited.

Root-shell calls use `luna-send -n 1` on both firmware versions, with bounded stdout/stderr
capture and operation-specific diagnostics for empty or invalid replies. `-t 1` is timing mode:
it logs the payload to stderr and writes timing summaries to stdout, not a JSON response.

The `enable` shell entry point prints the change summary and requires a `y`/`n` confirmation
before creating the state directory, acquiring the lock or invoking the installer. Only `y`/`Y`
proceeds. `n`/`N` or end-of-input cancels, and other input repeats the prompt. The boot hook and
`apply` remain non-interactive, and `disable`/`restore` remain available without confirmation.

The native CLI accepts SAM's Home `nid` and gives SDL the matching Home surface identity. The
executable itself stays at its installed path for LS2 authentication, `$ORIGIN/lib`, asset discovery
and preference selection. Opening Luma's normal tile while the Home mount is active redirects to
the Home instance. The scripts do not create a browser wrapper or change the package's app ID.

`10-luma-home` reapplies the mount from a detached boot hook. Homebrew Channel runs
`/var/lib/webosbrew/init.d` once LG's services are up (about 30–40 s after a cold boot), one hook
after another in name order, so the low number puts Luma before other apps' hooks, which can take
tens of seconds each. `enable`, a boot `apply` and `disable` remove an earlier `64-luma-home`
link when it still points at Luma's script; anyone else's hook is never touched. The existing TV
Home Auto Launch and Quick Start+ settings determine whether power-on opens Home. Until the hook
applies, LG Home can still appear; a Quick Start+ wake from standby keeps the running Luma. This
integration does not change those settings or install a remote-key filter.

The hook returns at once and runs `apply` detached, with no fixed delay: the helper waits only
until SAM answers (normally at the first check, at most 20 s), then mounts, has SAM reread the
manifest, stops LG Home and launches Luma. Its waits poll every 100 ms (`system::POLL`) within
the former budgets (5 s for the old Home to stop, 15 s for the manifest reread). Each step goes to
`/var/lib/luma-home/boot.log` with the time since `apply` started and the TV's uptime, after a
line with the hook's wall-clock start; the log is rotated to `boot.log.1` past 64 KiB.

After a successful boot `apply`, the helper compares the installed app's `home.sh` and
`luma-helper` with the copies in `/var/lib/luma-home` that the hook runs, and copies newer ones
for the next boot, but only when both files and their directory are owned by root and not
writable by group or others (root runs them at boot). Otherwise the log asks to run `enable`
again, which copies them as before. The copy is atomic, so the running helper is unaffected.

`disable` (also `restore`) removes the mount, refreshes LG's manifest, stops the native Home
instance and removes the boot hook. The copied restore scripts remain in `/var/lib/luma-home`
even if the installed package is removed. Disable the standalone `65-luma` cold-boot hook before
enabling this integration.

Build and script checks cannot establish native Home compatibility. Manually verify Home, Back
out of the last app, standby wake with the TV's chosen Quick Start+ setting, a full cold boot,
saved preferences and restoring LG Home. The broader webOS 6+ app compatibility statement does
not establish Home-replacement support on older firmware.

### Running in place of LG's Home executable (webOS 5/6/24)

On webOS 5 the manifest takeover above does not apply: SAM restarts a v1 native Home on every
Home launch. A root integration can instead bind-mount the installed `luma` executable over LG's
`/usr/bin/com.webos.app.home`. SAM then starts it with LG's own Home manifest and LS2 role, which
is bound to that executable path. Luma detects this (`platform::runs_as_lg_home`) and:

- disables SDL's own app registration, which cannot reach the bus under LG's Home role, and
  registers with SAM itself through `registerApp` (lifecycle v2) on its own LS2 connection.
  `luna::subscribe` waits up to 10 s for SAM's first reply (`registered`); a failed connection,
  call or refused registration is a startup error, so Luma exits and SAM starts Home afresh.
  Home-replacement mode also claims SDL-webOS's Home key, returning directly to the main screen
  when SAM does not relaunch an already-foreground Home. Normal app-tile launches do not claim it.
  `relaunch` returns to Luma's main screen, dismisses overlays, raises the window and refreshes
  the inventory. Keyboard edits are saved before leaving their subpage. `close` and a later
  `returnValue: false` (registration lost) quit. SAM keeps the process across Home launches and
  standby (`pause`, reason `keepAlive`) instead of restarting it;
- resolves `assets/`, `lib/` (extra RPATH) and the splash directory from the installed package,
  since `current_exe()` names LG's path. Production Homebrew Channel installs under
  `/media/cryptofs`, developer installs under `/media/developer` and system installs under
  `/usr/palm/applications` share the lookup list in `tv/install-directories.txt`. Library search
  retains `$ORIGIN/lib` first and includes all three locations before Rust startup. Native
  discovery validates the package manifest and matches the executable by device/inode, so assets
  and splash updates use the source package even when developer and production copies both exist.
  A missing or unrelated source package is an explicit startup error;
- writes its stderr to `/tmp/luma-home.log`, because SAM discards a system app's output;
- skips the per-icon elevated-service fallback for installed artwork: as root every file is
  readable, so that fallback would only spend seconds per icon to fail the same way.

`tv/home.sh` chooses this method (`"method": "executable"` in `state.json`) on webOS 5/6 and 24 (9.x) when LG
Home's manifest is native, starts `file:///usr/bin/com.webos.app.home` and declares
`nativeLifeCycleInterfaceVersion: 2`. `enable` and the boot hook bind-mount the installed
executable over that path, stop the previous Home process and open Home if it was in front (or
on `enable`). Luma in front within about 15 s is the success condition, with one repeated launch
after 6 s, because SAM can accept the first launch right after the old process stopped without
starting anything; otherwise the mount is removed again. A mount whose source is Luma's executable
counts as its own also after a package update (`//deleted`) and is replaced; any other mount over
LG's executable is refused. `disable` unmounts (lazily while Home runs), stops Luma and reopens LG
Home if Home was in front. While mounted, `/var/run/luma-home` names Luma, so a normal
tile launch redirects to the Home instance: the tile's jail sees `/usr/bin` without the mount but
shares `/var/run`, which is volatile like the mount itself. LG's file stays underneath, and a cold boot
without the hook gives LG's Home back. Verified on an LG 49UN7100
(webOS 5): Home key to Luma in about 0.4 s instead of a restart of about 2 s.

webOS 24 (9.x) also uses this method because its SAM has no `releaseBlockSystemApp` to reread a
mounted Home manifest. The author verified takeover, same-process Home-key relaunch and cold-boot
reapplication on one LG OLED65G46LA (2024 G4), running `9.2.4-48`. No other 9.x models have been
tested; treat this path as experimental rather than a claim of support for every webOS 24 TV.

### Home lifecycle on webOS 10/11

With the staged manifest (see [Optional native Home integration](#optional-native-home-integration)), SAM starts Luma's own executable for `com.webos.app.home`, but
never as a registered app: on every Home key it kills Luma and starts it again. Running in place
of LG's executable is not an option here, because LG Home's role
(`/usr/share/luna-service2/roles.d/com.webos.app.home.app.json`) is app-ID based
(`"appId": "com.webos.app.home"`, names `com.webos.app.home-*`), not bound to a path, and Luma's
role only allows `com.ecklf.luma` or an anonymous name.

The staged Home runs as root, and as root the system-bus `luna-send -a` may act for an app ID.
So when `options.webos_home` is set outside LG's executable path and the effective user is root,
Luma calls `luna::subscribe_as_app`, which runs `app_subscription::subscribe` with a child
`luna-send -a com.webos.app.home -i` that holds
`registerNativeApp`. SAM expects lifecycle v1 for this manifest and refuses `registerApp` with
"unmatched method with nativeLifeCycleInterfaceVersion". v1 names its events in `message` rather
than `event`; `platform::Lifecycle::from_reply` reads both and feeds the same `relaunch`/`close`
handling as v2.

- Startup does not wait for SAM. Until it answers, Home is simply unregistered.
- No answer within 10 s, a refused answer or the child ending before an answer kills and reaps
  the child and leaves Home unregistered, as before this integration: SAM restarts it per Home
  key. Once SAM has accepted the registration, losing it (a later `returnValue: false` or the
  child ending) quits Luma, as on the v2 path, so SAM starts Home afresh.
- The child gets `SIGKILL` when the thread that started it (Luma's main thread) ends
  (`PR_SET_PDEATHSIG`, re-checked against the parent PID after arming). A registration left with
  nobody handling its events leaves the Home key dead and a black screen after leaving an app.
- On `relaunch` Luma restores, shows and raises its window (on both lifecycle paths). If a
  relaunch arrives while Luma is not both focused and visible, `platform::ForegroundCheck` waits
  3 s for `FocusGained` or a remote key, which only reach the focused surface. `Shown` and
  `Restored` do not count, because `SDL_ShowWindow` emits `Shown` itself whether or not the raise
  reached the screen. Without confirmation, Luma assumes it cannot bring itself forward on this
  firmware: it creates `/var/lib/luma-home/no-lifecycle` and ends the registration, which quits
  it, so SAM starts Home afresh. The file (`platform::HomeFallback`) counts failures in a row: Luma
  starts afresh per Home press for 5 minutes after the first and 30 after the second, then
  registers again; the third stays until the next `home.sh apply`. A relaunch that reaches the
  front removes the file. On 1 January 2027 one return right after the TV's screensaver missed the
  3 s (`Restored` without `FocusGained`) and kept a TV on standby on the slow path for hours.
- A setup error after the child started (e.g. a thread cannot be created) kills and reaps the
  child before returning the error, so no registration is left behind while Luma keeps running.
- stderr goes to `/tmp/luma-home.log` in this mode too. Replies are logged as
  `Luma lifecycle: …`, the helper's end as `Luma app subscription ended (was registered: …)`,
  and window visibility and focus changes as `Luma window: …`.
- `app_subscription` has no LS2 dependency, so its host tests run it against fake `luna-send`
  scripts: replies and noise, refusal, silence, an early exit, a registration lost later, and
  failed thread starts. `ForegroundCheck` has its own tests, including relaunch → `Shown` without
  focus.
- SDL's own app registration (`SDL_WEBOS_REGISTER_APP`) is left as it was for the staged
  manifest. It does not register Home there (SAM restarted Luma per Home key with it enabled),
  and disabling it would change startup on a path without a reason seen on a TV.

Verified on an LG OLED65C36LC (webOS 26, 11.2.0-3701): without registration the Luma PID changes
on every Home key. With it, the PID stays the same across Home presses and Back out of apps, SAM
sends `relaunch` with `launchType: homeKey`, Luma comes to the front, and it registers again after
a cold boot. SDL's own registration logs `Failed to register app: Failed to get
nativeLifeCycleInterfaceVersion` at startup there, without effect. That the compositor sends
`FocusGained` after such a relaunch, which the watchdog relies on, shows in the `Luma window:` log.

**One process across Home presses.** On an LG OLED55B46LA (webOS 25, 10.3.2) every Home key
started a new Luma: a median 2.3 s from `NL_APP_LAUNCH_BEGIN` to a visible window (0.9–4.2 s over
15 presses), against 0.1 s for an app that stays running. The cause was the lifecycle latch
`/var/lib/luma-home/no-lifecycle`: it was created on 12 November when a test build was installed
over the running Home (the old process could not come forward), and nothing ever removed it, so
Luma stayed unregistered through cold boots, an update and a re-enable. Now:

- the latch records when and why it was set, and every `home.sh apply` (cold-boot hook,
  self-updater, enable) clears it and logs that; Luma also tries again by itself after a while
  (above); while it exists, `/tmp/luma-home.log` shows its contents;
- `/tmp/luma-home.log` is appended (rotated at 256 KiB) with a start line per process, so a Home
  that SAM restarted no longer erases why the previous one ended;
- every `apply` writes the staged manifest from the installed package when it differs (SAM
  rereads it in the same apply), so manifest changes reach existing installs at their next cold
  boot or update without enabling again. The stage keeps Luma's `handlesRelaunch: false`
  (relaunches come from the registration, as verified on webOS 26) and adds `spinnerOnLaunch:
  false` with `noSplashOnLaunch: false`: a relaunch shows no splash at all, and a true cold start
  (power on, after a crash or an update) shows only the staged splash, the user's wallpaper,
  without LG's spinner over it, until Luma's first frame;
- a relaunch keeps the process's state: `State::relaunch` closes Settings, overlays, Recents,
  move mode and the in-app screensaver, but on the main screen the focused app card (or the card
  a menu, delete alert or Recents was opened from) stays focused and scrolled into view; from
  Settings it opens the main screen at its start. The frame after a relaunch, and the first after
  any time out of sight, is drawn complete (no partial damage against an old back buffer).

A long-lived Home replaces what a restart used to refresh:

- the app inventory and inputs are read again whenever the window becomes visible or is
  relaunched (apps installed, removed or hidden elsewhere);
- weather follows its own staleness rules once Home is visible again;
- the clock and date are taken from the current time at every redraw, so hours in the background
  or a standby show the right time in the first frame;
- caches stay bounded (glyph atlas and its CPU cache, 48 MiB textures, 16 MiB decoded artwork,
  512 text runs) however long the process runs;
- while hidden nothing is drawn and the loop wakes once a second (was four times) for worker
  replies, the update check and frame statistics, which accumulate across foreground periods;
- the self-restart after an update (below) still applies.

**A stuck process.** The lifecycle thread counts every `relaunch` and the main loop acknowledges
each one it handles (`platform::RelaunchWatchdog`). A relaunch still unacknowledged after 6 s
means the main loop is stuck; the process then ends itself (`_exit`), the registration child dies
with it (`PR_SET_PDEATHSIG`), and SAM starts Home afresh on that or the next press. The existing
foreground check stays: a relaunch that does not bring Luma to the front within 3 s sets the latch
for the rest of the boot and ends the registration, so SAM restarts Home per press until then.

**After an update.** Homebrew Channel's installer closes the normal app (`com.ecklf.luma`)
before replacing the package, but not Luma running as Home, which then keeps running the old,
unlinked program (`/proc/self/exe` ends in " (deleted)"). Luma checks for that whenever it loses
the front or its window is hidden, and every 30 s while it stays out of sight. When it finds it,
it writes the running version to `/tmp/luma-update-restart` and asks SAM to close its running
identity (`closeByAppId` with the Home id as Home), as closing it from another app does; if SAM
refuses, it quits by itself. The next Home press or launch starts the installed program, and
preferences are already on disk. The marker allows one close per running version and boot, so a
new program that fails to start, or a webOS 5/6 bind mount still serving the old file, cannot
cause a restart loop. Only the detection is unit-tested; the close itself is TV behaviour.

### Optional screensaver takeover (webOS 25/26)

`tv/screensaver.sh` replaces LG's system screensaver app, `com.webos.app.screensaver` (a Flutter
app), with Luma's clock: the same look as Luma's own screensaver (pure black, the time in
`#bebebe` at Title 1 size and the date beneath in `#7c7c7c`, a jump to a random place inside the
safe area every 5 s with a 350 ms fade out and in, nothing else on screen). It shows wherever the
TV starts its screensaver, also over other apps, with the TV's own timing.

How it works, mirroring the Home manifest method:

- `luma-helper screensaver enable` stages `/var/lib/luma-screensaver/app`: **copies** of the
  packaged `screensaver/index.html` and `inter-clock.ttf` (never links into the package) and a
  manifest with LG's id, title, version and icon but `"type": "web"`, `"main": "index.html"`,
  `"defaultWindowType": "screenSaver"` and `"visible": false` (see the field set below). It bind-mounts the stage over
  `/usr/palm/applications/com.webos.app.screensaver`, then blocks and releases the app so SAM
  rereads the manifest, and waits until `getAppInfo` reports the web app. Any failure after the
  mount unmounts and makes SAM read LG's manifest again.
- It copies `screensaver.sh` and `luma-helper` to `/var/lib/luma-screensaver` and links
  `/var/lib/webosbrew/init.d/10-luma-screensaver` to that copy. The hook is its own, right after
  `10-luma-home` in Homebrew Channel's name order, because the Home hook exists only while the
  Home takeover is enabled. At boot it applies detached and logs to
  `/var/lib/luma-screensaver/boot.log`.
- Every apply (enable, cold boot, and the self-updater after a new package) copies the installed
  page again when it changed. The mount source lives in `/var/lib`, so replacing the package
  never leaves a stale mount, and the copied page keeps working if Luma is removed.
- `/var/run/luma-screensaver` marks the takeover as applied this boot. While it exists Luma keeps
  its own idle timer off (checked at start and whenever Luma comes to the front), so the clock is
  never shown twice. A jailed normal launch that cannot read `/var/run` keeps its own timer.
- The page uses timers only (one 5 s interval, a 350 ms timeout around each jump, and one timeout
  that refreshes the time 20 ms after each minute change without moving the clock) and stops
  them while hidden. Any `keydown`/`keyup`, pointer down, click, wheel or pointer movement that
  reaches it calls `window.close()` without acting on it; pointer movement in the first 800 ms is
  ignored, as the system places its cursor when a window opens. `webOSRelaunch` restarts the clock.
  The time is 24-hour; the date follows `navigator.language` (Dutch lowercase, otherwise English).
- webOS 5/6/24 are refused: their SAM cannot reread a system app's manifest (no
  `releaseBlockSystemApp` on 24), and the Flutter screensaver has no executable to replace.
- The staged manifest copies the field set of LG's own screen-saver web app on webOS 25,
  `com.webos.app.videoads` (`type: web`, `main: index.html`, `icon: icon.png`, `visible: false`,
  `defaultWindowType: screenSaver`, `noSplashOnLaunch`, `spinnerOnLaunch: false`,
  `trustLevel: trusted`, `uiRevision: 2`, `accessibility`, `requiredPermissions: ["all"]`), with
  the id, version, vendor and title of LG's screensaver. SAM's
  `/etc/palm/schemas/sam/ApplicationDescription.schema` requires `id`, `main`, `icon`, `type` and
  `title`; the first build had no `icon` field, which is the likely reason SAM dropped the app on
  its rescan. The stage carries LG's `icon.png` (LG's manifest names none), or Luma's app icon.
  Before SAM is touched, the helper validates the staged manifest (required fields, enumerated
  values) and that `index.html` and the icon exist, and refuses otherwise.
- After the release, SAM rescans and can briefly not know the app ("Invalid appId"); the helper
  keeps asking for 15 s instead of failing at the first refusal.
- **Failure:** if SAM does not register the staged app, the helper unmounts and makes SAM read
  LG's manifest again. Blocking fails once SAM has dropped the app, and a release alone does
  not make it rescan, so the rollback then reports that LG's screensaver is not registered and
  that a TV restart brings it back (the block is not persistent). `apply` and `enable` refuse to
  start while SAM does not know the app, and `status` reports `registered` from `getAppInfo`.
  Observed once on webOS 25 (10.3.2) with the first build of this feature, which also gave up at
  the first "Invalid appId" during the rescan.

There is no Settings row for it yet: enabling stays a root shell command with the same
confirmation as `home.sh`. `screensaver.sh status` prints JSON (`enabled`, `mounted`, `registered`, `applied`,
`bootHook`, `supported`, `foreignMount`, `appDir`, `stockType`).

Tests: `tv-helper/src/tests.rs` covers staging, the reread, restore after a refused reread,
refreshing after an update or cold boot, and refusals (old firmware, foreign mounts, non-root);
`tests/screensaver-wrapper.test.mjs` runs the script through its boot-hook symlink;
`tests/screensaver-page.test.mjs` runs the page against a minimal DOM with fake timers. None of
this is verified on a TV yet. If the TV does not hide a web-app screensaver itself, a key press
would reach the page and close it; if instead the screensaver stays up after input, or the TV's
screensaver no longer starts at all (`getAppInfo` shows the web manifest but nothing appears
after the timeout), the system does not treat the web app as its screensaver and the takeover
should be disabled.

### Preloading apps

Settings › General › Preload apps (on by default; `preload_apps`) keeps apps started hidden, so
they open at once. LG's preload manager does this for the apps in its own policy
(`getPreloadPolicy`), but `setPreloadPolicy` can only switch existing entries on or off ("Cannot
find …" for other apps), so Luma starts the others itself (`src/preload.rs`).

- **Which:** the user's own list, `preload_list` (an array of app ids in the preferences), chosen
  per app in its menu (Preload / Stop preloading, between Hide and Delete) or in Settings ›
  General › Preload apps, which lists every app of the grid with On, Off, Automatic or "Can't
  start hidden". Listed apps are preloaded in grid order, web or native, with no fixed number.
  While the list is empty, Luma chooses automatically: up to three web apps, ranked by launches
  from Luma (`launch_counts`) and then grid order.
- **LG's own preloads:** LG's policy lists some apps with `"preloadType": "periodic"` (on the TV
  measured: Netflix, YouTube) and keeps them warm itself; Luma never launches those a second
  time. A `"oneshot"` entry (Prime Video there) is not started again once it ended (Prime Video
  was not running after 15 hours of uptime), so Luma preloads it itself when it is listed and not
  running. While an app with an LG entry is in the list, Luma switches the entry on, and back off
  when it leaves the list. For every app hidden in Luma that LG's policy lists, the entry is
  switched off and an instance LG already preloaded is closed. Only entries Luma switched itself
  are ever switched back (`preload_lg_disabled`, `preload_lg_enabled`); entries of apps the user
  neither hid nor listed are never touched. The change is sent after every start (LG may restore
  its policy at boot) and on every change, and nothing is preloaded before the first reply, which
  also says which entries are periodic.
- **How:** `launch` with `{"preload": "partial", "noSplash": true, "launchHidden": true}` from
  Luma's own connection (accepted on webOS 25). 3 s later the foreground is checked, and the app
  stays watched for 90 s after the launch (`preload::RAISE_WINDOW`): Apple TV stayed hidden at
  3 s and came to the front later, without being started by the user. Within that window, when
  Luma loses focus or is hidden, the foreground is checked 1 s later and then every 5 s while
  Luma stays out of focus. An app found in front is closed, Luma's running identity is launched
  again, and the app joins `preload_blocked` ("Can't start hidden"; OK on it in Settings, or
  Preload in its menu, tries it again); the log says how many seconds after the launch it came
  forward. An app the user opens from Luma (grid or Recents) is not watched further. Home is
  brought back only when the user launched nothing from Luma since the hidden launch; otherwise
  only the raised app is closed, so Home never covers the user's own app. The window
  is bounded because the remote's own app buttons open apps without passing through Luma: within
  90 s, a press on the button of the app just preloaded is indistinguishable from the app raising
  itself and is closed. No other preload starts while an app is watched. Whether an app takes
  audio focus while hidden is not checked yet.
- **When:** one app at a time, at least 20 s between two launches, only while Luma is visible and
  focused, the in-app screensaver is off, no launch is under way, and there was no input for
  8 s. Never under the TV's screensaver (LG's, or Luma's clock): it takes Luma's focus without
  minimising it, so no preload starts while it shows. On the TV, an app launched hidden by hand
  under the screensaver came to the front 4 s later; it was closed, and seconds later the TV
  cold-booted with power-on reason `cpuAbnormal`. The cause is not proven, but Luma does not
  launch hidden in that state. An app that already runs is skipped first, before any memory
  check, so it never reports a memory skip, never pauses the rest and does not cost the 20 s:
  the next app is tried at once, as blocked apps and LG's periodic entries are passed over. The
  tried list resets whenever Luma comes back to the front.
- **Memory:** decided on LG's memory manager (`com.webos.memorymanager`), not on `MemAvailable`:
  with memory compression on, `MemAvailable` sat at 225–250 MB on an idle Home with seven apps
  warm while LG's `getCurrentMemState` reported level "normal" with 342 MB `usable`. A preload
  needs level "normal" and `usable` at least `memBoundary.medium.enter` from `getPolicy` plus 100
  MB (LG's own `requiredMemory`): 250 + 100 = 350 MB on that TV. Only when the memory manager does
  not answer does `MemAvailable` (350 MB) decide. At least a third of swap must be free either
  way. A level other than "normal" (it went to "medium" for about a minute while YouTube started)
  or memory pressure above 10 % ("some avg10" in `/proc/pressure/memory`) makes the app wait and
  be tried again after 20 s. Less `usable` than needed is retried every 60 s while Luma stays
  idle in front: on the TV it read 331 MB right after LG restarted its own preloads and 408 MB
  two minutes later. Too little `MemAvailable` (the fallback), low swap or (with the automatic
  choice) three running apps stop preloading until Luma comes back to the front. Luma never closes an app when memory runs
  low later; LG's memory manager does that.
- **Diagnostics:** the last 24 decisions (preloaded and what allowed it, skipped or waiting with
  LG's numbers, came forward and after how many seconds, stayed hidden for the watch window,
  policy and memory compression changes) are in `preload` in `luma-diagnostics.json` and, with
  the same UTC time, in `/tmp/luma-home.log`. Every 30 s while Luma runs, its preload
  thread also polls LG's memory state and the running apps; `lg_memory` has the current level
  and usable memory, the medium boundary, how often the level entered medium, low and critical
  since Luma started, and how often each listed app disappeared from the running list without
  Luma closing it (from Recents, or after it came forward). An app the user closed elsewhere
  counts as disappeared too. Whether a hidden app holds audio or video
  (`com.webos.media/getActivePipelines`) is not checked: its pipelines were not confirmed to name
  their app.

Measured on the TV this was designed with (LG OLED55B46LA, webOS 25, 1.7 GB RAM): VTM GO opened
in 3.4 s cold and in 0.2 s preloaded, Stremio in 0.74 s preloaded. A background app held about
3–4 MB in RAM and 17–30 MB in swap while only preloaded (GoPlay, VRT MAX), and 6–29 MB in RAM and
45–99 MB in swap once used (Disney+, Netflix, YouTube, Stremio). Prime Video (`amazon`, a oneshot
LG entry) preloaded by Luma stayed hidden through the 90 s watch; Apple TV came to the front 3 s
after its hidden launch and was closed and blocked by Luma. That a preloaded app never plays
sound or video in the background is not verified.

### Memory compression

Settings › System › Memory compression (`memory_compression`, on by default) sets up a compressed
swap in RAM on the kernel's spare zram device. LG's TVs boot with `/sys/block/zram0` present but
unused (disksize 0); LG's own swap on this TV is the 614 MB flash device `f2io`. The elevated
helper (`luma-helper memory-compression`, `tv-helper/src/memory.rs`) runs it as part of the Home
takeover's apply (the cold-boot hook, the self-updater, enable) and when the setting is switched
on:

- only when `zram0` is unused (disksize 0 and not in `/proc/swaps`): the best algorithm the kernel
  offers (zstd, else lz4, lzo-rle, lzo), a disksize of 45 % of `MemTotal` (768 MB on a 1.7 GB TV),
  `mkswap` and `swapon` at priority 100, above LG's swap;
- `vm.page-cluster` 0 (no read-ahead from a swap in RAM) and `vm.watermark_scale_factor` 150
  (earlier background reclaim; it was 10);
- a zram device already in use is left alone, LG's swap is never touched, and switching the
  setting off writes `/var/lib/luma-home/memory-compression.off` so the next cold boot skips it:
  a full compressed swap is never swapped off live.

What it did is in `boot.log` (`memory compression: …`), and `luma-diagnostics.json` has `memory`:
total and available memory, swap total and free, every swap with size, use and priority, and
every zram device with its size, data, RAM used and ratio. It applies only with the Home takeover,
whose cold-boot hook runs it. Measured during a manual trial on the TV (512 MB zstd at priority
100): within hours it held 469 MB of pages in 184 MB of RAM (ratio 2.6); before
`watermark_scale_factor` 150 there had been 2791 allocation stalls in 13.6 awake hours with 19 %
of reclaim done directly. Whether 768 MB is the best size is not measured.

### Bluetooth controller repair

Settings › System › Repair Bluetooth controller (`gamepad_repair`, on by default) is a workaround
for BLE gamepads that send a GATT Service Changed indication. It was measured with a Stadia
controller (BLE HID, class of device 1288) on an LG OLED55B46LA (webOS 25, MediaTek Fluoride
stack) only; other controllers, the Realtek tree, and behaviour across a TV suspend are not
verified.

- **Cause (HCI snoop on the TV):** at its first button press after every new LE connection, and
  again after being idle on the same link, the controller sends Service Changed (handle 0x0003, range 0x0001–0xffff). LG's stack rediscovers
  the services, clears the HID notification registration and never restores it: input
  notifications (handle 0x0040) keep arriving at HCI, but nothing reaches `/dev/uhid`. A plain HID
  disconnect and connect does not help: it makes a new LE connection, and the next press sends
  the indication again.
- **Trigger:** right after the indication the stack rewrites the device's GATT cache file,
  `/mnt/lg/cmn_data/btsvc/fluoride-<vendor>/rec/bluetooth/gatt_cache_<address in lowercase hex
  without colons>` (`vendor=mtk` in `btsvc/module.conf` on that TV; a `fluoride-rtk` tree has the
  same layout). A plain connect and the repair itself were not seen to rewrite it. Measured with
  the controller switched off and on: HID connected at 22:27:53, cache rewritten at 22:28:07.59
  (the first press), repair started at 22:28:09, HID connected again at 22:28:10.
- **Watcher (`src/gamepad.rs`, its own thread, also while Luma is in the background):** every 3 s
  it reads `com.webos.service.bluetooth2/device/getStatus` and watches BLE devices with class of
  device 1288 and `hid` in `connectedProfiles`; LG's remote ("LGE MR…") never counts. While one is
  connected, its cache file's time is checked every second (Luma running as root reads it
  itself; otherwise the elevated helper, `luma-helper bluetooth status`, reads both every 3 s,
  and every 10 s while no gamepad is connected).
  The first reading of a connection is its baseline; every later rewrite repairs again. The
  controller also sent Service Changed after being idle on the same link (21:28:07 and again at
  21:45:06 UTC, no connection event between), and a repair can drop the link itself: at
  21:45:10.972, 2 s after `hid/disconnect`, HCI reported disconnect reason 0x08 (connection
  timeout), a new LE connection followed at 21:45:11.088 and the controller sent the indication
  again at 21:45:14.552; a second repair held. So no repair is final, and the baseline is never
  re-read after a repair: a rewrite during it is repaired next. At most 5 repairs of one gamepad
  run within 5 minutes (counted across reconnects); further rewrites are logged as not repaired,
  so a stack that rewrites the cache because of the repair itself cannot loop. Without the
  cache file or tree the feature is simply inactive.
- **Repair (`tv-helper/src/bluetooth.rs`, as root through `luna-send`, otherwise through
  `luma-helper bluetooth repair ADDRESS`):** `gatt/connect` (a second GATT client keeps the LE link
  up; idempotent), `hid/disconnect`, up to 6 s for HID to drop and about 3 s in all,
  `hid/connect`, up to 10 s for HID to return. `gatt/disconnect` is never called: on the TV it did
  not answer. With no new LE connection there is no new indication, and the HID host registers
  for notifications again: on the TV the D-pad then moved the selection in GeForce NOW, and rumble
  writes went out.
- **Side effects:** the first button press after each connection is lost (it is what triggers the
  indication), and LG shows its own disconnected and connected notices during the repair.
- **Diagnostics:** a UTC-timestamped `Luma gamepad:` line at the start and end of each repair in
  `/tmp/luma-home.log`, and `gamepad_repair` in `luma-diagnostics.json`: the number of repairs, the
  last one's time, address, name and outcome, the gamepads watched, and why the watcher is
  inactive if it is.

### Screen Share listening off

Settings › System › Screen Share listening off (`wifi_direct_off`, on by default) keeps the TV's
Wi-Fi Direct listening (`listenState` of `com.webos.service.wifi/p2p`) disabled. Measured on one
TV only, an LG OLED55B46LA (webOS 25), while GeForce NOW lagged:

- `p2p/getstate` reported `"P2P":"enabled","listenState":"enabled"`, and `iw event -t` showed
  `p2p0` remain on 2437 MHz for 100 ms every 500 ms while the TV was connected at 5300 MHz
  (-34 dBm, 866 Mbit/s): the radio left the access point's channel twice a second. Router pings
  (50 at 200 ms): median 4.92 ms, p90 63.0 ms, max 76.2 ms (132 ms in a longer run).
- After `p2p/setstate {"listenState":"disabled"}`: no remain-on-channel events in 5 s, median
  4.2 ms, p90 7.1 ms, max 8.7 ms, the same again 40 s later with GeForce NOW in front.

How it works (`src/wifi_direct.rs`, its own thread, also while Luma is in the background):

- The state is read when Luma starts (cold boot, enable, update), on every reply of a
  `p2p/getstate` subscription when the TV accepts one, and once a minute in any case. While the
  setting is on and `listenState` is "enabled", Luma sets it to "disabled", except while LG's
  Screen Share app (`com.webos.app.miracast`) is the foreground app. At least 10 s pass between
  two changes by Luma, so a TV that switches listening straight back on is never fought in a
  tight loop.
- Switching the setting off sets "enabled" again only when Luma disabled it
  (`wifi_direct_disabled_by_luma` in the preferences); a state someone else changed is left
  alone.
- Calls go over Luma's own connection, else through the elevated helper (`luma-helper
  wifi-direct state|enable|disable`; as root through `luna-send`, as measured).
- While listening is off, Miracast devices may not find the TV; AirPlay is not affected.
- Diagnostics: a UTC-timestamped `Luma Wi-Fi Direct:` line per change in `/tmp/luma-home.log`,
  and `wifi_direct` in `luma-diagnostics.json`: the current `listenState`, the one at Luma's
  start, whether Luma disabled it, how often it had to disable it again, the last change, whether
  the subscription was accepted, and the last error.

Not verified: whether the disabled state survives a reboot or a suspend (`listen_state_at_start`
shows it), whether LG's miracast daemon (`/usr/sbin/miracast`) enables it again by itself
(`disabled_again` counts it), whether `p2p/getstate` accepts a subscription, and whether Luma's
own identity may call `p2p/*`.

### Close Nuvio in the background

Settings › System › Close Nuvio in the background (`close_nuvio`, on by default) ends Nuvio Legacy
(`space.nuvio.native.legacy`, process `nuvio-proto`) once another app is in front. Measured on one
TV only, an LG OLED55B46LA (webOS 25), with VRT MAX in front and Nuvio in the background:

- Nuvio used 0.9 of a core over 20 s (two `nv-decode` threads and its render thread); the TV
  swapped in about 3600 and out about 2700 pages a second and `kswapd0` used half a core; CPU
  pressure ("some avg10") was 55%, and LG's memory manager counted 332 MB usable.
- After `closeByAppId`: no swapping or `kswapd0` time in 15 s, pressure 8%, 68% idle, 539 MB usable.

How it works (`src/background_close.rs`, its own thread, also while Luma is in the background):

- `getForegroundAppInfo` with `extraInfo` is read every 10 s. Only another app's card window counts;
  Nuvio anywhere on screen, Home, Luma, overlays (LG's settings) and screensavers start over.
- After 30 s without a break, Luma asks SAM once whether Nuvio runs. If so it reads the power state
  (only "Active", never under the screensaver) and the foreground again, then sends `closeByAppId`,
  at most three times in one stretch. A call that fails never leads to a close.
- Only this app id is ever closed. Nuvio's web app (`space.nuvio.webos`) was not measured and is
  left alone. An app in the user's preload list is still preloaded: listing Nuvio Legacy there
  starts it again whenever Luma is in front.
- Diagnostics: a UTC-timestamped `Luma background close:` line in `/tmp/luma-home.log`, and
  `background_close` in `luma-diagnostics.json`: how often it was closed, when last, and the last
  error.

Verified on the same TV: Nuvio ended about 40 s after VRT MAX came to the front, VRT MAX stayed open.
Not verified: switching the setting off on the TV.

### Stadia controller as Xbox controller

Settings › System › Stadia controller as Xbox controller (`pad_bridge`, on by default) presents
the Stadia controller as a virtual Xbox 360 pad. In LG's browser (Chromium 120, where GeForce NOW
runs) the controller's buttons, sticks and D-pad worked but its analog triggers did not. The
kernel reports them as `ABS_GAS` (right) and `ABS_BRAKE` (left), with the right stick on
`ABS_Z`/`ABS_RZ` (capabilities abs=30627, 15 keys of which four are `BTN_TRIGGER_HAPPY`); that the
browser's mapping is the cause is an inference. Measured on an LG OLED55B46LA (webOS 25): with the
virtual pad the user could accelerate in a game in GeForce NOW.

- **Bridge (`tv-helper/src/pad.rs`, `luma-helper pad-bridge run`):** a uinput device named
  "Microsoft X-Box 360 pad" (USB, 045e:028e, version 0x0114) with BTN_A, B, X, Y, TL, TR, SELECT,
  START, MODE, THUMBL and THUMBR, sticks on ABS_X/Y/RX/RY (-32768..32767, fuzz 16, flat 128),
  triggers on ABS_Z/RZ (0..255) and the hat on ABS_HAT0X/Y. It reads the controller (Bluetooth,
  18d1:9400 only; other controllers are untested) with `EVIOCGRAB` and translates: sticks from
  0..255 to the Xbox range, ABS_Z/RZ to ABS_RX/RY, ABS_BRAKE/GAS to ABS_Z/RZ, the hat and the
  eleven buttons unchanged.
- **Lifetime:** the virtual pad is created when the controller is first seen and kept until a
  reboot or until the setting goes off, through the controller's reconnects (every Bluetooth
  repair recreates the controller's input device); when the controller goes away the pad is set
  to rest and the bridge looks for it again.
- **Started before a game:** if the browser already knew the real controller, the virtual pad
  became a second player and the game ignored it, while the grabbed real one was silent. So the
  bridge runs as its own systemd unit (`luma-pad-bridge`) started by the Home takeover's apply,
  at every cold boot and on enable, and stopped on disable. Switching the setting writes or
  removes `/var/lib/luma-home/pad-bridge.off` and starts or stops the unit.
- **TV workarounds from the prototype:** the controller is opened through a node of the bridge's
  own made from `/sys/class/input/eventN/dev` (the static `/dev/input/eventN` could point at a
  dead earlier instance after a reconnect, ENODEV); one second after creating the pad it writes
  "add" to the pad's `jsN/uevent` again (the browser sometimes lost the race with the node's
  permissions on the first event and never opened `jsN`); and it never blocks in `read()`: one
  single-threaded `poll()` covers the virtual pad and the controller, so the unit's SIGTERM
  (whose handler only sets a flag; the prototype's handler left it blocked in `read()`) ends it
  within the wait, after it sends zeros to the controller's motors, and the kernel removes the
  pad.
- **The real controller is hidden from apps:** the bridge grabs it, so its joystick node only
  shows its untouched start state; on the TV `/dev/input/js6` read -32767 on axes 0–5 (both
  sticks pinned in a corner) and the browser, which had both pads open, treated that as a second
  live pad ("the controller does very strange things"). At every start (after `systemd-run`) the
  helper writes the runtime udev rule `/run/udev/rules.d/99-luma-stadia-hide.rules`
  (`SUBSYSTEM=="input", ATTRS{id/vendor}=="18d1", ATTRS{id/product}=="9400"` clears `ID_INPUT`,
  `ID_INPUT_JOYSTICK` and `ID_INPUT_KEY` and sets mode 0600), runs `udevadm control --reload` and
  triggers a change for the controller's present `eventN`/`jsN`. /run is not persistent, so this
  repeats at every start; the rule also applies to the input device each repair recreates.
  Applied by hand on the TV, the browser then opened only the virtual pad (`event10`, `js7`) and
  `hidraw0`, and its home screen stayed still. Stopping the bridge or switching the setting off
  removes the rule, reloads and triggers the controller again so apps get it back; the unit also
  does that when it ends for any other reason (`ExecStopPost`, where the TV's systemd accepts it
  for a transient unit; otherwise only on stop, and the boot log says so). An app that was already
  running when the rule changed keeps its old view until it is restarted. The controller's
  `hidraw` node is not hidden (the browser opens it for rumble; hiding it was not needed).
- **Rumble:** the virtual pad offers force feedback like xpad (`EV_FF` with `FF_RUMBLE` and
  `FF_GAIN`, 16 effects). The bridge serves the uinput force-feedback protocol on the pad's
  descriptor (upload and erase answered at once, also while the controller is away during a
  repair, so an app's ioctl never waits) and plays effects on the controller as its rumble
  output report: id 5, then the strong and the weak magnitude as little-endian 16-bit values, as
  the kernel's hid-google-stadiaff sends it. The browser's own writes to the controller (ATT
  handle 0x0044, e.g. `006e0000`, `00000022`) fit that layout, and on the TV writing
  `05 ff ff ff ff` to the controller's hidraw node made it vibrate until `05 00 00 00 00`
  followed a second later. Several effects at once
  play their strongest magnitudes, scaled by the gain; an effect's replay length is honoured with
  the poll's timeout (its delay is not). The hidraw node belongs to the same uhid device as the
  controller's input device and is found from it in sysfs (`eventN/device/device/hidraw`), opened
  through a node of the bridge's own and reopened with the controller after every repair. Zeros
  are sent when an effect stops or ends, is erased while playing, when the controller goes away
  and when the bridge stops; whatever plays is sent again when the controller returns.
- **Diagnostics:** the bridge writes `/var/run/luma-pad-bridge.json`, shown as
  `gamepad_repair.pad_bridge` in `luma-diagnostics.json`: whether it runs, the controller's node
  (`source`), the virtual pad (`pad`) and its nodes, how often the controller connected, whether
  rumble is available (`rumble`, the `hidraw` node open) and how many effects apps uploaded and
  played (`effects_uploaded`, `effects_played`, written at most every 2 s). `boot.log` gets
  `pad bridge: …` from the apply.

Measured on the TV: LG's browser does send force feedback to the 360-style pad through evdev.
After a GeForce NOW session (Star Wars Galactic Racer) the status showed 23 effects uploaded and
23 played, the user felt the controller vibrate, and the browser had only the virtual pad's
`event10`/`js7` and the controller's `hidraw0` open. The pad reported ff capabilities
`1 10000 0 0` (FF_RUMBLE, FF_GAIN) and ev `20000b`.

Not verified: which of the two magnitudes drives which motor, behaviour across a TV suspend, a
second controller, and whether LG shows anything for the extra input device (none was seen).

## Manual extra-app preview

```sh
pnpm dev --test-extra-apps 120
```

On the TV, add `--test-extra-apps 120` after the JSON argument in the jailed command above.
This explicitly appends up to 300 labeled non-launchable cards to a successful real inventory,
using its apps as artwork/category templates. It uses `scroll-preview-preferences.json`,
initialized from normal choices once. Moving test cards exercises a long grid without changing the
normal order. Ctrl+C then a normal launch restores real inventory/preferences.
The placeholder cards are never a fallback for an inventory failure.

## Storage, weather and languages

TV preferences live in an app-owned persistent directory outside the installed executable's
payload. Startup probes `/media/developer/<appid>/`, `/media/developer/temp/<appid>/` and
`/media/internal/.<appid>/`, selecting a directory the jailed app can actually create and write.
Production `/media/cryptofs` installations prefer internal storage. `/media/developer/temp` is
on the persistent developer partition, not the reboot-cleared `/tmp`. No settings are placed
in `/tmp` and no system/app-payload permissions are widened. Root Home takeover reuses these
same app-owned directories, preferring existing app-owned preferences over root-owned fallback
files left by an earlier takeover. It does not merge or delete duplicate preferences. Preference
and weather-cache saves retain the directory owner's UID/GID so the normal app can still read
them after Home is disabled. Symlink storage directories remain rejected. The executable Home
method uses its source installation for storage precedence and legacy migration, not LG's
`/usr/bin` executable path. Existing JSON preferences and a
valid weather cache from beside this installation's old executable are imported once, without
overwriting the chosen destination. Invalid existing preferences still report an error.
Startup prints `Luma persistent storage:` with the chosen path. Desktop preview retains the legacy
`$XDG_CONFIG_HOME/luma-native/preferences.json` path, or `~/.config/luma-native/preferences.json`,
so existing preview choices survive flattening. `--preferences PATH` isolates a manual run.
Invalid preference files report an error rather than being overwritten. Writes use atomic
temporary-file renames; use one instance per preferences file. Browser local storage is not
migrated into native JSON preferences.

Weather Location searches cities/postcodes only on explicit Search. Forecasts run when Home is
visible, the widget enabled and a city configured. ureq/rustls uses embedded certificate roots,
an eight-second timeout, no redirects/proxy and 256 KiB reply limits. Search/forecast/cache writes
have separate workers and generation IDs, avoiding stale responses overwriting current state.
Fresh Celsius readings are reused for 15 minutes; valid saved data lasts up to six hours and
failure retries after five minutes. Unit changes convert unrounded cached Celsius immediately.
Removing a city clears its cache. The `.weather.json` sidecar uses Unix-seconds timestamps.
Mock servers accept only literal loopback HTTP origins and are refused in TV builds.

`assets/messages.json` supplies Dutch and English, including locale formatting and weather
labels. This fork deliberately ships only these two; a saved choice of a language earlier versions
offered loads as English. Dropping the others also removed the Noto CJK fonts (about 28 MB of the
IPK) and the lazy CJK fallback. App/device names and saved city names remain real data. No geolocation,
runtime font/translation services or telemetry are used. Weather attribution: Open-Meteo,
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

## Update availability

On interactive desktop or TV startup a separate worker checks
`https://github.com/Dimi3h/lg-luma/releases/latest/download/repo.json` once per process automatically.
It reads only this fork's feed and never falls back to upstream; a 404 (no release published yet)
counts as a successful check with nothing newer.
**Settings → System → Check again** retries on the same worker, with one request in flight at a time.
It only reads the `com.ecklf.luma` package/manifest version and compares numeric major/minor/patch
components with the compiled version. Equal, older, malformed or prerelease versions do not offer
updates. HTTP is HTTPS-only with bounded redirects, a ten-second timeout, a 256 KiB reply limit and
no proxy; failures are logged without interrupting launch and the status card offers retry.
Scripted captures and simulated update previews do not contact GitHub. Interactive desktop checks
use the same endpoint and worker as TV. The card shows the current version and only reports
**No newer version found** after a successful check, never while unchecked or offline.
A newer version shows an **Update available** notice and a **Settings → System** card with both
versions. Its **Install {version}** button explicitly starts installation on interactive TV runs.
The read-only checker never downloads an IPK. A separate installer worker rechecks release metadata,
requires the exact offered version, and accepts only this project's ARM release assets with a bounded
size and SHA-256. It downloads into a private random directory and verifies both before handing off
to `tv/self-update.sh`, detached through Homebrew Channel's root service into a systemd unit.
The handoff escapes dollar signs for systemd as well as quoting for the
exec service's shell, so systemd cannot expand the embedded script before `/bin/sh` runs it.
The installer locks, stages and re-verifies a root-owned copy, waits for installation completion and
checks the installed version before reopening Luma. Home takeover refreshes from the new package;
failed reapplication attempts verified LG Home recovery. Atomic attempt-specific results and a log
persist in `/var/lib/luma-update`. The card displays progress, ignores repeated presses while busy,
and returns to **Check again** after failure. On restart the installer worker observes an unfinished
attempt or reports its persisted failure. Desktop and scripted/simulated runs cannot install.

Preview the update card without a network request:

```sh
cargo run -- --test-update-version 99.0.0 --script settings,down,down,down,down,right
# Alternatively: LUMA_TEST_UPDATE_VERSION=99.0.0 cargo run
```

The flag overrides the environment variable and accepts the current or a newer numeric version.
Use the current version to preview the up-to-date card and **Check again** without HTTP. It is logged as
a simulated update, stored only in memory, and disables the public feed check even on TV. Open
**Settings → System** to see it. The install action is rejected locally without HTTP, Luna calls or
package installation in these previews.

## Compatibility

Luma's native startup, rendering and app/input discovery have been verified on rooted webOS 26.
External testing confirms compatibility with webOS 6 and newer. On webOS 26 use elevated Homebrew Channel
0.8.0-rc1+ for `lunabus.query`. Root SSH execution does not establish the normal jailed caller
permissions; check TV-menu startup, launching/reopening and remote/pointer behavior manually.

[webOS Homebrew Can I Use](https://www.webosbrew.org/develop/caniuse) lists firmware library
versions. Its [library guide](https://www.webosbrew.org/develop/guides/library-version) maps
internal releases to marketing names: 7/22, 8/23, 9/24, 10/25, 11/26. SDL-webOS's newer
[`2.30.12-webos.6`](https://github.com/webosbrew/SDL-webOS/releases/tag/release-2.30.12-webos.6)
reports hotplug verification on webOS 3.4, 4 and 10. That is subsystem evidence for a newer
prerelease than the pinned `.5` library, not a full Luma compatibility guarantee.

## Checks and CI

Rust behavior tests cover navigation, preferences, localization, rendering geometry and weather
state without a TV. `tests/` scripts exercise actual desktop framebuffers and mock HTTP responses
for navigation, persistence, pointer input, English/Dutch translations, weather limits/cache/races and
profiling. They contact no live weather APIs or television. On Linux:

```sh
pnpm format:check
pnpm check
pnpm test
pnpm assets
xvfb-run -a pnpm test:smoke
```

CI prepares checks, unit tests, native assets and the desktop binary once. Four independent
jobs run navigation/rendering, the brand gallery, mocked weather and translations in parallel,
each with its own Xvfb display, scratch preferences and diagnostic artifact. They consume a
same-run tar archive that preserves the binary's executable mode and use `LUMA_SMOKE_SKIP_BUILD=1`
to avoid compiling the same executable again. Local smoke commands still build by default.
The ARM package job runs alongside these suites using the shared assets, cross-links with a
pinned Linux SDK, inspects/normalizes the actual IPK and generates checksums/feed. The existing
**Rust checks, rendering, and native package** check remains as an aggregate that requires every
preparation, smoke and package job to succeed. It uploads release/rendering artifacts on PRs,
main-branch pushes and manual runs. `pnpm check` also validates synchronized release versions,
and `pnpm test:release` covers version synchronization and the publish gate, including the real
Changesets version command in an isolated fixture. Host CI cannot prove hardware compatibility,
small-text quality or presentation frame rate.

### PR test IPKs

`.github/workflows/pr-test-ipk.yml` runs **PR Test IPK** whenever a PR is opened, reopened or
receives new commits, including fork PRs and drafts. It automatically builds the exact PR head
commit and uploads the verified ARM IPK and `sha256sums`. One bot comment is created or updated
with the full commit hash, workflow run and artifact download link. Failed or cancelled builds
update the same comment with their status; superseded commits cannot overwrite the latest head's
comment. Downloads are GitHub artifact ZIPs, require signing in and expire after 14 days.

The workflow uses only the `opened`, `synchronize` and `reopened` PR events, without a deployment
environment or required reviewers. Each new commit cancels the previous run. It becomes active
after it is merged into the PR's base branch; reopen an existing PR to request its first build,
or rerun a workflow to rebuild the same commit.

Only the build job checks out PR code. It has read-only repository access, no persisted
checkout credentials and no shared build caches. A separate job with comment-writing permission
uses the trusted base-branch workflow and GitHub's artifact API without checking out PR code.
The package keeps the normal `com.ecklf.luma` identity and version, so installing it replaces
the existing Luma app. These builds are for manual TV verification; the ordinary CI checks still
run independently.

## Releases

Releases, the Homebrew Channel feed and in-app updates come from this fork, `Dimi3h/lg-luma`,
never from upstream `ecklf/lg-luma`. The fork's CI publishes them once GitHub Actions are enabled
in its repository settings; until the first release exists the feed URL answers 404, which the
update check treats as "no newer version" without a notice. The app ID stays `com.ecklf.luma`, so
installed builds update in place instead of appearing as a second app.

Add a changeset to feature/fix PRs that should be included in the next app release:

```sh
pnpm changeset
```

Select `lg-luma`, choose patch/minor/major and describe the change. Commit the generated file
under `.changeset/` with the PR. Documentation-only and maintenance PRs that do not need a release
can omit it. Keep the existing app version in ordinary PRs.

`.github/workflows/changeset-status.yml` adds a Changesets status check and maintains one comment
per PR, including fork PRs. It reports the requested release types or notes that a PR without a
changeset will not request an app version bump. For code or behavior changes, add a changeset
using semantic versioning: **patch** for backward-compatible fixes, **minor** for backward-compatible
features, or **major** for breaking changes. The comment is informational, so documentation-only
and maintenance PRs can still merge without a release changeset. It updates when a PR is opened,
reopened, edited, marked ready or receives new commits, and skips the generated Version Packages
PR. The workflow becomes active once it is merged into the PR's base branch. It uses
`pull_request_target` with a read-only status job and a separate comment-writing job, without
installing dependencies or running code from the PR.

After changesets merge into `main`, `.github/workflows/release-pr.yml` creates or updates the
**Version Packages** PR on `changeset-release/main`. Changesets combines the pending notes using
the highest requested bump. The custom `pnpm version:release` command updates `package.json`
and `CHANGELOG.md`, then synchronizes `appinfo.json`, the root `Cargo.toml`, the `luma` entry in
`Cargo.lock`, and the versioned IPK examples in `readme.md`. Dependency pins and supporting Rust
crate versions are preserved. The package stays private and is never published to npm.

The generated PR receives the same CI build as ordinary PRs. Since PRs created with GitHub's
built-in token do not trigger `pull_request` workflows, the release workflow explicitly dispatches
`ci.yml` for the version branch. Enable **Settings → Actions → General → Allow GitHub Actions to
create and approve pull requests** in the repository. No additional token or npm secret is needed.

Review and merge the version PR when ready to release. Only a main-branch push associated with
that merged, same-repository PR and a numeric version increase can enter the publish job. It must
also pass the existing checks, desktop smoke tests and native packaging build. Ordinary merges,
unmerged PRs and manual CI runs do not publish. To retry a failed publication, rerun the original
CI run for the merged version PR's main-branch commit.

The Actions graph now shows **Release eligibility → shared preparation → four parallel smoke
suites + ARM package → aggregate validation → Publish release and Homebrew feed**. Eligibility
runs on PRs and manual dispatches too, explicitly reporting validation-only rather than leaving
a skipped job to interpret. The **Release rollout summary** runs even when earlier jobs fail,
listing stage results, the run/artifact link, release eligibility and retry instructions.
The Release PR workflow also links the generated Version Packages PR and explains the rollout
in its summary and PR body. A version-branch dispatch validates only, while the main push after
merging is the publication candidate. Shared assets and release artifacts are always from that
same workflow run and commit, never from a previous PR build.

Publication retains the existing guards: an already-published version is skipped, a draft can be
resumed, and a tag pointing at another commit requires a new app version. `pnpm version:check`
checks synchronization without writing files. `pnpm version:sync` repairs metadata from the
current `package.json` version without calculating a bump. `pnpm version:release` is reserved for
the automated version PR.

Homebrew Channel's details page reads `packages[].shortDescription` (or `fullDescriptionUrl`),
not `manifest.appDescription`. The feed generator writes the root app metadata description into
`shortDescription` and `manifest.appDescription`. It also copies `assets/homebrew-description.html`
to `dist/description.html` and sets the package's `fullDescriptionUrl` to that version's release
asset. Homebrew Channel prefers this HTML description when the URL is present. CI uploads the
HTML alongside the feed and IPK, so the feed and its description must be published together.

Key modules: `state.rs` focus/preferences, `view.rs` geometry, `renderer.rs` GPU caches/draws,
`font.rs` lazy metrics/outlines, `vector.rs` GPU mesh upload, `platform.rs` worker/inventory,
`luna.rs` LS2, `weather*.rs` scheduling/HTTPS/cache, `storage.rs` atomic JSON, and `main.rs` SDL loop.

### Home-key routing on webOS 5/6 (#109)

`home.sh status` reports the selected `homeId` and installed Home candidates. `mounted`,
`enabled` and `bootHook` describe integration files, not a successful remote Home-key test;
`homeKeyVerified` therefore remains `null` (unknown). LG Home can be an overlay, so foreground app
identity alone is not sufficient evidence that Luma rendered or received the Home key.

If diagnostics on the affected TV establish that Home opens `com.webos.app.fullhome`, disable
existing takeover first, then explicitly select that target:

```sh
sh /var/lib/luma-home/home.sh disable
sh /media/developer/apps/usr/palm/applications/com.ecklf.luma/home.sh enable /media/developer/apps/usr/palm/applications/com.ecklf.luma com.webos.app.fullhome
```

Use the installed package directory on production installations. The selected target is saved
for boot, package reapply and restore; no input remapping or Linux key-code assumption is used.
The original `home` target remains the default. Press Home from another app to verify, then test
disable restores LG's dashboard. This is a targeted compatibility option, not confirmation of
the unreported cause of #109. The reporter's device still needs to establish which Home app
receives the key. Do not infer support for webOS 4 from this option.

### Native TV helper

The `tv-helper/` workspace crate ports the former `tv/*.cjs` operations. Its `luma-helper` binary
contains no GUI initialization, SDL dependency or persistent service. Root Home synchronizes its
splash directly through the same Rust library on the platform worker. Normal jailed launches
retain Homebrew Channel as the privilege boundary, executing the installed helper with individually
quoted arguments. The helper retains bounded file reads, combined stdout/stderr caps, timeouts,
protected application IDs and completion-based uninstall replies. `luna-send` is still used for
root-side LS2 operations; Node is no longer required by these helpers or by `tv/self-update.sh`,
which reads its two JSON fields with POSIX tools.

`home.sh` retains its explicit confirmation and filesystem lock. Enabling Home copies both that
script and the native helper into `/var/lib/luma-home`, so recovery remains available after the
source package is removed. When upgrading an existing integration from the interpreter helper,
run the packaged `home.sh enable` again to replace its copied recovery/boot files. Configurations
from the former scripts keep their method, installation and original stock manifest. Both `home`
and `fullhome` executable targets are supported; the latter requires matching native lifecycle
support from #142. Manifest takeover remains limited to webOS
10/11. The optional `tv-input` subcommand implements the #124 registration/verification contract;
its Settings integration is still tracked by that separate PR and requires `supportGIP`.

The former VM tests for interpreter code are replaced by filesystem and service fixtures in
`tv-helper/src/tests.rs`. They do not call a TV, real LS2 service or network. Host helper executables
reject TV operations; only ARM webOS builds can perform them. Use `cargo test -p luma-tv-helper`
for focused checks. The workspace tests include the helper, and ARM builds/package verification
require both native binaries with executable permissions. `tests/home-wrapper.test.mjs` runs
`home.sh` itself through absolute and relative boot-hook symlinks in a temporary root, so the copied
helper is found beside the script's target rather than the `init.d` link.

On an LG 49UN71006LB running webOS 5.6.2, a manual comparison of the same Homebrew Channel icon
request returned identical image bytes. Measured from a TV-local parent process around each
complete child invocation (startup, file reads, JSON/hex output and exit), the old Node 8.12.0
helper took a median 2.588 seconds over three samples; the native ARM helper took 0.0128 seconds
over seven samples (range 0.0120–0.0208 seconds). This is about 203 times faster for that helper
invocation, saving about 2.575 seconds. It excludes Homebrew transport and is not a measurement of
the full launcher startup or every helper operation. No memory-usage comparison was made.

Manual verification on that TV covered native package installation, Home enable/disable, the
actual HOME button from YouTube, explicit fullhome launch and normal-tile redirect, splash
synchronization, copied recovery files, protected uninstall rejection, and complete removal of a
new disposable test app through status 31. The previous build, preferences and integration policy
were restored after testing. Manifest takeover on webOS 10/11 is covered by fixtures, but was not
tested on hardware in this run; standby and cold boot were not tested.

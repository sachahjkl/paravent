# Screen savers

The screen saver runs after the chosen minutes without input, on every screen, until the mouse
moves or a key is pressed (`dialogs/mod.rs`, one overlay layer per screen). The Control Panel's
Lock screen page chooses it, shows it live in a small monitor, and holds its options.

Controller input can leave the Wayland seat idle. While a Steam game has focus and is not
minimized, drop the automatic saver's idle watch. Match `steam_app_` followed by a positive
decimal number, even in a window. Treat a focused `gamescope` window the same way.
Gamescope hides the inner game's app ID and also hosts controller navigation in Big Picture.
Track only changes to this decision: a title change must
not restart the delay. When the game loses focus or closes, a new Wayland idle notification
starts the full delay. Manual previews and the lock screen have their own triggers.

## One saver, one module

Aquarium uses the shared mesh batches for fish, moving fins, leaves, stones
and rising bubbles. Keep the object count fixed across screen resolutions.
Photos reads only a folder the user picked. Crossfade two textures, then leave
the view still until the next slide. Never change the desktop wallpaper.

Each saver is a module of `crates/shell/src/savers/`. There are three kinds:

- **A flat saver** implements `Saver`: `new(width, height, options)` for a box of that size in
  logical pixels, `step(dt)` that moves on by `dt` seconds (always its `step_time()`: 30 steps a
  second, 20 for Aurora), and `draw(sketch)` that puts all of itself into a `Sketch`, back to
  front. Sizes and speeds scale with the box, so the preview looks like the full screen.
- **A solid (3D) saver** implements `solid::Scene` (see below).
- **Clock** is a small view of its own: two lines of text and two bars, moved by its steps.
  Text is the toolkit's work, and a clock that drifts a pixel a step costs little.

`savers::view(id, width, height)` runs one in a box. The full-screen layer and the preview call
it the same way: there is one code path.

## The flat savers draw on the GPU

The flat savers first drew vector shapes into a retained `svg` tree. The toolkit rasterizes
those strokes and fills on the CPU, every step, over the whole screen: Mystify and Aurora took a
fifth of a core on two screens, the others 6 to 9 %. The 3D savers, on the GPU, took 2.5 %. So
the flat savers draw with AntiWebUI's `gpu_canvas` too (`savers/flat/`).

- **A `Sketch` is triangles, not paths.** A saver gives it a few kinds of shapes, in logical
  pixels and sRGB colours: `line` and `stroke` (a polyline with round or butt ends, a colour
  per point), `dot`, `grid` (columns of points with a colour each: a band, a curtain, a sky
  with its stops) and `rings` (an ellipse filled by a radial gradient, one ring per stop). The
  sketch makes the triangles on the CPU: a few thousand vertices a step.
- **A gradient is colours at vertices.** A linear gradient is exact along a column whose
  vertices sit at its stops; a radial gradient is exact along the radii of rings at its stops.
  Aurora's curtains take more rows than stops, so that the colour follows the bounding box of
  the curtain as the old gradient did.
- **Strokes are smoothed by their own shader, fills by 4× MSAA.** Each stroke vertex carries its
  distance from the middle line, and the fragment covers what lies within half the width, with
  half a pixel of ramp: thin lines (Mystify's, the far stars) stay smooth as they move. A line
  thinner than a pixel is drawn one pixel wide with less alpha. The edges of fills take the
  multisampling (one sample on a software renderer, as for the solid savers).
- **A polyline is one strip**, with its joins mitred: the joins of a translucent stroke (Neon's
  glow) do not overlap, so they show no beads where pieces would add up.
- **Blending is in sRGB, premultiplied**, as the `svg` renderer blended: the colours look as
  before. The canvas is cleared to transparent and the box's background (black, or Bubbles'
  dimmed screen) shows behind it.
- **Group opacity is the canvas node's opacity** (Neon's fade): a style, not a vertex alpha, so
  overlaps fade as one picture.
- **One painter draws every flat saver** (`flat/painter.rs`): one pipeline, one vertex buffer
  and one index buffer written once per step, one draw. It shares with the solid painter what
  both need (`savers/gpu.rs`): the sample count, the multisampled target and the buffers that
  grow.

Refused:

- Keeping the `svg` tree with fewer nodes: the cost is the rasterizing of the pixels, not the
  nodes.
- A shader per saver (an analytic picture in WGSL): each saver would become shader code, and the
  savers would share nothing.
- Signed-distance capsules, one instance per segment: the round ends of the pieces of a
  translucent polyline overlap and add up at each join.

## The solid savers draw in 3D

Tubes, Light tunnel and Crystals are 3D: lit, glossy solids with depth (`savers/solid/`).

- **A solid saver is a `Scene`**: the same `step(dt)` as a `Saver`, and `draw(frame)` that fills a
  `Frame`: a camera, a background that is also the fog, and instances of a few built-in meshes
  (sphere, open cylinder, hexagonal ring, polyhedra), each with a model matrix, a colour and a
  material. The saver never touches wgpu.
- **One painter draws every scene** (`solid/painter.rs`): one pipeline, one vertex buffer that
  holds all meshes, one instance buffer written once per step, one instanced draw per mesh. The
  shader lights in linear light (two lights, a Blinn-Phong highlight, a rim, an emissive part) and
  fades into the fog with distance.
- **The CPU only moves the scene**: a step builds a few hundred instances and writes them with
  one `write_buffer`. Vertices, lighting and pixels are GPU work.

## Both painters

- **A frame is drawn only when a step changed the props** (`Shot`, compared by its serial
  number: comparing the pictures would cost as much as drawing them).
- **Nothing outlives the saver**: a painter (pipeline, buffers, the multisampled targets) belongs
  to the canvas node, which goes with the layer or the Control Panel page. The device is the
  window's own; no other device or surface is made.
- **The preview is the same canvas** in the small monitor: it draws as many pixels as the box
  has, so it costs less than the full screen.

Refused: a layer surface of our own with its own wgpu device. It would duplicate what
`gpu_canvas` gives (presentation, scale, damage) and keep a second device for nothing.

## Time

`steps` in `savers/mod.rs` paces both kinds of saver. A timer sleeps until the next step is
due, then asks for one frame, and the step runs in that frame. The step stays in time with the
display, and the UI wakes once per step.

- Refused: `clock()`, a frame on every refresh of the display. Such a frame costs about as much
  as a frame that draws, so a 30-step saver paid for 60 or 144 frames a second.
- The steps count from the start time. After a long wait, as after the screens were off, at most
  four steps run to catch up. While the screens are off, no frame comes and nothing runs.
- A signal made in the view's owner tells the timer and the frame whether the view still lives.
  When the layer or the Control Panel page closes, the chain stops at its next link. Blank draws
  nothing and starts no timer.

## The savers

| id          | What it shows                                                                                        | Options  |
| ----------- | ---------------------------------------------------------------------------------------------------- | -------- |
| `blank`     | Black.                                                                                               |          |
| `aurora`    | Curtains of green, teal and violet light waving over a starry night and hills.                       |          |
| `bubbles`   | Soap bubbles that drift, wobble and bounce off the edges and each other, over the dimmed screen.     | How many |
| `clock`     | The time and the date, drifting slowly to spare the screen, with a line that fills over each minute. |          |
| `mystify`   | Two four-sided shapes whose corners bounce, with fading trails.                                      |          |
| `neon`      | Neon lines that grow on a grid, turn with rounded corners, then fade and start again.                |          |
| `ribbons`   | Wide bands of colour that curl, twist and fade behind their heads.                                   |          |
| `starfield` | Flying through stars.                                                                                | Speed    |
| `tubes`     | Glossy pipes that grow through a 3D grid with ball joints, fill it, then clear and start again.      |          |
| `tunnel`    | A flight down a winding tunnel of glowing, turning hexagonal rings.                                  |          |
| `crystals`  | Faceted jewels that turn slowly and drift toward the eye out of the dark.                            |          |

Bubbles is the only saver with a see-through backdrop. The saver's layer has the namespace
`no_blur`, so the dimmed desktop shows through it unblurred.

## Options

`settings.rs` keeps `screensaverBubbles` (6 to 36) and `screensaverStarSpeed` (1 to 4). A saver
reads them once, when it starts. The preview starts again when the saver or an option changes.

## Commands

`paravent-shell msg screensaver preview` starts the chosen saver at once, as the Preview button
does; moving the mouse ends it.

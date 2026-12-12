/**
 * Screen zoom: Super+Shift and the wheel magnify the screen around the
 * pointer, as Hyprland's cursor zoom does.
 *
 * The output is drawn into a texture, then drawn larger, so that the point
 * under the pointer stays where it is. The pointer therefore still clicks
 * what it shows. The zoom follows the pointer, and Super+Shift+wheel down to
 * 1x turns it off.
 */
import {
  COMPOSITOR,
  DefaultComposition,
  Solid,
  TextureView,
  outputLogicalSize,
  renderTexture,
  signal,
  type CompositionRenderable,
  type OutputInfo,
} from "shoji_wm";

/** Each wheel notch multiplies or divides the zoom by this. */
const STEP = 1.25;
const MAX_FACTOR = 10;

const locating = signal(false);
let lastTap = 0;
let hide: ReturnType<typeof setTimeout> | undefined;

export function enableLocator(enabled: boolean): void {
  lastTap = 0;
  if (hide !== undefined) clearTimeout(hide);
  locating.set(false);
  COMPOSITOR.key.bind(
    "locate-pointer",
    enabled ? "Ctrl" : "VoidSymbol",
    () => {
      const now = Date.now();
      if (lastTap && now >= lastTap && now - lastTap <= 420) {
        lastTap = 0;
        locating.set(true);
        if (hide !== undefined) clearTimeout(hide);
        hide = setTimeout(() => locating.set(false), 1000);
      } else lastTap = now;
    },
    enabled ? { on: "release", within: 260 } : {},
  );
}

export interface Zoom {
  marker(output: OutputInfo): CompositionRenderable | null;
  /** The output composition while zoomed, or null. */
  compose(output: OutputInfo): CompositionRenderable | null;
}

export function createZoom(): Zoom {
  const factor = signal(1);
  const centre = signal({ x: 0, y: 0 });
  const marker = signal({ x: 0, y: 0 });

  // The pointer, always: the zoom starts where the pointer is.
  let pointer = { x: 0, y: 0 };
  COMPOSITOR.event.onPointerMove((event) => {
    pointer = { x: event.position.x, y: event.position.y };
    if (locating.peek()) marker.set(pointer);
    if (factor.peek() > 1) {
      centre.set(pointer);
    }
  });

  function change(by: number): void {
    centre.set(pointer);
    const next = Math.min(MAX_FACTOR, factor.peek() * by);
    // Close to 1 is 1: the zoom is off and the output draws as usual.
    factor.set(next < 1.05 ? 1 : next);
  }

  COMPOSITOR.key.bind("zoom-in", "Super+Shift+WheelScrollUp", () =>
    change(STEP),
  );
  COMPOSITOR.key.bind("zoom-out", "Super+Shift+WheelScrollDown", () =>
    change(1 / STEP),
  );
  COMPOSITOR.key.bind("zoom-reset", "Super+Shift+0", () => factor.set(1));

  return {
    marker(output) {
      if (!locating()) return null;
      marker();
      const x = Math.round(pointer.x - output.position.x);
      const y = Math.round(pointer.y - output.position.y);
      const { width, height } = outputLogicalSize(output);
      if (x < 0 || y < 0 || x >= width || y >= height) return null;
      return (
        <>
          {[-1, 1].map((side) => {
            const dx = x + (side < 0 ? -68 : 18),
              dy = y + (side < 0 ? -68 : 18);
            return (
              <>
                <Solid
                  x={dx - 2}
                  y={y - 4}
                  width={54}
                  height={8}
                  color="#07121fff"
                />
                <Solid
                  x={x - 4}
                  y={dy - 2}
                  width={8}
                  height={54}
                  color="#07121fff"
                />
                <Solid
                  x={dx}
                  y={y - 2}
                  width={50}
                  height={4}
                  color="#ffec62ff"
                />
                <Solid
                  x={x - 2}
                  y={dy}
                  width={4}
                  height={50}
                  color="#ffec62ff"
                />
              </>
            );
          })}
        </>
      );
    },
    compose(output) {
      const scale = factor();
      if (scale <= 1) {
        return null;
      }
      const { width, height } = outputLogicalSize(output);
      const point = centre();
      // The pointer in output coordinates, kept on the output.
      const cx = Math.min(width, Math.max(0, point.x - output.position.x));
      const cy = Math.min(height, Math.max(0, point.y - output.position.y));
      const screen = renderTexture({
        key: `zoom:${output.name}`,
        content: <DefaultComposition />,
      });
      return (
        <TextureView
          texture={screen}
          x={cx - cx * scale}
          y={cy - cy * scale}
          width={width * scale}
          height={height * scale}
        />
      );
    },
  };
}

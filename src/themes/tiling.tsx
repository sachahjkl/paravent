import {
  Box,
  ClientWindow,
  COMPOSITOR,
  Label,
  WindowBorder,
  computed,
  createWindowState,
  signal,
  type ReadonlySignal,
  type WaylandWindow,
} from "shoji_wm";
import type { CompositionRenderable } from "shoji_wm/types";
import { stripLayout } from "../groups";
import { highlightShadow } from "../highlight";
import { WIN_MAXIMIZED, WIN_RECT, WIN_TILED } from "../window-manager";
import { I3_METRICS, tilingColors, type TilingState } from "./choice";
import { KFONT_TITLE } from "./modus/metrics";
import type { TabOptions } from "./tabs";

export const WIN_URGENT = createWindowState<boolean>("paravent.tiling.urgent", {
  default: false,
});

const outputs = signal(COMPOSITOR.output.current);
COMPOSITOR.event.onOutputChange(({ current }) => outputs.set(current));

interface TilingTitleProps {
  tab: WaylandWindow;
  host: WaylandWindow;
  colors: ReadonlySignal<ReturnType<typeof tilingColors>>;
  ruleWidth: ReadonlySignal<number>;
  width: ReadonlySignal<number>;
  left: ReadonlySignal<number>;
  first: boolean;
  last: boolean;
  side: number;
  shown: boolean;
  interactive: boolean;
  ghost: boolean;
  options: TabOptions;
}

function TilingTitle({
  tab,
  host,
  colors,
  ruleWidth,
  width,
  left,
  first,
  last,
  side,
  shown,
  interactive,
  ghost,
  options,
}: TilingTitleProps) {
  const rule = computed(() => ({ px: ruleWidth(), color: colors()[1] }));
  return (
    <Box
      direction="row"
      style={{
        width,
        height: I3_METRICS.caption,
        flexGrow: last ? 1 : 0,
        flexShrink: 0,
        alignItems: "stretch",
        overflow: "hidden",
        paddingLeft: first ? side : 0,
        paddingRight: last ? side : 0,
        background: computed(() => colors()[0]),
        borderTop: rule,
      }}
      onHoverChange={
        !interactive || shown
          ? undefined
          : (on) => options.onTabHover?.(tab, host, on, left(), width())
      }
      onActiveChange={
        interactive
          ? (on) => {
              if (on) {
                options.onTabHover?.(tab, host, false, left(), width());
                options.onTabPress(tab);
              }
            }
          : undefined
      }
      onMiddleClick={interactive ? () => tab.close() : undefined}
      onRightClick={ghost ? undefined : () => options.onTitleMenu(tab)}
    >
      <Box
        direction="row"
        style={{
          flexGrow: 1,
          minWidth: 0,
          alignItems: "center",
          paddingLeft: first ? 2 - side : 2,
          paddingRight: last ? 2 - side : 2,
          borderBottom: rule,
          pointerEvents: "none",
        }}
      >
        <Label
          text={tab.title}
          style={{
            color: computed(() => colors()[2]),
            fontFamily: KFONT_TITLE,
            fontSize: 12,
            textOverflow: "ellipsis",
            flexShrink: 1,
            minWidth: 0,
            pointerEvents: "none",
          }}
        />
      </Box>
    </Box>
  );
}

function titleState(
  tab: WaylandWindow,
  shown: boolean,
  grouped: boolean,
): TilingState {
  if (shown && tab.isFocused()) {
    return "focus";
  }
  if (tab.state[WIN_URGENT]()) {
    return "urgent";
  }
  return shown && grouped ? "selected" : "inactive";
}

export function tilingFrame(
  window: WaylandWindow,
  options: TabOptions,
  clientDecorated = false,
): CompositionRenderable {
  const members = options.groups.members(window.id);
  const drop = options.groups.dropOn(window.id);
  const titles = members
    .filter((id) => id !== drop?.dragged)
    .map((id) => ({ id, ghost: false }));
  if (drop) {
    titles.splice(drop.index, 0, { id: drop.dragged, ghost: true });
  }
  const grouped = members.length > 1;
  const selectedColors = computed(() =>
    tilingColors(titleState(window, true, grouped)),
  );
  const rect = window.state[WIN_RECT];
  const tabWidth = computed(
    () => stripLayout(rect().width, titles.length, I3_METRICS).width,
  );
  // ShojiWM snaps each border to its output's physical pixel grid.
  const ruleWidth = computed(
    () => 1 / (outputs()[window.output() ?? ""]?.scale ?? 1),
  );
  const side = clientDecorated ? 0 : I3_METRICS.border;
  const edge = computed(() => ({
    px: side,
    color: selectedColors()[3],
  }));
  const grab = computed(() => {
    if (clientDecorated || window.state[WIN_MAXIMIZED]()) return 0;
    return window.state[WIN_TILED]() ? 3 : 6;
  });
  const corner = computed(() => (grab() === 6 ? 16 : 0));
  return (
    <WindowBorder
      style={{ background: "#00000000", boxShadow: highlightShadow(window) }}
      // ShojiWM sends resize events from the grab band and move events from the rest of the title.
      interaction={{
        resizeHitArea: { edgePx: grab, cornerPx: corner, insetPx: grab },
      }}
    >
      <Box direction="column" style={{ flexGrow: 1 }}>
        <Box
          direction="row"
          style={{ height: I3_METRICS.caption, flexShrink: 0 }}
        >
          {titles.map(({ id, ghost }, index) => {
            const tab = id === window.id ? window : options.windowOf(id);
            if (!tab) {
              return null;
            }
            const shown = id === window.id && !ghost;
            const colors = shown
              ? selectedColors
              : computed(() =>
                  tilingColors(
                    ghost ? "inactive" : titleState(tab, false, grouped),
                  ),
                );
            return (
              <TilingTitle
                tab={tab}
                host={window}
                colors={colors}
                left={computed(() => index * tabWidth())}
                width={tabWidth}
                ruleWidth={ruleWidth}
                first={index === 0}
                last={index === titles.length - 1}
                side={side}
                shown={shown}
                interactive={grouped && !ghost}
                ghost={ghost}
                options={options}
              />
            );
          })}
        </Box>
        <Box
          direction="column"
          style={{
            flexGrow: 1,
            borderLeft: edge,
            borderRight: edge,
            borderBottom: edge,
          }}
        >
          <Box direction="column" style={{ flexGrow: 1, overflow: "hidden" }}>
            <ClientWindow />
          </Box>
        </Box>
      </Box>
    </WindowBorder>
  );
}

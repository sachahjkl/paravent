import {
  Box,
  Button,
  ClientWindow,
  COMPOSITOR,
  Image,
  Label,
  Popup,
  WindowBorder,
  computed,
  createWindowState,
  signal,
  useState,
  type ReadonlySignal,
  type WaylandWindow,
} from "shoji_wm";
import type { CompositionRenderable } from "shoji_wm/types";
import { stripLayout } from "../groups";
import { highlightShadow } from "../highlight";
import {
  WIN_MAXIMIZED,
  WIN_RECT,
  WIN_RESIZE_EDGES,
  WIN_TILED,
} from "../window-manager";
import {
  I3_BUTTON_WIDTH,
  I3_DESKTOP_METRICS,
  I3_METRICS,
  tilingColors,
  tilingMode,
  type TilingState,
} from "./choice";
import type { FrameOptions } from "./frames";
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
  endSide: number;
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
  endSide,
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
        flexGrow: last ? 1 : 0,
        flexShrink: 0,
        alignItems: "stretch",
        overflow: "hidden",
        paddingLeft: first ? side : 0,
        paddingRight: endSide,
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
          paddingRight: 2 - endSide,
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

type CaptionActions = Pick<
  FrameOptions,
  "onMinimize" | "onToggleMaximize" | "onClose"
>;

interface I3ButtonProps {
  icon: string | ReadonlySignal<string>;
  label: string | ReadonlySignal<string>;
  close?: boolean;
  onClick: () => void;
}

function I3Button({ icon, label, close = false, onClick }: I3ButtonProps) {
  const [hover, setHover] = useState(false);
  const [pressed, setPressed] = useState(false);
  const background = computed(() => {
    if (pressed()) return close ? "#8f2222" : "#ffffff42";
    if (hover()) return close ? "#b52d2d" : "#ffffff26";
    return "#00000000";
  });
  return (
    <Box
      direction="row"
      style={{
        position: "relative",
        width: I3_BUTTON_WIDTH,
        flexShrink: 0,
        alignItems: "center",
        justifyContent: "center",
        background,
      }}
    >
      <Image
        src={icon}
        style={{ width: 12, height: 12, pointerEvents: "none" }}
      />
      <Button
        onClick={onClick}
        onHoverChange={setHover}
        onActiveChange={setPressed}
        style={{
          position: "absolute",
          inset: 0,
          background: "#00000000",
        }}
      >
        <Popup trigger="hover" openDelay={600} placement="bottom" offset={4}>
          <Box style={{ background: "#222222", paddingX: 6, paddingY: 3 }}>
            <Label
              text={label}
              style={{
                color: "#ffffff",
                fontFamily: KFONT_TITLE,
                fontSize: 12,
              }}
            />
          </Box>
        </Popup>
      </Button>
    </Box>
  );
}

function I3Buttons({
  actions,
  maximized,
  rule,
  background,
}: {
  actions: CaptionActions;
  maximized: ReadonlySignal<boolean>;
  rule: ReadonlySignal<{ px: number; color: string }>;
  background: ReadonlySignal<string>;
}) {
  return (
    <Box
      direction="column"
      style={{
        width: I3_DESKTOP_METRICS.tabsRight,
        flexShrink: 0,
        paddingRight: I3_METRICS.border,
        borderTop: rule,
        background,
      }}
    >
      <Box
        direction="row"
        style={{ flexGrow: 1, alignItems: "stretch", borderBottom: rule }}
      >
        <I3Button
          icon="./assets/i3/minimize.svg"
          label="Minimize"
          onClick={actions.onMinimize}
        />
        <I3Button
          icon={computed(() =>
            maximized()
              ? "./assets/i3/restore.svg"
              : "./assets/i3/maximize.svg",
          )}
          label={computed(() => (maximized() ? "Restore" : "Maximize"))}
          onClick={actions.onToggleMaximize}
        />
        <I3Button
          icon="./assets/i3/close.svg"
          label="Close"
          close
          onClick={actions.onClose}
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
  actions: CaptionActions | null = null,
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
  const metrics = actions ? I3_DESKTOP_METRICS : I3_METRICS;
  const caption = computed(() =>
    clientDecorated && !tilingMode()
      ? I3_DESKTOP_METRICS.caption
      : window.state[WIN_MAXIMIZED]()
        ? metrics.captionMaximized
        : metrics.caption,
  );
  const tabWidth = computed(
    () => stripLayout(rect().width, titles.length, metrics).width,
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
        resizeHitArea: {
          edges: window.state[WIN_RESIZE_EDGES],
          edgePx: grab,
          cornerPx: corner,
          insetPx: grab,
        },
      }}
    >
      <Box direction="column" style={{ flexGrow: 1 }}>
        <Box
          direction="row"
          style={{ height: caption, flexShrink: 0, alignItems: "stretch" }}
        >
          {[
            ...titles.map(({ id, ghost }, index) => {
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
                  endSide={index === titles.length - 1 && !actions ? side : 0}
                  shown={shown}
                  interactive={grouped && !ghost}
                  ghost={ghost}
                  options={options}
                />
              );
            }),
            actions ? (
              <I3Buttons
                actions={actions}
                maximized={window.state[WIN_MAXIMIZED]}
                rule={computed(() => ({
                  px: ruleWidth(),
                  color: selectedColors()[1],
                }))}
                background={computed(() => selectedColors()[0])}
              />
            ) : null,
          ]}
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

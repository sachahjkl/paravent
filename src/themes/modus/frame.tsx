/**
 * The window frame of the Modus theme (metrics.ts says what it is).
 *
 * `assets/modus/frame.frag` paints the frame: the outer line, the tinted line,
 * the caption plate. The caption buttons are plates of `assets/modus/plate.frag`
 * with vector icons over them: the close button always red, the others clear
 * until the pointer is on them. An unfocused window takes the same drawing in
 * slate, its title and its icons dimmed.
 */

import {
  AppIcon,
  Box,
  Button,
  ClientWindow,
  Image,
  Label,
  Popup,
  WindowBorder,
  computed,
  paintShader,
  useState,
  type ReadonlySignal,
  type ShaderUniformVec4,
  type WaylandWindow,
} from "shoji_wm";
import type { CompositionRenderable } from "shoji_wm/types";
import type { FrameOptions } from "../frames";
import {
  WIN_MAXIMIZED,
  WIN_RESIZE_EDGES,
  WIN_TILED,
} from "../../window-manager";
import { KCOLOR, KFONT_TEXT, KFONT_TITLE, KFRAME } from "./metrics";
import { modusCaption } from "../choice";
import { captionTabs, type TabStyle } from "../tabs";
import { highlightShadow } from "../../highlight";

/** The tabs of a group, on the caption plate. */
export const KTAB: TabStyle = {
  // The shown tab: a dark plate, as the window under it, outlined on its top
  // and sides by the frame's outer line, open at its foot where it joins the
  // window. The others: no plate, their title alone, nothing between them.
  active: KCOLOR.tabShown,
  activeAway: KCOLOR.tabShownAway,
  idle: "#00000000",
  idleAway: "#00000000",
  hover: KCOLOR.tabHover,
  separator: "#00000000",
  edge: KCOLOR.outline,
  accent: "#00000000",
  accentAway: "#00000000",
  accentHeight: 0,
  light: "#00000000",
  // every tab as tall; the shown one reaches the window, over the line under
  // the caption
  top: 3,
  idleTop: 3,
  idleBottom: 1,
  ghost: KCOLOR.tabGhost,
  ghostLine: KCOLOR.tabGhostLine,
  ghostDash: 4,
  text: KCOLOR.title,
  textAway: KCOLOR.tabTextAway,
  textIdle: KCOLOR.tabText,
  textIdleAway: KCOLOR.tabTextIdleAway,
  iconIdle: 0.8,
  textGlow: null,
  fontFamily: KFONT_TITLE,
  fontSize: 12,
  radius: 0,
  closeIcon: "./assets/modus/caption/close.svg",
  closeHover: KCOLOR.closeBottom,
  closePlate: (hover, pressed) => closePlate(hover, pressed),
  tooltip: (text) => <Tooltip text={text} />,
};

/**
 * A tab's close button under the pointer, drawn as the window's: the red
 * plate in its gradient, its line of light and its seam, the gradient upside
 * down while held; nothing away from the pointer.
 */
function closePlate(
  hover: ReadonlySignal<boolean>,
  pressed: ReadonlySignal<boolean>,
) {
  const clear = colour("#00000000");
  const top = computed(() =>
    !hover()
      ? clear
      : colour(pressed() ? KCOLOR.closeBottom : KCOLOR.closeTopHover),
  );
  const bottom = computed(() =>
    !hover()
      ? clear
      : colour(pressed() ? KCOLOR.closeTop : KCOLOR.closeBottomHover),
  );
  return paintShader("./assets/modus/plate.frag", {
    uniforms: {
      top: [0, 1, 2, 3].map((i) =>
        computed(() => top()[i]),
      ) as unknown as ShaderUniformVec4,
      bottom: [0, 1, 2, 3].map((i) =>
        computed(() => bottom()[i]),
      ) as unknown as ShaderUniformVec4,
      light: computed(() => (hover() ? 0.32 : 0)),
      seam: computed(() => (hover() ? 0.55 : 0)),
    },
  });
}

/** `#rrggbbaa` to the four numbers a shader uniform takes. */
function colour(hex: string): [number, number, number, number] {
  const value = hex.replace("#", "");
  const part = (at: number) => parseInt(value.slice(at, at + 2), 16) / 255;
  return [part(0), part(2), part(4), value.length >= 8 ? part(6) : 1];
}

/** A colour uniform that is `on` or `off` as `when` says. */
function pick(
  when: ReadonlySignal<boolean>,
  on: string | (() => string),
  off: string,
): ShaderUniformVec4 {
  const a = computed(() => colour(typeof on === "string" ? on : on()));
  const b = colour(off);
  return [0, 1, 2, 3].map((i) =>
    computed(() => (when() ? a()[i] : b[i])),
  ) as unknown as ShaderUniformVec4;
}

const Tooltip = ({ text }: { text: string | ReadonlySignal<string> }) => (
  <Popup
    trigger="hover"
    openDelay={600}
    closeDelay={0}
    placement="bottom"
    offset={6}
  >
    <Box
      style={{
        background: KCOLOR.tooltip,
        paddingLeft: 8,
        paddingRight: 8,
        paddingY: 4,
        border: { px: 1, color: KCOLOR.tooltipLine },
        boxShadow: [{ y: 3, blur: 10, color: "#00000080" }],
      }}
    >
      <Label
        text={text}
        style={{
          color: KCOLOR.tooltipText,
          fontFamily: KFONT_TEXT,
          fontSize: 11.5,
        }}
      />
    </Box>
  </Popup>
);

interface ButtonProps {
  kind: string | ReadonlySignal<string>;
  width: number;
  height: ReadonlySignal<number>;
  label: string;
  focused: ReadonlySignal<boolean>;
  enabled?: ReadonlySignal<boolean>;
  close?: boolean;
  onClick: () => void;
}

/** A caption button: its plate, its icon, and a clear button over them that takes the clicks. */
const CaptionButton = ({
  kind,
  width,
  height,
  label,
  focused,
  enabled,
  close,
  onClick,
}: ButtonProps) => {
  const [hover, setHover] = useState(false);
  const [pressed, setPressed] = useState(false);
  const usable = computed(() => enabled?.() ?? true);
  const live = computed(() => usable() && focused());
  const src = computed(
    () =>
      `./assets/modus/caption/${typeof kind === "string" ? kind : kind()}.svg`,
  );
  // close: red, lighter under the pointer, its gradient upside down when held; inactive: a muted red.
  // the others: clear, a pale plate under the pointer, a dark one when held.
  const top = computed(() => {
    if (close) {
      if (!focused()) {
        return colour(KCOLOR.closeTopInactive);
      }
      if (pressed()) {
        return colour(KCOLOR.closeBottom);
      }
      return colour(hover() ? KCOLOR.closeTopHover : KCOLOR.closeTop);
    }
    if (!usable()) {
      return colour("#00000000");
    }
    if (pressed()) {
      return colour(KCOLOR.buttonPress);
    }
    return colour(hover() ? KCOLOR.buttonHover : "#00000000");
  });
  const bottom = computed(() => {
    if (close) {
      if (!focused()) {
        return colour(KCOLOR.closeBottomInactive);
      }
      if (pressed()) {
        return colour(KCOLOR.closeTop);
      }
      return colour(hover() ? KCOLOR.closeBottomHover : KCOLOR.closeBottom);
    }
    if (!usable()) {
      return colour("#00000000");
    }
    if (pressed()) {
      return colour(KCOLOR.buttonPress);
    }
    return colour(hover() ? "#ffffff0a" : "#00000000");
  });
  const plate = paintShader("./assets/modus/plate.frag", {
    uniforms: {
      top: [0, 1, 2, 3].map((i) =>
        computed(() => top()[i]),
      ) as unknown as ShaderUniformVec4,
      bottom: [0, 1, 2, 3].map((i) =>
        computed(() => bottom()[i]),
      ) as unknown as ShaderUniformVec4,
      light: computed(() =>
        close ? (focused() ? 0.32 : 0.12) : hover() && !pressed() ? 0.14 : 0,
      ),
      seam: computed(() => (close ? 0.55 : 0)),
    },
  });
  return (
    <Box style={{ position: "relative", width, height, flexShrink: 0 }}>
      <Box
        paint={plate}
        style={{
          position: "absolute",
          inset: 0,
          width,
          height,
          pointerEvents: "none",
        }}
      />
      <Box
        direction="row"
        style={{
          position: "absolute",
          inset: 0,
          width,
          height,
          alignItems: "center",
          justifyContent: "center",
          pointerEvents: "none",
        }}
      >
        <Image
          src={src}
          fit="fill"
          style={{
            width: KFRAME.glyph,
            height: KFRAME.glyph,
            opacity: computed(() =>
              live() || (close && focused()) ? 1 : 0.45,
            ),
          }}
        />
      </Box>
      <Button
        onHoverChange={setHover}
        onActiveChange={setPressed}
        onClick={() => {
          if (usable()) {
            onClick();
          }
        }}
        style={{
          position: "absolute",
          inset: 0,
          width,
          height,
          background: "#00000000",
        }}
      >
        <Tooltip text={label} />
      </Button>
    </Box>
  );
};

export function modusFrame(
  window: WaylandWindow,
  options: FrameOptions,
): CompositionRenderable {
  const focused = window.isFocused;
  const maximized = window.state[WIN_MAXIMIZED];
  const tiled = window.state[WIN_TILED];
  const grab = computed(() => (maximized() ? 0 : tiled() ? 3 : 6));
  const canMaximize = computed(() => !tiled() && window.isResizable());
  const caption = computed(() =>
    maximized() ? KFRAME.captionMaximized : KFRAME.caption,
  );
  const border = computed(() =>
    maximized() ? KFRAME.borderMaximized : KFRAME.border,
  );
  // the buttons sit on the plate: under the outer line, above the line under the caption
  const outer = computed(() => (maximized() ? 0 : 1));
  const buttonHeight = computed(() => caption() - outer() - 1);

  const paint = paintShader("./assets/modus/frame.frag", {
    uniforms: {
      radius: computed(() => (maximized() ? 0 : KFRAME.radius)),
      caption_h: caption,
      border_w: border,
      outer,
      cap_left: pick(
        focused,
        () => modusCaption().left,
        KCOLOR.captionLeftInactive,
      ),
      cap_right: pick(
        focused,
        () => modusCaption().right,
        KCOLOR.captionRightInactive,
      ),
      line_outer: pick(focused, KCOLOR.outline, KCOLOR.outlineInactive),
      line_tint: pick(focused, () => modusCaption().tint, KCOLOR.tintInactive),
      light: computed(() => (focused() ? 0.22 : 0.08)),
    },
  });

  const shadow = focused((on: boolean) =>
    on
      ? [{ y: 6, blur: 22, spread: 0, color: "#000000a6" }]
      : [{ y: 3, blur: 12, spread: 0, color: "#00000066" }],
  );

  const captionRow = (
    <Box
      direction="row"
      style={{
        height: caption,
        paddingTop: outer,
        paddingLeft: KFRAME.iconLeft,
        paddingRight: outer,
        gap: KFRAME.iconGap,
        alignItems: "center",
        flexShrink: 0,
      }}
    >
      {captionTabs(
        window,
        // down to the client: the shown tab covers the dark line under the caption
        computed(() => caption() - outer()),
        KTAB,
        options.tabs,
        KFRAME.iconGap,
        [
          <AppIcon
            icon={window.icon}
            style={{
              width: KFRAME.iconSize,
              height: KFRAME.iconSize,
              flexShrink: 0,
              opacity: focused((on: boolean) => (on ? 1 : 0.6)),
            }}
          />,
          <Label
            text={window.title}
            style={{
              color: focused((on: boolean) =>
                on ? KCOLOR.title : KCOLOR.titleInactive,
              ),
              fontFamily: KFONT_TITLE,
              fontSize: KFRAME.fontSize,
              textOverflow: "ellipsis",
              flexShrink: 1,
              minWidth: 0,
            }}
          />,
          <Box style={{ flexGrow: 1, minWidth: 0 }} />,
        ],
      )}
      {/* (the group fills the caption's height and sits at its top: the row's centring cannot push it down,
          and it stops short of the dark line under the caption) */}
      <Box
        direction="column"
        style={{
          height: computed(() => caption() - outer()),
          flexShrink: 0,
          alignItems: "start",
          justifyContent: "start",
        }}
      >
        <Box direction="row" style={{ height: buttonHeight, flexShrink: 0 }}>
          <CaptionButton
            kind="min"
            width={KFRAME.buttonWidth}
            height={buttonHeight}
            label="Minimize"
            focused={focused}
            onClick={options.onMinimize}
          />
          <CaptionButton
            kind={maximized((on: boolean) => (on ? "restore" : "max"))}
            width={KFRAME.buttonWidth}
            height={buttonHeight}
            label="Maximize"
            focused={focused}
            enabled={canMaximize}
            onClick={options.onToggleMaximize}
          />
          <CaptionButton
            kind="close"
            width={KFRAME.closeWidth}
            height={buttonHeight}
            label="Close"
            focused={focused}
            close
            onClick={options.onClose}
          />
        </Box>
      </Box>
    </Box>
  );

  return (
    <WindowBorder
      style={{
        borderRadius: computed(() => (maximized() ? 0 : KFRAME.radius)),
        boxShadow: highlightShadow(
          window,
          computed(() => (tiled() ? [] : shadow())),
        ),
        background: "#00000000",
      }}
      interaction={{
        resizeHitArea: {
          edges: window.state[WIN_RESIZE_EDGES],
          edgePx: grab,
          cornerPx: computed(() => (maximized() || tiled() ? 0 : 16)),
          insetPx: grab,
        },
      }}
    >
      <Box
        direction="column"
        paint={paint}
        style={{ flexGrow: 1, background: "#00000000" }}
      >
        {captionRow}
        <Box
          direction="column"
          style={{
            flexGrow: 1,
            paddingLeft: border,
            paddingRight: border,
            paddingBottom: border,
          }}
        >
          {/* Cropped to its place: a client's last picture, still larger while it shrinks, would spill over the frame. */}
          <Box direction="column" style={{ flexGrow: 1, overflow: "hidden" }}>
            <ClientWindow />
          </Box>
        </Box>
      </Box>
    </WindowBorder>
  );
}

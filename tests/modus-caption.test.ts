import assert from "node:assert/strict";
import { test } from "node:test";
import { modusCaptionColors } from "../src/themes/modus/metrics";

function channels(color: string) {
  return [1, 3, 5].map((offset) =>
    parseInt(color.slice(offset, offset + 2), 16),
  );
}

function luminance([red, green, blue]: number[]) {
  const linear = (channel: number) =>
    channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  return 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue);
}

test("the default, reset and invalid accents keep the original caption colors", () => {
  for (const accent of [undefined, "", "#3F7FCD", "#fff", "#zzff00", 0]) {
    assert.deepEqual(modusCaptionColors(accent), {
      left: "#3f7fcdff",
      right: "#1d3858ff",
      tint: "#2c5d93ff",
    });
  }
});

test("the three custom caption colors shade the chosen hue", () => {
  const { left, right, tint } = modusCaptionColors("#9354ce");
  for (const color of [left, right, tint]) {
    const [red, green, blue] = channels(color);
    assert.ok(blue > red && red > green);
  }
  for (const accent of ["#0f0300", "#000000", "#777777", "#ffffff"]) {
    const { left, right, tint } = modusCaptionColors(accent);
    const start = channels(left);
    const end = channels(right);
    const line = channels(tint);
    assert.ok(
      start.every((channel, i) => channel > line[i] && line[i] > end[i]),
    );
    for (const [red, green, blue] of [start, end, line]) {
      if (accent === "#0f0300") assert.ok(red > green && green > blue);
      else assert.ok(red === green && green === blue);
    }
  }
});

test("bright accents keep 4.5:1 title contrast after the shader's lift", () => {
  const title = luminance(channels("#eef5fd").map((channel) => channel / 255));
  for (const accent of [
    "#ffffff",
    "#ffff00",
    "#00ff00",
    "#00ffff",
    "#ff00ff",
  ]) {
    const { left } = modusCaptionColors(accent);
    const background = luminance(
      channels(left).map((channel) => 0.06 + (0.94 * channel) / 255),
    );
    assert.ok((title + 0.05) / (background + 0.05) >= 4.5, accent);
  }
});

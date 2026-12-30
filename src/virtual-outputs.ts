import { COMPOSITOR, type OutputInfo } from "shoji_wm";

interface VirtualOutputRule {
  appId: string;
  prefix: boolean;
  title?: string;
  fullscreen?: boolean;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function parseRule(value: unknown): VirtualOutputRule | undefined {
  if (!isRecord(value)) return;
  const { appId, title, fullscreen } = value;
  if (
    typeof appId !== "string" ||
    (title !== undefined && typeof title !== "string") ||
    (fullscreen !== undefined && typeof fullscreen !== "boolean")
  )
    return;
  const prefix = appId.endsWith("*");
  const id = prefix ? appId.slice(0, -1) : appId;
  if (!id.trim() || id.includes("*")) return;
  return {
    appId: id.toLowerCase(),
    prefix,
    title: title?.toLowerCase(),
    fullscreen,
  };
}

export function parseVirtualOutputs(
  json: string | undefined,
): ReadonlyMap<string, readonly VirtualOutputRule[]> {
  const policies = new Map<string, VirtualOutputRule[]>();
  if (!json) return policies;
  let value: unknown;
  try {
    value = JSON.parse(json);
  } catch {
    return policies;
  }
  if (!isRecord(value)) return policies;
  for (const name of Object.keys(value).sort()) {
    const policy = value[name];
    if (!name.trim() || !isRecord(policy) || !Array.isArray(policy.rules))
      continue;
    const rules = policy.rules
      .map(parseRule)
      .filter((rule) => rule !== undefined);
    if (rules.length) policies.set(name, rules);
  }
  return policies;
}

export const virtualOutputPolicies = parseVirtualOutputs(
  COMPOSITOR.env.get("PARAVENT_VIRTUAL_OUTPUTS"),
);

export function hasVirtualOutputPolicy(output: OutputInfo): boolean {
  return (
    output.make === "ShojiWM" &&
    output.model === "Headless" &&
    virtualOutputPolicies.has(output.name)
  );
}

export function matchingVirtualOutput(
  available: ReadonlyMap<string, unknown>,
  appId: string | undefined,
  title: () => string | undefined,
  fullscreen: () => boolean,
): string | undefined {
  const app = appId?.toLowerCase();
  if (!app) return;
  for (const [name, rules] of virtualOutputPolicies) {
    if (!available.has(name)) continue;
    if (
      rules.some(
        (rule) =>
          (rule.prefix ? app.startsWith(rule.appId) : app === rule.appId) &&
          (rule.title === undefined || title()?.toLowerCase() === rule.title) &&
          (rule.fullscreen === undefined || fullscreen() === rule.fullscreen),
      )
    )
      return name;
  }
}

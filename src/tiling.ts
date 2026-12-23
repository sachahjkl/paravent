import type { Rect } from "./window-manager";
import {
  type Axis,
  type Direction,
  type Gaps,
  DEFAULT_GAPS,
  directionStep,
  type Size,
  type Tile,
  type Tree,
  leaves,
  longerAxis,
  mapLeaves,
  resize,
  solve,
  split,
} from "./tiling-layout";

export interface Container {
  id: string;
  members: string[];
  desktop: number;
  minimum: Size;
  visible: boolean;
}

export const SHELL_APP_ID = "paravent-shell";

export function requiresFloating(
  appId: string | null | undefined,
  isTransient: boolean,
  title?: string | null,
): boolean {
  return (
    isTransient ||
    appId === "cliche" ||
    (appId === SHELL_APP_ID && title === "Run")
  );
}

interface Workspace {
  desktop: number;
  tree: Tree;
}

export interface TilingSnapshot {
  workspaces: Workspace[];
  members: [string, string[]][];
  floating: string[];
  admitted: string[];
}

export class TilingLayout {
  private workspaces: Workspace[] = [];
  private members = new Map<string, string[]>();
  private floating = new Set<string>();
  private admitted = new Set<string>();
  private nextAxis?: Axis;
  public gaps: Gaps = DEFAULT_GAPS;
  private included = new Map<Workspace, Map<string, Size>>();
  private projected = new Set<number>();
  // Hidden workspaces keep their last projection until reconciliation.
  public tiles = new Map<string, Tile>();

  public snapshot(): TilingSnapshot {
    return {
      workspaces: this.workspaces.map((workspace) => ({ ...workspace })),
      members: [...this.members],
      floating: [...this.floating],
      admitted: [...this.admitted],
    };
  }

  public restore(snapshot: TilingSnapshot): void {
    this.workspaces = snapshot.workspaces.map((workspace) => ({
      ...workspace,
    }));
    this.members = new Map(snapshot.members);
    this.floating = new Set(snapshot.floating);
    this.admitted = new Set(snapshot.admitted);
    this.included.clear();
    this.projected.clear();
    this.tiles.clear();
  }

  public hasSlot(id: string): boolean {
    return this.members.has(id);
  }

  public prepareSplit(axis: Axis): void {
    this.nextAxis = axis;
  }

  public setFloating(id: string, value: boolean): void {
    if (value) this.floating.add(id);
    else this.floating.delete(id);
  }

  public toggleFloating(id: string): boolean {
    // A window that did not fit already floats and can retry its slot.
    const floating = this.tiles.has(id);
    this.setFloating(id, floating);
    return floating;
  }

  public forget(id: string): void {
    this.members.delete(id);
    this.floating.delete(id);
    this.admitted.delete(id);
    this.tiles.delete(id);
    this.workspaces = this.workspaces.flatMap((workspace) => {
      const tree = mapLeaves(workspace.tree, (leaf) =>
        leaf === id ? undefined : leaf,
      );
      return tree === undefined ? [] : [{ ...workspace, tree }];
    });
  }

  public replace(from: string, to: string): void {
    if (from === to) return;
    if (this.floating.delete(from)) this.floating.add(to);
    if (this.admitted.delete(from)) this.admitted.add(to);
    this.members.delete(from);
    for (const workspace of this.workspaces) {
      workspace.tree = mapLeaves(workspace.tree, (id) =>
        id === from ? to : id,
      )!;
    }
    const tile = this.tiles.get(from);
    if (tile) {
      this.tiles.delete(from);
      this.tiles.set(to, tile);
    }
  }

  public reconcile(
    containers: Container[],
    areas: ReadonlyMap<number, Rect>,
    focused: string[],
  ): void {
    const byId = new Map(
      containers.map((container) => [container.id, container]),
    );
    const aliases = new Map(
      containers.flatMap((container) =>
        container.members.map((id) => [id, container.id] as const),
      ),
    );
    const pending = new Set(containers.map(({ id }) => id));
    const next: Workspace[] = [];
    for (const workspace of this.workspaces) {
      const tree = mapLeaves(workspace.tree, (id) => {
        const key =
          aliases.get(id) ??
          this.members
            .get(id)
            ?.map((member) => aliases.get(member))
            .find((candidate) => candidate !== undefined);
        const container = key === undefined ? undefined : byId.get(key);
        if (!container) {
          this.floating.delete(id);
          return undefined;
        }
        if (id !== container.id && this.floating.delete(id))
          this.floating.add(container.id);
        if (
          container.desktop !== workspace.desktop ||
          !pending.delete(container.id)
        )
          return undefined;
        return container.id;
      });
      if (tree === undefined) continue;
      next.push({ desktop: workspace.desktop, tree });
    }

    for (const id of pending) {
      const container = byId.get(id)!;
      const workspace = next.find((item) => item.desktop === container.desktop);
      if (!workspace) {
        next.push({ desktop: container.desktop, tree: id });
        continue;
      }
      const ids = leaves(workspace.tree);
      const sibling =
        focused
          .map((member) => aliases.get(member))
          .find(
            (candidate) =>
              candidate !== undefined &&
              ids.includes(candidate) &&
              byId.get(candidate)?.visible,
          ) ??
        [...ids].reverse().find((candidate) => byId.get(candidate)?.visible) ??
        ids[ids.length - 1];
      const area =
        this.tiles.get(sibling)?.rect ?? areas.get(container.desktop);
      const newContainer = !this.members.has(id);
      const axis =
        (newContainer ? this.nextAxis : undefined) ??
        (area ? longerAxis(area) : "width");
      if (newContainer) this.nextAxis = undefined;
      workspace.tree = mapLeaves(workspace.tree, (leaf) =>
        leaf === sibling ? split(leaf, id, axis) : leaf,
      )!;
    }
    this.workspaces = next;
    this.members = new Map(containers.map(({ id, members }) => [id, members]));
    this.tiles = new Map();
    this.included.clear();
    this.projected = new Set(areas.keys());
    for (const id of this.admitted) {
      if (!byId.has(id)) this.admitted.delete(id);
    }
    for (const workspace of next) {
      const area = areas.get(workspace.desktop);
      if (area) this.project(workspace, byId, area);
    }
  }

  public visit(
    desktop: number,
    area: Rect,
    sameOutput: boolean,
    collect: () => Container[],
  ): boolean {
    if (sameOutput && this.projected.has(desktop)) return false;
    const workspace = this.workspaces.find((item) => item.desktop === desktop);
    if (workspace) {
      for (const id of this.included.get(workspace)?.keys() ?? [])
        this.tiles.delete(id);
      const containers = new Map(collect().map((item) => [item.id, item]));
      this.project(workspace, containers, area);
    }
    this.projected.add(desktop);
    return true;
  }

  private project(
    workspace: Workspace,
    containers: ReadonlyMap<string, Container>,
    area: Rect,
  ): void {
    const ids = leaves(workspace.tree);
    const sizes = new Map<string, Size>();
    const candidates = [
      ...ids.filter((id) => this.admitted.has(id)),
      ...ids.filter((id) => !this.admitted.has(id)),
    ];
    for (const id of candidates) {
      const container = containers.get(id);
      if (container?.visible && !this.floating.has(id))
        sizes.set(id, container.minimum);
    }
    let tiles = solve(workspace.tree, area, sizes, this.gaps);
    if (!tiles) {
      const all = [...sizes];
      sizes.clear();
      tiles = new Map();
      for (const [id, minimum] of all) {
        sizes.set(id, minimum);
        const next = solve(workspace.tree, area, sizes, this.gaps);
        if (next) tiles = next;
        else sizes.delete(id);
      }
    }
    for (const id of ids) this.admitted.delete(id);
    for (const [id, tile] of tiles) {
      this.tiles.set(id, tile);
      this.admitted.add(id);
    }
    this.included.set(workspace, sizes);
  }

  public swap(first: string, second: string): void {
    for (const workspace of this.workspaces) {
      workspace.tree = mapLeaves(workspace.tree, (id) =>
        id === first ? second : id === second ? first : id,
      )!;
    }
  }

  public updateResizeMinimums(
    desktop: number,
    minimum: (members: string[], rect: Rect) => Size,
  ): void {
    for (const [workspace, sizes] of this.included) {
      if (workspace.desktop !== desktop) continue;
      for (const id of sizes.keys()) {
        const members = this.members.get(id);
        const rect = this.tiles.get(id)?.rect;
        if (members && rect) sizes.set(id, minimum(members, rect));
      }
      return;
    }
  }

  public resize(id: string, area: Rect, direction: Direction): boolean {
    for (const [workspace, sizes] of this.included) {
      if (!sizes.has(id)) continue;
      const tree = resize(
        workspace.tree,
        area,
        sizes,
        id,
        direction,
        directionStep(direction) * 24,
        this.gaps,
      );
      if (workspace.tree === tree) return false;
      workspace.tree = tree;
      return true;
    }
    return false;
  }

  public beginResize(
    id: string,
    area: Rect,
    edge: Direction,
  ): ((delta: number) => void) | undefined {
    for (const [workspace, sizes] of this.included) {
      if (!sizes.has(id)) continue;
      const { tree, desktop } = workspace;
      if (resize(tree, area, sizes, id, edge, 0, this.gaps, true) === tree)
        return undefined;
      return (delta) => {
        const current = this.workspaces.find(
          (item) => item.desktop === desktop,
        );
        if (current)
          current.tree =
            delta === 0
              ? tree
              : resize(tree, area, sizes, id, edge, delta, this.gaps, true);
      };
    }
    return undefined;
  }
}

# Opt in: nix build .#workspace-test
{
  pkgs,
  desktop,
  shell,
  shojiwm,
}: let
  # Only the TTY backend supports a second output without a connector.
  monitor = pkgs.writeText "monitor.ts" ''
    COMPOSITOR.key.bind("open-terminal", "F8", () => {
      COMPOSITOR.process.spawn({ command: "foot -m" });
    });
    COMPOSITOR.key.bind("close-restored-terminal", "F7", () => {
      const window = WINDOWS.focusedWindow();
      if (!window || window.state[WIN_TILED]()) return;
      const { width, height } = window.state[WIN_RECT]();
      if (width >= 100 && height >= 80) window.close();
    });
    COMPOSITOR.key.bind("point-at-second", "F10", () => {
      COMPOSITOR.cursor.setPosition({ output: "SECOND", anchor: "center" });
    });
    COMPOSITOR.key.bind("attach-monitor", "F11", () => {
      COMPOSITOR.output.create({ name: "SECOND", width: 1024, height: 768 });
    });
    COMPOSITOR.key.bind("detach-monitor", "F12", () => {
      COMPOSITOR.output.remove("SECOND");
    });
  '';
in
  pkgs.testers.runNixOSTest {
    name = "paravent-screen-workspaces";
    nodes.machine = {lib, ...}: {
      virtualisation = {
        cores = 4;
        memorySize = 4096;
        qemu.options = ["-vga none" "-device virtio-gpu-pci"];
      };
      hardware.graphics.enable = true;
      users.users.alice.isNormalUser = true;
      services.getty.autologinUser = "alice";
      environment.systemPackages = [shojiwm shell pkgs.socat pkgs.jq pkgs.foot pkgs.wayland-utils pkgs.grim];
      environment.loginShellInit = lib.mkAfter ''
        if [ "$(tty)" = /dev/tty1 ] && [ "$USER" = alice ]; then
          dir="$HOME/.config/shojiwm"
          mkdir -p "$dir"
          cp -r ${desktop}/. "$dir/"
          chmod -R u+w "$dir"
          cat ${monitor} >> "$dir/src/index.tsx"
          echo '{"tiling":true,"theme":"i3"}' > "$dir/settings.json"
          shojiwm-init-config
          export LIBGL_ALWAYS_SOFTWARE=1 PARAVENT_SHELL_DIR="$dir/shell"
          exec shoji_wm --tty > "$HOME/session.log" 2>&1
        fi
      '';
    };
    testScript = ''
      import json
      import shlex
      from datetime import timedelta

      machine.wait_for_unit("multi-user.target")
      limit = timedelta(seconds=45)
      socket = "/run/user/$(id -u alice)/paravent-wayland-*.sock"
      try:
          machine.wait_until_succeeds(f"test -S {socket}", timeout=limit)
      except Exception:
          print(machine.execute("tail -80 /home/alice/session.log"))
          raise

      def request(method, **params):
          message = json.dumps(dict(id=1, method=method, params=params))
          return f"echo {shlex.quote(message)} | socat -t1 - UNIX:$(echo {socket})"

      def expect(condition, tiling=True):
          query = request("layout", tiling=tiling, workspaces=True)
          test = shlex.quote('select(.event == "layout") | .payload | ' + condition)
          machine.wait_until_succeeds(f"{query} | jq -e {test}", timeout=limit)

      def select(output, index):
          machine.succeed(request("selectWorkspace", output=output, index=index) + " | jq -e 'select(.id == 1).result'")

      expect("(.outputs | map(.)) == [0]")
      machine.send_key("f11")
      expect(".outputs.SECOND == 1 and (.outputs | length) == 2")
      machine.send_key("f10")
      machine.send_key("f8")
      expect('.workspace == 1 and .occupied == [1] and .owners["1"] == "SECOND"')
      # A maximize request before the first buffer must not save an empty frame.
      expect(".outputs.SECOND == 1", tiling=False)
      machine.send_key("f7")
      expect(".occupied == []", tiling=False)
      expect(".outputs.SECOND == 1")
      machine.send_key("f8")
      expect('.workspace == 1 and .occupied == [1] and .owners["1"] == "SECOND"')
      machine.send_key("meta_l-3")
      expect(".occupied == [1] and .outputs.SECOND == 2 and (.outputs | map(.) | sort) == [0,2]")
      select("SECOND", 0)
      expect(".workspace == 0 and .outputs.SECOND == 2")
      # The next shortcut follows focus to the first screen without a mouse move.
      machine.send_key("meta_l-2")
      expect('.outputs.SECOND == 2 and .outputs[.owners["1"]] == 1 and .workspace == 1')
      machine.send_key("alt-f4")
      expect(".occupied == []")
      expect(".outputs.SECOND == 2 and .workspace == 1", tiling=False)
      machine.send_key("f10")
      machine.send_key("ctrl-meta_l-4")
      expect(".outputs.SECOND == 3 and (.outputs | map(.) | sort) == [1,3]", tiling=False)
      machine.send_key("f12")
      expect("(.outputs | map(.)) == [1]", tiling=False)

      # Use the TTY backend so the lease exercises real output globals and screencopy.
      runtime = "/run/user/$(id -u alice)"
      client = f"XDG_RUNTIME_DIR={runtime} WAYLAND_DISPLAY=$(basename $(echo {runtime}/wayland-*[0-9]))"
      info = f"{client} wayland-info"
      geometry = info + " | grep -E 'logical_|width: .* px, height:'"
      machine.succeed(geometry + " > /tmp/physical")
      for width, height, hz in [(2408, 1506, 60), (1920, 1200, 120)]:
          command = f"lease-output PRESENTATION {width} {height} {hz * 1000}"
          connect = f"socat - UNIX:$(echo {runtime}/shojiwm.wayland-*.sock)"
          cli = f"SHOJIWM_SOCKET=$(echo {runtime}/shojiwm.wayland-*.sock) shoji_wm --virtual-output"
          hold = f"{cli} PRESENTATION {width} {height} {hz * 1000}"
          machine.succeed("systemd-run --unit=lease --collect -p RuntimeMaxSec=90 /run/current-system/sw/bin/bash -lc " + shlex.quote(hold))
          mode = f"width: {width} px, height: {height} px, refresh: {hz}.000 Hz"
          machine.wait_until_succeeds(f"{info} | grep -F '{mode}'", timeout=limit)
          machine.succeed(f"echo {command} | {connect} | grep '^error:'")
          # A second owner can capture its own output without taking over the first.
          capture = 'test "$SHOJIWM_OUTPUT" = PREVIEW && grim -o "$SHOJIWM_OUTPUT" -t ppm /tmp/preview.ppm'
          machine.succeed(f"{client} {cli} PREVIEW 800 600 60000 -- timeout 15 bash -c {shlex.quote(capture)}")
          machine.succeed("head -c 64 /tmp/preview.ppm | grep -aF '800 600'")
          machine.wait_until_succeeds(f"{info} | grep -F '{mode}' && ! {info} | grep -F PREVIEW", timeout=limit)
          machine.succeed(f"{client} timeout 15 grim -o PRESENTATION -t ppm /tmp/stream.ppm")
          machine.succeed(f"head -c 64 /tmp/stream.ppm | grep -aF '{width} {height}'")
          machine.succeed("systemctl stop lease")
          machine.wait_until_succeeds(geometry + " | diff -u /tmp/physical -", timeout=limit)
    '';
  }

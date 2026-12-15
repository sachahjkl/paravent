# The log-on screen end to end, in VMs, through nixosModules.greeter:
#
#   - machine: greetd starts the greeter's Hyprland, which starts
#     `paravent-shell greeter`; the password is typed; the session starts
#     once that Hyprland has left, and the session chosen is kept;
#   - fallback: the log-on screen dies before any log-on; greetd then shows
#     its text log-on, which starts the default session;
#   - family: select the second account and verify its session and next log-on.
#   - stalled: the client never draws, then text log-on starts.
{
  pkgs,
  module,
  tracedModule,
  stalledModule,
}: let
  # A session that only leaves a mark, and only when its arguments reach it
  # whole, as uwsm's do: greetd joins the command's words before its shell
  # splits them.
  session = id: name:
    (pkgs.writeTextDir "share/wayland-sessions/${id}.desktop" ''
      [Desktop Entry]
      Name=${name}
      Exec=${pkgs.writeShellScript id ''
        [ "$*" = "start -e ${id}.desktop" ] || exit 1
        printf '%s:%s\n' "$(id -un)" ${id} > /tmp/session-started
        exec sleep infinity
      ''} start -e ${id}.desktop
      DesktopNames=Marker
      Type=Application
    '')
    // {providedSessions = [id];};

  node = {
    multiple ? false,
    trace ? false,
    stalled ? false,
    inheritedTrace ? false,
  }: {
    imports = [
      (
        if stalled
        then stalledModule
        else if trace
        then tracedModule
        else module
      )
    ];
    system.stateVersion = "26.11";
    virtualisation = {
      memorySize = 3072;
      cores = 2;
      qemu.options = ["-vga none" "-device virtio-gpu-pci${pkgs.lib.optionalString trace ",xres=1920,yres=1080"}"];
    };
    users.users =
      {
        alice = {
          isNormalUser = true;
          password = "secret1";
          description = "Alice Liddell";
        };
      }
      // pkgs.lib.optionalAttrs multiple {
        bob = {
          isNormalUser = true;
          password = "second";
          description = "Bob Builder";
        };
      };
    environment.sessionVariables.WAYLAND_DEBUG = pkgs.lib.mkIf inheritedTrace "client";
    environment.systemPackages = [pkgs.jq];
    services.displayManager.sessionPackages =
      [(session "marker" "Marker")]
      ++ pkgs.lib.optional multiple (session "second" "Second");
    systemd.tmpfiles.rules = pkgs.lib.optionals multiple [
      "d /var/lib/greeter/.local 0700 greeter - -"
      "d /var/lib/greeter/.local/state 0700 greeter - -"
      "d /var/lib/greeter/.local/state/paravent 0700 greeter - -"
      "C /var/lib/greeter/.local/state/paravent/greeter.json 0600 greeter - - ${pkgs.writeText "greeter-choices" (builtins.toJSON {
        account = "alice";
        sessions = {
          alice = "marker";
          bob = "second";
        };
      })}"
    ];
    services.paravent-greeter = {
      enable = true;
      users = ["alice"] ++ pkgs.lib.optional multiple "bob";
      defaultSession = "marker";
      mainScreen = pkgs.lib.mkIf trace "Virtual-1";
      monitors = pkgs.lib.optionals trace [
        {
          output = "GREETER-TEST";
          mode = "1920x1080";
          position = "1536x0";
          scale = 1.875;
        }
      ];
      keyboard = {
        numLock = true;
        repeatRate = 37;
        repeatDelay = 310;
      };
    };
    fonts.packages = [pkgs.inter];
  };
in
  pkgs.testers.runNixOSTest {
    name = "paravent-greeter";
    enableOCR = true;
    nodes = {
      machine = node {trace = true;};
      fallback = node {inheritedTrace = true;};
      family = node {multiple = true;};
      stalled = node {stalled = true;};
    };

    testScript = ''
      from datetime import timedelta
      import os

      # The driver runs three OCR processes per screenshot in parallel.
      os.environ["OMP_THREAD_LIMIT"] = "1"

      greeter_up = "pgrep -u greeter -f 'paravent-shell greeter'"
      compositor = "pgrep -u greeter -x 'Hyprland|[.]Hyprland-wrapp'"
      choices = "/var/lib/greeter/.local/state/paravent/greeter.json"

      def wait_for_greetd(node):
          node.wait_for_unit("greetd.service")
          node.fail("command -v Hyprland")

      def text_login(node):
          node.wait_until_succeeds("pgrep -u greeter -x agreety", timeout=timedelta(seconds=60))
          node.fail(compositor)
          node.fail(greeter_up)
          node.wait_until_tty_matches("1", "login:", timeout=timedelta(seconds=30))
          node.fail("systemctl is-active paravent-login")
          node.send_chars("alice\n")
          node.wait_until_tty_matches("1", "assword", timeout=timedelta(seconds=30))
          node.send_chars("secret1\n")
          node.wait_for_file("/tmp/session-started", timeout=timedelta(seconds=60))

      # The log-on screen logs on.
      wait_for_greetd(machine)
      machine.wait_until_succeeds(greeter_up, timeout=timedelta(seconds=120))
      machine.wait_for_text("Alice", timeout=timedelta(seconds=90))
      machine.wait_until_succeeds(
          "grep -Fx presented /run/user/$(id -u greeter)/paravent-greeter.*/presented",
          timeout=timedelta(seconds=15),
      )
      machine.wait_until_succeeds(
          "journalctl -b -t paravent-greeter --no-pager | grep -Eq 'wl_keyboard[@#][0-9]+\\.repeat_info\\(37, 310\\)'",
          timeout=timedelta(seconds=15),
      )
      machine.screenshot("greeter")
      hyprctl = "runuser -u greeter -- env XDG_RUNTIME_DIR=/run/user/$(id -u greeter) ${pkgs.hyprland}/bin/hyprctl -i 0"
      cursor_env = "tr '\\0' '\\n' < /proc/$(pgrep -u greeter -o -f '[p]aravent-shell greeter')/environ"
      machine.succeed(f"{cursor_env} | grep -Fx XCURSOR_THEME=Adwaita")
      machine.succeed(f"{cursor_env} | grep -Fx XCURSOR_SIZE=32")
      for scale in (1.25, 1.875):
          machine.succeed(
              f"""{hyprctl} eval 'hl.config({{cursor={{no_hardware_cursors=1}}}})
              hl.monitor({{output="", mode="1920x1080", position="0x0", scale={scale}}})
              hl.dispatch(hl.dsp.cursor.move({{x=80, y=80}}))' | grep -x ok"""
          )
          machine.wait_until_succeeds(
              f"{hyprctl} -j monitors | jq -e '.[0].scale == {scale}'",
              timeout=timedelta(seconds=15),
          )
          machine.screenshot(f"greeter-cursor-{scale}.png")
      # Add a second output without restarting the greeter.
      machine.succeed(
          f"""{hyprctl} eval 'hl.monitor({{output="", mode="1920x1080", position="0x0", scale=1.25}})' | grep -x ok"""
      )
      machine.succeed(f"{hyprctl} output create headless GREETER-TEST | grep -x ok")
      machine.wait_until_succeeds(
          f"""{hyprctl} -j monitors | jq -e 'any(.[]; .name == "GREETER-TEST" and .x == 1536 and .y == 0 and .scale == 1.875 and .width == 1920 and .height == 1080)'""",
          timeout=timedelta(seconds=15),
      )
      machine.wait_until_succeeds(
          f"""{hyprctl} -j layers | jq -e '."GREETER-TEST" | .. | objects | select(.namespace? == "paravent-greeter")'""",
          timeout=timedelta(seconds=15),
      )
      machine.succeed(f"{hyprctl} output remove GREETER-TEST | grep -x ok")
      machine.wait_until_fails(
          f"""{hyprctl} -j monitors | jq -e 'any(.[]; .name == "GREETER-TEST")'""",
          timeout=timedelta(seconds=15),
      )
      # The keypad sends a digit without a Num Lock keypress.
      machine.send_chars("secret")
      machine.send_key("kp_1")
      machine.send_key("ret")
      machine.wait_for_file("/tmp/session-started", timeout=timedelta(seconds=60))
      machine.wait_until_fails(compositor, timeout=timedelta(seconds=30))
      # The marker session has no compositor. The console must still animate.
      machine.wait_until_succeeds("journalctl -u paravent-login -b | grep 'Login frame displayed'", timeout=timedelta(seconds=15))
      frame = machine.succeed("sha256sum /dev/fb0").split()[0]
      machine.wait_until_fails(f"sha256sum /dev/fb0 | grep -q {frame}", timeout=timedelta(seconds=5))
      machine.screenshot("transition")
      machine.succeed("chvt 2")
      machine.wait_until_fails("systemctl is-active paravent-login", timeout=timedelta(seconds=5))
      machine.succeed("systemctl show paravent-login -p Result | grep -x Result=success")
      # The session chosen is kept for the next log-on.
      machine.succeed(f"jq -e '.account == \"alice\" and .sessions.alice == \"marker\"' {choices}")
      machine.shutdown()

      # A log-on screen that dies gives way to the text log-on.
      wait_for_greetd(fallback)
      fallback.wait_until_succeeds(greeter_up, timeout=timedelta(seconds=120))
      fallback.succeed("pkill -KILL -u greeter -f 'paravent-shell greeter'")
      text_login(fallback)

      # A compositor crash cannot leave the greeter waiting for its display.
      fallback.succeed("rm /tmp/session-started; pkill -TERM -u alice -x sleep")
      fallback.wait_until_succeeds(greeter_up, timeout=timedelta(seconds=90))
      fallback.succeed(f"kill -KILL $({compositor})")
      text_login(fallback)
      fallback.fail("journalctl -b -t paravent-greeter -o cat | grep -Eq 'wl_keyboard[#@][0-9]+\\.'")
      fallback.shutdown()

      # A live client that never creates a surface must time out too.
      wait_for_greetd(stalled)
      text_login(stalled)
      stalled.succeed("journalctl -b -t paravent-greeter -o cat | grep -Fxq 'Test greeter is waiting without a frame'")
      stalled.succeed("journalctl -b -t paravent-greeter -o cat | grep -Fxq 'Timed out waiting for the first frame'")
      stalled.fail("pgrep -u greeter -f '[s]leep infinity'")
      stalled.shutdown()

      wait_for_greetd(family)
      family.wait_for_text("Bob Builder", timeout=timedelta(seconds=120))
      family.send_key("right")
      family.send_key("ret")
      family.wait_for_text("Second", timeout=timedelta(seconds=30))
      family.send_key("esc")
      family.wait_for_text("Choose an account", timeout=timedelta(seconds=30))
      family.send_key("tab")
      family.send_key("tab")
      family.send_key("ret")
      family.wait_for_text("Second", timeout=timedelta(seconds=30))
      family.send_chars("second\n")
      family.wait_until_succeeds("grep -qx bob:second /tmp/session-started", timeout=timedelta(seconds=60))
      family.succeed(f"jq -e '.account == \"bob\" and .sessions.alice == \"marker\" and .sessions.bob == \"second\"' {choices}")

      # Start a new greeter and use Enter without moving the selection.
      family.succeed("rm /tmp/session-started; pkill -TERM -u bob -x sleep")
      family.wait_for_text("Choose an account", timeout=timedelta(seconds=120))
      family.send_key("ret")
      family.wait_for_text("Second", timeout=timedelta(seconds=30))
      family.send_chars("second\n")
      family.wait_until_succeeds("grep -qx bob:second /tmp/session-started", timeout=timedelta(seconds=60))
    '';
  }

# The log-on screen end to end, in VMs, through nixosModules.greeter:
#
#   - machine: greetd starts the greeter's Hyprland, which starts
#     `paravent-shell greeter`; the password is typed; the session starts
#     once that Hyprland has left, and the session chosen is kept;
#   - fallback: the log-on screen dies before any log-on; greetd then shows
#     its text log-on, which starts the default session.
{
  pkgs,
  module,
}: let
  # A session that only leaves a mark, and only when its arguments reach it
  # whole, as uwsm's do: greetd joins the command's words before its shell
  # splits them.
  session =
    (pkgs.writeTextDir "share/wayland-sessions/marker.desktop" ''
      [Desktop Entry]
      Name=Marker
      Exec=${pkgs.writeShellScript "marker" ''
        [ "$*" = "start -e marker.desktop" ] || exit 1
        touch /tmp/session-started
        exec sleep infinity
      ''} start -e marker.desktop
      DesktopNames=Marker
      Type=Application
    '')
    // {providedSessions = ["marker"];};

  node = {
    imports = [module];
    system.stateVersion = "26.11";
    virtualisation = {
      memorySize = 3072;
      cores = 2;
      qemu.options = ["-vga none" "-device virtio-gpu-pci"];
    };
    hardware.graphics.enable = true;
    users.users.alice = {
      isNormalUser = true;
      password = "secret1";
      description = "Alice Liddell";
    };
    programs.hyprland.enable = true;
    environment.sessionVariables.WAYLAND_DEBUG = "client";
    services.displayManager.sessionPackages = [session];
    services.paravent-greeter = {
      enable = true;
      user = "alice";
      defaultSession = "marker";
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
      machine = node;
      fallback = node;
    };

    testScript = ''
      from datetime import timedelta

      greeter_up = "pgrep -u greeter -f 'paravent-shell greeter'"

      # The log-on screen logs on.
      machine.wait_for_unit("greetd.service")
      machine.wait_until_succeeds(greeter_up, timeout=timedelta(seconds=120))
      machine.wait_for_text("Alice", timeout=timedelta(seconds=90))
      machine.wait_until_succeeds(
          "journalctl -b -t paravent-greeter --no-pager | grep -Eq 'wl_keyboard[@#][0-9]+\\.repeat_info\\(37, 310\\)'",
          timeout=timedelta(seconds=15),
      )
      machine.screenshot("greeter")
      # The keypad sends a digit without a Num Lock keypress.
      machine.send_chars("secret")
      machine.send_key("kp_1")
      machine.send_key("ret")
      machine.wait_for_file("/tmp/session-started", timeout=timedelta(seconds=60))
      machine.wait_until_fails("pgrep -u greeter -x Hyprland", timeout=timedelta(seconds=30))
      # The marker session has no compositor. The console must still animate.
      machine.wait_until_succeeds("journalctl -u paravent-login -b | grep 'Login frame displayed'", timeout=timedelta(seconds=15))
      frame = machine.succeed("sha256sum /dev/fb0").split()[0]
      machine.wait_until_fails(f"sha256sum /dev/fb0 | grep -q {frame}", timeout=timedelta(seconds=5))
      machine.screenshot("transition")
      machine.succeed("chvt 2")
      machine.wait_until_fails("systemctl is-active paravent-login", timeout=timedelta(seconds=5))
      machine.succeed("systemctl show paravent-login -p Result | grep -x Result=success")
      # The session chosen is kept for the next log-on.
      machine.succeed("grep -qx marker /var/lib/greeter/.local/state/paravent/last-session")

      # A log-on screen that dies gives way to the text log-on.
      fallback.wait_for_unit("greetd.service")
      fallback.wait_until_succeeds(greeter_up, timeout=timedelta(seconds=120))
      fallback.succeed("pkill -KILL -u greeter -f 'paravent-shell greeter'")
      fallback.wait_until_succeeds("pgrep -u greeter -x agreety", timeout=timedelta(seconds=60))
      fallback.wait_until_tty_matches("1", "login:", timeout=timedelta(seconds=30))
      fallback.fail("systemctl is-active paravent-login")
      fallback.send_chars("alice\n")
      fallback.wait_until_tty_matches("1", "assword", timeout=timedelta(seconds=30))
      fallback.send_chars("secret1\n")
      fallback.wait_for_file("/tmp/session-started", timeout=timedelta(seconds=60))
    '';
  }

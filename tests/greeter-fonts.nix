# Opt in: nix build .#greeter-fonts-test
{
  pkgs,
  module,
  checkBounds ? true,
}: let
  fontFiles = pkgs.buildEnv {
    name = "paravent-greeter-test-fonts";
    pathsToLink = ["/share/fonts"];
    paths =
      (with pkgs; [
        dejavu_fonts
        open-sans
        noto-fonts-cjk-sans
        noto-fonts-cjk-serif
        noto-fonts-color-emoji
      ])
      ++ (with pkgs.nerd-fonts; [
        _0xproto
        caskaydia-cove
        comic-shanns-mono
        commit-mono
        departure-mono
        fantasque-sans-mono
        fira-code
        fira-mono
        geist-mono
        iosevka
        jetbrains-mono
        lilex
        martian-mono
        monaspace
        recursive-mono
        victor-mono
        zed-mono
      ]);
  };
  fontconfig = pkgs.writeText "greeter-fonts.conf" ''
    <?xml version="1.0"?>
    <!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
    <fontconfig>
      <dir>/mnt/greeter-fonts/files</dir>
      <cachedir>/mnt/greeter-fonts/cache</cachedir>
    </fontconfig>
  '';
  accepted = pkgs.writeShellScript "greeter-fonts-password-accepted" ''
    if [ "$PAM_USER" = alice ]; then ${pkgs.coreutils}/bin/date +%s%N > /run/greeter-fonts/accepted; fi
  '';
  processExit = pkgs.writeText "greeter-fonts-process-exit.py" ''
    import os
    import select
    import sys
    import time
    from pathlib import Path

    with open("/run/greeter-fonts/exited", "w") as result:
        fd = os.pidfd_open(int(sys.argv[1]))
        Path("/run/greeter-fonts/watching").touch()
        if not select.select([fd], [], [], 40)[0]:
            raise TimeoutError("The greeter compositor did not exit")
        result.write(str(time.time_ns()))
  '';
in
  pkgs.testers.runNixOSTest {
    name = "paravent-greeter-fonts";
    nodes.machine = {lib, ...}: {
      imports = [module];
      system.stateVersion = "26.11";
      systemd = {
        defaultUnit = lib.mkForce "graphical.target";
        settings.Manager.DefaultIOAccounting = true;
        services.greetd.unitConfig.ConditionPathExists = "/run/greeter-fonts/start";
        tmpfiles.rules = ["d /run/greeter-fonts 0777 root root - -"];
      };
      virtualisation = {
        cores = 4;
        memorySize = 6144;
        emptyDiskImages = [8192];
        qemu.options = ["-vga none" "-device virtio-gpu-pci"];
      };
      users.users.alice = {
        isNormalUser = true;
        password = "font-test";
      };
      services.paravent = {
        enable = true;
        users = ["alice"];
        environment = {
          FONTCONFIG_FILE = "${fontconfig}";
          SHOJI_LABEL_DEBUG = "1";
          SHOJI_LOG_DIR = "/home/alice/shoji-logs";
        };
        programs = lib.genAttrs ["taskManager" "fileManager" "clipboard" "screenCapture"] (_: {package = null;});
      };
      services.paravent-greeter = {
        enable = true;
        defaultSession = "shojiwm-uwsm";
        startupTimeout = lib.mkIf (!checkBounds) 45;
      };
      environment.sessionVariables = {
        FONTCONFIG_FILE = "${fontconfig}";
        LIBGL_ALWAYS_SOFTWARE = "1";
        GALLIUM_DRIVER = "llvmpipe";
        WGPU_BACKEND = "gl";
      };
      environment.systemPackages = [pkgs.e2fsprogs pkgs.fontconfig pkgs.python3];
      security.pam.services.greetd.rules.auth.measurement = {
        order = 20000;
        control = "optional";
        modulePath = "${pkgs.pam}/lib/security/pam_exec.so";
        args = ["quiet" "${accepted}"];
      };
    };

    testScript = ''
      import json
      from datetime import timedelta

      def counters(pid):
          status = machine.succeed(f"grep -E '^(VmRSS|VmHWM|RssAnon|RssFile):' /proc/{pid}/status")
          io = machine.succeed(f"grep -E '^(rchar|read_bytes):' /proc/{pid}/io")
          return {key: int(value.split()[0]) for key, value in (line.split(":") for line in (status + io).splitlines())}

      def journal_time(message):
          entries = machine.succeed("journalctl -b -o json --no-pager -g 'pam_unix[(]greetd:session[)]'")
          for line in entries.splitlines():
              entry = json.loads(line)
              if message in entry.get("MESSAGE", ""):
                  return int(entry["__REALTIME_TIMESTAMP"]) * 1000
          raise AssertionError(f"Missing journal message: {message}")

      machine.wait_for_unit("graphical.target")
      machine.fail("systemctl is-active --quiet greetd")
      # Use a guest block disk. Reads from the shared Nix store do not appear
      # in the guest scope's block I/O counters.
      machine.succeed(
          "mkfs.ext4 -q /dev/vdb; mkdir -p /mnt/greeter-fonts; "
          "mount /dev/vdb /mnt/greeter-fonts; mkdir /mnt/greeter-fonts/files /mnt/greeter-fonts/cache; "
          "cp -RL ${fontFiles}/share/fonts/. /mnt/greeter-fonts/files/; "
          "FONTCONFIG_FILE=${fontconfig} fc-cache -f"
      )
      face_count = int(machine.succeed("FONTCONFIG_FILE=${fontconfig} fc-list | wc -l"))
      assert face_count >= 700, f"Only {face_count} font faces in the fixture"
      font_bytes = int(machine.succeed("du -sb /mnt/greeter-fonts/files | cut -f1"))
      assert font_bytes >= 3_000_000_000, f"Only {font_bytes} font bytes in the fixture"
      machine.succeed("sync; echo 3 > /proc/sys/vm/drop_caches; touch /run/greeter-fonts/start; systemctl start greetd")
      marker = "/run/user/$(id -u greeter)/paravent-greeter.*/presented"
      machine.wait_until_succeeds(f"grep -Fx presented {marker}", timeout=timedelta(seconds=50))
      greeter = machine.succeed("pgrep -u greeter -x '[.]shoji_wm-unwra'").strip()
      machine.wait_until_succeeds(
          f"for task in /proc/{greeter}/task/*; do "
          'if grep -Fxq shojiwm-async-a "$task/comm" 2>/dev/null; then grep -q futex "$task/wchan"; exit; fi; '
          "done; exit 1",
          timeout=timedelta(seconds=15),
      )
      greeter_stats = counters(greeter)
      shell = machine.succeed("pgrep -u greeter -o -f '[p]aravent-shell greeter'").strip()
      shell_stats = counters(shell)
      greeter_uid = machine.succeed("id -u greeter").strip()
      greeter_cgroup = machine.succeed(f"sed -n 's/^0:://p' /proc/{greeter}/cgroup").strip()
      assert greeter_cgroup.endswith(".scope"), greeter_cgroup
      scope = f"/sys/fs/cgroup{greeter_cgroup}"
      scope_memory = int(machine.succeed(f"cat {scope}/memory.peak"))
      disk = machine.succeed("lsblk -dn -o MAJ:MIN /dev/vdb").strip()
      io_stats = machine.succeed(f"cat {scope}/io.stat")
      font_disk_reads = 0
      for line in io_stats.splitlines():
          device, *fields = line.split()
          if device == disk:
              font_disk_reads = int(dict(field.split("=") for field in fields)["rbytes"])
      socket = f"/run/user/{greeter_uid}/wayland-1"
      clock = machine.succeed(
          "python3 -c 'import json, os, sys, time;"
          " now = time.time_ns(); boot = time.clock_gettime_ns(time.CLOCK_BOOTTIME);"
          " start = int(open(\"/proc/\" + sys.argv[1] + \"/stat\").read().rsplit(\")\", 1)[1].split()[19]);"
          " print(json.dumps({\"start\": now - boot + start * 10**9 // os.sysconf(\"SC_CLK_TCK\"),"
          " \"socket\": os.stat(sys.argv[2]).st_mtime_ns, \"frame\": os.stat(sys.argv[3]).st_mtime_ns}))' "
          f"{greeter} {socket} {marker}"
      )
      times = json.loads(clock)
      machine.succeed(f"systemd-run --unit=greeter-font-exit-monitor ${pkgs.python3}/bin/python3 ${processExit} {greeter}")
      machine.wait_for_file("/run/greeter-fonts/watching")
      machine.send_chars("font-test\n")
      machine.wait_until_succeeds("test -s /run/greeter-fonts/exited", timeout=timedelta(seconds=30))
      desktop_socket = "/run/user/$(id -u alice)/wayland-1"
      machine.wait_until_succeeds(f"test -S {desktop_socket}", timeout=timedelta(seconds=45))
      socket_time = int(machine.succeed(
          "python3 -c 'import os, sys; print(os.stat(sys.argv[1]).st_mtime_ns)' " + desktop_socket
      ))
      accepted = int(machine.succeed("cat /run/greeter-fonts/accepted"))
      process_exit = int(machine.succeed("cat /run/greeter-fonts/exited"))
      closed = journal_time("session closed for user greeter")
      opened = journal_time("session opened for user alice")
      exit_ms = (process_exit - accepted) / 1e6
      handoff_ms = (opened - closed) / 1e6
      print("FONT_MEASUREMENT " + json.dumps({
          "faces": face_count, "fontBytes": font_bytes, "scopeFontDiskReads": font_disk_reads,
          "scopeMemoryPeak": scope_memory, "compositor": greeter_stats, "shell": shell_stats,
          "socketMs": (times["socket"] - times["start"]) / 1e6, "frameMs": (times["frame"] - times["start"]) / 1e6,
          "acceptedToCompositorExitMs": exit_ms, "acceptedToGreeterPamCloseMs": (closed - accepted) / 1e6,
          "greeterPamCloseToUserPamOpenMs": handoff_ms,
          "acceptedToDesktopSocketMs": (socket_time - accepted) / 1e6,
      }), flush=True)
      ${pkgs.lib.optionalString checkBounds ''
        # A socket alone does not show that the authenticated desktop works.
        runtime = "/run/user/$(id -u alice)"
        desktop = f"runuser -u alice -- env XDG_RUNTIME_DIR={runtime} WAYLAND_DISPLAY=wayland-1"
        machine.wait_until_succeeds(f"test -S {runtime}/paravent-shell.wayland-1.sock", timeout=timedelta(seconds=30))
        machine.succeed(
            "systemd-run --unit=paravent-desktop-probe --uid=alice "
            f"--setenv=XDG_RUNTIME_DIR=\"{runtime}\" --setenv=WAYLAND_DISPLAY=wayland-1 "
            "${pkgs.foot}/bin/foot -o csd.preferred=server -T 'Desktop iii WWW 日本語' ${pkgs.coreutils}/bin/sleep infinity"
        )
        machine.wait_until_succeeds(
            "grep -F 'label debug: rendered label buffer' /home/alice/shoji-logs/latest.log "
            "| grep -F 'text=Desktop iii WWW 日本語 rect='",
            timeout=timedelta(seconds=30),
        )
        machine.succeed(f"{desktop} ${pkgs.grim}/bin/grim /tmp/paravent-desktop.png")
        machine.copy_from_machine("/tmp/paravent-desktop.png")

        assert font_disk_reads < 32 * 1024**2, f"Greeter read {font_disk_reads} bytes from the font disk"
        assert 0 < exit_ms < 200, f"Greeter compositor exit took {exit_ms:.1f} ms"
        assert 0 <= handoff_ms < 200, f"greetd session handoff took {handoff_ms:.1f} ms"
      ''}
      machine.shutdown()
    '';
  }

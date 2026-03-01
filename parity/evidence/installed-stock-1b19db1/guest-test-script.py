from datetime import timedelta

machine.start()
machine.wait_for_console_text("Reached target.*Multi-User System", timeout=1200)
machine.wait_for_unit("multi-user.target")
assert machine.succeed("systemctl show -p Result --value register-nix-paths.service").strip() == "success"
machine.succeed('nix-store --check-validity "$(dirname "$(dirname "$(readlink -f /run/current-system/sw/bin/multifunplayer)")")"')
machine.succeed("test -x /run/current-system/sw/bin/multifunplayer")
assert "dialout" in machine.succeed("id -nG mfp-test").split()
assert "dialout" not in machine.succeed("id -nG unrelated").split()
machine.succeed("test -x /nix/store/8jgwa9fn1syc727lqdbgj8zg4sa9andl-xvfb-run-1+g87f6705/bin/xvfb-run && test -r /nix/store/83mdfmpc06jd7d212967idkyvdbim9cf-source/smoke_plugin_x11.py")

user = (
    "/nix/store/8x4c8zah3fbnyckaic4sskjbw7d2y98n-util-linux-2.42.4-bin/bin/runuser -u mfp-test -- env LP_NUM_THREADS=2 "
    "VK_ICD_FILENAMES=/nix/store/x6c8ff2w13g4s2xr5bw2algpn7sb2k2f-mesa-26.3.0/share/vulkan/icd.d/lvp_icd.x86_64.json "
)
desktop = (
    "/nix/store/8jgwa9fn1syc727lqdbgj8zg4sa9andl-xvfb-run-1+g87f6705/bin/xvfb-run -a -s '-screen 0 1280x1024x24' "
    "/nix/store/lgxwdnb7bf4lgvncxfy940adpxzx9fiz-python3-3.14.10-env/bin/python "
)

failures = []

def exercise(name: str, script: str, args: str, output: str, artifact: str, session: str = "") -> None:
    with subtest(name):
        result, log = machine.execute(
            user + session + desktop + f"/nix/store/83mdfmpc06jd7d212967idkyvdbim9cf-source/{script} --binary /run/current-system/sw/bin/multifunplayer "
            f"{args} --output {output}", timeout=timedelta(minutes=30)
        )
        print(log)
        status, _ = machine.execute(f"test -d {output}")
        if status == 0:
            machine.copy_from_machine(output, artifact)
        if result:
            failures.append(f"{name}: exit {result}")

exercise("Native GPUI MPC HTTP peer fixture through serial TCode", "smoke_mpc_x11.py",
         "--timeout 180", "/tmp/mfp-mpc-smoke", "native-mpc")

exercise("Native chapter and bookmark shortcuts through mpv and Serial", "smoke_marker_shortcuts_x11.py",
         "--timeout 180", "/tmp/mfp-marker-shortcuts", "native-marker-shortcuts")

exercise("Native focused Wayland keyboard through C# shortcuts", "smoke_keyboard_wayland.py",
         "--timeout 180 --weston /nix/store/b22bl06ir9qpdf9vjdr8fihfvda2jdk8-weston-16.0.0/bin/weston", "/tmp/mfp-keyboard-wayland", "native-keyboard-wayland")

assert not failures, "\n".join(failures)

import json
import os
import sys
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

sys.path.insert(0, "/tmp/mfp-media-nav-review.yOiXv9")
from protocol_probe import ProtocolPeer
from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_websocket_x11 import prepare_view
from smoke_x11 import Controls, wait_for_window_manager

binary, output, mode, injection = sys.argv[1:]
output=Path(output)
with tempfile.TemporaryDirectory(prefix="mfp-polled-first-serial-") as temporary, ExitStack() as stack:
    base=Path(temporary)
    config=base/"config"
    endpoint=base/"mpv.sock"
    media=create_media(base,"blocked first serial.wav")
    media.with_suffix(".funscript").write_text(json.dumps({
        "actions": [{"at": i*2000, "pos": value}
                    for i,value in enumerate((20,80,50,20,50))],
    }))
    serial=SerialProbe(config,output,firmware="TCode v0.4")
    stack.callback(serial.close)
    stack.callback(serial.save)
    settings_path=config/"multifunplayer/settings.json"
    settings=json.loads(settings_path.read_text())
    settings.update(
        source_visible=True, mpv_endpoint=str(endpoint), mpv_auto_start=False,
        auto_skip={"enabled":False,"offset":0.0},
        motion={"L0":{"auto_home_enabled":False,"interpolation":"step"}},
    )
    for axis,limits in settings["serial"]["axes"].items():
        limits.update(enabled=axis=="L0",minimum=0.3,maximum=0.7)
    settings["serial"].update(visible=True, expanded=True, update_mode="polled",
                              cubic_moves=True, additional_polled_duration_ms=0.0)
    settings_path.write_text(json.dumps(settings))
    runtime=base/"runtime"
    runtime.mkdir(mode=0o700)
    env=dict(os.environ,XDG_CONFIG_HOME=str(config),XDG_RUNTIME_DIR=str(runtime))
    mark,release=base/"first-write",base/"writable"
    stack.callback(release.touch)
    app_env=dict(env,LD_PRELOAD=injection,MFP_REVIEW_PTY=serial.path,
                 MFP_REVIEW_PRESSURE_MARK=str(mark),MFP_REVIEW_PRESSURE_RELEASE=str(release))
    if mode=="partial":
        app_env["MFP_REVIEW_PRESSURE_PARTIAL"]="1"
    stack.enter_context(process(["openbox","--sm-disable"],env,output/"wm.log"))
    wait_for_window_manager(15)
    peer=ProtocolPeer(endpoint)
    stack.callback(peer.close)
    stack.callback(peer.save,output/"peer-timeline.json")
    app=stack.enter_context(process([binary],app_env,output/"app.log"))
    controls=Controls(set(),16)
    stack.callback(controls.display.close)
    header=prepare_view(controls)
    wait=controls.wait

    def frames():
        serial.count()
        with serial.lock:
            return [entry["data"] for entry in serial.frames]

    controls.click(25,header+36)
    wait(lambda: frames()==["D1\n"],"serial version query")
    wait(lambda: SerialProbe.status(controls,header,True),"serial Connected")
    controls.click(25,99)
    wait(controls.connected,"media socket connected")
    assert peer.connected.wait(2)
    controls.screenshot().save(output/"connected-before-first.png")
    axis_y=header+164
    axis_x=28
    max_x=252
    if mode in ("disable","range"):
        check_image=controls.screenshot()
        candidates=[
            y for y in range(header+140,header+195)
            if check_image.getpixel((22,y))==(113,135,146) and check_image.getpixel((24,y))==(113,135,146)
        ]
        if candidates:
            axis_y=candidates[len(candidates)//2]
        (output/"coordinates.json").write_text(json.dumps({"header":header,"axis_y":axis_y}))
    if mode=="range":
        controls.click(max_x,axis_y)
        time.sleep(0.12)
        controls.replace_text("55")
        time.sleep(0.12)
        controls.screenshot().save(output/"staged-maximum.png")

    peer.emit(("pause","yes"),("path",str(media)),("duration",30.0),("time-pos",0.0))
    deadline=time.monotonic()+5
    while not mark.is_file():
        assert time.monotonic()<deadline
        time.sleep(.002)
    began=time.monotonic()
    assert frames()==["D1\n"]
    if mode in ("expiry","seek","partial"):
        if mode=="seek":
            peer.connection.sendall(b'{"event":"seek"}\n')
        peer.emit(("time-pos",4.1))
        wait(lambda: controls.seeked(4.1,30.0),"new segment reaches desktop before write release")
    elif mode=="smooth":
        peer.emit(("time-pos",0.2))
        time.sleep(.075)
    elif mode=="disable":
        primary=(113,135,146)
        assert controls.screenshot().getpixel((22,axis_y))==primary
        controls.click(axis_x,axis_y)
        controls.move(585,header)
        wait(lambda: controls.screenshot().getpixel((22,axis_y))!=primary,
             "axis visibly disabled before write release")
    elif mode=="range":
        controls.press("Return")
        time.sleep(.07)
    else:
        raise ValueError(mode)
    release.touch()
    release_age=time.monotonic()-began
    assert release_age<.195, release_age
    time.sleep(.32)
    assert SerialProbe.status(controls,header,True), "connection timed out instead of guarded decision"
    after=frames()
    if mode=="disable":
        controls.screenshot().save(output/"disabled-after-write-released.png")
        controls.click(axis_x,axis_y)
        controls.move(585,header)
        wait(lambda: controls.screenshot().getpixel((22,axis_y))==(113,135,146),"axis visibly reenabled")
    if mode in ("range","disable","smooth"):
        peer.connection.sendall(b'{"event":"seek"}\n')
        peer.emit(("time-pos",4.1))
        wait(lambda: len(frames())>len(after),"fresh observed move after intervention")
    controls.screenshot().save(output/"before-close.png")
    controls.close()
    wait(lambda: app.poll() is not None,"normal application exit")
    assert app.returncode==0
    final=frames()
    settings=json.loads(settings_path.read_text())["serial"]["axes"]["L0"]
    required_after={
        "smooth":["L06199I2000\n"],
        "expiry":["L03800I2000\n"],
        "seek":["L03800I2000\n"],
        "partial":["L06199I2000\n","L03800I2000\n"],
        "disable":[],
        "range":[],
    }[mode]
    if mode=="range":
        assert settings["maximum"]==0.55, settings
        assert final[-1]=="L03500I2000\n", final
    assert not serial.tail, serial.tail
    result={"mode":mode,"frames_released_after_pressure":after[1:],"all_frames":final,
            "passed":after[1:]==required_after,"release_seconds":release_age,"axis_settings":settings}
    (output/"results.json").write_text(json.dumps(result,indent=2)+"\n")
    print(json.dumps(result))
    assert result["passed"],result

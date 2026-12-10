"""Compare video codecs on the same pictures at the same bit rate (tools/perf/media/README.md).

Each sequence is written once by the bench (`video_codec_bench generate`, the engine's own BGRA
to I420 conversion) or read from a y4m file. The engine's VP8 (all three simulcast layers, and the
top layer alone) runs through `video_codec_bench vp8`; the other encoders run through FFmpeg with
real-time settings close to what WebRTC uses. Every decoded result is scored by
`video_codec_bench score` (luma PSNR on every picture, SSIMULACRA2 on a sample), so all codecs
are measured by the same code.

Standard library only:

    python -I tools/perf/media/codec_compare.py --bench <video_codec_bench> --work <temp dir> \
        [--only camera-fourpeople,screen-text-scroll-1080] [--codecs vp8-engine,vp9,...]
"""

import argparse
import json
import os
import re
import subprocess
import sys
import time

FRAMES = 150
SSIMULACRA2_EVERY = 15
# Pictures left out of the quality figures (the first keyframe and rate control start).
WARMUP = 0

# name: (scene or y4m, size, engine kind, top layer's asked bit rate in kbit/s)
SEQUENCES = {
    "camera-fourpeople": ("y4m:FourPeople_1280x720_60.y4m", "1280x720", "camera", 1500),
    "camera-synthetic": ("camera-synthetic", "1280x720", "camera", 1500),
    "screen-text-scroll-1080": ("screen-text-scroll", "1920x1080", "screen-1080", 5000),
    "screen-static-cursor-1080": ("screen-static-cursor", "1920x1080", "screen-1080", 5000),
    "screen-video-window-1080": ("screen-video-window", "1920x1080", "screen-1080", 5000),
    "screen-text-scroll-1440": ("screen-text-scroll", "2560x1440", "screen-1440", 8000),
    "screen-video-window-1440": ("screen-video-window", "2560x1440", "screen-1440", 8000),
}


def ffmpeg_encoders(kbps, is_screen):
    """FFmpeg encoders in real-time, constant-rate modes, one layer, 30 fps, no B-frames."""
    rate = f"{kbps}k"
    half_second = f"{kbps // 2}k"
    vpx_rate = ["-b:v", rate, "-minrate", rate, "-maxrate", rate, "-lag-in-frames", "0"]
    content = ["-tune-content", "screen"] if is_screen else []
    return {
        # Sanity check: FFmpeg's libvpx with the engine's settings (vp8_shim.c).
        "vp8-ffmpeg": ["-c:v", "libvpx", "-deadline", "realtime", "-cpu-used", "6", "-threads", "4",
                       "-undershoot-pct", "100", "-overshoot-pct", "15", "-error-resilient", "1",
                       "-static-thresh", "100" if is_screen else "1",
                       "-screen-content-mode", "1" if is_screen else "0", *vpx_rate],
        # libwebrtc's VP9 real-time profile: speed 7 to 9, row multithreading, cyclic refresh.
        "vp9": ["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-row-mt", "1",
                "-tile-columns", "2", "-threads", "4", "-aq-mode", "3", "-error-resilient", "1",
                *content, *vpx_rate],
        "av1-aom": ["-c:v", "libaom-av1", "-usage", "realtime", "-cpu-used", "8", "-row-mt", "1",
                    "-tiles", "2x2", *content, *vpx_rate],
        "av1-svt": ["-c:v", "libsvtav1", "-preset", "10", "-b:v", rate,
                    "-svtav1-params", "rtc=1:rc=2" + (":scm=1" if is_screen else "")],
        "h264-x264": ["-c:v", "libx264", "-profile:v", "baseline", "-preset", "veryfast",
                      "-tune", "zerolatency", "-b:v", rate, "-maxrate", rate, "-bufsize", half_second],
        "h264-amf": ["-c:v", "h264_amf", "-usage", "lowlatency", "-rc", "cbr", "-b:v", rate,
                     "-maxrate", rate, "-bufsize", half_second, "-bf", "0",
                     "-profile:v", "constrained_baseline"],
        "h264-mf": ["-pix_fmt", "nv12", "-c:v", "h264_mf", "-hw_encoding", "1",
                    "-rate_control", "cbr", "-b:v", rate],
        "av1-amf": ["-c:v", "av1_amf", "-usage", "lowlatency", "-rc", "cbr", "-b:v", rate,
                    "-maxrate", rate, "-bufsize", half_second],
    }


HARDWARE_DECODABLE = {"vp9", "av1-aom", "av1-svt", "h264-x264", "h264-amf", "h264-mf", "av1-amf"}


def run(command, **kwargs):
    return subprocess.run(command, check=True, capture_output=True, **kwargs)


def benchmark_times(stderr):
    """FFmpeg's `-benchmark` line: user + system CPU seconds and real seconds."""
    match = re.search(rb"bench: utime=([\d.]+)s stime=([\d.]+)s rtime=([\d.]+)s", stderr)
    if not match:
        return None, None
    return float(match[1]) + float(match[2]), float(match[3])


def score(bench, reference, decoded_command):
    decoder = subprocess.Popen(decoded_command, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    scorer = run([bench, "score", "--y4m", reference, "--frames", str(FRAMES), "--distorted", "-",
                  "--ssimulacra2-every", str(SSIMULACRA2_EVERY), "--warmup", str(WARMUP)], stdin=decoder.stdout)
    decoder.wait()
    return json.loads(scorer.stdout)


def main():
    global FRAMES, WARMUP
    parser = argparse.ArgumentParser()
    parser.add_argument("--bench", required=True)
    parser.add_argument("--work", required=True, help="a temporary directory for y4m and streams")
    parser.add_argument("--sources", help="where FourPeople_1280x720_60.y4m is", default=None)
    parser.add_argument("--only", default=None)
    parser.add_argument("--codecs", default=None)
    parser.add_argument("--rates", default="1", help="fractions of the asked rate, e.g. 1,0.5")
    parser.add_argument("--keep", action="store_true", help="keep the y4m files")
    parser.add_argument("--frames", type=int, default=FRAMES)
    parser.add_argument("--warmup", type=int, default=WARMUP, help="pictures not scored, e.g. 60")
    arguments = parser.parse_args()
    FRAMES, WARMUP = arguments.frames, arguments.warmup
    os.makedirs(arguments.work, exist_ok=True)
    names = arguments.only.split(",") if arguments.only else list(SEQUENCES)
    for name in names:
        source, size, kind, asked = SEQUENCES[name]
        reference = os.path.join(arguments.work, f"{name}.y4m")
        if not os.path.exists(reference):
            generate = [arguments.bench, "generate", "--size", size, "--frames", str(FRAMES)]
            if source.startswith("y4m:"):
                path = os.path.join(arguments.sources or arguments.work, source[4:])
                generate += ["--y4m", path, "--y4m-step", "2"]
            else:
                generate += ["--scene", source]
            with open(reference, "wb") as output:
                subprocess.run(generate, check=True, stdout=output)
        is_screen = kind.startswith("screen")
        for fraction in [float(value) for value in arguments.rates.split(",")]:
            kbps = int(asked * fraction)
            results = []
            # The engine's rate is fixed by its source kind: it runs at the asked rate only.
            if fraction == 1 and (not arguments.codecs or "vp8-engine" in arguments.codecs):
                for layers, label in [("h", "vp8-engine-top"), ("q,l,h", "vp8-engine-simulcast")]:
                    output = run([arguments.bench, "vp8", "--y4m", reference, "--kind", kind,
                                  "--frames", str(FRAMES), "--layers", layers,
                                  "--ssimulacra2-every", str(SSIMULACRA2_EVERY), "--warmup", str(WARMUP)])
                    report = json.loads(output.stdout)
                    top = next(layer for layer in report["layers"] if layer["layer"] == "High")
                    results.append({
                        "codec": label, "kbps": top["mean_kbps"],
                        "all_layers_kbps": sum(layer["mean_kbps"] for layer in report["layers"]),
                        "encode_cpu_ms": report["encode_cpu_ms_per_frame"],
                        "encode_wall_ms_p50": report["encode_wall_ms"]["p50"],
                        "encode_wall_ms_p95": report["encode_wall_ms"]["p95"],
                        "decode_ms_p50": top["decode_ms"]["p50"],
                        "psnr_y": top["psnr_y_db"]["mean"], "ssimulacra2": top["ssimulacra2"]["mean"],
                        "keyframe_bytes": [k["bytes"] for k in top["keyframes"]],
                    })
            for codec, options in ffmpeg_encoders(kbps, is_screen).items():
                if arguments.codecs and codec not in arguments.codecs.split(","):
                    continue
                stream = os.path.join(arguments.work, f"{name}-{codec}-{kbps}.mkv")
                try:
                    encoded = run(["ffmpeg", "-hide_banner", "-y", "-benchmark", "-i", reference,
                                   *options, "-frames:v", str(FRAMES), "-f", "matroska", stream])
                except subprocess.CalledProcessError as error:
                    print(f"{name} {codec}: encoder failed: {error.stderr[-300:]!r}", file=sys.stderr)
                    continue
                cpu, wall = benchmark_times(encoded.stderr)
                stream_bytes = os.path.getsize(stream)
                software = run(["ffmpeg", "-hide_banner", "-benchmark", "-threads", "2", "-i", stream,
                                "-f", "null", "-"])
                decode_cpu, decode_wall = benchmark_times(software.stderr)
                hardware_cpu = hardware_wall = None
                if codec in HARDWARE_DECODABLE:
                    try:
                        hardware = run(["ffmpeg", "-hide_banner", "-benchmark", "-hwaccel", "d3d11va",
                                        "-hwaccel_output_format", "d3d11", "-i", stream, "-f", "null", "-"])
                        hardware_cpu, hardware_wall = benchmark_times(hardware.stderr)
                    except subprocess.CalledProcessError:
                        pass
                quality = score(arguments.bench, reference,
                                ["ffmpeg", "-hide_banner", "-i", stream, "-f", "yuv4mpegpipe",
                                 "-pix_fmt", "yuv420p", "-strict", "-1", "-"])
                results.append({
                    "codec": codec, "kbps": stream_bytes * 8 / (FRAMES / 30) / 1000,
                    "encode_cpu_ms": cpu * 1000 / FRAMES if cpu is not None else None,
                    "encode_wall_ms_mean": wall * 1000 / FRAMES if wall is not None else None,
                    "decode_sw_cpu_ms": decode_cpu * 1000 / FRAMES if decode_cpu is not None else None,
                    "decode_hw_cpu_ms": hardware_cpu * 1000 / FRAMES if hardware_cpu is not None else None,
                    "decode_hw_wall_ms": hardware_wall * 1000 / FRAMES if hardware_wall is not None else None,
                    "psnr_y": quality["psnr_y_db"]["mean"], "ssimulacra2": quality["ssimulacra2"]["mean"],
                })
                os.remove(stream)
            print(json.dumps({"sequence": name, "asked_kbps": kbps, "at": time.strftime("%H:%M:%S"),
                              "results": results}), flush=True)
        if not arguments.keep:
            os.remove(reference)


if __name__ == "__main__":
    main()

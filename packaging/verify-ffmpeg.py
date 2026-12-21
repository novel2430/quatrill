#!/usr/bin/env python3
"""Verify a bundled private FFmpeg executable without relying on libavdevice/lavfi.

Exercises the exact audio (f32le PCM + legacy ID3v2.3 WAV), artwork (PNG -> RGBA PAM),
and video (multi-frame AVI -> filtergraph -> RGBA PAM stream) decode paths used by
quatrill-media.
"""
from __future__ import annotations

import math
import pathlib
import struct
import subprocess
import sys
import tempfile
import wave


def run_ffmpeg(ffmpeg: str, args: list[str]) -> bytes:
    proc = subprocess.run(
        [ffmpeg, *args],
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    if proc.returncode != 0:
        err = proc.stderr.decode("utf-8", errors="replace").strip()
        raise SystemExit(
            f"FAIL: ffmpeg exited with {proc.returncode} for args {args!r}:\n{err}"
        )
    return proc.stdout


def parse_pam_frames(data: bytes) -> list[tuple[dict[str, str], bytes]]:
    frames: list[tuple[dict[str, str], bytes]] = []
    pos = 0
    total = len(data)
    while pos < total:
        if data[pos:].startswith(b"P7\n"):
            header_start = pos + 3
        elif data[pos:].startswith(b"P7\r\n"):
            header_start = pos + 4
        else:
            raise SystemExit(
                f"FAIL: expected PAM P7 header at byte {pos}, got {data[pos:pos + 16]!r}"
            )
        end_lf = data.find(b"ENDHDR\n", header_start)
        end_crlf = data.find(b"ENDHDR\r\n", header_start)
        candidates = [(i, 7) for i in (end_lf,) if i != -1] + [
            (i, 8) for i in (end_crlf,) if i != -1
        ]
        if not candidates:
            raise SystemExit(f"FAIL: unterminated PAM header at byte {pos}")
        end_idx, marker_len = min(candidates, key=lambda pair: pair[0])
        header_text = data[header_start:end_idx].decode("ascii")
        fields: dict[str, str] = {}
        for line in header_text.splitlines():
            line = line.strip()
            if not line or line.startswith("#"):
                continue
            key, _, val = line.partition(" ")
            fields[key] = val.strip()
        width = int(fields["WIDTH"])
        height = int(fields["HEIGHT"])
        depth = int(fields["DEPTH"])
        maxval = int(fields["MAXVAL"])
        bytes_per_sample = 1 if maxval < 256 else 2
        payload_len = width * height * depth * bytes_per_sample
        payload_start = end_idx + marker_len
        payload_end = payload_start + payload_len
        if payload_end > total:
            raise SystemExit(
                f"FAIL: truncated PAM payload (need {payload_len}, have {total - payload_start})"
            )
        frames.append((fields, data[payload_start:payload_end]))
        pos = payload_end
    return frames


def write_sine_wav(path: pathlib.Path, rate: int = 44100, duration: float = 0.25) -> None:
    count = int(rate * duration)
    samples = bytearray()
    for i in range(count):
        v = int(0.5 * 32767 * math.sin(2.0 * math.pi * 440.0 * i / rate))
        samples.extend(struct.pack("<h", v))
    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(rate)
        wf.writeframes(bytes(samples))


def prepend_id3v23(src: pathlib.Path, dst: pathlib.Path) -> None:
    payload = src.read_bytes()
    assert payload[:4] == b"RIFF" and payload[8:12] == b"WAVE"
    text = b"\x00Quatrill legacy fixture"
    frame = b"TIT2" + len(text).to_bytes(4, "big") + b"\x00\x00" + text
    body = frame.ljust(4184, b"\x00")
    size = bytes((len(body) >> shift) & 0x7F for shift in (21, 14, 7, 0))
    tag = b"ID3\x03\x00\x00" + size + body
    dst.write_bytes(tag + payload)


def write_uncompressed_avi(
    path: pathlib.Path, width: int, height: int, fps: int, bgr_colors: list[tuple[int, int, int]]
) -> None:
    """Write a minimal valid 24-bit uncompressed BI_RGB RIFF/AVI."""
    assert (width * 3) % 4 == 0, "width*3 must be 4-byte aligned"
    frame_size = width * height * 3
    num_frames = len(bgr_colors)
    usec_per_frame = int(1_000_000 / fps)

    def chunk(fourcc: bytes, body: bytes) -> bytes:
        pad = b"\x00" if len(body) % 2 == 1 else b""
        return fourcc + struct.pack("<I", len(body)) + body + pad

    def list_chunk(list_type: bytes, body: bytes) -> bytes:
        return chunk(b"LIST", list_type + body)

    # MainAVIHeader (56 bytes)
    avih = struct.pack(
        "<14I",
        usec_per_frame,  # dwMicroSecPerFrame
        frame_size * fps,  # dwMaxBytesPerSec
        0,  # dwPaddingGranularity
        0x10,  # dwFlags (AVIF_HASINDEX)
        num_frames,  # dwTotalFrames
        0,  # dwInitialFrames
        1,  # dwStreams
        frame_size,  # dwSuggestedBufferSize
        width,  # dwWidth
        height,  # dwHeight
        0,
        0,
        0,
        0,
    )

    # AVIStreamHeader (56 bytes)
    strh = struct.pack(
        "<4s4sIHHIIIIIIII4h",
        b"vids",  # fccType
        b"DIB ",  # fccHandler
        0,  # dwFlags
        0,  # wPriority
        0,  # wLanguage
        0,  # dwInitialFrames
        1,  # dwScale
        fps,  # dwRate
        0,  # dwStart
        num_frames,  # dwLength
        frame_size,  # dwSuggestedBufferSize
        0,  # dwQuality
        0,  # dwSampleSize
        0,
        0,
        width,
        height,
    )

    # BITMAPINFOHEADER (40 bytes)
    strf = struct.pack(
        "<IiiHHIIiiII",
        40,  # biSize
        width,
        height,
        1,  # biPlanes
        24,  # biBitCount
        0,  # biCompression = BI_RGB
        frame_size,
        0,
        0,
        0,
        0,
    )

    strl = list_chunk(b"strl", chunk(b"strh", strh) + chunk(b"strf", strf))
    hdrl = list_chunk(b"hdrl", chunk(b"avih", avih) + strl)

    movi_items = bytearray()
    idx1_entries = bytearray()
    offset = 4  # relative to 'movi'
    for b, g, r in bgr_colors:
        raw = bytes((b, g, r)) * (width * height)
        c = chunk(b"00dc", raw)
        movi_items.extend(c)
        idx1_entries.extend(struct.pack("<4sIII", b"00dc", 0x10, offset, len(raw)))
        offset += len(c)

    movi = list_chunk(b"movi", bytes(movi_items))
    idx1 = chunk(b"idx1", bytes(idx1_entries))
    riff_body = b"AVI " + hdrl + movi + idx1
    path.write_bytes(b"RIFF" + struct.pack("<I", len(riff_body)) + riff_body)


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit(f"Usage: {sys.argv[0]} FFMPEG_BIN SAMPLE_PNG")
    ffmpeg = sys.argv[1]
    sample_png = pathlib.Path(sys.argv[2])
    if not sample_png.is_file():
        raise SystemExit(f"FAIL: missing sample PNG: {sample_png}")

    # 1. Version and LGPL check.
    run_ffmpeg(ffmpeg, ["-version"])
    license_out = run_ffmpeg(ffmpeg, ["-L"]).decode("utf-8", errors="replace")
    if "lesser general public license" not in license_out.lower():
        raise SystemExit("FAIL: expected LGPL license text from ffmpeg -L")

    with tempfile.TemporaryDirectory(prefix="quatrill-ffmpeg-verify-") as tmp:
        root = pathlib.Path(tmp)

        # 2. Audio PCM decode + ID3v2.3-prefixed WAV regression check.
        wav_path = root / "sine.wav"
        id3_wav_path = root / "id3-sine.wav"
        write_sine_wav(wav_path)
        prepend_id3v23(wav_path, id3_wav_path)

        pcm_plain = run_ffmpeg(
            ffmpeg,
            [
                "-nostdin",
                "-v",
                "error",
                "-y",
                "-i",
                str(wav_path),
                "-map",
                "0:a:0",
                "-vn",
                "-sn",
                "-dn",
                "-ac",
                "2",
                "-ar",
                "48000",
                "-f",
                "f32le",
                "pipe:1",
            ],
        )
        pcm_id3 = run_ffmpeg(
            ffmpeg,
            [
                "-nostdin",
                "-v",
                "error",
                "-y",
                "-i",
                str(id3_wav_path),
                "-map",
                "0:a:0",
                "-vn",
                "-sn",
                "-dn",
                "-ac",
                "2",
                "-ar",
                "48000",
                "-f",
                "f32le",
                "pipe:1",
            ],
        )
        if len(pcm_plain) < 80_000 or len(pcm_plain) % 8 != 0:
            raise SystemExit(f"FAIL: unexpected PCM byte length: {len(pcm_plain)}")
        if pcm_plain != pcm_id3:
            raise SystemExit("FAIL: ID3v2.3-prefixed WAV decoded differently from plain WAV")
        floats = struct.unpack(f"<{len(pcm_plain) // 4}f", pcm_plain)
        if not any(abs(x) > 0.05 for x in floats):
            raise SystemExit("FAIL: decoded audio PCM appears silent")
        print(f"PASS: audio PCM + ID3v2.3 WAV decode ({len(pcm_plain)} bytes)")

        # 3. Artwork PNG decode (exercises zlib + PNG decoder + PAM RGBA output) without mutating source.
        png_before = sample_png.read_bytes()
        art_pam = run_ffmpeg(
            ffmpeg,
            [
                "-nostdin",
                "-v",
                "error",
                "-y",
                "-i",
                str(sample_png),
                "-map",
                "0:v:0",
                "-frames:v",
                "1",
                "-vf",
                "scale=w='min(1024,iw)':h='min(1024,ih)':force_original_aspect_ratio=decrease",
                "-pix_fmt",
                "rgba",
                "-c:v",
                "pam",
                "-f",
                "image2pipe",
                "pipe:1",
            ],
        )
        if sample_png.read_bytes() != png_before:
            raise SystemExit("FAIL: PNG input file was modified during decode")
        art_frames = parse_pam_frames(art_pam)
        if len(art_frames) != 1:
            raise SystemExit(f"FAIL: expected 1 artwork PAM frame, got {len(art_frames)}")
        art_hdr, art_px = art_frames[0]
        if (
            art_hdr.get("WIDTH") != "256"
            or art_hdr.get("HEIGHT") != "256"
            or art_hdr.get("DEPTH") != "4"
            or art_hdr.get("TUPLTYPE") != "RGB_ALPHA"
        ):
            raise SystemExit(f"FAIL: unexpected artwork PAM header: {art_hdr}")
        if not any(art_px[3::4]):
            raise SystemExit("FAIL: decoded artwork PNG has all-zero alpha")
        print(f"PASS: artwork PNG -> RGBA PAM decode ({art_hdr['WIDTH']}x{art_hdr['HEIGHT']})")

        # 4. Multi-frame video decode via the production filtergraph.
        avi_path = root / "video.avi"
        write_uncompressed_avi(
            avi_path,
            width=16,
            height=8,
            fps=30,
            bgr_colors=[
                (0, 0, 255),  # frame 0: pure red
                (255, 0, 0),  # frame 1: pure blue
                (0, 255, 0),  # frame 2: pure green
            ],
        )
        vid_pam = run_ffmpeg(
            ffmpeg,
            [
                "-nostdin",
                "-v",
                "error",
                "-y",
                "-threads",
                "2",
                "-filter_threads",
                "1",
                "-i",
                str(avi_path),
                "-map",
                "0:v:0",
                "-an",
                "-sn",
                "-dn",
                "-vf",
                "setpts=PTS-STARTPTS,fps=30:start_time=0,scale=64:64,setsar=1",
                "-frames:v",
                "2",
                "-pix_fmt",
                "rgba",
                "-c:v",
                "pam",
                "-threads",
                "1",
                "-fps_mode",
                "passthrough",
                "-f",
                "image2pipe",
                "pipe:1",
            ],
        )
        vid_frames = parse_pam_frames(vid_pam)
        if len(vid_frames) != 2:
            raise SystemExit(f"FAIL: expected 2 video PAM frames, got {len(vid_frames)}")
        for idx, (hdr, px) in enumerate(vid_frames):
            if (
                hdr.get("WIDTH") != "64"
                or hdr.get("HEIGHT") != "64"
                or hdr.get("DEPTH") != "4"
                or hdr.get("TUPLTYPE") != "RGB_ALPHA"
            ):
                raise SystemExit(f"FAIL: unexpected video frame {idx} PAM header: {hdr}")
            if any(a != 255 for a in px[3::4]):
                raise SystemExit(f"FAIL: video frame {idx} has non-opaque alpha")
        r0, g0, b0 = vid_frames[0][1][0], vid_frames[0][1][1], vid_frames[0][1][2]
        r1, g1, b1 = vid_frames[1][1][0], vid_frames[1][1][1], vid_frames[1][1][2]
        if not (r0 > 200 and b0 < 50 and b1 > 200 and r1 < 50):
            raise SystemExit(
                f"FAIL: unexpected decoded video frame colors: frame0=({r0},{g0},{b0}) frame1=({r1},{g1},{b1})"
            )
        print("PASS: multi-frame video -> filtergraph -> RGBA PAM stream decode (2x 64x64)")

    print("PASS: private FFmpeg audio, artwork, and video verification")


if __name__ == "__main__":
    main()

"""Original lo-fi background loop for the demo video, synthesised from scratch.

No samples or third-party recordings: every sound below is generated here, so the track
ships under the project's own licence (MIT OR Apache-2.0). Deterministic (fixed seed).
Usage: python3 scripts/demo_music.py <out.wav> [seconds]
"""

import sys
import wave

import numpy as np

SR = 44100
BPM = 84
BEAT = 60 / BPM
SWING = 0.12 * BEAT  # late off-beats: the lazy lo-fi feel
rng = np.random.default_rng(7)


def hz(midi):
    return 440.0 * 2 ** ((midi - 69) / 12)


def env(n, attack, decay):
    t = np.arange(n) / SR
    return np.minimum(t / attack, 1.0) * np.exp(-t / decay)


def add(buf, at, sound):
    i = int(at * SR)
    if i >= len(buf):
        return
    sound = sound[: len(buf) - i]
    buf[i : i + len(sound)] += sound


def keys(midi, dur, vel):
    """Soft electric piano: detuned sines, a little bell harmonic, slow tremolo."""
    n = int(dur * SR)
    t = np.arange(n) / SR
    f = hz(midi)
    tone = np.sin(2 * np.pi * f * t) + 0.6 * np.sin(2 * np.pi * f * 1.003 * t) + 0.18 * np.sin(2 * np.pi * f * 2 * t) * np.exp(-t / 0.25)
    return vel * tone * env(n, 0.012, 1.1) * (1 + 0.08 * np.sin(2 * np.pi * 4.5 * t))


def bass(midi, dur):
    n = int(dur * SR)
    t = np.arange(n) / SR
    return 0.55 * np.sin(2 * np.pi * hz(midi) * t) * env(n, 0.01, 0.6)


def kick():
    n = int(0.35 * SR)
    t = np.arange(n) / SR
    f = 45 + 80 * np.exp(-t / 0.04)
    return 0.9 * np.sin(2 * np.pi * np.cumsum(f) / SR) * env(n, 0.002, 0.16)


def snare():
    n = int(0.25 * SR)
    noise = np.convolve(rng.standard_normal(n), np.ones(6) / 6, "same")  # take the fizz off
    t = np.arange(n) / SR
    return 0.32 * (noise * env(n, 0.001, 0.07) + 0.6 * np.sin(2 * np.pi * 185 * t) * env(n, 0.001, 0.05))


def hat():
    n = int(0.06 * SR)
    noise = rng.standard_normal(n)
    return 0.07 * (noise - np.convolve(noise, np.ones(4) / 4, "same")) * env(n, 0.001, 0.015)


def lowpass(x, cutoff):
    spec = np.fft.rfft(x)
    f = np.fft.rfftfreq(len(x), 1 / SR)
    spec *= 1 / np.sqrt(1 + (f / cutoff) ** 4)
    return np.fft.irfft(spec, len(x))


def song(seconds):
    n = int(seconds * SR)
    music, drums = np.zeros(n), np.zeros(n)
    duck = np.ones(n)
    # Fmaj7 - G6 - Em7 - Am9: bright, hopeful, loops cleanly.
    chords = [[53, 57, 60, 64], [55, 59, 62, 64], [52, 55, 59, 62], [57, 60, 64, 67]]
    roots = [41, 43, 40, 45]
    hook = [[72, 69, None, 67], [71, None, 67, 69], [67, None, 64, 66], [69, 71, None, 72]]
    bar = 4 * BEAT
    for b in range(int(seconds / bar) + 1):
        start, k = b * bar, b % 4
        for j, m in enumerate(chords[k]):
            add(music, start + j * 0.012, keys(m, bar, 0.16))  # slight strum
            add(music, start + 2.5 * BEAT + SWING + j * 0.01, keys(m, 1.5 * BEAT, 0.08))
        add(music, start, bass(roots[k], 2 * BEAT))
        add(music, start + 2 * BEAT, bass(roots[k] + (7 if k % 2 else 12), 2 * BEAT))
        if b >= 1:  # the hook enters once the title card is gone
            for j, m in enumerate(hook[k]):
                if m is not None:
                    add(music, start + j * BEAT + (SWING if j % 2 else 0), keys(m + 12, BEAT, 0.07))
        for beat in range(4):
            at = start + beat * BEAT
            if beat in (0, 2):
                add(drums, at, kick())
                i = int(at * SR)
                d = 1 - 0.45 * np.exp(-np.arange(min(int(0.3 * SR), n - i)) / SR / 0.09) if i < n else []
                duck[i : i + len(d)] = np.minimum(duck[i : i + len(d)], d)
            else:
                add(drums, at, snare())
            add(drums, at, hat())
            add(drums, at + BEAT / 2 + SWING, hat() * 0.7)
        add(drums, start + 2.5 * BEAT + SWING, kick() * 0.5)
    t = np.arange(n) / SR
    wow = np.interp(t + 0.0012 * np.sin(2 * np.pi * 0.6 * t), t, lowpass(music, 2600) * duck)  # tape wobble
    crackle = np.zeros(n)
    pops = rng.choice(n, size=int(seconds * 9), replace=False)
    crackle[pops] = rng.uniform(-0.25, 0.25, len(pops))
    crackle = lowpass(crackle + 0.004 * rng.standard_normal(n), 5000)
    mix = wow + lowpass(drums, 6000) * 0.85 + crackle
    fade = np.minimum(1, np.minimum(t / 0.6, (seconds - t) / 2.2))
    mix *= np.clip(fade, 0, 1)
    return 0.6 * mix / np.max(np.abs(mix))


if __name__ == "__main__":
    out, seconds = sys.argv[1], float(sys.argv[2]) if len(sys.argv) > 2 else 19
    pcm = (song(seconds) * 32767).astype("<i2")
    with wave.open(out, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(pcm.tobytes())

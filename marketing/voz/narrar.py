"""Narração do vídeo: gera cada frase do roteiro com uma voz, guarda o tempo
de cada palavra e junta tudo numa faixa só.

    python marketing/voz/narrar.py
    python marketing/voz/narrar.py roteiro-agenda-email.json voz-agenda-email
        (outro roteiro desta pasta → marketing/out/voz-agenda-email/)

A voz vem do roteiro.json:
  "provider": "elevenlabs" — a voz clonada no ElevenLabs ("voice_id"); a chave
      fica na variável de ambiente ELEVENLABS_API_KEY (do usuário do Windows),
      nunca no repositório. O ElevenLabs devolve o tempo de cada letra.
  "provider": "edge" (padrão) — voz neural da Microsoft ("voice"), grátis.

Lê marketing/voz/roteiro.json e escreve em marketing/out/voz/:
  narracao.wav   — a faixa de voz (mono, 24 kHz)
  timeline.json  — quando começa e termina cada frase e cada palavra (segundos)

Precisa de `pip install edge-tts imageio-ffmpeg` e de internet (a voz é da Microsoft).
"""

import asyncio
import base64
import json
import os
import subprocess
import sys
import urllib.error
import urllib.request
import wave
from pathlib import Path

import edge_tts
import imageio_ffmpeg

HERE = Path(__file__).resolve().parent
OUT = HERE.parent / "out" / "voz"
RATE = 24_000
LEAD = 0.35  # silêncio antes da primeira fala
TAIL = 1.6   # o fim segura a última cena (logo e link)


async def speak(text: str, voice: str, rate: str, pitch: str, mp3: Path) -> list[dict]:
    """Uma frase em mp3; devolve as palavras com início e fim (segundos)."""
    words: list[dict] = []
    com = edge_tts.Communicate(text, voice, rate=rate, pitch=pitch, boundary="WordBoundary")
    with mp3.open("wb") as f:
        async for chunk in com.stream():
            if chunk["type"] == "audio":
                f.write(chunk["data"])
            elif chunk["type"] == "WordBoundary":
                start = chunk["offset"] / 10_000_000
                words.append({"w": chunk["text"], "start": start, "end": start + chunk["duration"] / 10_000_000})
    return words


def elevenlabs_key() -> str:
    """The API key: this process's environment, else the Windows user's (set
    after this terminal opened)."""
    key = os.environ.get("ELEVENLABS_API_KEY", "").strip()
    if not key and sys.platform == "win32":
        import winreg

        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, "Environment") as k:
                key = str(winreg.QueryValueEx(k, "ELEVENLABS_API_KEY")[0]).strip()
        except OSError:
            key = ""
    if not key:
        raise SystemExit("Defina ELEVENLABS_API_KEY (veja marketing/voz/GRAVAR.md).")
    return key


def words_from_alignment(al: dict) -> list[dict]:
    """ElevenLabs gives a time per character: join them into words."""
    words: list[dict] = []
    cur, start, end = "", 0.0, 0.0
    for ch, a, b in zip(al["characters"], al["character_start_times_seconds"], al["character_end_times_seconds"]):
        if ch.isspace():
            if cur:
                words.append({"w": cur, "start": start, "end": end})
            cur = ""
            continue
        if not cur:
            start = a
        cur += ch
        end = b
    if cur:
        words.append({"w": cur, "start": start, "end": end})
    # Punctuation alone ("…", "-") is not a word to show.
    return [w for w in words if any(c.isalnum() for c in w["w"])]


def eleven(text: str, script: dict, mp3: Path, prev: str, nxt: str) -> list[dict]:
    """One line with the cloned voice; the previous/next lines keep the
    intonation flowing from one to the other."""
    body = {
        "text": text,
        "model_id": script.get("model", "eleven_multilingual_v2"),
        "previous_text": prev,
        "next_text": nxt,
        "voice_settings": {
            "stability": script.get("stability", 0.42),
            "similarity_boost": script.get("similarity", 0.88),
            "style": script.get("style", 0.32),
            "use_speaker_boost": True,
            "speed": script.get("speed", 1.05),
        },
    }
    req = urllib.request.Request(
        f"https://api.elevenlabs.io/v1/text-to-speech/{script['voice_id']}/with-timestamps?output_format=mp3_44100_128",
        data=json.dumps(body).encode(),
        headers={"xi-api-key": elevenlabs_key(), "Content-Type": "application/json"},
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=90) as r:
            data = json.loads(r.read())
    except urllib.error.HTTPError as e:
        detail = e.read().decode(errors="replace")[:300]
        raise SystemExit(f"ElevenLabs ({e.code}): {detail}")
    mp3.write_bytes(base64.b64decode(data["audio_base64"]))
    return words_from_alignment(data.get("alignment") or data["normalized_alignment"])


def to_pcm(mp3: Path) -> bytes:
    """mp3 → PCM 16-bit mono 24 kHz."""
    ffmpeg = imageio_ffmpeg.get_ffmpeg_exe()
    out = subprocess.run(
        [ffmpeg, "-v", "error", "-i", str(mp3), "-f", "s16le", "-ac", "1", "-ar", str(RATE), "-"],
        check=True,
        capture_output=True,
    )
    return out.stdout


async def main() -> None:
    global OUT
    args = sys.argv[1:]
    script = json.loads((HERE / (args[0] if args else "roteiro.json")).read_text(encoding="utf-8"))
    if len(args) > 1:
        OUT = HERE.parent / "out" / args[1]
    OUT.mkdir(parents=True, exist_ok=True)
    silence = lambda secs: b"\x00\x00" * int(secs * RATE)
    pcm = bytearray(silence(LEAD))
    t = LEAD
    lines = []
    provider = script.get("provider", "edge")
    texts = [l["text"] for l in script["lines"]]
    for i, line in enumerate(script["lines"]):
        mp3 = OUT / f"{line['id']}.mp3"
        # A line already said with the same text and voice is kept (no new
        # ElevenLabs credits): change its text, or delete its .json, to redo it.
        cache = OUT / f"{line['id']}.json"
        voice_key = [provider, script.get("voice_id"), script.get("model"), script.get("speed"), script.get("stability"), script.get("similarity"), script.get("style"), script.get("voice"), script.get("rate"), script.get("pitch")]
        saved = json.loads(cache.read_text(encoding="utf-8")) if cache.exists() else {}
        if mp3.exists() and saved.get("text") == line["text"] and saved.get("voice") == voice_key:
            words = saved["words"]
        else:
            if provider == "elevenlabs":
                words = eleven(line["text"], script, mp3, " ".join(texts[max(0, i - 2) : i]), " ".join(texts[i + 1 : i + 3]))
            else:
                words = await speak(line["text"], script["voice"], script["rate"], script["pitch"], mp3)
            cache.write_text(json.dumps({"text": line["text"], "voice": voice_key, "words": words}, ensure_ascii=False), encoding="utf-8")
        audio = to_pcm(mp3)
        # The voice comes with silence before and after: keep from just before
        # the first word to just after the last one (a brisker pace).
        if words:
            head = max(0.0, words[0]["start"] - 0.06)
            tail = words[-1]["end"] + 0.14
            audio = audio[int(head * RATE) * 2 : int(tail * RATE) * 2]
            for w in words:
                w["start"] -= head
                w["end"] -= head
        secs = len(audio) / 2 / RATE
        lines.append(
            {
                "id": line["id"],
                "text": line["text"],
                "start": round(t, 3),
                "end": round(t + secs, 3),
                "words": [{"w": w["w"], "start": round(t + w["start"], 3), "end": round(t + w["end"], 3)} for w in words],
            }
        )
        pcm += audio
        t += secs
        gap = float(line.get("gap", script.get("gap", 0.3)))
        pcm += silence(gap)
        t += gap
        print(f"{line['id']:9s} {secs:5.2f}s  {len(words)} palavras")
    pcm += silence(TAIL)
    t += TAIL
    with wave.open(str(OUT / "narracao.wav"), "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(bytes(pcm))
    (OUT / "timeline.json").write_text(json.dumps({"total": round(t, 3), "lines": lines}, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"total {t:.2f}s -> {OUT}")


if __name__ == "__main__":
    sys.exit(asyncio.run(main()))
